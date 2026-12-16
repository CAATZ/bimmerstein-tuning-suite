//! Capture one pull or timed run at acquisition cadence, independent of the display history.
use super::{Distance, MAX_PULL_MS, ToMph, at_full_throttle, formats, speed_scale};
use serde::Serialize;
use std::{collections::BTreeMap, fmt::Write};

#[derive(Debug, Clone, Copy)]
pub(crate) enum CaptureMode {
    Power { tps_min: f64 },
    Et { kmh: bool },
}

#[derive(Debug, Clone, Serialize)]
pub struct CaptureStatus {
    pub readings: usize,
    pub finished: Option<&'static str>,
    pub timing: bool,
}

#[derive(Debug)]
enum RunKind {
    Power { tps_min: f64 },
    Et { to_mph: ToMph, distance: Distance },
}

#[derive(Debug)]
pub(crate) struct Capture {
    pub status: CaptureStatus,
    kind: RunKind,
    first_ms: Option<f64>,
    csv: String,
}

impl Capture {
    pub(crate) fn new(mode: CaptureMode, speed_units: &str) -> Result<Self, String> {
        let (kind, csv) = match mode {
            CaptureMode::Power { tps_min } => {
                if !(0.0..=100.).contains(&tps_min) {
                    return Err("Set the throttle minimum between 0 and 100%.".into());
                }
                (RunKind::Power { tps_min }, "Time (msec),P8,P13\n".into())
            }
            CaptureMode::Et { kmh } => {
                let (_, to_mph) = speed_scale(formats::speed_unit(speed_units), kmh)?;
                let distance = Distance::default();
                // Preserve a missing unit so the timer can identify the user's assumption.
                let header = format!("Time (msec),Vehicle Speed ({}) [P9]\n", speed_units.trim());
                (RunKind::Et { to_mph, distance }, header)
            }
        };
        Ok(Self {
            status: CaptureStatus {
                readings: 0,
                finished: None,
                timing: matches!(mode, CaptureMode::Et { .. }),
            },
            kind,
            first_ms: None,
            csv,
        })
    }

    pub(crate) fn accept(&mut self, timestamp_ms: f64, values: &BTreeMap<String, f64>) {
        if self.status.finished.is_some() {
            return;
        }
        if timestamp_ms - *self.first_ms.get_or_insert(timestamp_ms) > MAX_PULL_MS {
            self.finish("One-hour capture limit");
            return;
        }
        match &mut self.kind {
            RunKind::Power { tps_min } => {
                let (Some(&rpm), Some(&throttle)) = (values.get("P8"), values.get("P13")) else {
                    return;
                };
                if !at_full_throttle(throttle, *tps_min) {
                    if self.status.readings > 0 {
                        self.finish("Throttle lift");
                    }
                    return;
                }
                writeln!(self.csv, "{timestamp_ms},{rpm},{throttle}").expect("write to String");
                self.status.readings += 1;
            }
            RunKind::Et { to_mph, distance } => {
                if let Some(&speed) = values.get("P9") {
                    writeln!(self.csv, "{timestamp_ms},{speed}").expect("write to String");
                    self.status.readings += 1;
                    if distance.advance(timestamp_ms, to_mph(speed)) {
                        self.finish("Distance reached");
                    }
                } else {
                    writeln!(self.csv, "{timestamp_ms},").expect("write to String");
                }
            }
        }
        // Replayed samples can share timestamps, so duration alone cannot bound memory.
        if self.csv.len() >= 8 * 1024 * 1024 {
            self.finish("Capture size limit");
        }
    }

    pub(crate) fn finish(&mut self, reason: &'static str) {
        self.status.finished.get_or_insert(reason);
    }

    pub(crate) fn into_csv(self) -> String {
        self.csv
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dyno::elapsed;

    #[test]
    fn rejects_invalid_thresholds_and_unknown_speed_units_before_arming() {
        assert!(Capture::new(CaptureMode::Power { tps_min: 101. }, "").is_err());
        assert!(Capture::new(CaptureMode::Et { kmh: true }, "knots").is_err());
    }

    #[test]
    fn duration_limit_preserves_valid_rows_and_the_missing_unit_flag() {
        let mut capture = Capture::new(CaptureMode::Et { kmh: true }, "").unwrap();
        let speed = BTreeMap::from([("P9".into(), 96.56064)]);
        capture.accept(5000., &BTreeMap::from([("P9".into(), 0.)]));
        capture.accept(6000., &speed);
        capture.accept(5001. + MAX_PULL_MS, &speed);
        capture.finish("Stopped");
        assert_eq!(capture.status.finished, Some("One-hour capture limit"));
        assert_eq!(capture.status.readings, 2);
        let timer = elapsed(&capture.into_csv(), true).unwrap();
        assert!(timer.assumed_unit);
        assert_eq!(timer.input_unit, "km/h");
        assert_eq!(timer.zero_to_sixty_s, Some(1.));
        assert!(!timer.splits.contains_key(&1320));
    }
}
