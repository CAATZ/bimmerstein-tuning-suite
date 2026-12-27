//! Offline logger fits. Each report owns one fresh sample window and no document.
use super::{Preview, Result, least_squares, maf};
use crate::{Document, Field, Storage, logger::Sample};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Maf,
    Injector,
}

/// Only optional sample gates may be disabled. Fit inputs, closed loop and
/// the MAF correction's voltage range are always required.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Ord, PartialOrd)]
#[serde(rename_all = "snake_case")]
pub enum Filter {
    Afr,
    Rpm,
    Maf,
    Iat,
    Ect,
    Throttle,
    VoltageRate,
}

impl Filter {
    fn label(self) -> &'static str {
        match self {
            Self::Afr => "AFR",
            Self::Rpm => "RPM",
            Self::Maf => "Airflow",
            Self::Iat => "Intake temperature",
            Self::Ect => "Coolant temperature",
            Self::Throttle => "Throttle rate",
            Self::VoltageRate => "Voltage rate",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Destination {
    Maf,
    Flow,
    Latency,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Filters {
    pub afr_min: f64,
    pub afr_max: f64,
    pub rpm_min: f64,
    pub rpm_max: f64,
    pub maf_min: f64,
    pub maf_max: f64,
    pub mafv_min: f64,
    pub mafv_max: f64,
    pub ect_min: f64,
    pub iat_max: f64,
    pub dmafv_dt_max: f64,
    pub tip_in_max: f64,
}
impl Default for Filters {
    fn default() -> Self {
        Self {
            afr_min: 13.,
            afr_max: 16.,
            rpm_min: 0.,
            rpm_max: 4500.,
            maf_min: 0.,
            maf_max: 100.,
            mafv_min: 1.2,
            mafv_max: 2.6,
            ect_min: 70.,
            iat_max: 100.,
            dmafv_dt_max: 0.1,
            tip_in_max: 50.,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Request {
    pub kind: Kind,
    pub channels: BTreeMap<String, String>,
    pub filters: Filters,
    pub skip_filters: BTreeSet<Filter>,
    pub destination: Option<Destination>,
    pub order: usize,
    pub stoich_afr: f64,
    pub fuel_density: f64,
}
impl Default for Request {
    fn default() -> Self {
        Self {
            kind: Kind::Maf,
            channels: BTreeMap::new(),
            filters: Filters::default(),
            skip_filters: BTreeSet::new(),
            destination: None,
            order: 6,
            stoich_afr: 14.7,
            fuel_density: 732.,
        }
    }
}

// Defaults are the reference editor's MS41 bindings. Roles can be explicitly rebound.
const CHANNELS: [(&str, &str); 12] = [
    ("afr", "P58"),
    ("rpm", "P8"),
    ("maf", "P12"),
    ("iat", "P11"),
    ("ect", "P2"),
    ("closed_loop", "E218"),
    ("throttle", "E23"),
    ("maf_voltage", "P18"),
    ("learning", "E19"),
    ("correction", "E13"),
    ("pulse_width", "P21"),
    ("load", "E2"),
];

#[derive(Clone, Debug)]
enum Model {
    Maf {
        coefficients: Vec<f64>,
        scale: f64,
        lo: f64,
        hi: f64,
    },
    Injector {
        flow: f64,
        latency: f64,
    },
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Report {
    pub total: usize,
    pub accepted: usize,
    pub coverage: Option<(f64, f64)>,
    pub rejected: BTreeMap<&'static str, usize>,
    pub points: Vec<(f64, f64)>,
    pub fit: Vec<(f64, f64)>,
    pub missing: Vec<String>,
    pub skipped: Vec<&'static str>,
    #[serde(skip)]
    destination: Option<Destination>,
    pub problem: Option<String>,
    pub slope_cc_per_ms: Option<f64>,
    pub intercept_cc: Option<f64>,
    pub flow_ccmin: Option<f64>,
    pub latency_ms: Option<f64>,
    #[serde(skip)]
    model: Option<Model>,
}

fn check(r: &Request) -> Result<()> {
    let f = &r.filters;
    let active = |k| !r.skip_filters.contains(&k);
    if let Some(role) = r.destination
        && (role == Destination::Maf) != (r.kind == Kind::Maf)
    {
        return Err("Choose a destination matching the analysis.".into());
    }
    for (enabled, lo, hi) in [
        (active(Filter::Afr), f.afr_min, f.afr_max),
        (active(Filter::Rpm), f.rpm_min, f.rpm_max),
        (active(Filter::Maf), f.maf_min, f.maf_max),
        (r.kind == Kind::Maf, f.mafv_min, f.mafv_max),
    ] {
        if enabled && (!lo.is_finite() || !hi.is_finite() || lo > hi) {
            return Err("Check the minimum and maximum sample filters.".into());
        }
    }
    if (active(Filter::Ect) && !f.ect_min.is_finite())
        || (active(Filter::Iat) && !f.iat_max.is_finite())
        || (active(Filter::Throttle) && (!f.tip_in_max.is_finite() || f.tip_in_max < 0.))
        || (active(Filter::VoltageRate) && (!f.dmafv_dt_max.is_finite() || f.dmafv_dt_max < 0.))
    {
        return Err("Check temperature and rate limits.".into());
    }
    if r.kind == Kind::Maf && !(3..=20).contains(&r.order) {
        return Err("Choose a polynomial order from 3 to 20.".into());
    }
    if r.kind == Kind::Injector
        && [r.stoich_afr, r.fuel_density]
            .iter()
            .any(|v| !v.is_finite() || *v <= 0.)
    {
        return Err("Stoichiometric AFR and fuel density must be positive.".into());
    }
    for (role, id) in &r.channels {
        if id.trim().is_empty() || !CHANNELS.iter().any(|&(name, _)| name == role) {
            return Err(format!("Invalid channel binding for {role}."));
        }
    }
    Ok(())
}

/// Rebuild rate baselines and fitted coefficients together. A failed fit leaves no correction.
pub fn calculate<'a>(
    samples: impl IntoIterator<Item = &'a Sample>,
    request: &Request,
) -> Result<Report> {
    calculate_with_units(samples, request, [])
}

/// Normalize display choices at the analysis boundary. Logged readings stay
/// untouched, including when an alternative channel is bound to a role.
pub fn calculate_with_units<'a, 'b>(
    samples: impl IntoIterator<Item = &'a Sample>,
    request: &Request,
    units: impl IntoIterator<Item = (&'b str, &'b str)>,
) -> Result<Report> {
    check(request)?;
    let f = &request.filters;
    let maf = request.kind == Kind::Maf;
    let ids = CHANNELS.map(|(role, id)| request.channels.get(role).map_or(id, String::as_str));
    if maf && ids[8] == ids[9] {
        return Err("Choose different channels for Learning and Correction to avoid adding the same trim twice.".into());
    }
    let units: BTreeMap<_, _> = units.into_iter().collect();
    let factors = std::array::from_fn::<_, 12, _>(|i| {
        let unit = units
            .get(ids[i])
            .map_or("", |s| *s)
            .trim()
            .to_ascii_lowercase();
        match (CHANNELS[i].0, unit.as_str()) {
            ("iat" | "ect", "°f" | "f" | "deg f" | "fahrenheit") => (1. / 1.8, -32.),
            ("iat" | "ect", "k") => (1., -273.15),
            ("maf", "kg/h" | "kg/hr" | "kgph") => (1. / 3.6, 0.),
            ("maf", "lb/min" | "lbs/min") => (453.59237 / 60., 0.),
            ("maf_voltage", "mv") | ("pulse_width", "us" | "µs") => (0.001, 0.),
            ("pulse_width", "s") => (1000., 0.),
            ("afr", "lambda" | "λ") => (request.stoich_afr, 0.),
            _ => (1., 0.),
        }
    });
    let active = |k| !request.skip_filters.contains(&k);
    // Keep aligned with CHANNELS. Injector voltage is optional even when
    // filtering by voltage rate, which can only compare two present samples.
    let required = [
        active(Filter::Afr),
        active(Filter::Rpm),
        active(Filter::Maf),
        active(Filter::Iat),
        active(Filter::Ect),
        true,
        active(Filter::Throttle),
        maf,
        maf,
        maf,
        !maf,
        !maf,
    ];
    let voltage_rate = active(Filter::VoltageRate);
    let mut seen = [false; 12];
    let mut prev: Option<(f64, Option<f64>, f64)> = None;
    let mut report = Report {
        skipped: request.skip_filters.iter().map(|k| k.label()).collect(),
        destination: request.destination,
        ..Report::default()
    };
    for sample in samples {
        report.total += 1;
        let mut reject = |reason| *report.rejected.entry(reason).or_default() += 1;
        let values: [Option<f64>; 12] = std::array::from_fn(|i| {
            let (factor, offset) = factors[i];
            sample
                .values
                .get(ids[i])
                .map(|v| (v + offset) * factor)
                .filter(|v| v.is_finite())
        });
        for (seen, value) in seen.iter_mut().zip(values) {
            *seen |= value.is_some();
        }
        if !sample.timestamp_ms.is_finite() || (0..12).any(|i| required[i] && values[i].is_none()) {
            reject("Missing reading");
            continue;
        }
        let [
            afr,
            rpm,
            air,
            iat,
            ect,
            closed,
            throttle,
            voltage,
            learning,
            correction,
            pulse,
            load,
        ] = values.map(Option::unwrap_or_default);
        let now = sample.timestamp_ms;
        // Complete rejected samples establish a new rate baseline. Missing roles never do.
        let old = prev.replace((now, values[7], throttle));
        if let Some((time, volts, position)) = old {
            let dt = (now - time) / 1000.;
            if dt > 0.
                && ((required[6] && (throttle - position).abs() / dt > f.tip_in_max)
                    || voltage_rate
                        && volts
                            .zip(values[7])
                            .is_some_and(|(v, w)| (w - v).abs() / dt > f.dmafv_dt_max))
            {
                reject("Rate of change");
                continue;
            }
        }
        // Count the first rejection only so totals reconcile.
        if let Some((_, reason)) = [
            (closed == 0., "Open loop"),
            (
                required[0] && !(f.afr_min..=f.afr_max).contains(&afr),
                "AFR",
            ),
            (
                required[1] && !(f.rpm_min..=f.rpm_max).contains(&rpm),
                "RPM",
            ),
            (
                required[2] && !(f.maf_min..=f.maf_max).contains(&air),
                "Airflow",
            ),
            (
                required[4] && ect < f.ect_min || required[3] && iat > f.iat_max,
                "Temperature",
            ),
            (
                maf && !(f.mafv_min..=f.mafv_max).contains(&voltage),
                "Voltage",
            ),
        ]
        .into_iter()
        .find(|(failed, _)| *failed)
        {
            reject(reason);
            continue;
        }
        let point = if maf {
            (voltage, learning + correction)
        } else {
            (
                pulse,
                load / 2. / request.stoich_afr * 1000. / request.fuel_density,
            )
        };
        if !point.1.is_finite() {
            return Err("Correction exceeds numeric range.".into());
        }
        report.points.push(point);
    }
    for (i, &present) in seen.iter().enumerate() {
        if required[i] && !present {
            report
                .missing
                .push(format!("{} ({})", CHANNELS[i].0, ids[i]));
        }
    }
    report.accepted = report.points.len();
    report.coverage = (!report.points.is_empty()).then(|| range(&report.points));
    let fit = if maf {
        fit_maf(&mut report, request)
    } else {
        fit_injector(&mut report)
    };
    match fit {
        Ok(model) => report.model = Some(model),
        Err(e) => {
            report.fit.clear();
            report.problem = Some(e);
        }
    }
    Ok(report)
}

fn range(points: &[(f64, f64)]) -> (f64, f64) {
    points
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &(x, _)| {
            (lo.min(x), hi.max(x))
        })
}

fn evaluate(coefficients: &[f64], x: f64) -> f64 {
    coefficients.iter().rev().fold(0., |a, c| a * x + c)
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

// A one-sided Jacobi SVD on at most 21 columns. As in numpy.polyfit, normalize
// each power column first and reject fits below the sample-count rank cutoff.
fn polynomial(points: &[(f64, f64)], n: usize, scale: f64) -> Result<Vec<f64>> {
    let base = points[0].1;
    let y: Vec<_> = points.iter().map(|p| p.1 - base).collect();
    let mut powers = Vec::with_capacity(n);
    let mut right = Vec::with_capacity(n);
    let mut norms = Vec::with_capacity(n);
    for j in 0..n {
        let mut col: Vec<_> = points
            .iter()
            .map(|p| (p.0 / scale).powi(j as i32))
            .collect();
        let norm = dot(&col, &col).sqrt();
        for v in &mut col {
            *v /= norm;
        }
        norms.push(norm);
        powers.push(col);
        let mut basis = vec![0.; n];
        basis[j] = 1.;
        right.push(basis);
    }
    let tol = points.len() as f64 * f64::EPSILON;
    for _ in 0..50 {
        let mut rotated = false;
        for i in 0..n {
            for j in i + 1..n {
                let (a, b) = (&powers[i], &powers[j]);
                let (aa, bb, ab) = (dot(a, a), dot(b, b), dot(a, b));
                if ab.abs() <= tol * (aa * bb).sqrt() {
                    continue;
                }
                let tau = (bb - aa) / (2. * ab);
                let t = tau.signum() / (tau.abs() + tau.hypot(1.));
                let c = 1. / t.hypot(1.);
                let s = t * c;
                for m in [&mut powers, &mut right] {
                    let (l, r) = m.split_at_mut(j);
                    for (u, v) in l[i].iter_mut().zip(&mut r[0]) {
                        (*u, *v) = (c * *u - s * *v, s * *u + c * *v);
                    }
                }
                rotated = true;
            }
        }
        if rotated {
            continue;
        }
        let squares: Vec<_> = powers.iter().map(|col| dot(col, col)).collect();
        let cutoff = squares.iter().copied().fold(0., f64::max) * tol * tol;
        if squares.iter().any(|&v| v <= cutoff) {
            break;
        }
        let mut coeff = vec![0.; n];
        for i in 0..n {
            let weight = dot(&powers[i], &y) / squares[i];
            for j in 0..n {
                coeff[j] += right[i][j] * weight / norms[j];
            }
        }
        coeff[0] += base;
        return Ok(coeff);
    }
    Err("Use a lower order or a wider voltage range.".into())
}

fn fit_maf(report: &mut Report, r: &Request) -> Result<Model> {
    let n = r.order + 1;
    let mut xs: Vec<_> = report.points.iter().map(|p| p.0).collect();
    xs.sort_unstable_by(f64::total_cmp);
    xs.dedup();
    if xs.len() < n {
        return Err(format!(
            "Order {} needs {n} distinct accepted MAF voltages.",
            r.order
        ));
    }
    let (lo, hi) = range(&report.points);
    let scale = hi.abs().max(lo.abs());
    let coeff = polynomial(&report.points, n, scale)?;
    for i in 0..32 {
        let x = lo + (hi - lo) * i as f64 / 31.;
        let y = evaluate(&coeff, x / scale);
        if !y.is_finite() {
            return Err("MAF fit exceeds the numeric range.".into());
        }
        report.fit.push((x, y));
    }
    Ok(Model::Maf {
        coefficients: coeff,
        scale,
        lo: r.filters.mafv_min,
        hi: r.filters.mafv_max,
    })
}

fn fit_injector(report: &mut Report) -> Result<Model> {
    let (lo, hi) = range(&report.points);
    if lo >= hi {
        return Err("Record at least two distinct accepted pulse widths.".into());
    }
    let [intercept, slope] = least_squares(report.points.iter().map(|&(x, y)| ([1., x], y)))?;
    let flow = slope * 1000. * 60.;
    let latency = if slope != 0. { -intercept / slope } else { 0. };
    if !flow.is_finite() || !latency.is_finite() {
        return Err("Injector fit exceeds the numeric range.".into());
    }
    report.flow_ccmin = Some(flow);
    report.latency_ms = Some(latency);
    report.intercept_cc = Some(intercept);
    report.slope_cc_per_ms = Some(slope);
    if flow <= 0. {
        return Err("Positive injector flow is required for a correction.".into());
    }
    report.fit = vec![(lo, slope * lo + intercept), (hi, slope * hi + intercept)];
    Ok(Model::Injector { flow, latency })
}

fn voltage_axis(field: &Field) -> bool {
    if matches!(field.storage, Storage::Labels(_) | Storage::Index) {
        return false;
    }
    match field.unit.trim().to_ascii_lowercase().as_str() {
        "v" | "volt" | "volts" => true,
        "" | "raw value" => field
            .name
            .split(|c: char| !c.is_ascii_alphabetic())
            .any(|word| {
                matches!(
                    word.to_ascii_lowercase().as_str(),
                    "v" | "volt" | "volts" | "voltage"
                )
            }),
        _ => false,
    }
}

fn voltages(doc: &Document, snapshot: &Preview) -> Result<Vec<f64>> {
    let table = doc.table();
    if snapshot.values.len() == 256
        && let Some(v) = maf::destination_volts(doc)?
    {
        return Ok(v);
    }
    let x = voltage_axis(&table.x) && table.cols > 1;
    let y = voltage_axis(&table.y) && table.rows > 1;
    if !x && !y {
        return Err("Select a MAF table with a defined voltage axis.".into());
    }
    if table.cols == 1 {
        return Ok(snapshot.x.clone());
    }
    let span = |v: &[f64]| {
        v.iter().copied().fold(f64::NEG_INFINITY, f64::max)
            - v.iter().copied().fold(f64::INFINITY, f64::min)
    };
    let vertical = y && (!x || span(&snapshot.y) > span(&snapshot.x));
    Ok((0..snapshot.values.len())
        .map(|i| {
            if vertical {
                snapshot.y[i / table.cols]
            } else {
                snapshot.x[i % table.cols]
            }
        })
        .collect())
}

fn recognized_role(name: &str) -> Option<Destination> {
    match name {
        "MAF Sensor Scaling"
        | "MAF Sensor Scaling (16x16)"
        | "MAF"
        | "MAF (1024 kg/hr Mode) (256x1)"
        | "MAF (2048 kg/hr Mode) (EDIT)"
        | "MAF · Folded"
        | "MAF · Curve" => Some(Destination::Maf),
        "Injector Flow Scaling" | "Injector Scaling" => Some(Destination::Flow),
        "Fuel Injector - Dead Time / Latency" => Some(Destination::Latency),
        _ => None,
    }
}

/// A manual choice identifies this one table for this one review. It cannot
/// override a recognized role, unit, voltage axis, mode, lock or revision.
pub fn preview(doc: &Document, report: &Report) -> Result<Preview> {
    let target = &doc.table().values;
    let name = target.name.trim();
    let unit = target.unit.trim().to_ascii_lowercase();
    let model = report
        .model
        .as_ref()
        .ok_or("A valid fit is required before preview.")?;
    let known = recognized_role(maf::table_identity(name).0);
    let role = known.or(report.destination).ok_or(
        "Unrecognized table name. Select the correct table or choose its role for this review.",
    )?;
    if (role == Destination::Maf) != matches!(model, Model::Maf { .. })
        || report.destination.is_some_and(|d| d != role)
    {
        return Err("Select the destination table matching this correction.".into());
    }
    let custom = known.is_none();
    let flow = role == Destination::Flow;
    if custom && flow && !matches!(doc.table().kind, crate::Kind::Scalar) {
        return Err("Custom injector flow requires a single scaling value in cc/min.".into());
    }
    let snapshot = super::prepare(
        doc,
        &super::Request {
            operation: "snapshot".into(),
            ..Default::default()
        },
        flow,
    )?;
    let mut source = snapshot.source.clone();
    let mut warnings = Vec::new();
    if !report.skipped.is_empty() {
        warnings.push(format!(
            "Sample filters off · {}",
            report.skipped.join(", ")
        ));
    }
    if custom {
        let label = match role {
            Destination::Maf => "MAF scaling",
            Destination::Flow => "Injector flow",
            Destination::Latency => "Injector latency",
        };
        warnings.push(format!("Custom destination · {label} for this review only. Check the table and units before applying."));
    }
    let mut volts = Vec::new();
    let mut extrapolated = Vec::new();
    match model {
        Model::Maf {
            coefficients,
            scale,
            lo,
            hi,
        } => {
            if maf::maf_flow_unit(&unit).is_none() {
                return Err("Select a MAF scaling table in g/s or kg/hr.".into());
            }
            maf::check_mode(doc, &mut warnings)?;
            volts = voltages(doc, &snapshot)?;
            if custom {
                super::map::validate_axis(&volts, false)
                    .map_err(|_| "Custom MAF scaling requires a single, ordered voltage axis.")?;
            }
            let (min, max) = range(&report.points);
            for (index, (value, &x)) in source.iter_mut().zip(&volts).enumerate() {
                if x >= *lo && x <= *hi {
                    let correction = evaluate(coefficients, x / scale);
                    if !correction.is_finite() || correction <= -100. {
                        return Err("Invalid fitted flow factor. Review the voltage range.".into());
                    }
                    *value *= 1. + correction / 100.;
                    if x < min || x > max {
                        extrapolated.push(index);
                    }
                }
            }
            let outside = extrapolated.len();
            if outside > 0 {
                warnings.push(format!(
                    "{outside} cells extrapolate beyond measured voltages."
                ));
            }
        }
        Model::Injector { flow, latency } => match (role, unit.as_str()) {
            (Destination::Flow, "cc/min") => source.fill(*flow),
            (Destination::Latency, "ms") => {
                for v in &mut source {
                    *v += latency;
                }
                warnings.push(
                    "This adds an offset. Applying another preview would add it again.".into(),
                );
            }
            _ => {
                return Err(
                    "Select injector flow scaling in cc/min or injector latency in ms.".into(),
                );
            }
        },
    }
    let mut result = super::prepare(
        doc,
        &super::Request {
            operation: "edit".into(),
            source,
            ..Default::default()
        },
        flow,
    )?;
    result.volts = volts;
    result.marked = extrapolated;
    result.warnings.extend(warnings);
    Ok(result)
}
