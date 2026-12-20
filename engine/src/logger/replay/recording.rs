//! Review a recording independently of the playback position and bounded live display.
use super::{Replay, Sample, Source};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, ops::Range, sync::Arc};

#[derive(Deserialize, Clone, Debug)]
pub struct Interval {
    pub session: usize,
    pub first: usize,
    pub last: usize,
    pub units: Vec<(String, String)>,
}

pub struct Recording {
    storage: Arc<Vec<Sample>>,
    csv_warning: Option<String>,
    range: Range<usize>,
    first: usize,
    origin: f64,
    pub units: Vec<(String, String)>,
    names: Vec<String>,
}

#[derive(Serialize)]
pub struct Point {
    pub sequence: usize,
    pub timestamp_ms: f64,
    pub values: BTreeMap<String, f64>,
}
#[derive(Serialize)]
pub struct Overview {
    pub samples: Vec<Point>,
    pub csv_warning: Option<String>,
    pub units: Vec<(String, String)>,
    pub origin: f64,
    pub count: usize,
}

#[derive(Serialize)]
pub struct Statistic {
    pub id: String,
    pub count: usize,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub mean: Option<f64>,
}

impl Replay {
    /// Stream a file range straight to the session directory. Acquisition can
    /// keep its short state lock while the potentially large CSV is written.
    pub fn save_graph_csv(&self, interval: &Interval) -> Result<(), String> {
        let data = self.interval(interval)?;
        let dir = self
            .state
            .lock()
            .map_err(|_| "Logger unavailable.")?
            .dir
            .clone();
        let (path, file) = crate::logger::new_file(&dir, "graph", "csv")?;
        data.write_csv(file)?;
        let mut state = self.state.lock().map_err(|_| "Logger unavailable.")?;
        state.completed(path);
        state.notice = "Saved graph".into();
        Ok(())
    }

    // File data are immutable. Share them and release the session lock before doing work.
    pub fn interval(&self, request: &Interval) -> Result<Recording, String> {
        let state = self.state.lock().map_err(|_| "Logger unavailable.")?;
        if state.session != request.session || request.first > request.last {
            return Err("Recording changed. Select the interval again.".into());
        }
        let names = request
            .units
            .iter()
            .map(|(id, unit)| {
                state
                    .channels
                    .iter()
                    .find(|c| c.id == *id && c.conversion().units == *unit)
                    .map(|c| c.name.clone())
                    .ok_or_else(|| format!("{id} or its units changed. Select the interval again."))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let (storage, range, origin) = if let Source::Csv { samples: file, .. } = &state.source {
            if request.last >= file.len() {
                return Err("Choose rows within the recording.".into());
            }
            (
                Arc::clone(file),
                request.first..request.last + 1,
                file[0].timestamp_ms,
            )
        } else {
            let start = state.index - state.samples.len();
            if request.first < start || request.last >= state.index {
                return Err("Those samples have left the live history. Open the saved recording to inspect them.".into());
            }
            let data = state
                .samples
                .range(request.first - start..=request.last - start)
                .cloned()
                .collect::<Vec<_>>();
            let count = data.len();
            (
                Arc::new(data),
                0..count,
                state.graph_origin.unwrap_or_default(),
            )
        };
        Ok(Recording {
            storage,
            // A selection belongs to the active logger, which displays the file-wide warning.
            csv_warning: None,
            range,
            origin,
            first: request.first,
            units: request.units.clone(),
            names,
        })
    }
}

impl Recording {
    pub fn from_csv(csv: &str) -> Result<Self, String> {
        let (
            Source::Csv {
                samples: storage,
                warning,
            },
            channels,
        ) = Source::csv(csv)?
        else {
            unreachable!()
        };
        let units = channels
            .iter()
            .map(|c| (c.id.clone(), c.conversion().units.clone()))
            .collect();
        let names = channels.into_iter().map(|c| c.name).collect();
        Ok(Self {
            first: 0,
            csv_warning: warning,
            range: 0..storage.len(),
            origin: storage[0].timestamp_ms,
            storage,
            units,
            names,
        })
    }

    pub fn samples(&self) -> &[Sample] {
        &self.storage[self.range.clone()]
    }

    pub fn statistics(&self) -> Vec<Statistic> {
        self.units
            .iter()
            .map(|(id, _)| {
                let mut count = 0;
                let (mut mean, mut min, mut max) = (0., f64::INFINITY, f64::NEG_INFINITY);
                for &v in self.samples().iter().filter_map(|row| row.values.get(id)) {
                    count += 1;
                    mean += (v - mean) / (count as f64);
                    min = min.min(v);
                    max = max.max(v);
                }
                Statistic {
                    id: id.clone(),
                    count,
                    min: (count > 0).then_some(min),
                    max: (count > 0).then_some(max),
                    mean: (count > 0).then_some(mean),
                }
            })
            .collect()
    }

    // Keep both endpoints and each channel's local peaks and gaps for the overview.
    // Neither statistics nor analysis nor the raw CSV use this reduced representation.
    pub fn overview(&self) -> Overview {
        let rows = self.samples();
        let mut keep = vec![false; rows.len()];
        let size = if rows.len() <= 3072 {
            1
        } else {
            let buckets = (3072 / (2 + 3 * self.units.len())).max(1);
            rows.len().div_ceil(buckets)
        };
        for (index, chunk) in rows.chunks(size).enumerate() {
            let start = index * size;
            keep[start] = true;
            if size == 1 {
                continue;
            }
            keep[start + chunk.len() - 1] = true;
            for (id, _) in &self.units {
                let (mut low, mut high) = ((f64::INFINITY, 0), (f64::NEG_INFINITY, 0));
                let mut gap = None;
                for (i, row) in chunk.iter().enumerate() {
                    if let Some(&v) = row.values.get(id) {
                        if v < low.0 {
                            low = (v, i);
                        }
                        if v > high.0 {
                            high = (v, i);
                        }
                    } else {
                        gap = Some(i);
                    }
                }
                keep[start + low.1] = true;
                keep[start + high.1] = true;
                if let Some(i) = gap {
                    keep[start + i] = true;
                }
            }
        }
        let samples = rows
            .iter()
            .enumerate()
            .filter(|(i, _)| keep[*i])
            .map(|(i, row)| Point {
                sequence: self.first + i,
                timestamp_ms: row.timestamp_ms,
                values: self
                    .units
                    .iter()
                    .filter_map(|(id, _)| Some((id.clone(), *row.values.get(id)?)))
                    .collect(),
            })
            .collect();
        Overview {
            samples,
            csv_warning: self.csv_warning.clone(),
            units: self.units.clone(),
            origin: self.origin,
            count: rows.len(),
        }
    }

    pub fn graph_csv(&self) -> Result<String, String> {
        let mut bytes = Vec::new();
        self.write_csv(&mut bytes)?;
        String::from_utf8(bytes).map_err(|e| e.to_string())
    }

    fn write_csv(&self, output: impl std::io::Write) -> Result<(), String> {
        let mut writer = csv::WriterBuilder::new()
            .terminator(csv::Terminator::CRLF)
            .from_writer(output);
        writer
            .write_record(
                std::iter::once("time (s)".to_string()).chain(
                    self.units
                        .iter()
                        .zip(&self.names)
                        .map(|((id, unit), name)| format!("{name} [{id}] ({unit})")),
                ),
            )
            .map_err(|e| e.to_string())?;
        for sample in self.samples() {
            let time = sample.timestamp_ms / 1000.;
            writer
                .write_record(
                    std::iter::once(time.to_string()).chain(self.units.iter().map(|(id, _)| {
                        sample
                            .values
                            .get(id)
                            .map(ToString::to_string)
                            .unwrap_or_default()
                    })),
                )
                .map_err(|e| e.to_string())?;
        }
        writer.flush().map_err(|e| e.to_string())
    }
}
