//! One logger session. Recording follows acquisition, independent of window refresh.
pub(super) mod live;
pub mod recording;
use super::{
    Channel, Entry, Recorder, Sample, Script,
    definition::{self, Conversion, Formula},
    profile,
    source::Source,
};
use crate::dyno::{self, Capture, CaptureMode, CaptureStatus};
use crate::transport::Cancellation;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

const HISTORY: usize = 200;
// Sequence distinguishes separate readings with identical CSV timestamps.
type PlotPoint = (usize, f64, f64);

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    #[default]
    Auto,
    Batch,
    Memory,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Action {
    Status,
    Refresh {
        since: usize,
    },
    LoadCsv {
        csv: String,
    },
    LoadScript {
        xml: String,
        json: String,
    },
    OpenLive {
        port: String,
        xml: String,
        simulation: Option<String>,
    },
    Demo,
    Step,
    Play {
        speed: f64,
    },
    Pause,
    Connect,
    Disconnect,
    CloseSource,
    ResetMinMax {
        gauge: Option<String>,
    },
    Select {
        entries: Vec<Entry>,
    },
    Poll {
        mode: Mode,
    },
    Record {
        name: String,
        absolute: bool,
        trigger: Option<String>,
        threshold: f64,
        #[serde(default)]
        below: bool,
    },
    Stop,
    StartDyno {
        profile: dyno::Profile,
        settings: dyno::Settings,
    },
    StartEt {
        kmh: bool,
    },
    StopCapture,
    CancelCapture,
    TakeCapture,
    AcknowledgeRecordingError,
    SaveProfile,
    SavePlot {
        svg: String,
    },
    SavePlotData {
        data: Vec<u8>,
    },
    OpenProfile {
        xml: String,
    },
}

#[derive(Serialize)]
pub struct Row {
    pub id: String,
    pub name: String,
    pub units: String,
    pub discrete: bool,
    pub options: Vec<String>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub data_range: Option<[f64; 2]>,
    pub gauge_range: Option<[f64; 2]>,
    /// Sparse or newly selected trace. Dense channels reuse the shared samples.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trace: Option<Vec<PlotPoint>>,
    pub decimals: usize,
    pub problem: Option<&'static str>,
}

#[derive(Serialize)]
pub struct View {
    pub session: usize,
    pub source: &'static str,
    pub csv_warning: Option<String>,
    pub rate_hz: Option<f64>,
    pub port: Option<String>,
    pub connecting: bool,
    pub stale: bool,
    pub ecu: String,
    pub connected: bool,
    pub playing: bool,
    pub ended: bool,
    pub mode: Mode,
    pub polling: &'static str,
    pub rows: Vec<Row>,
    pub entries: Vec<Entry>,
    pub samples: VecDeque<Sample>,
    pub retained: usize,
    pub graph_origin: Option<f64>,
    pub overlay: BTreeMap<String, BTreeMap<String, f64>>,
    pub count: usize,
    pub total: Option<usize>,
    pub recording: bool,
    pub capture: Option<CaptureStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capture_csv: Option<String>,
    pub recording_error: Option<String>,
    pub armed: bool,
    pub trigger: Option<(String, Warning)>,
    pub recorded: usize,
    pub elapsed_ms: f64,
    pub log_dir: Option<PathBuf>,
    pub recording_path: Option<PathBuf>,
    pub waiting: bool,
    pub path: Option<PathBuf>,
    pub outputs: Vec<String>,
    pub notice: String,
    pub error: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Warning {
    pub units: String,
    pub below: bool,
    pub value: f64,
}

impl Warning {
    fn convert(&self, from: &Conversion, to: &Conversion) -> Option<Self> {
        if self.units != from.units {
            return None;
        }
        let (factor, offset) = from.transform_to(to)?;
        let value = self.value * factor + offset;
        value.is_finite().then(|| Self {
            units: to.units.clone(),
            below: self.below ^ (factor < 0.),
            value,
        })
    }
}

struct Trigger {
    index: usize,
    name: String,
    absolute: bool,
    threshold: Warning,
}

// The Data table and each dashboard gauge have independent reset controls.
// Observe every sample, even those that fall out of the bounded plot history.
#[derive(Default, Clone, Copy)]
struct Extrema {
    data: Option<[f64; 2]>,
    gauge: Option<[f64; 2]>,
}

impl Extrema {
    fn observe(&mut self, entry: &Entry, value: f64) {
        for (enabled, range) in [
            (entry.livedata, &mut self.data),
            (entry.dash, &mut self.gauge),
        ] {
            if enabled {
                let [lo, hi] = range.get_or_insert([value; 2]);
                *lo = lo.min(value);
                *hi = hi.max(value);
            }
        }
    }

    fn convert(&mut self, factor: f64, offset: f64) -> Result<(), String> {
        for range in [&mut self.data, &mut self.gauge].into_iter().flatten() {
            let [a, b] = range.map(|v| v * factor + offset);
            if !a.is_finite() || !b.is_finite() {
                return Err("Unit conversion out of range.".into());
            }
            *range = [a.min(b), a.max(b)];
        }
        Ok(())
    }
}

struct Session {
    session: usize,
    dir: PathBuf,
    log_dir: Option<PathBuf>,
    source: Source,
    ecu: String,
    channels: Vec<Channel>,
    extrema: Vec<Extrema>,
    // Definition indices in requested order, rebuilt only when selection changes.
    indices: Vec<usize>,
    entries: Vec<Entry>,
    mode: Mode,
    connected: bool,
    playing: bool,
    samples: VecDeque<Sample>,
    graph_origin: Option<f64>,
    traces: Vec<Option<VecDeque<PlotPoint>>>,
    index: usize,
    recorder: Option<Recorder>,
    capture: Option<Capture>,
    recording_error: Option<String>,
    trigger: Option<Trigger>,
    path: Option<PathBuf>,
    outputs: Vec<String>,
    recorded: usize,
    first_recorded: Option<f64>,
    elapsed_ms: f64,
    notice: String,
    error: String,
}

impl Session {
    fn new(dir: PathBuf, source: Source, ecu: String, channels: Vec<Channel>) -> Self {
        let indices: Vec<_> = channels
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                (matches!(source, Source::Csv { .. }) || c.problem(false).is_none()).then_some(i)
            })
            .collect();
        let entries = indices
            .iter()
            .map(|&i| Entry::selected(&channels[i]))
            .collect();
        let mut traces = vec![None; channels.len()];
        for &i in &indices {
            traces[i] = Some(VecDeque::new());
        }
        Self {
            session: 0,
            dir,
            log_dir: None,
            source,
            ecu,
            extrema: vec![Extrema::default(); channels.len()],
            channels,
            indices,
            entries,
            mode: Mode::Auto,
            connected: true,
            playing: false,
            samples: VecDeque::new(),
            graph_origin: None,
            traces,
            index: 0,
            recorder: None,
            capture: None,
            recording_error: None,
            trigger: None,
            path: None,
            outputs: Vec::new(),
            recorded: 0,
            first_recorded: None,
            elapsed_ms: 0.,
            notice: String::new(),
            error: String::new(),
        }
    }
    fn idle(dir: PathBuf) -> Self {
        let mut session = Self::new(dir, Source::Idle, String::new(), Vec::new());
        session.connected = false;
        session
    }
    fn demo(dir: PathBuf) -> Result<Self, String> {
        Ok(Self::new(dir, Source::Demo, "DEMO".into(), Source::demo()?))
    }
    fn memory(&self) -> bool {
        self.mode == Mode::Memory || self.fallback()
    }
    fn fallback(&self) -> bool {
        match &self.source {
            Source::Live(live) => live.fallback,
            Source::Script { script, .. } => script.fallback.is_some(),
            _ => false,
        }
    }
    fn total(&self) -> Option<usize> {
        if let Source::Csv { samples, .. } = &self.source {
            Some(samples.len())
        } else {
            None
        }
    }
    fn ended(&self) -> bool {
        self.total() == Some(self.index)
    }
    // Only resolve alternate units at display time. The polling loop and
    // recording keep their original units and cadence.
    fn editor_overlay(
        &self,
        readings: &BTreeMap<String, f64>,
    ) -> BTreeMap<String, BTreeMap<String, f64>> {
        let mut result = BTreeMap::new();
        for channel in &self.channels {
            let Some(&value) = readings.get(&channel.id) else {
                continue;
            };
            let base = &channel.conversions[0];
            let mut units = BTreeMap::from([(base.units.clone(), value)]);
            for other in &channel.conversions[1..] {
                if let Some((scale, offset)) = base.transform_to(other) {
                    let converted = value * scale + offset;
                    if converted.is_finite() {
                        units.entry(other.units.clone()).or_insert(converted);
                    }
                }
            }
            // A logger definition may expose only one of the common scales.
            let alternate = match base.units.trim().to_ascii_lowercase().as_str() {
                "°c" | "deg c" | "celsius" => Some(("°F", value * 1.8 + 32.)),
                "°f" | "deg f" | "fahrenheit" => Some(("°C", (value - 32.) / 1.8)),
                "g/s" => Some(("kg/hr", value * 3.6)),
                "kg/h" | "kg/hr" => Some(("g/s", value / 3.6)),
                "mph" => Some(("km/h", value * 1.609344)),
                "km/h" => Some(("mph", value / 1.609344)),
                _ => None,
            };
            if let Some((name, converted)) = alternate {
                units.entry(name.into()).or_insert(converted);
            }
            result.insert(channel.id.clone(), units);
        }
        result
    }

    fn view(&self, since: usize) -> View {
        // A sleeping logger may have missed more than one whole graph window.
        let start = self.index - self.samples.len();
        let skip = if since <= self.index {
            since.saturating_sub(start)
        } else {
            0
        };
        let csv = matches!(self.source, Source::Csv { .. });
        let rows = self
            .channels
            .iter()
            .zip(&self.extrema)
            .zip(&self.traces)
            .map(|((c, range), trace)| {
                let active = c.conversion();
                Row {
                    id: c.id.clone(),
                    name: c.name.clone(),
                    units: active.units.clone(),
                    discrete: c.discrete(),
                    options: c.conversions.iter().map(|v| v.units.clone()).collect(),
                    min: active.min,
                    max: active.max,
                    data_range: range.data,
                    gauge_range: range.gauge,
                    trace: trace.as_ref().and_then(|points| {
                        let dense = points.len() == self.samples.len()
                            && points.front().is_none_or(|p| p.0 == start);
                        (!dense).then(|| points.iter().copied().collect())
                    }),
                    decimals: active.decimals,
                    problem: if csv { None } else { c.problem(self.memory()) },
                }
            })
            .collect();
        let polling = if matches!(self.source, Source::Idle) {
            ""
        } else if csv {
            "Playback"
        } else if self.fallback() {
            "Compatible · batch fallback"
        } else if !self.memory() && self.indices.iter().any(|&i| self.channels[i].batch) {
            "Fast batch"
        } else {
            "Compatible"
        };
        let live = if let Source::Live(live) = &self.source {
            Some(live)
        } else {
            None
        };
        let stale = self.playing && self.index > 0 && live.is_some_and(|l| l.stale());
        View {
            session: self.session,
            source: self.source.name(),
            csv_warning: match &self.source {
                Source::Csv { warning, .. } => warning.clone(),
                _ => None,
            },
            rate_hz: live.filter(|_| self.playing).map(live::Live::rate),
            port: live.map(|l| l.config.port.clone()),
            connecting: live.is_some_and(|l| l.connecting),
            stale,
            ecu: self.ecu.clone(),
            connected: self.connected,
            playing: self.playing,
            ended: self.ended(),
            mode: self.mode,
            polling,
            rows,
            entries: self.entries.clone(),
            samples: self.samples.range(skip..).cloned().collect(),
            retained: self.samples.len(),
            graph_origin: self.graph_origin,
            overlay: match &self.source {
                Source::Live(live) if self.playing && self.connected && !stale => {
                    self.editor_overlay(&live.overlay)
                }
                Source::Script { script, .. }
                    if self.playing && self.connected && self.error.is_empty() =>
                {
                    self.editor_overlay(&script.overlay)
                }
                _ => Default::default(),
            },
            count: self.index,
            total: self.total(),
            recording: self.recorder.is_some(),
            capture: self.capture.as_ref().map(|capture| capture.status.clone()),
            capture_csv: None,
            recording_error: self.recording_error.clone(),
            armed: self.trigger.is_some(),
            trigger: self
                .trigger
                .as_ref()
                .map(|t| (self.channels[t.index].id.clone(), t.threshold.clone())),
            recorded: self.recorded,
            elapsed_ms: self.elapsed_ms,
            log_dir: self.log_dir.clone(),
            recording_path: self.recorder.as_ref().map(|file| file.path.clone()),
            waiting: self.recorder.as_ref().is_some_and(|file| file.waiting),
            path: self.path.clone(),
            outputs: self.outputs.clone(),
            notice: self.notice.clone(),
            error: self.error.clone(),
        }
    }

    fn configure(&mut self, entries: Vec<Entry>, from_profile: bool) -> Result<(), String> {
        // Data, Graph and Dash are independent of the fixed CSV columns and units.
        let same_poll = entries.len() == self.entries.len()
            && entries
                .iter()
                .zip(&self.entries)
                .all(|(a, b)| a.id == b.id && a.units == b.units);
        if self.recorder.is_some() && !same_poll {
            return Err("Stop recording before changing channels or units.".into());
        }
        if self.capture.is_some() && !same_poll {
            return Err("Finish the Dyno capture before changing channels or units.".into());
        }
        let mut selected = Vec::new();
        let mut extrema = vec![Extrema::default(); self.channels.len()];
        let mut seen = HashSet::new();
        let mut skipped = Vec::new();
        let mut changes = Vec::new();
        let mut limit = None;
        for mut entry in entries {
            if !seen.insert(entry.id.clone()) {
                continue;
            }
            let Some(i) = self.channels.iter().position(|c| c.id == entry.id) else {
                skipped.push(entry.id);
                continue;
            };
            let c = &self.channels[i];
            let choice = match c.conversions.iter().position(|v| v.units == entry.units) {
                Some(i) if !entry.units.is_empty() => i,
                // Python leaves the unit selector alone for absent or obsolete units.
                _ if from_profile || entry.units.is_empty() => c.choice,
                _ => return Err(format!("Unavailable units for {}", entry.id)),
            };
            let old = c.conversion();
            let next = &c.conversions[choice];
            if entry.livedata {
                extrema[i].data = self.extrema[i].data;
            }
            if entry.dash {
                extrema[i].gauge = self.extrema[i].gauge;
            }
            if next.formula == Formula::Unsupported {
                return Err(format!("Unsupported conversion for {}", entry.id));
            }
            if choice != c.choice
                && let Some(t) = &self.trigger
                && i == t.index
            {
                limit = Some(
                    t.threshold
                        .convert(old, next)
                        .ok_or_else(|| format!("Incompatible trigger units for {}", entry.id))?,
                );
            }
            if choice != c.choice && !self.samples.is_empty() {
                let (factor, offset) = old
                    .transform_to(next)
                    .ok_or_else(|| format!("Incompatible conversions for {}", entry.id))?;
                extrema[i].convert(factor, offset)?;
                if self
                    .samples
                    .iter()
                    .filter_map(|s| s.values.get(&entry.id))
                    .chain(self.traces[i].iter().flatten().map(|p| &p.2))
                    .any(|v| !(v * factor + offset).is_finite())
                {
                    return Err("Unit conversion out of range.".into());
                }
                changes.push((i, entry.id.clone(), factor, offset));
            }
            entry.units = next.units.clone();
            selected.push((entry, i, choice));
        }
        if let (Some(limit), Some(trigger)) = (limit, &mut self.trigger) {
            trigger.threshold = limit;
        }
        for (i, id, factor, offset) in changes {
            for v in self
                .samples
                .iter_mut()
                .filter_map(|s| s.values.get_mut(&id))
                .chain(self.traces[i].iter_mut().flatten().map(|p| &mut p.2))
            {
                *v = *v * factor + offset;
            }
        }
        self.entries.clear();
        self.indices.clear();
        self.extrema = extrema;
        let mut traces = vec![None; self.channels.len()];
        for (e, index, choice) in selected {
            self.channels[index].choice = choice;
            if e.graph {
                traces[index] = Some(self.traces[index].take().unwrap_or_default());
            }
            self.indices.push(index);
            self.entries.push(e);
        }
        self.traces = traces;
        if !self.entries.iter().any(|e| e.graph) {
            self.graph_origin = None;
        }
        if !same_poll {
            self.reset_poll();
        }
        if self.selected().is_empty() {
            self.playing = false;
        }
        self.notice = if skipped.is_empty() {
            String::new()
        } else {
            format!("Unavailable channels — {}", skipped.join(", "))
        };
        Ok(())
    }

    fn completed(&mut self, path: PathBuf) {
        let name = if path.parent() == Some(&self.dir) {
            path.file_name().unwrap()
        } else {
            path.as_os_str()
        };
        self.outputs.push(name.to_string_lossy().into_owned());
        self.path = Some(path);
    }

    fn replace(&mut self, mut session: Session) {
        session.session = self.session + 1;
        session.outputs = std::mem::take(&mut self.outputs);
        session.recording_error = self.recording_error.take();
        session.log_dir = self.log_dir.take();
        *self = session;
    }

    fn finish(&mut self) -> Result<(), String> {
        if let Some(mut file) = self.recorder.take() {
            if let Err(error) = file.flush() {
                self.recording_error = Some(format!(
                    "{error} · {} rows submitted. File incomplete.",
                    file.count
                ));
                return Err(error);
            }
            self.completed(file.path);
            self.notice = format!("Saved {} samples", file.count);
        }
        Ok(())
    }

    fn stop(&mut self) -> Result<(), String> {
        self.trigger = None;
        if self.indices.is_empty() {
            self.playing = false;
        }
        self.finish()
    }
    fn disconnect(&mut self) -> Result<(), String> {
        if let Some(capture) = &mut self.capture {
            capture.finish("Disconnected");
        }
        if let Source::Live(live) = &mut self.source {
            live.connecting = false;
            live.overlay.clear();
        }
        self.connected = false;
        self.playing = false;
        self.stop()
    }

    fn selected(&self) -> Vec<&Channel> {
        Self::polled(
            &self.channels,
            &self.indices,
            matches!(self.source, Source::Csv { .. }),
            self.memory(),
            self.trigger.as_ref(),
        )
    }

    fn available<'a>(
        channels: &'a [Channel],
        indices: &[usize],
        csv: bool,
        memory: bool,
    ) -> Vec<&'a Channel> {
        indices
            .iter()
            .map(|&i| &channels[i])
            .filter(|c| csv || c.problem(memory).is_none())
            .collect()
    }

    fn polled<'a>(
        channels: &'a [Channel],
        indices: &[usize],
        csv: bool,
        memory: bool,
        trigger: Option<&Trigger>,
    ) -> Vec<&'a Channel> {
        let mut poll = Self::available(channels, indices, csv, memory);
        if let Some(t) = trigger
            && !indices.contains(&t.index)
            && (csv || channels[t.index].problem(memory).is_none())
        {
            poll.push(&channels[t.index]);
        }
        poll
    }

    fn reset_recording_status(&mut self) {
        self.notice.clear();
        self.recording_error = None;
        self.recorded = 0;
        self.first_recorded = None;
        self.elapsed_ms = 0.;
    }

    fn start(&mut self, name: &str, absolute: bool) -> Result<(), String> {
        // The Qt recorder freezes the checked channels in definition order at start.
        let mut order = self.indices.clone();
        order.sort_unstable();
        let columns = Self::available(
            &self.channels,
            &order,
            matches!(self.source, Source::Csv { .. }),
            self.memory(),
        );
        let dir = self.log_dir.as_deref().unwrap_or(&self.dir);
        let prefix = match &self.source {
            Source::Demo => "demo",
            Source::Script { .. } => "replay",
            Source::Live(live) if live.config.simulation.is_some() => "simulation",
            _ => "",
        };
        let file_name = match (prefix, name) {
            ("", _) => name.to_owned(),
            (_, "") => prefix.to_owned(),
            _ => format!("{prefix}_{name}"),
        };
        let file = Recorder::start(dir, &columns, absolute, &file_name)
            .map_err(|e| format!("Could not start recording in {} — {e}", dir.display()))
            .inspect_err(|error| self.recording_error = Some(error.clone()))?;
        self.reset_recording_status();
        self.path = Some(file.path.clone());
        self.recorder = Some(file);
        Ok(())
    }

    fn step(&mut self) -> Result<(), String> {
        if !self.connected || self.ended() {
            return Err("Reconnect to start a new replay.".into());
        }
        let memory = self.memory();
        let csv = matches!(self.source, Source::Csv { .. });
        let selected = Self::polled(
            &self.channels,
            &self.indices,
            csv,
            memory,
            self.trigger.as_ref(),
        );
        if selected.is_empty() {
            return Err("Select at least one available logger channel.".into());
        }
        let sample = self.source.poll(&selected, memory, self.index)?;
        self.accept(sample)
    }

    fn record_sample(&mut self, sample: &mut Sample) -> Result<(), String> {
        if let Some(trigger) = &self.trigger {
            let id = &self.channels[trigger.index].id;
            let value = if self.indices.contains(&trigger.index) {
                sample.values.get(id).copied()
            } else {
                sample.values.remove(id)
            };
            if let Some(v) = value {
                let active = if trigger.threshold.below {
                    v <= trigger.threshold.value
                } else {
                    v >= trigger.threshold.value
                };
                if active && self.recorder.is_none() && !self.indices.is_empty() {
                    self.start(&trigger.name.clone(), trigger.absolute)?;
                } else if !active {
                    self.finish()?
                }
            }
        }
        if let Some(file) = &mut self.recorder {
            file.write(sample)?;
            self.recorded = file.count;
            self.elapsed_ms =
                sample.timestamp_ms - *self.first_recorded.get_or_insert(sample.timestamp_ms);
        }
        Ok(())
    }

    fn start_capture(&mut self, mode: CaptureMode) -> Result<(), String> {
        if self.capture.is_some() || !self.connected || self.ended() {
            return Err("Finish any current capture and connect or restart playback.".into());
        }
        let channels = Self::available(
            &self.channels,
            &self.indices,
            matches!(self.source, Source::Csv { .. }),
            self.memory(),
        );
        // Live and scripted decoders preserve the definition's original values in
        // the overlay. A recording trigger alone must not qualify a channel.
        let unit = |id: &str| {
            channels
                .iter()
                .find(|c| c.id == id)
                .map(|c| c.conversions[0].units.as_str())
        };
        let speed_unit = match mode {
            CaptureMode::Power { .. } => {
                let (Some(rpm), Some(throttle)) = (unit("P8"), unit("P13")) else {
                    return Err(
                        "Select Engine Speed (P8) and Throttle (P13) under Channels.".into(),
                    );
                };
                dyno::validate_power_units(rpm, throttle)?;
                ""
            }
            CaptureMode::Et { .. } => {
                unit("P9").ok_or("Select Vehicle Speed (P9) under Channels.")?
            }
        };
        self.capture = Some(Capture::new(mode, speed_unit)?);
        Ok(())
    }

    fn accept(&mut self, mut sample: Sample) -> Result<(), String> {
        if let Err(error) = self.record_sample(&mut sample) {
            if let Some(file) = self.recorder.take() {
                self.recording_error = Some(format!(
                    "{error} · {} rows submitted. File incomplete.",
                    file.count
                ));
            }
            self.trigger = None;
        }
        if let Some(capture) = &mut self.capture {
            let values = match &self.source {
                Source::Live(live) => &live.overlay,
                Source::Script { script, .. } => &script.overlay,
                _ => &sample.values,
            };
            capture.accept(sample.timestamp_ms, values);
        }
        self.graph_origin.get_or_insert(sample.timestamp_ms);
        for (entry, &i) in self.entries.iter().zip(&self.indices) {
            if let Some(&v) = sample.values.get(&entry.id) {
                self.extrema[i].observe(entry, v);
                if let Some(points) = &mut self.traces[i] {
                    if points.len() == HISTORY {
                        points.pop_front();
                    }
                    points.push_back((self.index, sample.timestamp_ms, v));
                }
            }
        }
        self.index += 1;
        if self.samples.len() == HISTORY {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
        if self.ended() {
            if let Some(capture) = &mut self.capture {
                capture.finish("End of file");
            }
            self.playing = false;
            // Finish preserves write errors independently of acquisition and status notices.
            let _ = self.stop();
        }
        Ok(())
    }

    fn tick(&mut self) {
        if let Err(error) = self.step() {
            self.error = error;
            if let Err(e) = self.disconnect() {
                self.error
                    .push_str(&format!(" · Could not finish recording — {e}"))
            }
        }
    }

    fn delay(&self, speed: f64) -> Duration {
        let ms = match &self.source {
            Source::Csv { samples, .. } if self.index > 0 && !self.ended() => {
                samples[self.index].timestamp_ms - samples[self.index - 1].timestamp_ms
            }
            _ => 100.,
        };
        Duration::from_secs_f64((ms / speed / 1000.).clamp(0., 86400.))
    }

    fn reset_poll(&mut self) {
        match &mut self.source {
            Source::Script { script, .. } => script.reset(),
            Source::Live(live) => live.reset(),
            _ => (),
        }
    }

    fn update(&mut self, action: Action) -> Result<Option<String>, String> {
        if self.capture.is_some()
            && matches!(
                action,
                Action::Poll { .. }
                    | Action::OpenProfile { .. }
                    | Action::CloseSource
                    | Action::LoadCsv { .. }
                    | Action::Demo
                    | Action::LoadScript { .. }
                    | Action::Connect
                    | Action::OpenLive { .. }
            )
        {
            return Err("Finish the Dyno capture before changing the source or polling.".into());
        }
        if self.recorder.is_some()
            && matches!(action, Action::Poll { .. } | Action::OpenProfile { .. })
        {
            return Err("Stop recording before changing channels or units.".into());
        }
        if matches!(
            action,
            Action::LoadCsv { .. }
                | Action::Demo
                | Action::LoadScript { .. }
                | Action::Connect
                | Action::OpenLive { .. }
        ) && (self.playing || self.trigger.is_some() || self.recorder.is_some())
        {
            return Err("Stop recording and pause playback first.".into());
        }
        match action {
            Action::Status | Action::Refresh { .. } => (),
            Action::OpenLive {
                port,
                xml,
                simulation,
            } => {
                let live = live::Live::new(port, xml, simulation)?;
                self.replace(Self::new(
                    self.dir.clone(),
                    Source::Live(live),
                    String::new(),
                    Vec::new(),
                ));
                self.connected = false;
            }
            Action::Step => {
                if matches!(self.source, Source::Live(_)) {
                    return Err("Step is available for replay only.".into());
                }
                if self.playing {
                    return Err("Pause playback to step.".into());
                }
                if self.selected().is_empty() || self.ended() || !self.connected {
                    return Err(
                        "Check the replay source and select at least one available channel.".into(),
                    );
                }
                self.tick()
            }
            Action::Play { speed } => {
                if !(0.1..=16.).contains(&speed)
                    || !self.connected
                    || self.ended()
                    || self.selected().is_empty()
                {
                    return Err("Check the replay source, speed and channel selection.".into());
                }
                if let Source::Script { script, .. } = &mut self.source {
                    script.overlay.clear();
                }
                self.playing = true;
            }
            Action::Pause => self.playing = false,
            Action::Disconnect => self.disconnect()?,
            Action::CloseSource => {
                if matches!(self.source, Source::Live(_)) {
                    return Err("Use Disconnect to end a live connection.".into());
                }
                // Flush before replacing the session. Any failure stays in recording_error.
                let _ = self.stop();
                self.replace(Self::idle(self.dir.clone()));
            }
            Action::ResetMinMax { gauge } => {
                if let Some(id) = gauge {
                    if let Some(i) = self.channels.iter().position(|c| c.id == id) {
                        self.extrema[i].gauge = None;
                    }
                } else {
                    for range in &mut self.extrema {
                        range.data = None;
                    }
                }
            }
            Action::Connect => {
                if matches!(self.source, Source::Idle) {
                    return Err("Choose a logger source first.".into());
                }
                if let Source::Script { json, script } = &mut self.source {
                    *script = Script::parse(json)?.0
                }
                if let Source::Live(live) = &mut self.source {
                    live.connecting = true;
                    live.reset();
                    self.connected = false;
                } else {
                    self.connected = true;
                }
                self.session += 1;
                self.index = 0;
                self.samples.clear();
                self.graph_origin = None;
                for points in self.traces.iter_mut().flatten() {
                    points.clear();
                }
                self.extrema.fill(Extrema::default());
                self.error.clear();
            }
            Action::LoadCsv { csv } => {
                let (source, channels) = Source::csv(&csv)?;
                self.replace(Self::new(self.dir.clone(), source, String::new(), channels))
            }
            Action::LoadScript { xml, json } => {
                let (script, ecu) = Script::parse(&json)?;
                let channels = definition::resolve(&xml, &ecu)?;
                self.replace(Self::new(
                    self.dir.clone(),
                    Source::Script { script, json },
                    ecu,
                    channels,
                ))
            }
            Action::Demo => self.replace(Self::demo(self.dir.clone())?),
            Action::Select { entries } => self.configure(entries, false)?,
            Action::OpenProfile { xml } => {
                let (entries, directory) = profile::parse(&xml)?;
                self.configure(entries, true)?;
                if directory.is_some() {
                    self.log_dir = directory;
                }
            }
            Action::SaveProfile => {
                self.completed(profile::save(
                    &self.dir,
                    &self.entries,
                    &self.channels,
                    &self.indices,
                    self.log_dir.as_deref(),
                )?);
                self.notice = "Saved profile".into();
            }
            Action::SavePlot { svg } => {
                self.completed(profile::save_plot(&self.dir, &svg)?);
                self.notice = "Saved graph".into();
            }
            Action::SavePlotData { data } => {
                self.completed(profile::save_plot_data(&self.dir, &data)?);
                self.notice = "Saved graph".into();
            }
            Action::Poll { mode } => {
                self.mode = mode;
                self.reset_poll();
                if self.selected().is_empty() {
                    self.playing = false;
                }
            }
            Action::Record {
                name,
                absolute,
                trigger,
                threshold,
                below,
            } => {
                if self.recorder.is_some()
                    || self.trigger.is_some()
                    || !self.connected
                    || self.ended()
                {
                    return Err("Check the replay and recording status.".into());
                }
                if let Some(id) = trigger {
                    let Some(index) = self
                        .channels
                        .iter()
                        .position(|c| {
                            c.id == id
                                && (matches!(self.source, Source::Csv { .. })
                                    || c.problem(self.memory()).is_none())
                        })
                        .filter(|_| threshold.is_finite())
                    else {
                        return Err("Select a trigger channel and enter a valid threshold.".into());
                    };
                    self.reset_recording_status();
                    self.trigger = Some(Trigger {
                        index,
                        name,
                        absolute,
                        threshold: Warning {
                            units: self.channels[index].conversion().units.clone(),
                            below,
                            value: threshold,
                        },
                    });
                } else {
                    self.start(&name, absolute)?
                }
            }
            Action::Stop => {
                let _ = self.stop();
            }
            Action::StartDyno { profile, settings } => {
                dyno::validate_pull(&profile, &settings)?;
                self.start_capture(CaptureMode::Power {
                    tps_min: settings.tps_min,
                })?;
            }
            Action::StartEt { kmh } => self.start_capture(CaptureMode::Et { kmh })?,
            Action::StopCapture => {
                if let Some(capture) = &mut self.capture {
                    capture.finish("Stopped manually");
                }
            }
            Action::CancelCapture => self.capture = None,
            Action::TakeCapture => {
                let capture = self
                    .capture
                    .take_if(|c| c.status.finished.is_some())
                    .ok_or("No completed capture.")?;
                return Ok(Some(capture.into_csv()));
            }
            Action::AcknowledgeRecordingError => self.recording_error = None,
        }
        Ok(None)
    }
}

pub struct Replay {
    state: Arc<Mutex<Session>>,
    worker: Option<(mpsc::Sender<()>, thread::JoinHandle<()>)>,
    live_cancel: Option<Cancellation>,
}

impl Replay {
    pub fn recording(&self) -> Result<bool, String> {
        let state = self.state.lock().map_err(|_| "Logger unavailable.")?;
        // The editor asks before exiting with a file or a pending in-memory run.
        Ok(state.recorder.is_some() || state.capture.is_some())
    }

    /// Snapshot the same bounded history as AFR and correction review. Use the
    /// Dyno reader's channel IDs, preserving empty cells and timestamps.
    pub fn dyno_input(&self) -> Result<(String, usize), String> {
        let state = self.state.lock().map_err(|_| "Logger unavailable.")?;
        if !state.connected || state.samples.is_empty() {
            return Err("Wait for logger samples or load a saved log.".into());
        }
        let mut csv = String::from("Time (msec)");
        for id in ["P8", "P9", "P13"] {
            let units = state
                .channels
                .iter()
                .find(|c| c.id == id)
                .map_or("", |c| c.conversion().units.as_str());
            csv.push_str(&format!(
                ",\"{id} ({}) [{id}]\"",
                units.replace('"', "\"\"")
            ));
        }
        csv.push('\n');
        for row in &state.samples {
            csv.push_str(&row.timestamp_ms.to_string());
            for id in ["P8", "P9", "P13"] {
                csv.push(',');
                if let Some(value) = row.values.get(id) {
                    csv.push_str(&value.to_string());
                }
            }
            csv.push('\n');
        }
        Ok((csv, state.samples.len()))
    }

    pub fn set_log_directory(&self, directory: Option<PathBuf>) -> Result<(), String> {
        let mut state = self.state.lock().map_err(|_| "Replay state unavailable.")?;
        state.log_dir = directory;
        Ok(())
    }

    pub fn completed_output(&self, name: &str) -> bool {
        self.state
            .lock()
            .is_ok_and(|state| state.outputs.iter().any(|output| output == name))
    }

    pub fn save_dyno_run(&self, run: &crate::dyno::Run) -> Result<String, String> {
        let dir = self
            .state
            .lock()
            .map_err(|_| "Logger unavailable.")?
            .dir
            .clone();
        let file = run.save(&dir)?;
        self.state
            .lock()
            .map_err(|_| "Logger unavailable.")?
            .completed(dir.join(&file));
        Ok(file)
    }

    /// Persist thresholds in the definition's first unit, as in the Qt dashboard.
    pub fn stored_warning(&self, id: &str, warning: Warning) -> Result<Warning, String> {
        let state = self.state.lock().map_err(|_| "Replay state unavailable.")?;
        state
            .channels
            .iter()
            .find(|c| c.id == id)
            .and_then(|c| warning.convert(c.conversion(), &c.conversions[0]))
            .ok_or_else(|| format!("Cannot convert the warning for {id} to its default units."))
    }

    pub fn display_threshold(&self, id: &str, warning: Warning) -> Result<Warning, String> {
        let state = self.state.lock().map_err(|_| "Replay state unavailable.")?;
        let channel = state
            .channels
            .iter()
            .find(|c| c.id == id)
            .ok_or("Select a trigger channel.")?;
        channel
            .conversions
            .iter()
            .find(|c| c.units == warning.units)
            .and_then(|unit| warning.convert(unit, channel.conversion()))
            .ok_or_else(|| format!("Check the trigger for {id} after changing units."))
    }

    pub fn display_warnings(
        &self,
        stored: &BTreeMap<String, Warning>,
    ) -> Result<BTreeMap<String, Warning>, String> {
        let state = self.state.lock().map_err(|_| "Replay state unavailable.")?;
        Ok(state
            .channels
            .iter()
            .filter_map(|c| {
                let warning = stored
                    .get(&c.id)?
                    .convert(&c.conversions[0], c.conversion())?;
                Some((c.id.clone(), warning))
            })
            .collect())
    }

    pub fn idle(dir: PathBuf) -> Self {
        Self::new(Session::idle(dir))
    }
    pub fn demo(dir: PathBuf) -> Result<Self, String> {
        Ok(Self::new(Session::demo(dir)?))
    }
    fn new(session: Session) -> Self {
        Self {
            state: Arc::new(Mutex::new(session)),
            worker: None,
            live_cancel: None,
        }
    }
    fn join(&mut self) -> Result<(), String> {
        if let Some(token) = self.live_cancel.take() {
            token.cancel();
        }
        if let Some((stop, thread)) = self.worker.take() {
            let _ = stop.send(());
            thread.join().map_err(|_| "Replay worker failed.")?;
        }
        Ok(())
    }
    pub fn disconnect(&mut self) -> Result<(), String> {
        self.join()?;
        let mut state = self.state.lock().map_err(|_| "Replay state unavailable.")?;
        state.disconnect()?;
        // The editor keeps this session alive when the Logger window closes.
        if matches!(state.source, Source::Demo) && state.capture.is_none() {
            let idle = Session::idle(state.dir.clone());
            state.replace(idle);
        }
        Ok(())
    }
    pub fn update(&mut self, action: Action) -> Result<View, String> {
        if self.live_cancel.is_some() {
            return self.update_live(action);
        }
        let speed = if let Action::Play { speed } = action {
            Some(speed)
        } else {
            None
        };
        if matches!(
            action,
            Action::Pause | Action::Disconnect | Action::Play { .. }
        ) {
            self.join()?
        }
        let shared = self.state.clone();
        let mut state = shared.lock().map_err(|_| "Replay state unavailable.")?;
        let since = match action {
            Action::Refresh { since } => since,
            _ => 0,
        };
        let closing = matches!(action, Action::CloseSource);
        let capture_csv = state.update(action)?;
        if let Source::Live(live) = &state.source
            && live.connecting
            && let Err(error) = self.start_live(live.config.clone())
        {
            state.disconnect()?;
            state.error = error;
        }
        if let Some(speed) = speed {
            let shared = self.state.clone();
            let (tx, rx) = mpsc::channel();
            let handle = thread::Builder::new()
                .name("offline-logger".into())
                .spawn(move || {
                    // Relative sleeps accumulate Windows timer granularity and
                    // decode time. Keep pacing anchored to the replay timeline.
                    let mut deadline = Instant::now();
                    loop {
                        let delay = {
                            let Ok(mut session) = shared.lock() else {
                                break;
                            };
                            if !session.playing {
                                break;
                            }
                            session.tick();
                            if !session.playing {
                                break;
                            }
                            session.delay(speed)
                        };
                        deadline += delay;
                        if rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                            != Err(mpsc::RecvTimeoutError::Timeout)
                        {
                            break;
                        }
                    }
                })
                .map_err(|e| {
                    state.playing = false;
                    e.to_string()
                })?;
            self.worker = Some((tx, handle));
        }
        let mut view = state.view(since);
        view.capture_csv = capture_csv;
        if closing {
            // Validate the transition before stopping a worker that may still be capturing.
            drop(state);
            self.join()?;
        }
        Ok(view)
    }
}

impl Drop for Replay {
    fn drop(&mut self) {
        let _ = self.disconnect();
    }
}

#[test]
fn close_source_keeps_a_final_flush_error_in_the_idle_view() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = Session::demo(dir.path().into()).unwrap();
    session.start("", false).unwrap();
    session.recorder.as_mut().unwrap().fail_flush();
    session.step().unwrap();
    session.update(Action::CloseSource).unwrap();
    let view = session.view(0);
    assert_eq!(view.source, "No source");
    assert!(view.recording_error.unwrap().contains("Could not finish"));
    assert!(view.outputs.is_empty());
}

#[test]
fn failed_final_flush_stays_visible_until_acknowledged() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = Session::demo(dir.path().to_owned()).unwrap();
    session.start("failed", false).unwrap();
    session.recorder.as_mut().unwrap().fail_flush();
    session.step().unwrap();
    session.update(Action::Stop).unwrap();
    session.update(Action::SaveProfile).unwrap();
    let view = session.view(0);
    assert!(!view.recording && !view.armed);
    assert!(view.recording_error.unwrap().contains("Could not finish"));
    assert!(!view.outputs.iter().any(|name| name.ends_with(".csv")));
    session.update(Action::AcknowledgeRecordingError).unwrap();
    assert!(session.view(0).recording_error.is_none());
}
