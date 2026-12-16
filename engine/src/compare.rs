//! Compare current calibrated values without changing selection or formatting cells.
use crate::{Document, Field, Storage};

fn value(field: &Field, image: &[u8], i: usize) -> f64 {
    match &field.storage {
        Storage::Fixed(points) => points[i],
        _ => field.real(field.read_storage(field.offsets(i).unwrap(), image)),
    }
}

fn equal(a: &Field, left: &[u8], b: &Field, right: &[u8], count: usize) -> bool {
    use Storage::{Index, Labels, Patterns};
    match (a.storage.base(), b.storage.base()) {
        // Index labels are synthesized for display when an axis is absent.
        (Index, Index) => true,
        (Labels(x), Labels(y)) => x == y,
        (Index | Labels(_), _) | (_, Index | Labels(_)) => false,
        // Two unknown patterns can both decode to the same sentinel.
        (Patterns(_), Patterns(_)) => a
            .offsets(0)
            .unwrap()
            .map(|i| left[i])
            .eq(b.offsets(0).unwrap().map(|i| right[i])),
        (Patterns(_), _) | (_, Patterns(_)) => false,
        _ => (0..count).all(|i| value(a, left, i) == value(b, right, i)),
    }
}

impl Document {
    /// Python compares shape, decoded numbers and axis content, independent of
    /// display precision, storage address, and axis titles.
    pub fn same_calibration(&self, index: usize, other: &Self, other_index: usize) -> bool {
        self.calibration_differences(index, other, other_index)
            .is_empty()
    }

    pub fn calibration_differences(
        &self,
        index: usize,
        other: &Self,
        other_index: usize,
    ) -> Vec<&'static str> {
        let (Some(a), Some(b)) = (self.tables.get(index), other.tables.get(other_index)) else {
            return vec!["Missing"];
        };
        if a.rows != b.rows || a.cols != b.cols {
            return vec!["Dimensions"];
        }
        let mut parts = Vec::new();
        for (name, x, y, count) in [
            ("Values", &a.values, &b.values, a.rows * a.cols),
            ("X axis", &a.x, &b.x, a.cols),
            ("Y axis", &a.y, &b.y, a.rows),
        ] {
            if !equal(x, self.bytes(), y, other.bytes(), count) {
                parts.push(name);
            }
        }
        parts
    }
}
