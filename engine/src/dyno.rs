// SPDX-License-Identifier: GPL-2.0-or-later
// Physics formulas adapted via BimmerStein Tuning Suite's Python dyno/physics.py
// from RomRaider DynoControlPanel.java, Copyright (C) 2006-2022 RomRaider.com.
//! Dyno and elapsed-time estimates from recorded samples and logger captures.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};
mod capture;
mod formats;
pub use capture::CaptureStatus;
pub(crate) use capture::{Capture, CaptureMode};
use formats::Analysis;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
pub enum Units {
    #[default]
    Imperial,
    Metric,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub car_mass_lb: f64,
    pub final_ratio: f64,
    pub roll_coeff: f64,
    pub drag_coeff: f64,
    pub frontal_area_ft2: f64,
    pub transmission: String,
    pub gear_ratios: Vec<f64>,
    pub tire_width_mm: f64,
    pub tire_aspect_pct: f64,
    pub wheel_size_in: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub gear_ratio: f64,
    pub air_temp_c: f64,
    pub humidity_pct: f64,
    pub elevation_ft: f64,
    pub delta_mass_lb: f64,
    pub pressure_pa_override: Option<f64>,
    pub tps_min: f64,
    pub rpm_min: f64,
    pub rpm_max: f64,
    pub order: usize,
    pub units: Units,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            gear_ratio: 1.,
            air_temp_c: 20.,
            humidity_pct: 60.,
            elevation_ft: 200.,
            delta_mass_lb: 225.,
            pressure_pa_override: None,
            tps_min: 90.,
            rpm_min: 2000.,
            rpm_max: 6500.,
            order: 9,
            units: Units::Imperial,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Run {
    #[serde(default)]
    pub csv_warning: Option<String>,
    pub units: Units,
    pub order: usize,
    pub points: Vec<[f64; 3]>,
    pub max_power: (f64, f64),
    pub max_torque: (f64, f64),
}

#[derive(Debug, Serialize, Default)]
pub struct Timer {
    pub csv_warning: Option<String>,
    pub splits: BTreeMap<u16, (f64, f64)>,
    pub zero_to_sixty_s: Option<f64>,
    pub start_mph: f64,
    pub start_ms: f64,
    pub rolling_to_sixty_s: Option<f64>,
    pub input_unit: &'static str,
    pub assumed_unit: bool,
    pub missing: usize,
    pub readings: usize,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Action {
    Profiles {
        xml: String,
    },
    Calculate {
        csv: String,
        profile: Profile,
        settings: Settings,
    },
    Et {
        csv: String,
        kmh: bool,
    },
    Open {
        text: String,
    },
    Convert {
        run: Run,
        units: Units,
    },
    Save {
        run: Run,
    },
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum Reply {
    Profiles(Vec<Profile>),
    Run(Run),
    Et(Timer),
    File(String),
}

impl Action {
    pub fn run_interval(self, data: &crate::logger::Recording) -> Result<Reply, String> {
        Ok(match self {
            Self::Calculate {
                profile, settings, ..
            } => Reply::Run(calculate_inputs(
                formats::recording(data, Analysis::Power)?,
                &profile,
                &settings,
            )?),
            Self::Et { kmh, .. } => Reply::Et(elapsed_inputs(
                formats::recording(data, Analysis::Et)?,
                kmh,
            )?),
            _ => return Err("Choose Dyno or elapsed time for this selection.".into()),
        })
    }

    pub fn run(self, dir: &Path) -> Result<Reply, String> {
        Ok(match self {
            Self::Profiles { xml } => Reply::Profiles(Profile::parse(&xml)?),
            Self::Calculate {
                csv,
                profile,
                settings,
            } => Reply::Run(calculate(&csv, &profile, &settings)?),
            Self::Et { csv, kmh } => Reply::Et(elapsed(&csv, kmh)?),
            Self::Open { text } => Reply::Run(Run::parse(&text)?),
            Self::Convert { run, units } => Reply::Run(run.converted(units)),
            Self::Save { run } => Reply::File(run.save(dir)?),
        })
    }
}

const HP_TO_KW: f64 = 0.7457;
const LBFT_TO_NM: f64 = HP_TO_KW * 9549.296748 / 5252.113122;

impl Run {
    pub fn converted(mut self, units: Units) -> Self {
        if self.units != units {
            let (p, t) = if units == Units::Metric {
                (HP_TO_KW, LBFT_TO_NM)
            } else {
                (1. / HP_TO_KW, 1. / LBFT_TO_NM)
            };
            for point in &mut self.points {
                point[1] *= p;
                point[2] *= t;
            }
            self.max_power.0 *= p;
            self.max_torque.0 *= t;
            self.units = units;
        }
        self
    }
}

pub fn elapsed(csv: &str, kmh: bool) -> Result<Timer, String> {
    let (samples, warning) = formats::samples(csv, Analysis::Et)?;
    let mut timer = elapsed_inputs(samples, kmh).map_err(|e| with_warning(e, &warning))?;
    timer.csv_warning = warning;
    Ok(timer)
}

fn with_warning(error: String, warning: &Option<String>) -> String {
    if let Some(warning) = warning {
        format!("{error} {warning}")
    } else {
        error
    }
}

type ToMph = fn(f64) -> f64;

fn speed_scale(unit: formats::SpeedUnit, kmh: bool) -> Result<(&'static str, ToMph), String> {
    use formats::SpeedUnit;
    match (unit, kmh) {
        (SpeedUnit::MetresPerSecond, _) => Ok(("m/s", |v| v * 3.6 / 1.609344)),
        (SpeedUnit::Kmh, _) | (SpeedUnit::Missing, true) => Ok(("km/h", |v| v / 1.609344)),
        (SpeedUnit::Mph, _) | (SpeedUnit::Missing, false) => Ok(("mph", |v| v)),
        (SpeedUnit::Unsupported, _) => {
            Err("Unsupported Vehicle Speed unit. Use mph, km/h or m/s.".into())
        }
    }
}

#[derive(Debug, Default)]
struct Distance {
    previous_ms: Option<f64>,
    feet: f64,
}

impl Distance {
    fn advance(&mut self, time_ms: f64, mph: f64) -> bool {
        if let Some(t) = self.previous_ms.replace(time_ms) {
            self.feet += mph * 5280. / 3600. * (time_ms - t) / 1000.;
        }
        self.feet > 1330.
    }
}

fn elapsed_inputs(
    inputs: impl IntoIterator<Item = formats::Input>,
    kmh: bool,
) -> Result<Timer, String> {
    use formats::SpeedUnit;
    let mut result = Timer::default();
    let mut start = None;
    let mut distance = Distance::default();
    for sample in inputs {
        let Some(speed) = sample.speed else {
            result.missing += 1;
            continue;
        };
        result.readings += 1;
        result.assumed_unit = matches!(sample.speed_unit, SpeedUnit::Missing);
        let (unit, to_mph) = speed_scale(sample.speed_unit, kmh)?;
        let mph = to_mph(speed);
        result.input_unit = unit;
        if start.is_none() || (distance.feet == 0. && mph == 0.) {
            result.start_mph = mph;
            result.start_ms = sample.t;
            start = Some(sample.t);
        }
        let seconds = (sample.t - *start.get_or_insert(sample.t)) / 1000.;
        let finished = distance.advance(sample.t, mph);
        if mph >= 60. {
            if result.start_mph == 0. {
                result.zero_to_sixty_s.get_or_insert(seconds);
            } else if result.start_mph < 60. {
                result.rolling_to_sixty_s.get_or_insert(seconds);
            }
        }
        for feet in [60, 330, 660, 1000, 1320] {
            if distance.feet >= f64::from(feet) {
                result.splits.entry(feet).or_insert((seconds, mph));
            }
        }
        if finished {
            break;
        }
    }
    if start.is_none() {
        return Err("ET requires recorded Vehicle Speed (P9).".into());
    }
    Ok(result)
}

fn air_density(settings: &Settings) -> Result<f64, String> {
    let t = settings.air_temp_c + 273.15;
    let pressure = settings.pressure_pa_override.unwrap_or_else(|| {
        101325. * (1. - 22.5577e-6 * settings.elevation_ft * 0.3048).powf(5.25578)
    });
    let vapor =
        settings.humidity_pct / 100. * 610.78 * 10f64.powf((7.5 * t - 2048.625) / (t - 35.85));
    let density = (pressure - vapor) / (287.05 * t) + vapor / (461.495 * t);
    if !(0.0..=100.).contains(&settings.humidity_pct)
        || t <= 35.85
        || pressure < vapor
        || density <= 0.
        || !density.is_finite()
    {
        return Err("Check temperature, pressure and humidity.".into());
    }
    Ok(density)
}

/// Higher orders are ill-conditioned in raw milliseconds. Fit the same
/// polynomial basis on [-1,1] and scale its derivative back to mph per ms.
fn fit(pull: &[(f64, f64)], order: usize, duration: f64) -> Result<[f64; 20], String> {
    let rows = pull.iter().map(|&(time, speed)| {
        let x = 2. * (time - pull[0].0) / duration - 1.;
        let mut row = [0.; 20];
        row[0] = 1.;
        for i in 1..=order {
            row[i] = row[i - 1] * x;
        }
        (row, speed)
    });
    // Keep unused coefficients at zero in the fixed-size QR solver.
    let unused = (order + 1..20).map(|i| {
        let mut row = [0.; 20];
        row[i] = 1.;
        (row, 0.)
    });
    let (r, mut b) = crate::analysis::qr(rows.chain(unused));
    match_polyfit_rank(&r, &mut b, order, pull.len());
    crate::analysis::back_substitute(&r, b)
}

/// NumPy polyfit discards weak singular modes of the column-normalized
/// elapsed-time Vandermonde matrix. A centered fit alone retains them,
/// which can move the high-order peaks substantially. Work only on R
/// (at most 20 × 20) since Q preserves lengths and inner products.
fn match_polyfit_rank(r: &[[f64; 20]; 20], b: &mut [f64; 20], order: usize, samples: usize) {
    fn dot(u: &[f64; 20], v: &[f64; 20]) -> f64 {
        u.iter().zip(v).map(|(x, y)| x * y).sum()
    }

    // Convert powers of x to (x + 1)^j by Pascal's rule. The remaining
    // factor (duration / 2)^j cancels when each column is normalized.
    let mut columns = [[0.; 20]; 20];
    let cols = &mut columns[..=order];
    for (j, col) in cols.iter_mut().enumerate() {
        for (v, row) in col.iter_mut().zip(r) {
            *v = row[j];
        }
    }
    for i in 1..=order {
        for j in (i..=order).rev() {
            let prev = cols[j - 1];
            for (v, x) in cols[j].iter_mut().zip(prev) {
                *v += x;
            }
        }
    }
    for col in &mut *cols {
        let len = dot(col, col).sqrt();
        for x in col {
            *x /= len;
        }
    }

    // One-sided Jacobi SVD. Rotating columns to orthogonality leaves
    // each left singular vector scaled by its singular value.
    for _ in 0..2 * cols.len() {
        let mut changed = false;
        for i in 1..cols.len() {
            let (before, rest) = cols.split_at_mut(i);
            let v = &mut rest[0];
            for u in before {
                let (uu, vv, uv) = (dot(u, u), dot(v, v), dot(u, v));
                if uv.abs() <= f64::EPSILON * (uu * vv).sqrt() {
                    continue;
                }
                let tau = (vv - uu) / (2. * uv);
                let tan = tau.signum() / (tau.abs() + tau.hypot(1.));
                let c = 1. / tan.hypot(1.);
                let s = c * tan;
                for (x, y) in u.iter_mut().zip(&mut *v) {
                    (*x, *y) = (c * *x - s * *y, s * *x + c * *y);
                }
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    // Apply polyfit's sample-count cutoff, retaining the stable centered
    // basis for evaluating the speed and its derivative.
    let largest = cols.iter().map(|u| dot(u, u)).fold(0., f64::max);
    let cutoff = largest * (samples as f64 * f64::EPSILON).powi(2);
    for u in cols {
        let norm = dot(u, u);
        if norm > 0. && norm <= cutoff {
            let projection = dot(u, b) / norm;
            for (x, v) in b.iter_mut().zip(u) {
                *x -= projection * *v;
            }
        }
    }
}

pub fn calculate(csv: &str, car: &Profile, s: &Settings) -> Result<Run, String> {
    let (samples, warning) = formats::samples(csv, Analysis::Power)?;
    let mut run = calculate_inputs(samples, car, s).map_err(|e| with_warning(e, &warning))?;
    run.csv_warning = warning;
    Ok(run)
}

pub(crate) fn validate_power_units(rpm: &str, throttle: &str) -> Result<(), String> {
    // Older logs omit units and use the original rpm and percent conventions.
    if !matches!(
        rpm.trim().to_ascii_lowercase().as_str(),
        "rpm" | "r/min" | ""
    ) || !matches!(throttle.trim(), "%" | "")
    {
        return Err("Power requires P8 in rpm and P13 in percent.".into());
    }
    Ok(())
}

const MAX_PULL_MS: f64 = 3_600_000.;

fn at_full_throttle(throttle: f64, tps_min: f64) -> bool {
    throttle >= tps_min
}

pub(crate) fn validate_pull(car: &Profile, s: &Settings) -> Result<(), String> {
    pull_parameters(car, s).map(|_| ())
}

fn pull_parameters(car: &Profile, s: &Settings) -> Result<(f64, f64, f64), String> {
    let mass = (car.car_mass_lb + s.delta_mass_lb) * 0.45359237;
    let diameter = car.wheel_size_in + car.tire_width_mm / 25.4 * car.tire_aspect_pct / 100. * 2.;
    let rpm_per_mph = s.gear_ratio * car.final_ratio / (diameter * 0.002975);
    let air = air_density(s)?;
    if [
        car.car_mass_lb,
        mass,
        car.wheel_size_in,
        car.tire_width_mm,
        car.tire_aspect_pct,
        s.gear_ratio,
        car.final_ratio,
        rpm_per_mph,
        car.frontal_area_ft2,
    ]
    .iter()
    .any(|x| !x.is_finite() || *x <= 0.)
        || car.drag_coeff < 0.
        || car.roll_coeff < 0.
    {
        return Err("Check tire size, gearing, mass and resistance coefficients.".into());
    }
    if !(1..=19).contains(&s.order)
        || !(0.0..=100.).contains(&s.tps_min)
        || s.rpm_min < 0.
        || s.rpm_max <= s.rpm_min
    {
        return Err("Check smoothing order, throttle threshold and RPM range.".into());
    }
    Ok((mass, rpm_per_mph, air))
}

fn calculate_inputs(
    inputs: impl IntoIterator<Item = formats::Input>,
    car: &Profile,
    s: &Settings,
) -> Result<Run, String> {
    let (mass, rpm_per_mph, air) = pull_parameters(car, s)?;
    let mut pull = Vec::new();
    for sample in inputs {
        let (Some(rpm), Some(throttle)) = (sample.rpm, sample.throttle) else {
            continue;
        };
        if at_full_throttle(throttle, s.tps_min) {
            pull.push((sample.t, rpm / rpm_per_mph))
        } else if !pull.is_empty() {
            break;
        }
    }
    if pull.len() <= s.order {
        return Err(if pull.len() >= 2 {
            format!(
                "Too few full-throttle samples. {} readings support smoothing order {} or lower.",
                pull.len(),
                pull.len() - 1
            )
        } else {
            "Too few full-throttle samples. Check Engine Speed (P8) and Throttle (P13).".into()
        });
    }
    let duration = pull[pull.len() - 1].0 - pull[0].0;
    if !(0.0..=MAX_PULL_MS).contains(&duration) || duration == 0. {
        return Err("Expected a positive pull duration of one hour or less.".into());
    }
    let coefficients = fit(&pull, s.order, duration)?;
    let mut points = Vec::new();
    let mut max_power = (f64::NEG_INFINITY, 0.);
    let mut max_torque = (f64::NEG_INFINITY, 0.);
    for index in 0..=(duration / 10.) as usize {
        let x = index as f64 * 20. / duration - 1.;
        let (mut mph, mut derivative) = (0., 0.);
        for &coefficient in coefficients[..=s.order].iter().rev() {
            derivative = derivative * x + mph;
            mph = mph * x + coefficient;
        }
        let rpm = mph * rpm_per_mph;
        if !(s.rpm_min..=s.rpm_max).contains(&rpm) || rpm <= 0. {
            continue;
        }
        let accel_g = derivative * 2. / duration * 45.5486542443;
        let speed = 0.44704 * mph;
        let drive = 9.8067 * accel_g * mass * speed;
        let rolling = speed * car.roll_coeff * mass * 9.8067;
        let drag = 0.5 * car.drag_coeff * air * 0.0929 * car.frontal_area_ft2 * speed.powi(3);
        let hp = (drive + rolling + drag) / 745.7;
        let torque = hp / rpm * 5252.113122;
        if !hp.is_finite() || !torque.is_finite() {
            return Err("Non-finite dyno result.".into());
        }
        if hp > max_power.0 {
            max_power = (hp, rpm)
        }
        if torque > max_torque.0 {
            max_torque = (torque, rpm)
        }
        points.push([rpm, hp, torque]);
    }
    if points.is_empty() {
        return Err("No evaluated points inside the RPM range.".into());
    }
    Ok(Run {
        csv_warning: None,
        units: Units::Imperial,
        order: s.order,
        points,
        max_power,
        max_torque,
    }
    .converted(s.units))
}
