//! Review the representable result, including every affected alias, before copying a table.
use crate::{
    Change, Document, Kind, Table, Target,
    analysis::{Grid, Request, transform},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ImportMode {
    #[default]
    Exact,
    Axes,
    Resample,
}

#[derive(Serialize)]
pub struct Difference {
    pub role: &'static str,
    pub row: usize,
    pub col: usize,
    pub current: String,
    pub source: String,
    pub result: String,
    pub real: f64,
}

#[derive(Serialize)]
pub struct Donor {
    pub changes: Vec<Difference>,
    pub shared: Vec<String>,
    pub padding: [usize; 2],
    pub rounded: usize,
    pub outside: usize,
    /// Reviewed cells held at a donor boundary, including unchanged values.
    pub held: Vec<[usize; 2]>,
    #[serde(skip)]
    table: Table,
    #[serde(skip)]
    active: usize,
    #[serde(skip)]
    before: Vec<u8>,
    #[serde(skip)]
    writes: Vec<Change>,
}

fn points(d: &Document, index: usize, horizontal: bool) -> Result<Vec<f64>, String> {
    let t = &d.tables()[index];
    let (n, axis): (usize, fn(usize) -> Target) = if horizontal {
        (t.cols, Target::X)
    } else {
        (t.rows, Target::Y)
    };
    (0..n)
        .map(|i| d.read_from(index, axis(i)).map(|v| v.real))
        .collect()
}

fn resample(
    dest: &Document,
    source: &Document,
    index: usize,
    values: Vec<f64>,
) -> Result<(Vec<f64>, Vec<usize>), String> {
    let horizontal = dest.table().cols > 1;
    let map = dest.table().kind == Kind::Map;
    let y = |d: &Document, index| {
        if map {
            points(d, index, false)
        } else {
            Ok(vec![])
        }
    };
    let g = Grid {
        x: points(source, index, horizontal)?,
        y: y(source, index)?,
        values,
    };
    let original = points(dest, dest.active(), horizontal)?;
    let mut x = original.clone();
    // A padded curve has repeated destination coordinates. Evaluate each distinct point once.
    if !map {
        x.dedup();
    }
    let out = transform(
        &g,
        &Request {
            operation: "resample".into(),
            x: x.clone(),
            y: y(dest, dest.active())?,
            boundary: "hold".into(),
            ..Request::default()
        },
    )?;
    if map || original.len() == x.len() {
        return Ok((out.values, out.marked));
    }
    let mut index = 0;
    let mut outside = Vec::new();
    let mut expanded = Vec::with_capacity(original.len());
    for v in original {
        if x[index] != v {
            index += 1;
        }
        expanded.push(out.values[index]);
        if out.marked.binary_search(&index).is_ok() {
            outside.push(expanded.len() - 1);
        }
    }
    Ok((expanded, outside))
}

impl Donor {
    fn stage(
        &mut self,
        dest: &Document,
        target: Target,
        value: f64,
        text: String,
    ) -> Result<(), String> {
        let current = dest.read(target)?;
        if current.real == value {
            return Ok(());
        }
        let (field, _) = dest.table().locate(target)?;
        if field.storage.width() == 0 {
            return Err("Fixed axis differs. Resample onto destination axes.".into());
        }
        let raw = field.quantize_strict(value)?;
        let real = field.real(raw);
        self.rounded +=
            usize::from((real - value).abs() > 1e-12 * value.abs().max(real.abs()).max(1.));
        if Some(raw) == current.raw {
            return Ok(());
        }
        dest.append_change(&mut self.writes, target, &raw.to_string(), true, false)?;
        let (role, row, col) = match target {
            Target::Cell(r, c) => ("Cell", r, c),
            Target::X(c) => ("X", 0, c),
            Target::Y(r) => ("Y", r, 0),
        };
        self.changes.push(Difference {
            role,
            row,
            col,
            current: current.text,
            source: text,
            result: field.format(real),
            real,
        });
        Ok(())
    }

    fn aliases(&self, dest: &Document) -> Result<Vec<String>, String> {
        let mut bytes = self.before.clone();
        for c in &self.writes {
            c.write(&mut bytes, c.after);
        }
        let mut shared = Vec::new();
        for (i, t) in dest.tables().iter().enumerate() {
            if i == dest.active() || !t.dirty(&bytes, &self.before) {
                continue;
            }
            if t.locked
                || (matches!(t.kind, Kind::Switch(_))
                    && t.read(Target::Cell(0, 0), &bytes, &self.before, None)?.text == "Unknown")
            {
                return Err(format!(
                    "Import would affect locked or unrecognized storage in {}.",
                    t.values.name
                ));
            }
            shared.push(t.values.name.clone());
        }
        Ok(shared)
    }
}

fn same_label(a: &str, b: &str) -> bool {
    a == b
        || a.split_whitespace()
            .map(str::to_lowercase)
            .eq(b.split_whitespace().map(str::to_lowercase))
}

impl Table {
    /// Candidate filtering and the final proposal share the same compatibility rules.
    pub fn check_donor(
        &self,
        source: &Table,
        channels: [Option<(&str, &str)>; 2],
    ) -> Result<(), String> {
        if self.locked
            || self.kind != source.kind
            || matches!(self.kind, Kind::Switch(_))
            || (source.cols == 1) != (self.cols == 1)
            || (source.rows == 1) != (self.rows == 1)
        {
            return Err("Select matching numeric table types and orientations.".into());
        }
        if source.rows > self.rows || source.cols > self.cols {
            return Err("The donor must fit the destination in both dimensions.".into());
        }
        if self.values.unit.trim() != source.values.unit.trim() {
            return Err("Donor and destination data units differ.".into());
        }
        for (a, b, count, ids) in [
            (&self.x, &source.x, self.cols, channels[0]),
            (&self.y, &source.y, self.rows, channels[1]),
        ] {
            if count == 1 {
                continue;
            }
            if a.storage.width() == 0 || b.storage.width() == 0 {
                if a.storage != b.storage || a.name != b.name {
                    return Err("Fixed axes must have matching labels and dimensions.".into());
                }
                if !same_label(&self.values.name, &source.values.name) {
                    return Err("Index-only axes require the same calibration name.".into());
                }
            } else {
                // Qt prefers a shared logger identifier over a descriptive axis title.
                let (left, right) = ids
                    .filter(|(x, y)| !x.trim().is_empty() && !y.trim().is_empty())
                    .unwrap_or((&a.name, &b.name));
                if a.unit.trim() != b.unit.trim()
                    || left.trim().is_empty()
                    || !same_label(left, right)
                {
                    return Err("Axis quantities or units differ.".into());
                }
            }
        }
        Ok(())
    }
}

impl Document {
    pub fn donor(&self, other: &Self) -> Result<Donor, String> {
        self.propose(other, ImportMode::Exact)
    }

    pub fn propose(&self, other: &Self, mode: ImportMode) -> Result<Donor, String> {
        if self.table().values.name != other.table().values.name {
            return Err("Select the matching calibration.".into());
        }
        self.propose_from(other, other.active(), mode, [None; 2])
    }

    pub fn propose_from(
        &self,
        other: &Self,
        index: usize,
        mode: ImportMode,
        channels: [Option<(&str, &str)>; 2],
    ) -> Result<Donor, String> {
        self.propose_region(other, index, mode, channels, None)
    }

    pub fn propose_region(
        &self,
        other: &Self,
        index: usize,
        mode: ImportMode,
        channels: [Option<(&str, &str)>; 2],
        area: Option<&super::Selection>,
    ) -> Result<Donor, String> {
        if std::ptr::eq(self, other) {
            return Err("Choose a separate donor BIN.".into());
        }
        let t = self.table();
        let s = other
            .tables()
            .get(index)
            .ok_or("Unknown donor calibration.")?;
        t.check_donor(s, channels)?;
        if mode == ImportMode::Exact && (t.rows, t.cols) != (s.rows, s.cols) {
            return Err("Exact import requires matching dimensions.".into());
        }
        let mut result = Donor {
            changes: vec![],
            shared: vec![],
            padding: [0, 0],
            rounded: 0,
            outside: 0,
            held: Vec::new(),
            active: self.active(),
            table: t.clone(),
            before: self.bytes.clone(),
            writes: vec![],
        };
        for horizontal in [true, false] {
            let (a, n, m, axis) = if horizontal {
                (&t.x, t.cols, s.cols, Target::X as fn(usize) -> Target)
            } else {
                (&t.y, t.rows, s.rows, Target::Y as fn(usize) -> Target)
            };
            if n == 1 || a.storage.width() == 0 {
                continue;
            }
            for i in 0..n {
                let v = other.read_from(index, axis(i.min(m - 1)))?;
                if mode == ImportMode::Exact && self.read(axis(i))?.real != v.real {
                    return Err(
                        "Breakpoints differ. Select a reviewed axis import or resample.".into(),
                    );
                }
                if mode == ImportMode::Axes {
                    result.stage(self, axis(i), v.real, v.text)?;
                }
            }
        }
        let values = (0..s.rows * s.cols)
            .map(|i| {
                other
                    .read_from(index, Target::Cell(i / s.cols, i % s.cols))
                    .map(|v| v.real)
            })
            .collect::<Result<Vec<_>, String>>()?;
        let fit = mode == ImportMode::Resample && t.kind != Kind::Scalar;
        let (values, outside) = if fit {
            resample(self, other, index, values)?
        } else {
            result.padding = [t.rows - s.rows, t.cols - s.cols];
            (values, vec![])
        };
        let full = super::Selection::new(0, 0, t.rows - 1, t.cols - 1);
        for (r, c) in area.unwrap_or(&full).positions(t)? {
            if outside.binary_search(&(r * t.cols + c)).is_ok() {
                result.held.push([r, c]);
            }
            let i = if fit {
                r * t.cols + c
            } else {
                r.min(s.rows - 1) * s.cols + c.min(s.cols - 1)
            };
            let value = values[i];
            result.stage(
                self,
                Target::Cell(r, c),
                value,
                if fit {
                    value.to_string()
                } else {
                    s.values.format(value)
                },
            )?;
        }
        result.outside = result.held.len();
        result.writes.sort_unstable_by_key(|c| c.address);
        if result.writes.windows(2).any(|pair| {
            pair[0].address == pair[1].address
                && (pair[0].after, pair[0].mask) != (pair[1].after, pair[1].mask)
        }) {
            return Err("Conflicting import at shared storage.".into());
        }
        result.writes.dedup_by_key(|c| c.address);
        result.shared = result.aliases(self)?;
        Ok(result)
    }

    pub fn import(&mut self, p: &Donor) -> Result<(), String> {
        if self.active() != p.active
            || self.table() != &p.table
            || self.bytes() != p.before
            || p.aliases(self)? != p.shared
        {
            return Err("The destination changed. Review the import again.".into());
        }
        self.apply_named(p.writes.clone(), "Import")
    }
}
