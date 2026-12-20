use super::{Channel, Sample, Script, definition, replay::live::Live};
use std::collections::HashSet;

/// Both recorder (name (unit) [id]) and graph (name [id] (unit)) exports.
pub(crate) fn column(label: &str) -> (&str, Option<&str>, &str) {
    let label = label.trim();
    fn split_id(s: &str) -> Option<(&str, &str)> {
        s.strip_suffix(']').and_then(|v| v.rsplit_once('['))
    }
    let (title, id) = split_id(label).map_or((label, None), |(s, id)| (s.trim_end(), Some(id)));
    let (name, units) = title
        .strip_suffix(')')
        .and_then(|s| s.rsplit_once(" ("))
        .unwrap_or((title, ""));
    if id.is_none()
        && let Some((name, id)) = split_id(name)
    {
        return (name.trim_end(), Some(id.trim()), units.trim());
    }
    (name.trim(), id.map(str::trim), units.trim())
}

fn time_scale(header: &str) -> Option<f64> {
    match header.trim().to_ascii_lowercase().as_str() {
        "time" | "time (ms)" | "time (msec)" | "time (milliseconds)" => Some(1.),
        "time/s" | "seconds" | "time (s)" | "time (sec)" | "time (seconds)" => Some(1000.),
        _ => None,
    }
}

pub(crate) fn time_column(headers: &csv::StringRecord) -> Result<(usize, f64), String> {
    let mut times = headers
        .iter()
        .enumerate()
        .filter_map(|(i, header)| time_scale(header).map(|scale| (i, scale)));
    let time = times
        .next()
        .ok_or("No recognized time column. Use Time (s) or Time (ms).")?;
    if times.next().is_some() {
        return Err("Ambiguous time columns.".into());
    }
    Ok(time)
}

/// A bad measurement is a gap. Timestamps and channel identities still have to
/// be unambiguous, since losing either would attach data to the wrong sample.
#[derive(Default)]
pub(crate) struct CsvReadings {
    invalid: usize,
    first: String,
}

impl CsvReadings {
    pub fn parse(&mut self, text: &str, row: usize, channel: &str) -> Option<f64> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        let value = text.parse::<f64>().ok().filter(|v| v.is_finite());
        if value.is_none() {
            if self.invalid == 0 {
                self.first = format!(
                    "row {row} · {}",
                    channel.chars().take(60).collect::<String>()
                );
            }
            self.invalid += 1;
        }
        value
    }

    pub fn warning(&self) -> Option<String> {
        (self.invalid > 0).then(|| {
            let noun = if self.invalid == 1 {
                "reading"
            } else {
                "readings"
            };
            format!(
                "{} invalid CSV {noun} left blank · First at {}",
                self.invalid, self.first
            )
        })
    }
}

pub enum Source {
    Idle,
    Demo,
    Live(Live),
    Script {
        script: Script,
        json: String,
    },
    Csv {
        samples: std::sync::Arc<Vec<Sample>>,
        warning: Option<String>,
    },
}

impl Source {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Idle => "No source",
            Self::Demo => "Synthetic replay",
            Self::Live(live) if live.config.simulation.is_some() => "DS2 simulation",
            Self::Live(_) => "Live DS2",
            Self::Script { .. } => "DS2 replay",
            Self::Csv { .. } => "CSV playback",
        }
    }

    pub fn csv(text: &str) -> Result<(Self, Vec<Channel>), String> {
        let mut reader = csv::ReaderBuilder::new()
            .flexible(true)
            .from_reader(text.as_bytes());
        let mut ids = HashSet::new();
        let mut channels = Vec::new();
        let headers = reader.headers().map_err(|e| e.to_string())?;
        let (clock, scale) = time_column(headers)?;
        for (i, header) in headers.iter().enumerate() {
            if i == clock {
                continue;
            }
            let (name, id, units) = column(header);
            let id = id.unwrap_or(header.trim());
            if id.is_empty() || !ids.insert(id.to_owned()) {
                return Err(format!("Duplicate or missing CSV channel ID {id}"));
            }
            channels.push(Channel {
                id: id.into(),
                name: name.into(),
                address: None,
                batch: false,
                count: 1,
                choice: 0,
                conversions: vec![definition::Conversion::identity(units.into())],
            });
        }
        if channels.is_empty() {
            return Err("CSV needs a time column and at least one channel.".into());
        }
        let mut samples = Vec::new();
        let mut quality = CsvReadings::default();
        for (i, row) in reader.records().enumerate() {
            let row = row.map_err(|e| e.to_string())?;
            let number = |s: &str| {
                s.trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .ok_or_else(|| format!("Invalid number on CSV row {}", i + 2))
            };
            let t = number(row.get(clock).unwrap_or_default())? * scale;
            if !t.is_finite()
                || row.len() > channels.len() + 1
                || samples.last().is_some_and(|s: &Sample| s.timestamp_ms > t)
            {
                return Err(format!(
                    "Check channel count and timestamp order on CSV row {}",
                    i + 2
                ));
            }
            let mut sample = Sample {
                timestamp_ms: t,
                values: Default::default(),
            };
            let readings = row
                .iter()
                .enumerate()
                .filter_map(|(i, v)| (i != clock).then_some(v));
            for (key, v) in channels.iter().zip(readings) {
                if let Some(value) = quality.parse(v, i + 2, &key.id) {
                    sample.values.insert(key.id.clone(), value);
                }
            }
            samples.push(sample);
        }
        if samples.is_empty() {
            return Err("CSV contains no samples.".into());
        }
        Ok((
            Source::Csv {
                samples: samples.into(),
                warning: quality.warning(),
            },
            channels,
        ))
    }

    pub fn demo() -> Result<Vec<Channel>, String> {
        // Entirely synthetic, including the ECU id and addresses.
        definition::resolve(
            r#"<logger><protocol id="DS2">
        <ecuparam id="RPM" name="Engine Speed" group="0x0B" subgroup="0x01">
          <ecu id="DEMO"><address>F000</address></ecu><conversions><conversion units="rpm" storagetype="uint16" gauge_min="0" gauge_max="7500"/></conversions>
        </ecuparam>
        <ecuparam id="ECT" name="Coolant Temp" group="0x0B" subgroup="0x01">
          <ecu id="DEMO"><address>F002</address></ecu><conversions><conversion units="°C" gauge_min="0" gauge_max="130"/><conversion units="°F" expr="x*1.8+32" gauge_min="32" gauge_max="266" format="0.0"/></conversions>
        </ecuparam>
        <ecuparam id="LOAD" name="Engine Load" group="0x0B" subgroup="0x01">
          <ecu id="DEMO"><address>F003</address></ecu><conversions><conversion units="%" gauge_min="0" gauge_max="100"/></conversions>
        </ecuparam>
        <ecuparam id="IAT" name="Intake Air Temp">
          <ecu id="DEMO"><address>F004</address></ecu><conversions><conversion units="°C" gauge_min="-20" gauge_max="80"/><conversion units="°F" expr="x*1.8+32" gauge_min="-4" gauge_max="176" format="0.0"/></conversions>
        </ecuparam>
        <ecuparam id="MAF" name="Mass Airflow">
          <ecu id="DEMO"><address>F005</address></ecu><conversions><conversion units="g/s" expr="x*0.8" format="0.0" gauge_min="0" gauge_max="200"/></conversions>
        </ecuparam>
        <ecuparam id="S1" name="Throttle Switch">
          <ecu id="DEMO"><address bit="0">F006</address></ecu><conversions><conversion units="On/Off" gauge_min="0" gauge_max="1"/></conversions>
        </ecuparam></protocol></logger>"#,
            "DEMO",
        )
    }

    pub fn poll(
        &mut self,
        channels: &[&Channel],
        memory: bool,
        index: usize,
    ) -> Result<Sample, String> {
        let timestamp_ms = index as f64 * 100.;
        match self {
            Self::Idle => Err("Choose a logger source first.".into()),
            Self::Live(_) => Err("Use the live logger to acquire samples.".into()),
            Self::Script { script, .. } => script.poll(channels, memory, timestamp_ms),
            Self::Csv { samples, .. } => {
                let raw = samples.get(index).ok_or("End of CSV")?;
                Ok(Sample {
                    timestamp_ms: raw.timestamp_ms,
                    values: channels
                        .iter()
                        .filter_map(|c| Some((c.id.clone(), *raw.values.get(&c.id)?)))
                        .collect(),
                })
            }
            Self::Demo => {
                let wave = (60 - index as i32 % 120).unsigned_abs();
                let n = 60 - wave;
                let mut sample = Sample {
                    timestamp_ms,
                    values: Default::default(),
                };
                for channel in channels {
                    let raw = match channel.id.as_str() {
                        "RPM" => 800 + 100 * n,
                        "ECT" => 82 + n / 3,
                        "LOAD" => 10 + n,
                        "IAT" => 15 + n / 4,
                        "MAF" => 25 + n * 3,
                        "S1" => u32::from(n >= 8),
                        _ => return Err("Unknown synthetic channel".into()),
                    };
                    let conversion = channel.conversion();
                    sample.values.insert(
                        channel.id.clone(),
                        conversion.decode(&raw.to_be_bytes()[4 - conversion.width..])?,
                    );
                }
                Ok(sample)
            }
        }
    }
}
