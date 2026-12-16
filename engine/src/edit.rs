use crate::{Field, Storage};
use serde::Serialize;

/// One operation counts logical targets, never the bytes in a word. Rounding
/// and limiting are details of the operation and may include unchanged cells.
#[derive(Default, Debug, Clone, Copy, Serialize)]
pub struct EditReport {
    pub changed: usize,
    pub unchanged: usize,
    pub rounded: usize,
    pub limited: usize,
    pub skipped: usize,
}

impl EditReport {
    pub(crate) fn one(changed: bool) -> Self {
        Self {
            changed: changed as usize,
            unchanged: (!changed) as usize,
            ..Self::default()
        }
    }

    pub(crate) fn numeric(request: f64, actual: f64, limited: bool, changed: bool) -> Self {
        let epsilon = f64::EPSILON * 8. * request.abs().max(actual.abs()).max(1.);
        Self {
            rounded: usize::from(!limited && (request - actual).abs() > epsilon),
            limited: limited as usize,
            ..Self::one(changed)
        }
    }
}

impl std::ops::AddAssign for EditReport {
    fn add_assign(&mut self, next: Self) {
        self.changed += next.changed;
        self.unchanged += next.unchanged;
        self.skipped += next.skipped;
        self.rounded += next.rounded;
        self.limited += next.limited;
    }
}

impl Field {
    /// A defined hex field accepts both bare and prefixed hex. Raw values
    /// use decimal unless explicitly prefixed. Pasted numbers may be rounded.
    pub(crate) fn parse_input(&self, text: &str, raw: bool, paste: bool) -> Result<f64, String> {
        let text = text.trim();
        let invalid = || {
            if raw {
                "Enter a whole raw value or 0x hexadecimal.".to_string()
            } else {
                format!("Enter a valid number for {} ({}).", self.name, self.unit)
            }
        };
        let hex = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X"));
        let value =
            if (!raw && matches!(self.storage.base(), Storage::Hex(_))) || (raw && hex.is_some()) {
                i64::from_str_radix(hex.unwrap_or(text), 16).map_err(|_| invalid())? as f64
            } else if raw && !paste {
                text.parse::<i64>().map_err(|_| invalid())? as f64
            } else {
                text.parse::<f64>().map_err(|_| invalid())?
            };
        value.is_finite().then_some(value).ok_or_else(invalid)
    }

    pub(crate) fn store_number(&self, number: f64, raw: bool) -> Result<(i64, bool), String> {
        if raw {
            let (lo, hi) = self.storage.bounds().ok_or("This axis is fixed.")?;
            let rounded = number.round_ties_even();
            let limited = !(lo as f64..=hi as f64).contains(&rounded);
            Ok(((rounded as i64).clamp(lo, hi), limited))
        } else {
            match self.quantize_strict(number) {
                Ok(code) => Ok((code, false)),
                Err(_) => Ok((self.quantize(number)?, true)),
            }
        }
    }
}
