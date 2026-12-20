//! Logger channel definitions, live acquisition, playback and recording.
use serde::Serialize;
use std::{collections::BTreeMap, path::Path};
mod csv_log;
pub(crate) use csv_log::new_file;
mod definition;
mod profile;
mod replay;
mod source;
pub(crate) use source::{CsvReadings, column, time_column};
mod transport;
use csv_log::Recorder;
use definition::Channel;
pub use profile::Entry;
pub use replay::recording::{Interval, Overview, Recording, Statistic};
pub use replay::{Action, Mode, Replay, Row, View, Warning};
use transport::Script;

#[derive(Debug, Clone, Serialize)]
pub struct Sample {
    pub timestamp_ms: f64,
    pub values: BTreeMap<String, f64>,
}

pub struct ReplayResult {
    pub ecu_id: String,
    pub samples: Vec<Sample>,
    pub warnings: Vec<String>,
}

/// Replay keyed DS2 replies at the Python CLI's deterministic 100 ms cadence.
pub fn run_replay_session(
    logger_def: &Path,
    script: &Path,
    channels: &[String],
    polls: usize,
    record_dir: Option<&Path>,
) -> Result<ReplayResult, String> {
    let read = |kind: &str, path: &Path| {
        std::fs::read_to_string(path).map_err(|e| {
            let detail = if e.kind() == std::io::ErrorKind::NotFound {
                format!("[Errno 2] No such file or directory: '{}'", path.display())
            } else {
                e.to_string()
            };
            format!("Cannot read {kind} {}: {detail}", path.display())
        })
    };
    let definition = read("logger definition", logger_def)?;
    let replies = transport::Responses::parse(&read("replay script", script)?)
        .map_err(|e| format!("Cannot read replay script {}: {e}", script.display()))?;
    let (mut source, ecu_id) = Script::start(replies)?;
    let resolved = definition::resolve(&definition, &ecu_id)?;
    let mut warnings = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut selected = Vec::new();
    for id in channels.iter().filter(|id| seen.insert(*id)) {
        if let Some(c) = resolved.iter().find(|c| &c.id == id) {
            if let Some(problem) = c.problem(false) {
                warnings.push(format!("{id} — {problem}"))
            } else {
                selected.push(c)
            }
        } else {
            warnings.push(format!("Unknown channel {id}"))
        }
    }
    let mut recorder = record_dir
        .map(|p| Recorder::start(p, &selected, false, ""))
        .transpose()?;
    let mut samples = Vec::new();
    for tick in 0..polls {
        let sample = source.poll(&selected, false, tick as f64 * 100.)?;
        if let Some(writer) = &mut recorder {
            writer.write(&sample)?
        }
        samples.push(sample);
    }
    if let Some(writer) = &mut recorder {
        writer.flush()?
    }
    if let Some(error) = source.fallback {
        warnings.push(format!("Compatible polling after batch failure — {error}"));
        for c in selected {
            if let Some(problem) = c.problem(true) {
                warnings.push(format!("{} — {problem}", c.id))
            }
        }
    }
    Ok(ReplayResult {
        ecu_id,
        samples,
        warnings,
    })
}
