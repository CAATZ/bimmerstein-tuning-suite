use super::{Document, Preview, Result, axis, least_squares};
use crate::{Kind, Storage, Target};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MafRequest {
    pub source: Vec<f64>,
    pub volts: Vec<f64>,
    pub source_diameter: f64,
    pub target_diameter: f64,
    pub unit: String,
    /// Used for an external transfer only when the table has no recognized flow unit.
    pub target_flow_unit: String,
    pub pullup: f64,
    pub series: f64,
    pub multiplier: f64,
    pub floor: bool,
}

pub fn maf_flow_unit(unit: &str) -> Option<&'static str> {
    match unit.split('[').next()?.trim().to_ascii_lowercase().as_str() {
        "kg/hr" | "kg/h" | "kgph" => Some("kg/hr"),
        "g/s" | "g/sec" | "gps" => Some("g/s"),
        _ => None,
    }
}

pub fn canonical_volts() -> Vec<f64> {
    // Decimal ROUND_HALF_UP at two places for i * 5 / 256.
    (0..256)
        .map(|i| ((i * 500 + 128) / 256) as f64 / 100.)
        .collect()
}

fn check_volts(v: &[f64]) -> Result<()> {
    if v.len() != 256 || v.iter().any(|n| !n.is_finite()) || v.windows(2).any(|w| w[1] <= w[0]) {
        return Err("MAF voltage breakpoints must be 256 strictly increasing numbers.".into());
    }
    Ok(())
}

fn millivolts(v: f64) -> f64 {
    // Match Decimal(str(value)), including values represented just below a decimal tie.
    let digits = v.abs().to_string();
    let Some((_, fraction)) = digits.split_once('.') else {
        return v;
    };
    if fraction.len() <= 3 {
        return v;
    }
    let increment = if fraction.as_bytes()[3] >= b'5' {
        1.
    } else {
        0.
    };
    let thousandths = fraction[..3].parse::<u16>().unwrap_or_default() as f64;
    (v.abs().trunc() + (thousandths + increment) / 1000.).copysign(v)
}

/// Unquantized flow in the input unit at the destination voltage breakpoints.
pub fn scale_maf(r: &MafRequest, dest: &[f64]) -> Result<Vec<f64>> {
    check_volts(dest)?;
    let mut volts = if r.volts.is_empty() {
        canonical_volts()
    } else {
        r.volts.clone()
    };
    check_volts(&volts)?;
    if r.source.len() != 256 || r.source.iter().any(|v| !v.is_finite()) {
        return Err("Supply exactly 256 finite flow values.".into());
    }
    let unit = match r.unit.trim().to_ascii_lowercase().as_str() {
        "mm" => 1.,
        "cm" => 10.,
        "m" => 1000.,
        "in" | "inch" => 25.4,
        _ => return Err("Choose mm, cm, m or in.".into()),
    };
    let (from, to) = (r.source_diameter * unit, r.target_diameter * unit);
    if [from, to, r.pullup]
        .iter()
        .any(|v| !v.is_finite() || *v <= 0.)
        || !r.series.is_finite()
        || r.series < 0.
    {
        return Err("Use positive inside diameters and pull-up resistance, and nonnegative series resistance.".into());
    }
    if !r.multiplier.is_finite() || r.multiplier < 0. {
        return Err("Enter a nonnegative flow multiplier.".into());
    }
    let area = (to / from).powi(2);
    let ratio = r.pullup / (r.series + r.pullup);
    let mut flows = r.source.clone();
    // Center the polynomial around the source interval to reduce cancellation.
    let center = (volts[0] + volts[255]) * 0.5;
    let span = (volts[255] - volts[0]) * 0.5;
    let fit = least_squares(volts.iter().zip(&flows).map(|(&x, &y)| {
        let v = (x - center) / span;
        ([1., v, v * v, v.powi(3), v.powi(4)], y)
    }))?;
    for i in 0..133 {
        let x = (500 + 2 * i) as f64 / 100.;
        if x > volts[255] {
            volts.push(x);
            flows.push(
                fit.iter()
                    .rev()
                    .fold(0., |a, b| a * ((x - center) / span) + b),
            );
        }
    }
    if r.series != 0. {
        for x in &mut volts {
            *x = millivolts(*x * ratio);
        }
    }
    if volts.windows(2).any(|p| p[1] <= p[0])
        || dest[0] < volts[0]
        || dest[255] > volts[volts.len() - 1]
    {
        return Err("Adjusted voltages overlap or do not cover the destination range.".into());
    }
    for flow in &mut flows {
        *flow *= area;
        if !flow.is_finite() {
            return Err("Flow exceeds the numeric range.".into());
        }
    }
    dest.iter()
        .map(|&x| {
            let i = volts.partition_point(|&v| v <= x) - 1;
            let value = if x == volts[i] {
                flows[i]
            } else {
                flows[i] + (flows[i + 1] - flows[i]) / (volts[i + 1] - volts[i]) * (x - volts[i])
            };
            let result = value * r.multiplier;
            if result.is_finite() {
                Ok(result)
            } else {
                Err("Scaled flow exceeds the numeric range.".into())
            }
        })
        .collect()
}

fn defined_volts(doc: &Document, index: usize) -> Result<Option<Vec<f64>>> {
    let t = &doc.tables()[index];
    for (field, len, horizontal) in [(&t.x, t.cols, true), (&t.y, t.rows, false)] {
        // XML static breakpoints may carry a name but no explicit scaling units.
        let units = if field.unit.is_empty()
            || (field.unit == "raw value" && matches!(field.storage, Storage::Fixed(_)))
        {
            &field.name
        } else {
            &field.unit
        };
        if len == 256
            && matches!(
                units.trim().to_ascii_lowercase().as_str(),
                "v" | "volt" | "volts"
            )
        {
            if matches!(field.storage, Storage::Labels(_)) {
                return Err("MAF voltage labels must be numeric.".into());
            }
            let values = axis(doc, index, horizontal, len)?;
            check_volts(&values)?;
            return Ok(Some(values));
        }
    }
    Ok(None)
}

pub fn destination_volts(doc: &Document) -> Result<Option<Vec<f64>>> {
    if let Some(grid) = defined_volts(doc, doc.active())? {
        return Ok(Some(grid));
    }
    let field = &doc.table().values;
    let mut found = None;
    for (i, t) in doc.tables().iter().enumerate() {
        if i == doc.active()
            || t.rows * t.cols != 256
            || t.values.storage.width() != field.storage.width()
            || (0..256).any(|j| t.values.offsets(j) != field.offsets(j))
        {
            continue;
        }
        if let Some(grid) = defined_volts(doc, i)? {
            if found.as_ref().is_some_and(|old| *old != grid) {
                return Err(
                    "Overlapping curves use different voltage axes. Open the intended curve."
                        .into(),
                );
            }
            found = Some(grid);
        }
    }
    Ok(found)
}

#[derive(Serialize)]
pub struct MafMode {
    pub index: Option<usize>,
    pub status: String,
    pub mismatch: bool,
    #[serde(skip)]
    warning: bool,
}

// Combined XML definitions append a frame label to each table's display name.
// Other bracketed text belongs to the original calibration name.
pub(super) fn table_identity(name: &str) -> (&str, Option<&str>) {
    if let Some((base, section)) = name.rsplit_once(" [")
        && section.ends_with(")]")
        && (section.starts_with("Partial BIN (") || section.starts_with("Full BIN ("))
    {
        return (base, Some(section));
    }
    (name, None)
}

pub fn maf_mode(doc: &Document) -> Result<MafMode> {
    let (name, section) = table_identity(&doc.table().values.name);
    let expected = ["2048", "1024"].into_iter().find(|s| name.contains(s));
    let switches = doc.tables().iter().enumerate().filter_map(|(index, t)| {
        if !matches!(t.kind, Kind::Switch(_)) {
            return None;
        }
        let (name, scope) = table_identity(&t.values.name);
        (name == "MAF Mode - 2048 kg/hr").then_some((index, scope))
    });
    // Prefer the destination's own section. A single shared switch may only
    // be defined in the other section, but never guess between duplicates.
    let local_found = switches.clone().any(|(_, scope)| scope == section);
    let mut states = switches.filter(|(_, scope)| !local_found || *scope == section);
    let Some((index, _)) = states.next() else {
        return Ok(MafMode {
            index: None,
            status: if let Some(limit) = expected {
                format!("{limit} kg/hr MAF mode cannot be verified from this definition.")
            } else {
                "This destination does not declare a separate 1024/2048 MAF mode.".into()
            },
            mismatch: false,
            warning: expected.is_some(),
        });
    };
    if states.next().is_some() {
        return Err("Multiple MAF mode switches. Select an unambiguous definition.".into());
    }
    let state = doc.read_from(index, Target::Cell(0, 0))?.text;
    let words = state.to_ascii_lowercase().replace("kg/hr", "");
    let has = |labels: &[&str]| {
        words
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| labels.contains(&w))
    };
    let enabled = has(&["2048", "on", "enabled"]);
    let disabled = has(&["1024", "off", "disabled"]);
    let warning = expected.is_none() || enabled == disabled;
    let mismatch = !warning && (expected == Some("2048")) != enabled;
    let limit = expected.unwrap_or_default();
    let status = if warning {
        format!("Verify MAF mode. The switch reads {state}.")
    } else if mismatch {
        format!("MAF mode mismatch. Switch is {state}, destination expects {limit} kg/hr.")
    } else {
        format!("MAF mode verified. {state} matches this {limit} kg/hr destination.")
    };
    Ok(MafMode {
        index: Some(index),
        status,
        mismatch,
        warning,
    })
}

pub(super) fn check_mode(doc: &Document, warnings: &mut Vec<String>) -> Result<()> {
    let mode = maf_mode(doc)?;
    if mode.mismatch {
        return Err(mode.status);
    }
    if mode.warning {
        warnings.push(mode.status);
    }
    Ok(())
}

pub(super) fn propose(doc: &Document, request: &MafRequest, p: &mut Preview) -> Result<()> {
    if p.source.len() != 256 {
        return Err("MAF Scaling requires 256 editable cells.".into());
    }
    let mode = maf_mode(doc)?;
    if mode.mismatch {
        p.blocked = Some(mode.status);
    } else if mode.warning {
        p.warnings.push(mode.status);
    }
    p.volts = destination_volts(doc)?.unwrap_or_else(canonical_volts);
    let mut r = request.clone();
    if r.source.is_empty() {
        r.source = p.source.clone();
        r.volts = p.volts.clone();
    } else {
        // Paste and v1 catalogs are always kg/hr. Compare, scale and quantize
        // in the table unit. A manual choice cannot override a known unit.
        let unit = maf_flow_unit(&doc.table().values.unit)
            .or_else(|| maf_flow_unit(&r.target_flow_unit))
            .ok_or("Choose the destination flow unit for this transfer.")?;
        if unit == "g/s" {
            for flow in &mut r.source {
                *flow /= 3.6;
            }
        }
        p.source.clone_from(&r.source);
    }
    if r.source.iter().any(|v| *v < 0.) {
        p.warnings
            .push("Source contains negative flow values.".into());
    }
    if r.source.windows(2).any(|w| w[1] < w[0]) {
        p.warnings.push("Source contains local decreases.".into());
    }
    p.values = scale_maf(&r, &p.volts)?;
    p.calculated.clone_from(&p.values);
    if r.floor {
        p.marked = p
            .values
            .iter()
            .enumerate()
            .filter_map(|(i, &v)| (v < 0.).then_some(i))
            .collect();
        for &index in &p.marked {
            p.values[index] = 0.;
        }
        if !p.marked.is_empty() {
            p.warnings.push(format!(
                "{} negative flow values set to zero.",
                p.marked.len()
            ));
        }
    }
    Ok(())
}
