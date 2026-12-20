use super::{Profile, Run, Units};
use std::{fmt::Write, path::Path};

fn number(text: &str) -> Result<f64, String> {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("Expected a finite number, found {text:?}"))
}

impl Profile {
    pub fn parse(text: &str) -> Result<Vec<Self>, String> {
        let mut xml = text.to_string();
        // cars_def commonly declares an external DTD. No external loading.
        if let Some(start) = xml.find("<!DOCTYPE")
            && let Some(end) = xml[start..].find('>')
        {
            xml.replace_range(start..=start + end, "");
        }
        let document = roxmltree::Document::parse(&xml).map_err(|e| e.to_string())?;
        let mut profiles = Vec::new();
        for node in document.descendants().filter(|n| n.has_tag_name("car")) {
            let get = |name: &str| {
                node.children()
                    .find(|n| n.has_tag_name(name))
                    .and_then(|n| n.text())
                    .unwrap_or("")
                    .trim()
            };
            let field = |key: &str| {
                number(get(key)).map_err(|_| format!("Missing or invalid car profile field {key}."))
            };
            let gear_ratios = (1..=8)
                .map(|i| get(&format!("gearratio{i}")))
                .filter(|v| !v.is_empty())
                .map(number)
                .collect::<Result<_, _>>()?;
            profiles.push(Self {
                name: get("type").into(),
                car_mass_lb: field("carmass")?,
                final_ratio: field("finalratio")?,
                roll_coeff: field("rollcoeff")?,
                drag_coeff: field("dragcoeff")?,
                frontal_area_ft2: field("frontalarea")?,
                transmission: match get("transmission").to_ascii_lowercase().as_str() {
                    "automatic" | "at" | "auto" | "a" => "automatic",
                    _ => "manual",
                }
                .into(),
                gear_ratios,
                tire_width_mm: field("tirewidth")?,
                tire_aspect_pct: field("tireaspect")?,
                wheel_size_in: field("wheelsize")?,
            });
        }
        if profiles.is_empty() {
            return Err("No car profiles in this XML.".into());
        }
        Ok(profiles)
    }
}

pub(super) struct Input {
    pub t: f64,
    pub rpm: Option<f64>,
    pub speed: Option<f64>,
    pub speed_unit: SpeedUnit,
    pub throttle: Option<f64>,
}

#[derive(Clone, Copy)]
pub(super) enum SpeedUnit {
    Kmh,
    Mph,
    MetresPerSecond,
    Missing,
    Unsupported,
}

pub(super) fn speed_unit(units: &str) -> SpeedUnit {
    match units.trim().to_ascii_lowercase().as_str() {
        "km/h" | "kmh" | "kph" | "km/hr" => SpeedUnit::Kmh,
        "mph" | "mi/h" | "mi/hr" => SpeedUnit::Mph,
        "m/s" | "mps" => SpeedUnit::MetresPerSecond,
        "" => SpeedUnit::Missing,
        _ => SpeedUnit::Unsupported,
    }
}

pub(super) enum Analysis {
    Power,
    Et,
}

// Keep the original sample clock and skip empty readings just as the CSV parser does.
pub(super) fn recording(
    data: &crate::logger::Recording,
    analysis: Analysis,
) -> Result<impl Iterator<Item = Input> + '_, String> {
    let find = |key: &str, names: &[&str]| {
        data.units.iter().find(|(id, _)| id == key).or_else(|| {
            data.units.iter().find(|(id, _)| {
                names
                    .iter()
                    .any(|prefix| id.to_ascii_lowercase().starts_with(prefix))
            })
        })
    };
    let rpm = find("P8", &["engine speed", "rpm"]);
    let speed = find("P9", &["vehicle speed"]);
    let throttle = find("P13", &["throttle"]);
    if matches!(analysis, Analysis::Power) {
        super::validate_power_units(
            rpm.map_or("", |(_, unit)| unit),
            throttle.map_or("", |(_, unit)| unit),
        )?;
    }
    let speed_unit = speed_unit(speed.map_or("", |(_, unit)| unit));
    Ok(data.samples().iter().map(move |sample| {
        let value = |channel: Option<&(String, String)>| {
            channel.and_then(|(id, _)| sample.values.get(id).copied())
        };
        Input {
            t: sample.timestamp_ms,
            rpm: value(rpm),
            speed: value(speed),
            speed_unit,
            throttle: value(throttle),
        }
    }))
}

pub(super) fn samples(
    csv: &str,
    analysis: Analysis,
) -> Result<(Vec<Input>, Option<String>), String> {
    let mut reader = csv::ReaderBuilder::new()
        .flexible(true)
        .from_reader(csv.as_bytes());
    let headers = reader.headers().map_err(|e| e.to_string())?;
    let (column, scale) = crate::logger::time_column(headers)?;
    let mut channels = [None; 3];
    for (i, header) in headers.iter().enumerate() {
        if i == column {
            continue;
        }
        let label = header.trim().to_ascii_lowercase();
        let (_, id, _) = crate::logger::column(header);
        match id.unwrap_or(header) {
            "P8" => channels[0] = Some(i),
            "P9" => channels[1] = Some(i),
            "P13" => channels[2] = Some(i),
            _ if id.is_none() => {
                for (prefix, index) in [
                    ("engine speed", 0),
                    ("rpm", 0),
                    ("vehicle speed", 1),
                    ("throttle", 2),
                ] {
                    if label.starts_with(prefix) {
                        channels[index].get_or_insert(i);
                    }
                }
            }
            _ => (),
        }
    }
    // An exact ID can override an earlier column matched by name. The unused
    // readings must not affect a different analysis, including its warnings.
    match analysis {
        Analysis::Power => channels[1] = None,
        Analysis::Et => {
            channels[0] = None;
            channels[2] = None;
        }
    }
    let [rpm, speed, throttle] =
        channels.map(|index| index.map_or("", |i| crate::logger::column(&headers[i]).2));
    if matches!(analysis, Analysis::Power) {
        super::validate_power_units(rpm, throttle)?;
    }
    let speed_units = speed_unit(speed);
    let width = headers.len();
    let mut readings = crate::logger::CsvReadings::default();
    let mut result = Vec::new();
    for (i, line) in reader.records().enumerate() {
        let row = line.map_err(|e| e.to_string())?;
        if row.len() > width {
            return Err(format!("Check channel count on CSV row {}", i + 2));
        }
        let mut value =
            |index: Option<usize>, name: &str| readings.parse(row.get(index?)?, i + 2, name);
        let t = number(row.get(column).unwrap_or_default())
            .map_err(|_| format!("Check timestamp on row {}", i + 2))?
            * scale;
        if !t.is_finite() || result.last().is_some_and(|s: &Input| s.t > t) {
            return Err(format!("Check timestamp on row {}", i + 2));
        }
        result.push(Input {
            t,
            rpm: value(channels[0], "Engine speed"),
            speed: value(channels[1], "Vehicle speed"),
            speed_unit: speed_units,
            throttle: value(channels[2], "Throttle"),
        });
    }
    Ok((result, readings.warning()))
}

impl Run {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut lines = text.lines();
        let header = lines
            .next()
            .ok_or("Empty dyno run.")?
            .split('\t')
            .collect::<Vec<_>>();
        let [label, order, power, p_rpm, torque, t_rpm, ..] = header.as_slice() else {
            return Err("Malformed dyno run header.".into());
        };
        let units = match label.trim() {
            "Imperial" | "" => Units::Imperial,
            "Metric" => Units::Metric,
            _ => return Err("Unknown dyno units.".into()),
        };
        let mut points = Vec::new();
        for line in lines.filter(|s| !s.trim().is_empty()) {
            let items = line.split(',').collect::<Vec<_>>();
            let [r, p, t] = items.as_slice() else {
                return Err("Expected RPM, power and torque.".into());
            };
            points.push([number(r)?, number(p)?, number(t)?]);
        }
        if points.is_empty() {
            return Err("Empty dyno run.".into());
        }
        Ok(Self {
            units,
            csv_warning: None,
            order: order.parse().map_err(|_| "Check smoothing order.")?,
            points,
            max_power: (number(power)?, number(p_rpm)?),
            max_torque: (number(torque)?, number(t_rpm)?),
        })
    }

    pub(crate) fn save(&self, dir: &Path) -> Result<String, String> {
        if self.points.is_empty() {
            return Err("No run to save.".into());
        }
        let mut text = format!(
            "{:?}\t{}\t{:?}\t{:?}\t{:?}\t{:?}\n",
            self.units,
            self.order,
            self.max_power.0,
            self.max_power.1,
            self.max_torque.0,
            self.max_torque.1
        );
        for [r, p, t] in &self.points {
            writeln!(text, "{r:?},{p:?},{t:?}").map_err(|e| e.to_string())?
        }
        let (path, mut file) = crate::logger::new_file(dir, "dyno", "dyno")?;
        std::io::Write::write_all(&mut file, text.as_bytes()).map_err(|e| e.to_string())?;
        Ok(path
            .file_name()
            .ok_or("Invalid output path.")?
            .to_string_lossy()
            .into_owned())
    }
}
