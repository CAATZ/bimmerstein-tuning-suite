//! Numerical previews operate on local values. Only a reviewed, current proposal can mutate bytes.
mod adjust;
pub mod afr;
pub mod corrections;
mod maf;
mod map;
mod resample;
use crate::{Document, Kind, Storage, Target};
pub use adjust::{AdjustedSource, adjust_source};
pub use maf::{
    MafMode, MafRequest, canonical_volts, destination_volts, maf_flow_unit, maf_mode, scale_maf,
};
pub use map::{Grid, Output, transform};
use serde::{Deserialize, Serialize};
type Result<T> = std::result::Result<T, String>;

#[derive(Default, Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Request {
    pub operation: String,
    pub source: Vec<f64>,
    pub selected: Vec<usize>,
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    /// Map Studio interpolates on stored breakpoints. The numerical API
    /// accepts arbitrary target coordinates before conversion to storage.
    pub quantize_axes: bool,
    pub method: String,
    pub boundary: String,
    pub maf: Option<MafRequest>,
}

/// Stored endpoints differ from ordinary rounding. Retain even unchanged endpoints.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct LimitedCell {
    pub index: usize,
    pub requested: f64,
    pub stored: f64,
}

pub(crate) fn data_code(
    field: &crate::Field,
    index: usize,
    requested: f64,
    limits: &mut Vec<LimitedCell>,
) -> Result<i64> {
    let (code, limited) = field.store_number(requested, false)?;
    if limited {
        limits.push(LimitedCell {
            index,
            requested,
            stored: field.real(code),
        });
    }
    Ok(code)
}

#[derive(Debug, Clone, Serialize)]
pub struct Preview {
    pub calculated: Vec<f64>,
    pub limited: Vec<LimitedCell>,
    pub rounded_cells: Vec<usize>,
    pub changed_cells: Vec<usize>,
    pub blocked: Option<String>,
    pub source: Vec<f64>,
    pub values: Vec<f64>,
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub volts: Vec<f64>,
    pub marked: Vec<usize>,
    pub warnings: Vec<String>,
    pub changed: usize,
    pub axes_changed: usize,
    pub rounded: usize,
    #[serde(skip)]
    image: Vec<u8>,
    #[serde(skip)]
    active: usize,
    #[serde(skip)]
    table: crate::Table,
    #[serde(skip)]
    edits: Vec<(Target, i64)>,
    #[serde(skip)]
    history: Option<ResultHistory>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ResultAction {
    Edit {
        changes: Vec<(usize, f64)>,
    },
    Adjust {
        selected: Vec<usize>,
        operation: crate::operations::Operation,
        amount: f64,
    },
    Undo,
    Redo,
}

type Delta = Vec<(usize, f64, Option<LimitedCell>)>;

// Qt retains 100 states including the current one. Only changed cells need history.
#[derive(Default, Debug, Clone)]
struct ResultHistory {
    undo: std::collections::VecDeque<Delta>,
    redo: Vec<Delta>,
}

// Small streaming QR solve for degree-four curves and local weighted planes.
// Orthogonal rotations avoid squaring the condition number as normal equations would.
pub(crate) fn least_squares<const N: usize>(
    rows: impl IntoIterator<Item = ([f64; N], f64)>,
) -> Result<[f64; N]> {
    let (r, b) = qr(rows);
    back_substitute(&r, b)
}

/// Return the upper triangular factor R and the projected observations Qᵀb.
pub(crate) fn qr<const N: usize>(
    rows: impl IntoIterator<Item = ([f64; N], f64)>,
) -> ([[f64; N]; N], [f64; N]) {
    let mut r = [[0.; N]; N];
    let mut b = [0.; N];
    for (mut row, mut z) in rows {
        for i in 0..N {
            if row[i] == 0. {
                continue;
            }
            let len = f64::hypot(r[i][i], row[i]);
            let (c, s) = (r[i][i] / len, row[i] / len);
            for (v, w) in r[i][i..].iter_mut().zip(&mut row[i..]) {
                (*v, *w) = (c * *v + s * *w, c * *w - s * *v);
            }
            (b[i], z) = (c * b[i] + s * z, c * z - s * b[i]);
        }
    }
    (r, b)
}

pub(crate) fn back_substitute<const N: usize>(
    r: &[[f64; N]; N],
    mut b: [f64; N],
) -> Result<[f64; N]> {
    for i in (0..N).rev() {
        b[i] = (b[i] - (i + 1..N).map(|j| r[i][j] * b[j]).sum::<f64>()) / r[i][i];
        if !b[i].is_finite() || r[i][i].abs() < f64::EPSILON {
            return Err("Insufficient independent samples.".into());
        }
    }
    Ok(b)
}

fn axis(doc: &Document, index: usize, horizontal: bool, len: usize) -> Result<Vec<f64>> {
    (0..len)
        .map(|i| {
            doc.read_from(
                index,
                if horizontal {
                    Target::X(i)
                } else {
                    Target::Y(i)
                },
            )
            .map(|v| v.real)
        })
        .collect()
}

fn stage(doc: &Document, target: Target, value: &mut f64) -> Result<Option<(Target, i64)>> {
    let (field, _) = doc.table().locate(target)?;
    // Breakpoints and already-converted values must be exactly representable.
    let raw = field.quantize_strict(*value)?;
    stage_code(doc, target, raw, value)
}

fn stage_code(
    doc: &Document,
    target: Target,
    raw: i64,
    value: &mut f64,
) -> Result<Option<(Target, i64)>> {
    let (field, _) = doc.table().locate(target)?;
    let current = doc.read(target)?;
    let changed = current.raw != Some(raw);
    if changed && !current.editable {
        return Err("The result would change locked storage.".into());
    }
    *value = field.real(raw);
    Ok(changed.then_some((target, raw)))
}

pub fn preview(doc: &Document, request: &Request) -> Result<Preview> {
    let mut p = prepare(doc, request, false)?;
    if matches!(
        request.operation.as_str(),
        "edit" | "resample" | "expand" | "smooth" | "repair"
    ) {
        p.history = Some(ResultHistory::default());
    }
    Ok(p)
}

fn even_axis(source: &[f64], count: usize) -> Vec<f64> {
    let last = source[source.len() - 1];
    let step = (last - source[0]) / (count - 1) as f64;
    (0..count)
        .map(|i| {
            if i + 1 == count {
                last
            } else {
                source[0] + step * i as f64
            }
        })
        .collect()
}

fn check_table(doc: &Document, operation: &str, scalar: bool) -> Result<()> {
    let table = doc.table();
    let count = table.rows * table.cols;
    let grid = matches!(table.kind, Kind::Map | Kind::Curve) && (2..=65_536).contains(&count);
    if !(grid || scalar)
        || matches!(
            table.values.storage.base(),
            Storage::Hex(_) | Storage::Bit(_)
        )
    {
        return Err("Select a numeric curve or map with 2 to 65,536 cells.".into());
    }
    if table.locked && !matches!(operation, "snapshot" | "detect" | "padding") {
        return Err("This table is locked.".into());
    }
    Ok(())
}

fn table_axes(doc: &Document) -> Result<(Vec<f64>, Vec<f64>)> {
    let table = doc.table();
    let vertical = table.cols == 1;
    let x = axis(
        doc,
        doc.active(),
        !vertical,
        if vertical { table.rows } else { table.cols },
    )?;
    let y = if vertical || table.rows == 1 {
        vec![]
    } else {
        axis(doc, doc.active(), false, table.rows)?
    };
    Ok((x, y))
}

fn prepare(doc: &Document, request: &Request, injector_flow: bool) -> Result<Preview> {
    let table = doc.table();
    let count = table.rows * table.cols;
    let scalar = injector_flow && table.kind == Kind::Scalar && count == 1;
    check_table(doc, &request.operation, scalar)?;
    let vertical = table.cols == 1;
    let source: Vec<_> = (0..count)
        .map(|i| {
            doc.read(Target::Cell(i / table.cols, i % table.cols))
                .map(|v| v.real)
        })
        .collect::<Result<_>>()?;
    let (x, y) = table_axes(doc)?;
    let rounded = |v: f64, stored: f64| {
        usize::from((v - stored).abs() > 1e-12 * v.abs().max(stored.abs()).max(1.))
    };
    let mut p = Preview {
        calculated: vec![],
        limited: vec![],
        rounded_cells: vec![],
        changed_cells: vec![],
        blocked: None,
        values: source.clone(),
        source,
        x,
        y,
        volts: vec![],
        marked: vec![],
        warnings: vec![],
        changed: 0,
        axes_changed: 0,
        rounded: 0,
        image: doc.bytes().to_vec(),
        active: doc.active(),
        table: table.clone(),
        edits: vec![],
        history: None,
    };
    match request.operation.as_str() {
        "snapshot" => return Ok(p),
        "edit" if scalar && request.source.len() == 1 => p.values.clone_from(&request.source),
        "maf" => maf::propose(
            doc,
            request.maf.as_ref().ok_or("Missing MAF inputs.")?,
            &mut p,
        )?,
        _ => {
            let input = if request.source.is_empty() {
                &p.source
            } else {
                &request.source
            };
            if input.len() != count || input.iter().any(|v| !v.is_finite()) {
                return Err("Check local source dimensions and numbers.".into());
            }
            let mut grid = Grid {
                x: p.x.clone(),
                y: p.y.clone(),
                values: input.clone(),
            };
            let op = request.operation.as_str();
            if op == "padding" {
                p.marked = grid.active_region()?;
                return Ok(p);
            }
            if op == "edit" && !request.selected.is_empty() {
                grid.mirror_edits(&request.selected, request.selected.len() == count)?;
            }
            // Qt evaluates the interpolant at the stored destination breakpoints.
            // Rounding the axes after interpolation changes the resulting bytes.
            let out = if matches!(op, "resample" | "expand") {
                let stored = request.quantize_axes || op == "expand";
                if stored && !request.selected.is_empty() {
                    grid = grid.region(&request.selected)?;
                }
                for (a, new, source, horizontal) in [
                    (&mut p.x, &request.x, &grid.x, !vertical),
                    (&mut p.y, &request.y, &grid.y, false),
                ] {
                    if a.is_empty() && (new.is_empty() || op == "expand") {
                        continue;
                    }
                    if op == "expand" {
                        let axis = if horizontal {
                            Target::X(0)
                        } else {
                            Target::Y(0)
                        };
                        if !doc.read(axis)?.editable {
                            continue;
                        }
                        *a = even_axis(source, a.len());
                    } else if new.is_empty() || new == a {
                        continue;
                    } else if new.len() != a.len() {
                        return Err("Keep the destination axis lengths unchanged.".into());
                    } else {
                        a.clone_from(new);
                    }
                    for (i, v) in a.iter_mut().enumerate() {
                        let input = *v;
                        p.edits.extend(stage(
                            doc,
                            if horizontal {
                                Target::X(i)
                            } else {
                                Target::Y(i)
                            },
                            v,
                        )?);
                        p.rounded += rounded(input, *v);
                    }
                    map::validate_axis(a, false).map_err(
                        |_| "Axis must remain strictly monotonic after storage quantization.",
                    )?;
                }
                if stored {
                    transform(
                        &grid,
                        &Request {
                            operation: "resample".into(),
                            method: request.method.clone(),
                            boundary: request.boundary.clone(),
                            x: p.x.clone(),
                            y: p.y.clone(),
                            ..Default::default()
                        },
                    )?
                } else {
                    transform(&grid, request)?
                }
            } else {
                transform(&grid, request)?
            };
            p.marked = out.marked;
            p.values = out.values;
            if op == "detect" {
                return Ok(p);
            }
        }
    }
    p.axes_changed = p.edits.len();
    for (i, v) in p.values.iter_mut().enumerate() {
        let input = *v;
        let raw = data_code(&table.values, i, input, &mut p.limited)?;
        if let Some(edit) = stage_code(doc, Target::Cell(i / table.cols, i % table.cols), raw, v)? {
            p.edits.push(edit);
            p.changed_cells.push(i);
        }
        if p.limited.last().is_none_or(|limit| limit.index != i) && rounded(input, *v) > 0 {
            p.rounded += 1;
            p.rounded_cells.push(i);
        }
    }
    p.changed = p.edits.len();
    Ok(p)
}

/// Review the local Source against the table's original breakpoints. No pending
/// Result or ROM snapshot is needed until the user generates a new Result.
pub fn source_operation(
    doc: &Document,
    source: Vec<f64>,
    operation: &str,
    selected: Vec<usize>,
) -> Result<Output> {
    source_review(doc, source, operation, selected, 100)
}

pub fn source_review(
    doc: &Document,
    source: Vec<f64>,
    operation: &str,
    selected: Vec<usize>,
    strength: u8,
) -> Result<Output> {
    check_table(doc, operation, false)?;
    let (x, y) = table_axes(doc)?;
    let grid = Grid {
        x,
        y,
        values: source,
    };
    review_operation(doc, &grid, operation, selected, strength)
}

fn review_operation(
    doc: &Document,
    grid: &Grid,
    operation: &str,
    selected: Vec<usize>,
    strength: u8,
) -> Result<Output> {
    if !matches!(operation, "detect" | "repair" | "smooth") {
        return Err("Choose Detect, Repair or Smooth.".into());
    }
    let request = Request {
        operation: operation.into(),
        selected,
        ..Default::default()
    };
    let mut out = transform(grid, &request)?;
    if operation == "detect" {
        out.values.clear();
    } else {
        let table = doc.table();
        let field = &table.values;
        for (i, value) in out.values.iter_mut().enumerate() {
            if operation == "smooth" && strength < 100 {
                *value = grid.values[i] + (*value - grid.values[i]) * f64::from(strength) / 100.;
            }
            let raw = data_code(field, i, *value, &mut out.limited)?;
            if doc.locks.is_empty() {
                *value = field.real(raw);
            } else {
                // Another table may lock individual cells through shared storage.
                stage_code(
                    doc,
                    Target::Cell(i / table.cols, i % table.cols),
                    raw,
                    value,
                )?;
            }
        }
    }
    Ok(out)
}

impl Preview {
    /// Saving can finalize checksums outside the table without changing Studio's inputs.
    pub fn refresh_after_save(&mut self, doc: &Document) -> bool {
        if self.history.is_none()
            || self.active != doc.active()
            || self.table != *doc.table()
            || self.image.len() != doc.bytes().len()
            || self.table.dirty(doc.bytes(), &self.image)
        {
            return false;
        }
        self.image.copy_from_slice(doc.bytes());
        true
    }

    fn check_current(&self, doc: &Document) -> Result<()> {
        if doc.active() != self.active || doc.table() != &self.table || doc.bytes() != self.image {
            return Err("Preview is stale. Preview the current table again.".into());
        }
        Ok(())
    }

    pub fn can_undo(&self) -> bool {
        self.history.as_ref().is_some_and(|h| !h.undo.is_empty())
    }

    pub fn can_redo(&self) -> bool {
        self.history.as_ref().is_some_and(|h| !h.redo.is_empty())
    }

    /// Review against the edited Result. Only an accepted proposal goes through revise.
    pub fn result_operation(
        &self,
        doc: &Document,
        operation: &str,
        selected: Vec<usize>,
    ) -> Result<Output> {
        self.result_review(doc, operation, selected, 100)
    }

    pub fn result_review(
        &self,
        doc: &Document,
        operation: &str,
        selected: Vec<usize>,
        strength: u8,
    ) -> Result<Output> {
        self.check_current(doc)?;
        if self.history.is_none() {
            return Err("This preview is read-only.".into());
        }
        let grid = Grid {
            x: self.x.clone(),
            y: self.y.clone(),
            values: self.values.clone(),
        };
        review_operation(doc, &grid, operation, selected, strength)
    }

    /// Edit only the Result layer. Resampled axes and extrapolation marks stay intact.
    pub fn revise(&mut self, doc: &Document, action: ResultAction) -> Result<()> {
        self.check_current(doc)?;
        let history = self.history.as_mut().ok_or("This preview is read-only.")?;
        let mut values = self.values.clone();
        let mut limits = Vec::new();
        let mut touched = Vec::new();
        let mut restoring = false;
        if let ResultAction::Adjust {
            selected,
            operation,
            amount,
        } = &action
        {
            let mut grid = Grid {
                x: self.x.clone(),
                y: self.y.clone(),
                values,
            };
            grid.adjust(
                &self.table.values,
                selected,
                *operation,
                *amount,
                &mut limits,
            )?;
            touched.extend_from_slice(selected);
            values = grid.values;
        } else if let ResultAction::Edit { changes } = &action {
            let field = &self.table.values;
            let mut selected = Vec::with_capacity(changes.len());
            for &(i, value) in changes {
                let cell = values
                    .get_mut(i)
                    .ok_or("Selection is outside the result.")?;
                *cell = field.real(data_code(field, i, value, &mut limits)?);
                touched.push(i);
                selected.push(i);
            }
            // Qt uses the first physical copy on whole-grid paste. Partial edits
            // propagate only cells that actually differ after quantization.
            if map::has_padding(&self.x, &self.y) {
                selected.sort_unstable();
                selected.dedup();
                if selected.len() != values.len() {
                    selected.retain(|&i| values[i] != self.values[i]);
                }
                let mut grid = Grid {
                    x: self.x.clone(),
                    y: self.y.clone(),
                    values,
                };
                grid.mirror_edits(&selected, selected.len() == grid.values.len())?;
                values = grid.values;
            }
        } else {
            let delta = if matches!(action, ResultAction::Undo) {
                history.undo.back().ok_or("Nothing to undo.")?
            } else {
                history.redo.last().ok_or("Nothing to redo.")?
            };
            restoring = true;
            for &(i, value, previous_limit) in delta {
                touched.push(i);
                limits.extend(previous_limit);
                values[i] = value;
            }
        }

        // Stage every changed cell before replacing any part of the valid review.
        let cols = self.table.cols;
        let mut edits = Vec::new();
        let mut previous = Vec::new();
        let old = self
            .limited
            .iter()
            .map(|v| (v.index, *v))
            .collect::<std::collections::BTreeMap<_, _>>();
        let mut next = old.clone();
        for i in touched {
            next.remove(&i);
        }
        for v in limits {
            if values[v.index] == v.stored {
                next.insert(v.index, v);
            }
        }
        for (i, value) in values.iter_mut().enumerate() {
            if *value != self.values[i] {
                edits.extend(stage(doc, Target::Cell(i / cols, i % cols), value)?);
                if !restoring && next.get(&i).is_some_and(|v| v.stored != *value) {
                    next.remove(&i);
                }
            }
            if *value != self.values[i] || next.get(&i) != old.get(&i) {
                previous.push((i, self.values[i], old.get(&i).copied()));
            }
        }
        if previous.is_empty() {
            return Ok(());
        }
        self.edits.retain(|&(target, _)| match target {
            Target::Cell(r, c) => values[r * cols + c] == self.values[r * cols + c],
            _ => true,
        });
        self.edits.extend(edits);
        self.changed = self.edits.len();
        self.changed_cells = self
            .edits
            .iter()
            .filter_map(|(t, _)| match *t {
                Target::Cell(r, c) => Some(r * cols + c),
                _ => None,
            })
            .collect();
        self.changed_cells.sort_unstable();
        self.limited = next.into_values().collect();
        self.values = values;
        match action {
            ResultAction::Undo => {
                history.undo.pop_back();
                history.redo.push(previous);
            }
            ResultAction::Redo => {
                history.redo.pop();
                history.undo.push_back(previous);
            }
            ResultAction::Edit { .. } | ResultAction::Adjust { .. } => {
                history.redo.clear();
                history.undo.push_back(previous);
                if history.undo.len() > 99 {
                    history.undo.pop_front();
                }
            }
        }
        Ok(())
    }
}

/// Prepare raw changes through the usual document path so a composite edit has one Undo.
pub fn apply(doc: &mut Document, p: &Preview) -> Result<()> {
    p.check_current(doc)?;
    if let Some(reason) = &p.blocked {
        return Err(reason.clone());
    }
    // A matching, editable Studio Result still completes the review. Empty
    // groups leave both document history stacks intact.
    if p.edits.is_empty() && p.history.is_none() {
        return Err("There are no reviewed changes to apply.".into());
    }
    let mut changes = Vec::new();
    for &(target, raw) in &p.edits {
        doc.append_change(&mut changes, target, &raw.to_string(), true, false)?;
    }
    changes.sort_unstable_by_key(|v| v.address);
    if changes
        .windows(2)
        .any(|w| w[0].address == w[1].address && (w[0].after, w[0].mask) != (w[1].after, w[1].mask))
    {
        return Err("Conflicting edits to shared bytes.".into());
    }
    changes.dedup_by_key(|v| v.address);
    doc.apply_named(changes, "Apply preview")
}
