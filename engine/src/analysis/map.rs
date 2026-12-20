use super::{Request, Result, least_squares, resample};

/// Row-major values. An empty Y axis denotes a curve in either storage orientation.
#[derive(Debug, Clone)]
pub struct Grid {
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub values: Vec<f64>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Output {
    pub limited: Vec<super::LimitedCell>,
    pub values: Vec<f64>,
    pub marked: Vec<usize>,
}

pub(super) fn has_padding(x: &[f64], y: &[f64]) -> bool {
    x.windows(2).chain(y.windows(2)).any(|v| v[0] == v[1])
}

pub(super) fn validate_axis(a: &[f64], padded: bool) -> Result<()> {
    if a.len() < 2 || a.iter().any(|n| !n.is_finite()) || a[0] == a[a.len() - 1] {
        return Err("Each axis needs at least two distinct finite breakpoints.".into());
    }
    let asc = a[0] < a[a.len() - 1];
    if a.windows(2).any(|p| {
        if p[0] == p[1] {
            !padded
        } else {
            (p[0] < p[1]) != asc
        }
    }) {
        return Err("Axis values must increase or decrease consistently.".into());
    }
    Ok(())
}

fn unique(axis: &[f64]) -> Result<(Vec<f64>, Vec<usize>)> {
    validate_axis(axis, true)?;
    let mut sorted = axis.to_vec();
    sorted.dedup();
    if sorted[0] > sorted[1] {
        sorted.reverse();
    }
    let inverse = axis
        .iter()
        .map(|&v| sorted.partition_point(|&n| n < v))
        .collect();
    Ok((sorted, inverse))
}

impl Grid {
    /// Return the physical cells before trailing, repeated breakpoints.
    pub(super) fn active_region(&self) -> Result<Vec<usize>> {
        let (grid, _) = self.collapsed()?;
        for (axis, size) in [(&self.x, grid.x.len()), (&self.y, grid.y.len())] {
            if axis[..size].windows(2).any(|p| p[0] == p[1]) {
                return Err(
                    "Detect Padding needs trailing repeats. Select the region manually.".into(),
                );
            }
        }
        Ok((0..grid.y.len().max(1))
            .flat_map(|r| (0..grid.x.len()).map(move |c| r * self.x.len() + c))
            .collect())
    }

    pub(super) fn region(&self, selected: &[usize]) -> Result<Self> {
        let mut indices = selected.to_vec();
        indices.sort_unstable();
        let w = self.x.len();
        let (&first, &last) = indices
            .first()
            .zip(indices.last())
            .ok_or("Select a source region.")?;
        let (top, bottom, left, right) = (first / w, last / w, first % w, last % w);
        if last >= self.values.len()
            || right <= left
            || (!self.y.is_empty() && top == bottom)
            || indices
                .iter()
                .copied()
                .ne((top..=bottom).flat_map(|r| (left..=right).map(move |c| r * w + c)))
        {
            return Err(if self.y.is_empty() {
                "Select at least two contiguous curve points."
            } else {
                "Select one rectangle with at least 2 × 2 cells."
            }
            .into());
        }
        Ok(Self {
            x: self.x[left..=right].to_vec(),
            y: if self.y.is_empty() {
                vec![]
            } else {
                self.y[top..=bottom].to_vec()
            },
            values: indices.iter().map(|&i| self.values[i]).collect(),
        })
    }

    /// Local edits of a padded point affect every copy. A full-grid paste
    /// takes the first row-major value for each distinct coordinate.
    pub(super) fn mirror_edits(&mut self, selected: &[usize], full_paste: bool) -> Result<()> {
        let (x, xi) = unique(&self.x)?;
        let (y, yi) = if self.y.is_empty() {
            (vec![], vec![0])
        } else {
            unique(&self.y)?
        };
        let mut changes = vec![None; x.len() * y.len().max(1)];
        let point = |i: usize| yi[i / xi.len()] * x.len() + xi[i % xi.len()];
        for &i in selected {
            let &value = self
                .values
                .get(i)
                .ok_or("Selection is outside the source.")?;
            let first = changes[point(i)].get_or_insert(value);
            if !full_paste && *first != value {
                return Err("Conflicting values in repeated padding.".into());
            }
        }
        for (i, v) in self.values.iter_mut().enumerate() {
            if let Some(value) = changes[point(i)] {
                *v = value;
            }
        }
        Ok(())
    }

    // Work on unique ascending coordinates, and remember every padded or descending bin.
    fn collapsed(&self) -> Result<(Self, Vec<usize>)> {
        let (x, xi) = unique(&self.x)?;
        let (y, yi) = if self.y.is_empty() {
            (vec![], vec![0])
        } else {
            unique(&self.y)?
        };
        let mut values = vec![f64::NAN; x.len() * y.len().max(1)];
        let mut inverse = Vec::with_capacity(self.values.len());
        for row in yi {
            for &col in &xi {
                let i = row * x.len() + col;
                let v = self.values[inverse.len()];
                if values[i].is_nan() {
                    values[i] = v;
                } else if (values[i] - v).abs()
                    > 1e-12 * (1_f64.max(v.abs()).max(values[i].abs()) + values[i].abs())
                {
                    return Err("Repeated breakpoints refer to different values.".into());
                }
                inverse.push(i);
            }
        }
        Ok((Self { x, y, values }, inverse))
    }

    fn local_fit(&self, index: usize, include: bool) -> Result<f64> {
        let w = self.x.len();
        let (row, col) = (index / w, index % w);
        let x = col.saturating_sub(1)..(col + 2).min(w);
        let sx = (self.x[col] - self.x[x.start])
            .max(self.x[x.end - 1] - self.x[col])
            .max(f64::EPSILON);
        if self.y.is_empty() {
            let points = x
                .filter(|&i| include || i != col)
                .map(|i| ([1., (self.x[i] - self.x[col]) / sx], self.values[i]));
            return Ok(least_squares(points)?[0]);
        }
        let y = row.saturating_sub(1)..(row + 2).min(self.y.len());
        let sy = (self.y[row] - self.y[y.start])
            .max(self.y[y.end - 1] - self.y[row])
            .max(f64::EPSILON);
        let mut points = Vec::with_capacity(9);
        for r in y {
            for c in x.clone() {
                if !include && (r, c) == (row, col) {
                    continue;
                }
                let nx = (self.x[c] - self.x[col]) / sx;
                let ny = (self.y[r] - self.y[row]) / sy;
                let root = (1. + nx * nx + ny * ny).sqrt().recip();
                points.push(([root, nx * root, ny * root], self.values[r * w + c] * root));
            }
        }
        Ok(least_squares(points)?[0])
    }

    fn detect(&self) -> Result<Vec<bool>> {
        let mut samples = vec![];
        let mut residual = vec![0.; self.values.len()];
        for (i, delta) in residual.iter_mut().enumerate() {
            let w = self.x.len();
            if i % w == 0
                || i % w + 1 == w
                || (!self.y.is_empty() && (i < w || i + w >= self.values.len()))
            {
                continue;
            }
            *delta = (self.values[i] - self.local_fit(i, false)?).abs();
            samples.push(*delta);
        }
        let lo = self.values.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = self
            .values
            .iter()
            .copied()
            .fold(f64::NEG_INFINITY, f64::max);
        let mut threshold = 0.05 * (hi - lo).max(f64::EPSILON);
        if samples.len() >= 7 {
            let mid = median(&mut samples);
            for v in &mut samples {
                *v = (*v - mid).abs();
            }
            threshold = threshold.max(mid + 6. * 1.4826 * median(&mut samples));
        }
        Ok(residual.iter().map(|v| *v > threshold).collect())
    }

    fn repair(&self, mask: &[bool]) -> Result<Vec<f64>> {
        let mut result = self.values.clone();
        let fixed: Vec<_> = (0..mask.len()).filter(|&i| !mask[i]).collect();
        if fixed.is_empty() || fixed.len() == mask.len() {
            return Err("Select values to repair and leave surrounding values unchanged.".into());
        }
        if self.y.is_empty() {
            if fixed.len() < 2 {
                return Err("A curve needs two unchanged reference points.".into());
            }
            for (i, v) in result.iter_mut().enumerate() {
                if !mask[i] {
                    continue;
                }
                let j = fixed.partition_point(|&n| n < i).clamp(1, fixed.len() - 1);
                let (a, b) = (fixed[j - 1], fixed[j]);
                let t = (self.x[i] - self.x[a]) / (self.x[b] - self.x[a]);
                *v = self.values[a] + t * (self.values[b] - self.values[a]);
            }
            return Ok(result);
        }
        // Solve the four-neighbor irregular-grid Laplace equations without dense storage.
        // Keep fixed cells constant and refuse a result if the iteration fails to converge.
        let w = self.x.len();
        let selected: Vec<_> = (0..mask.len()).filter(|&i| mask[i]).collect();
        let mut equations = Vec::with_capacity(selected.len());
        for &i in &selected {
            let (r, c) = (i / w, i % w);
            let (left, right) = weights(&self.x, c)?;
            let (above, below) = weights(&self.y, r)?;
            let neighbors = [
                (i.saturating_sub(1), left),
                ((i + 1).min(mask.len() - 1), right),
                (i.saturating_sub(w), above),
                ((i + w).min(mask.len() - 1), below),
            ];
            equations.push((i, neighbors, left + right + above + below));
        }
        let scale = fixed
            .iter()
            .map(|&i| self.values[i].abs())
            .fold(1., f64::max);
        for _ in 0..(16_000_000 / selected.len()).min(20_000) {
            let mut delta = 0_f64;
            for &(i, neighbors, total) in &equations {
                let value = neighbors.iter().map(|&(j, k)| result[j] * k).sum::<f64>() / total;
                let change = value - result[i];
                if !change.is_finite() {
                    return Err("Check axis spacing and selected values.".into());
                }
                delta = delta.max(change.abs());
                result[i] += 1.4 * change;
            }
            if delta <= scale * 1e-14 {
                return Ok(result);
            }
        }
        Err("Repair could not converge. Leave more surrounding cells unchanged.".into())
    }
}

fn weights(axis: &[f64], i: usize) -> Result<(f64, f64)> {
    let left = axis[i] - axis[i.saturating_sub(1)];
    let right = axis[(i + 1).min(axis.len() - 1)] - axis[i];
    let pair = if i == 0 {
        (0., 1. / right.powi(2))
    } else if i + 1 == axis.len() {
        (1. / left.powi(2), 0.)
    } else {
        (2. / (left * (left + right)), 2. / (right * (left + right)))
    };
    if !(pair.0 + pair.1).is_normal() {
        return Err("Axis spacing is outside the numeric range.".into());
    }
    Ok(pair)
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_unstable_by(f64::total_cmp);
    (values[(values.len() - 1) / 2] + values[values.len() / 2]) / 2.
}

/// Pure local calculation. Conversion back into the destination's storage is a separate review step.
pub fn transform(input: &Grid, request: &Request) -> Result<Output> {
    if input.x.len().checked_mul(input.y.len().max(1)) != Some(input.values.len())
        || input.values.len() > 65_536
        || input.values.iter().any(|v| !v.is_finite())
    {
        return Err("Check map dimensions and finite values.".into());
    }
    let (g, inverse) = input.collapsed()?;
    let mut flagged = vec![false; g.values.len()];
    let values = match request.operation.as_str() {
        "resample" => return resample::run(&g, input, request),
        "detect" => {
            flagged = g.detect()?;
            g.values
        }
        "repair" => {
            for &i in &request.selected {
                flagged[*inverse.get(i).ok_or("Selection is outside the source.")?] = true;
            }
            g.repair(&flagged)?
        }
        "smooth" => (0..g.values.len())
            .map(|i| g.local_fit(i, true))
            .collect::<Result<_>>()?,
        "edit" => g.values,
        _ => return Err("Choose a supported Map Studio operation.".into()),
    };
    if values.iter().any(|v| !v.is_finite()) {
        return Err("Result exceeds the numeric range.".into());
    }
    Ok(Output {
        limited: vec![],
        values: inverse.iter().map(|&i| values[i]).collect(),
        marked: inverse
            .iter()
            .enumerate()
            .filter_map(|(i, &j)| flagged[j].then_some(i))
            .collect(),
    })
}
