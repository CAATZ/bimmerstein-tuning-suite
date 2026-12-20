//! Map Studio adjusts local values and uses the active layer's breakpoints.
use super::{Grid, Result, check_table, stage, table_axes};
use crate::{Document, Field, Target, operations::Operation};

#[derive(serde::Serialize)]
pub struct AdjustedSource {
    pub limited: Vec<super::LimitedCell>,
    pub values: Vec<f64>,
    // Qt emits valuesEdited before quantization, even when rounding restores the value.
    pub edited: bool,
}

pub fn adjust_source(
    doc: &Document,
    source: &[f64],
    selected: &[usize],
    operation: Operation,
    amount: f64,
) -> Result<AdjustedSource> {
    check_table(doc, "edit", false)?;
    let table = doc.table();
    if source.len() != table.rows * table.cols || !source.iter().all(|v| v.is_finite()) {
        return Err("Check local source dimensions and numbers.".into());
    }
    let (x, y) = table_axes(doc)?;
    let mut grid = Grid {
        x,
        y,
        values: source.to_vec(),
    };
    let mut limited = vec![];
    let edited = grid.adjust(&table.values, selected, operation, amount, &mut limited)?;
    for (i, value) in grid.values.iter_mut().enumerate() {
        if *value != source[i] {
            stage(doc, Target::Cell(i / table.cols, i % table.cols), value)?;
        }
    }
    Ok(AdjustedSource {
        limited,
        values: grid.values,
        edited,
    })
}

// A step smaller than one raw count still moves by one.
fn step(field: &Field, current: f64, amount: f64) -> Result<f64> {
    let before = field.quantize_strict(current)?;
    let mut after = field.quantize(current + amount)?;
    if before == after && amount != 0. {
        let (low, high) = field.storage.bounds().ok_or("This table is read-only.")?;
        let increasing = field.real(1) >= field.real(0);
        after = (before + if (amount > 0.) == increasing { 1 } else { -1 }).clamp(low, high);
    }
    Ok(field.real(after))
}

impl Grid {
    pub(super) fn adjust(
        &mut self,
        field: &Field,
        selection: &[usize],
        operation: Operation,
        amount: f64,
        limited: &mut Vec<super::LimitedCell>,
    ) -> Result<bool> {
        if selection.is_empty() || selection.iter().any(|&i| i >= self.values.len()) {
            return Err("Select one or more cells inside the table.".into());
        }
        if !amount.is_finite() {
            return Err("Enter a finite amount.".into());
        }
        let mut selected = selection.to_vec();
        selected.sort_unstable();
        selected.dedup();
        let mut edited = false;
        let mut changed = Vec::new();
        let padded = super::map::has_padding(&self.x, &self.y);
        let interpolated = if operation == Operation::Interpolate {
            self.interpolation(&selected)?
        } else {
            Vec::new()
        };
        for (position, i) in selected.into_iter().enumerate() {
            let current = self.values[i];
            let next = match operation {
                Operation::Interpolate => interpolated[position],
                Operation::Increment => {
                    super::data_code(field, i, current + amount, limited)?;
                    step(field, current, amount)?
                }
                _ => operation.arithmetic(current, amount)?,
            };
            if next != current {
                edited = true;
                let value = field.real(super::data_code(field, i, next, limited)?);
                self.values[i] = value;
                if padded && value != current {
                    changed.push(i);
                }
            }
        }
        if !changed.is_empty() {
            self.mirror_edits(&changed, false)?;
        }
        Ok(edited)
    }

    // Qt Studio accepts interior repeats whenever the selected endpoints differ.
    fn interpolation(&self, selected: &[usize]) -> Result<Vec<f64>> {
        let width = self.x.len();
        let first = selected[0];
        let last = selected[selected.len() - 1];
        let (top, left) = (first / width, first % width);
        let (bottom, right) = (last / width, last % width);
        if first == last
            || selected
                .iter()
                .copied()
                .ne((top..=bottom).flat_map(|r| (left..=right).map(move |c| r * width + c)))
            || (left != right && self.x[left] == self.x[right])
            || (top != bottom && self.y[top] == self.y[bottom])
        {
            return Err("Interpolation needs a contiguous row, column, or rectangle with distinct endpoints.".into());
        }
        let weight = |axis: &[f64], i: usize, a: usize, b: usize| {
            if a == b {
                0.
            } else {
                (axis[i] - axis[a]) / (axis[b] - axis[a])
            }
        };
        let (a, b) = (self.values[first], self.values[top * width + right]);
        let (c, d) = (self.values[bottom * width + left], self.values[last]);
        Ok(selected
            .iter()
            .map(|&i| {
                let x = weight(&self.x, i % width, left, right);
                let y = weight(&self.y, i / width, top, bottom);
                let upper = a + (b - a) * x;
                upper + (c + (d - c) * x - upper) * y
            })
            .collect())
    }
}
