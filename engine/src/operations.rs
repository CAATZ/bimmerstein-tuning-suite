//! Numeric rectangle editing, local revert points and reviewed table copies.
use super::{Change, Document, Kind, Target};
mod donor;
pub use donor::{Difference, Donor, ImportMode};
use serde::Deserialize;

#[derive(Clone, Deserialize)]
pub struct Selection {
    pub top: usize,
    pub left: usize,
    pub bottom: usize,
    pub right: usize,
    /// Sparse row-major selection within the rectangle. None selects every cell.
    #[serde(default)]
    pub cells: Option<std::collections::BTreeSet<usize>>,
}

impl Selection {
    pub fn positions(
        &self,
        table: &crate::Table,
    ) -> Result<impl Iterator<Item = (usize, usize)> + '_, String> {
        let (rows, cols) = (table.rows, table.cols);
        let (top, left, bottom, right) = (self.top, self.left, self.bottom, self.right);
        if top > bottom || left > right || bottom >= rows || right >= cols {
            return Err("Choose a rectangle inside the current table.".into());
        }
        if let Some(points) = &self.cells
            && (points.is_empty()
                || points.iter().any(|&i| {
                    !(top..=bottom).contains(&(i / cols)) || !(left..=right).contains(&(i % cols))
                }))
        {
            return Err("Selection falls outside this table.".into());
        }
        Ok((top..=bottom).flat_map(move |r| {
            (left..=right)
                .filter(move |&c| {
                    self.cells
                        .as_ref()
                        .is_none_or(|s| s.contains(&(r * cols + c)))
                })
                .map(move |c| (r, c))
        }))
    }

    pub fn new(r: usize, c: usize, end_r: usize, end_c: usize) -> Self {
        Self {
            top: r.min(end_r),
            left: c.min(end_c),
            bottom: r.max(end_r),
            right: c.max(end_c),
            cells: None,
        }
    }
}

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Operation {
    Set,
    Add,
    Subtract,
    Multiply,
    Divide,
    Percent,
    Increment,
    Interpolate,
    Horizontal,
    Vertical,
    RampX,
    RampY,
    Normalize,
    Clamp,
    Row,
    Column,
    Smooth,
    Blend,
}

#[derive(Deserialize)]
pub struct MathEdit {
    pub selection: Selection,
    pub operation: Operation,
    pub raw: bool,
    #[serde(default)]
    pub amount: f64,
    #[serde(default)]
    pub end: f64,
    pub text: Option<String>,
}

#[derive(Default, serde::Serialize)]
pub struct Calculation {
    pub report: crate::EditReport,
    /// Row-major index and before / after in the selected scale. Filled only for a preview.
    pub values: Vec<(usize, f64, f64)>,
    #[serde(skip)]
    writes: Vec<Change>,
}

impl Operation {
    fn name(self) -> &'static str {
        match self {
            Self::Set => "Set",
            Self::Add => "Add",
            Self::Subtract => "Subtract",
            Self::Multiply => "Multiply",
            Self::Divide => "Divide",
            Self::Percent => "Percent",
            Self::Increment => "Step",
            Self::Interpolate => "Interpolate",
            Self::Horizontal => "Interpolate rows",
            Self::Vertical => "Interpolate columns",
            Self::RampX => "Row ramp",
            Self::RampY => "Column ramp",
            Self::Normalize => "Normalize",
            Self::Clamp => "Clamp",
            Self::Row => "Copy first row",
            Self::Column => "Copy first column",
            Self::Smooth => "Smooth",
            Self::Blend => "Blend edges",
        }
    }

    pub(crate) fn arithmetic(self, current: f64, amount: f64) -> Result<f64, String> {
        Ok(match self {
            Self::Set => amount,
            Self::Add | Self::Increment => current + amount,
            Self::Subtract => current - amount,
            Self::Multiply => current * amount,
            Self::Divide if amount == 0. => return Err("Division by zero is not allowed.".into()),
            Self::Divide => current / amount,
            Self::Percent => current * (1. + amount / 100.),
            _ => return Err("Choose a table selection for this operation.".into()),
        })
    }
}

fn weights(
    d: &Document,
    from: usize,
    to: usize,
    axis: fn(usize) -> Target,
) -> Result<Vec<f64>, String> {
    if from == to {
        return Ok(vec![0.]);
    }
    let mut xs = (from..=to)
        .map(|i| d.read(axis(i)).map(|v| v.real))
        .collect::<Result<Vec<_>, _>>()?;
    let first = xs[0];
    let span = xs[to - from] - first;
    if span == 0. || xs.windows(2).any(|p| (p[1] - p[0]) * span < 0.) {
        return Err("Select ordered breakpoints with distinct endpoints.".into());
    }
    for x in &mut xs {
        *x = (*x - first) / span;
    }
    Ok(xs)
}

impl Document {
    pub fn transform(
        &mut self,
        area: Selection,
        op: Operation,
        amount: f64,
        raw: bool,
    ) -> Result<(), String> {
        self.apply_math(&MathEdit {
            selection: area,
            operation: op,
            amount,
            raw,
            text: None,
            end: 0.,
        })
        .map(|_| ())
    }

    pub fn preview_math(&self, edit: &MathEdit) -> Result<Calculation, String> {
        self.calculate(edit, true)
    }

    pub fn apply_math(&mut self, edit: &MathEdit) -> Result<crate::EditReport, String> {
        let calc = self.calculate(edit, false)?;
        self.commit(calc.writes, edit.operation.name());
        Ok(calc.report)
    }

    fn calculate(&self, edit: &MathEdit, preview: bool) -> Result<Calculation, String> {
        use Operation::*;
        let t = self.table();
        let area = &edit.selection;
        let Selection {
            top,
            left,
            bottom,
            right,
            ..
        } = *area;
        let positions = area.positions(t)?;
        let (op, raw, amount, end) = (edit.operation, edit.raw, edit.amount, edit.end);
        if t.locked || t.values.storage.bounds().is_none() || matches!(t.kind, Kind::Switch(_)) {
            return Err("Choose an editable numeric table.".into());
        }
        if !amount.is_finite() || !end.is_finite() || (op == Divide && amount == 0.) {
            return Err("Enter a finite amount and a nonzero divisor.".into());
        }
        if matches!(op, Smooth | Blend) && !(0.0..=100.).contains(&amount) {
            return Err("Use a strength from 0 to 100%.".into());
        }
        if matches!(op, Clamp | Normalize) && end < amount {
            return Err("The maximum must be at least the minimum.".into());
        }
        if area.cells.is_some()
            && matches!(
                op,
                Interpolate | Horizontal | Vertical | Row | Column | RampX | RampY
            )
        {
            return Err("Select a continuous rectangle for this operation.".into());
        }
        if (matches!(op, Horizontal | Column | RampX) && left == right)
            || (matches!(op, Vertical | Row | RampY) && top == bottom)
            || (op == Interpolate && top == bottom && left == right)
        {
            return Err("Select at least two cells in the specified direction.".into());
        }

        let field = &t.values;
        let stored = |r, c| field.read_storage(field.offsets(r * t.cols + c).unwrap(), &self.bytes);
        let value = |code| if raw { code as f64 } else { field.real(code) };
        let at = |r, c| value(stored(r, c));
        let xs = if matches!(op, Interpolate | Horizontal) {
            weights(self, left, right, Target::X)?
        } else {
            vec![]
        };
        let ys = if matches!(op, Interpolate | Vertical) {
            weights(self, top, bottom, Target::Y)?
        } else {
            vec![]
        };
        let lerp = |a: f64, b: f64, w: f64| a + (b - a) * w;
        let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
        if op == Normalize {
            for (r, c) in area.positions(t)? {
                let x = at(r, c);
                low = low.min(x);
                high = high.max(x);
            }
            if high == low {
                return Err("Normalize needs at least two different values.".into());
            }
        }
        let mut calc = Calculation::default();
        for (r, c) in positions {
            let index = r * t.cols + c;
            let old = stored(r, c);
            let current = value(old);
            let next = match op {
                Set if edit.text.is_some() => {
                    field.parse_input(edit.text.as_ref().unwrap(), raw, false)?
                }
                Interpolate => lerp(
                    lerp(at(top, left), at(top, right), xs[c - left]),
                    lerp(at(bottom, left), at(bottom, right), xs[c - left]),
                    ys[r - top],
                ),
                Horizontal => lerp(at(r, left), at(r, right), xs[c - left]),
                Vertical => lerp(at(top, c), at(bottom, c), ys[r - top]),
                RampX => lerp(amount, end, (c - left) as f64 / (right - left) as f64),
                RampY => lerp(amount, end, (r - top) as f64 / (bottom - top) as f64),
                Row => at(top, c),
                Column => at(r, left),
                Clamp => current.clamp(amount, end),
                Normalize => lerp(amount, end, (current - low) / (high - low)),
                Smooth | Blend => {
                    // Simultaneous four-neighbor pass. Only the outside of the
                    // selected region contributes to edge blending.
                    let (mut sum, mut n) = (0., 0.);
                    for (y, x) in [
                        (r.wrapping_sub(1), c),
                        (r + 1, c),
                        (r, c.wrapping_sub(1)),
                        (r, c + 1),
                    ] {
                        if y >= t.rows || x >= t.cols {
                            continue;
                        }
                        if op == Blend
                            && (top..=bottom).contains(&y)
                            && (left..=right).contains(&x)
                            && area
                                .cells
                                .as_ref()
                                .is_none_or(|s| s.contains(&(y * t.cols + x)))
                        {
                            continue;
                        }
                        sum += at(y, x);
                        n += 1.;
                    }
                    if n == 0. {
                        calc.report.skipped += 1;
                        continue;
                    }
                    lerp(current, sum / n, amount / 100.)
                }
                _ => op.arithmetic(current, amount)?,
            };
            if !next.is_finite() {
                return Err("Operation exceeded numeric range.".into());
            }
            let (mut code, mut limited) = field.store_number(next, raw)?;
            if next == current {
                code = old;
            }
            if op == Increment && !raw && amount != 0. && old == code {
                let (lo, hi) = field.storage.bounds().unwrap();
                let step = if amount.signum() == field.step.signum() {
                    1
                } else {
                    -1
                };
                code = (code + step).clamp(lo, hi);
                limited = code == old;
            }
            let after = value(code);
            calc.report += crate::EditReport::numeric(next, after, limited, old != code);
            if preview {
                calc.values.push((index, current, after));
            }
            if old != code {
                self.append_change(
                    &mut calc.writes,
                    Target::Cell(r, c),
                    &code.to_string(),
                    true,
                    false,
                )?;
            }
        }
        self.validate_edits(&calc.writes)?;
        Ok(calc)
    }

    pub fn revert_point(&mut self) -> Result<(), String> {
        self.set_revert_points(1)
    }

    fn revert_range(&self, count: usize) -> Result<std::ops::Range<usize>, String> {
        let range = self.active..self.active.saturating_add(count);
        let tables = self.tables.get(range.clone()).ok_or("Unknown table.")?;
        if tables.iter().any(|t| t.locked) {
            return Err("Locked table.".into());
        }
        Ok(range)
    }

    pub fn set_revert_points(&mut self, count: usize) -> Result<(), String> {
        for index in self.revert_range(count)? {
            self.history[index].revert = Some(
                self.tables[index]
                    .stored_bytes()
                    .map(|(i, _)| self.bytes[i])
                    .collect(),
            );
        }
        Ok(())
    }

    pub fn revert(&mut self) -> Result<(), String> {
        self.revert_group(1)
    }

    /// Restore exact storage bytes, keeping each changed word intact for Undo.
    pub fn revert_selection(
        &mut self,
        targets: impl IntoIterator<Item = Target>,
    ) -> Result<(), String> {
        let table = self.table();
        if table.locked || matches!(table.kind, Kind::Switch(_)) {
            return Err("Choose an editable numeric table.".into());
        }
        let point = self.history[self.active].revert.as_deref();
        let mut changes = Vec::new();
        for target in targets {
            let (field, index) = table.locate(target)?;
            let offsets = field.offsets(index).ok_or("This axis is fixed.")?;
            let first = table.checkpoint_start(target, index, field.storage.width());
            let mask = field.storage.mask();
            let word = offsets.enumerate().map(|(i, address)| Change {
                address,
                before: self.bytes[address],
                after: point.map_or(self.saved[address], |p| p[first + i]),
                mask,
            });
            if word.clone().any(|c| (c.before ^ c.after) & mask != 0) {
                changes.extend(word);
            }
        }
        self.apply_named(Self::merge_changes(changes)?, "Revert selection")
    }

    /// Validate all masks before changing a single byte of a bitwise group.
    pub fn revert_group(&mut self, count: usize) -> Result<(), String> {
        let mut changes = Vec::new();
        for index in self.revert_range(count)? {
            let point = &self.history[index].revert;
            changes.extend(self.tables[index].stored_bytes().enumerate().filter_map(
                |(i, (address, mask))| {
                    let after = point.as_ref().map_or(self.saved[address], |p| p[i]);
                    let before = self.bytes[address];
                    ((before ^ after) & mask != 0).then_some(Change {
                        address,
                        before,
                        after,
                        mask,
                    })
                },
            ));
        }
        self.apply(changes)
    }
}
