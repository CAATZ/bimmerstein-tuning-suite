//! The worker creates, uses and closes the adapter on its own thread. It never
//! holds the session mutex during a device call, retry, wait or XML parse.
use super::*;
use crate::{
    logger::transport::{Poller, Responses},
    transport::{Port, SerialParams, Transport},
};

#[cfg(test)]
mod tests;

pub(crate) struct Config {
    pub port: String,
    pub simulation: Option<String>,
    xml: String,
}

impl Config {
    fn open(&self) -> Result<Transport, String> {
        if let Some(json) = &self.simulation {
            return Transport::from_device(Responses::parse(json)?, SerialParams::DS2, false)
                .map_err(|e| e.to_string());
        }
        #[cfg(windows)]
        return Transport::open(&self.port, SerialParams::DS2, true).map_err(|e| e.to_string());
        #[cfg(not(windows))]
        Err("The COM and D2XX adapters require Windows.".into())
    }
}

pub(crate) struct Live {
    pub config: Arc<Config>,
    pub connecting: bool,
    pub fallback: bool,
    pub overlay: BTreeMap<String, f64>,
    generation: usize,
    recent: VecDeque<Instant>,
}

impl Live {
    pub(super) fn new(
        port: String,
        xml: String,
        simulation: Option<String>,
    ) -> Result<Self, String> {
        if simulation.is_some() {
            if port != "SIM" {
                return Err("Choose the simulation port for a scripted adapter.".into());
            }
        } else {
            port.parse::<Port>()?;
        }
        Ok(Self {
            config: Arc::new(Config {
                port,
                xml,
                simulation,
            }),
            connecting: true,
            fallback: false,
            overlay: BTreeMap::new(),
            generation: 0,
            recent: VecDeque::new(),
        })
    }
    pub(super) fn stale(&self) -> bool {
        self.recent
            .back()
            .is_none_or(|t| t.elapsed() > Duration::from_secs(2))
    }
    pub(super) fn rate(&self) -> f64 {
        let now = Instant::now();
        let start = self
            .recent
            .partition_point(|t| now.duration_since(*t) > Duration::from_secs(3));
        let count = self.recent.len() - start;
        if count < 2 {
            return 0.;
        }
        count as f64
            / now
                .duration_since(self.recent[start])
                .as_secs_f64()
                .max(1e-9)
    }
    fn observe(&mut self) {
        let now = Instant::now();
        while self.recent.len() >= 4096
            || self
                .recent
                .front()
                .is_some_and(|t| now.duration_since(*t) > Duration::from_secs(3))
        {
            self.recent.pop_front();
        }
        self.recent.push_back(now);
    }
    pub(super) fn reset(&mut self) {
        self.generation += 1;
        self.fallback = false;
        self.overlay.clear();
        self.recent.clear();
    }
}

impl Replay {
    pub(super) fn update_live(&mut self, action: Action) -> Result<View, String> {
        let mut state = self.state.lock().map_err(|_| "Logger unavailable.")?;
        let since = match action {
            Action::Refresh { since } => since,
            _ => 0,
        };
        match action {
            Action::Disconnect => {
                drop(state);
                self.disconnect()?;
                return self.update(Action::Status);
            }
            Action::Connect
            | Action::OpenLive { .. }
            | Action::Demo
            | Action::LoadCsv { .. }
            | Action::LoadScript { .. } => {
                // Reject a bad replacement before losing a paused connection.
                state.update(action)?;
                if let Some(cancel) = &self.live_cancel {
                    cancel.cancel();
                }
                drop(state);
                self.join()?;
                return self.update(Action::Status);
            }
            _ => (),
        }
        let was_armed = state.trigger.is_some();
        let resume = matches!(action, Action::Play { .. });
        let capture_csv = state.update(action)?;
        let changed = was_armed != state.trigger.is_some();
        if let Source::Live(live) = &mut state.source
            && (changed || resume)
        {
            live.reset();
        }
        let mut view = state.view(since);
        view.capture_csv = capture_csv;
        Ok(view)
    }

    pub(super) fn start_live(&mut self, config: Arc<Config>) -> Result<(), String> {
        self.spawn_live(config, Config::open)
    }

    fn spawn_live(
        &mut self,
        config: Arc<Config>,
        open: impl FnOnce(&Config) -> Result<Transport, String> + Send + 'static,
    ) -> Result<(), String> {
        let shared = self.state.clone();
        let token = Cancellation::default();
        let cancel = token.clone();
        let (tx, rx) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("ds2-logger".into())
            .spawn(move || {
                let result = acquire(&shared, &config, open, &cancel, &rx);
                if let Err(error) = result
                    && let Ok(mut state) = shared.lock()
                    && cancel.check().is_ok()
                {
                    state.error = format!("{} · {error}", config.port);
                    if let Err(e) = state.disconnect() {
                        state
                            .error
                            .push_str(&format!(" · Could not finish recording — {e}"));
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        self.worker = Some((tx, worker));
        self.live_cancel = Some(token);
        Ok(())
    }
}

fn acquire(
    shared: &Mutex<Session>,
    config: &Config,
    open: impl FnOnce(&Config) -> Result<Transport, String>,
    cancel: &Cancellation,
    stop: &mpsc::Receiver<()>,
) -> Result<(), String> {
    // The reference ships DS2 only. Check that protocol before touching a port.
    let (mut poller, ecu, channels) = definition::with_ds2(&config.xml, |protocol| {
        cancel.check().map_err(|e| e.to_string())?;
        let mut transport = open(config)?;
        transport.set_cancellation(cancel.clone());
        let (mut poller, ecu) = Poller::start(transport)?;
        let (address, channels) = definition::resolve_module(protocol, &ecu)?;
        poller.address = address;
        Ok((poller, ecu, channels))
    })?;
    let lock = || shared.lock().map_err(|_| "Logger unavailable.");
    {
        let mut state = lock()?;
        if cancel.check().is_err() {
            return Ok(());
        }
        let Source::Live(live) = &mut state.source else {
            return Ok(());
        };
        live.connecting = false;
        // Only keep a previous profile if the identifier still matches.
        if state.ecu != ecu {
            let old = std::mem::replace(&mut state.source, Source::Demo);
            let dir = state.dir.clone();
            state.replace(Session::new(dir, old, ecu, channels));
        }
        if state.channels.iter().all(|c| c.problem(false).is_some()) {
            return Err(format!("No available channels for ECU {}.", state.ecu));
        }
        state.connected = true;
        state.playing = !state.selected().is_empty();
    }
    let origin = Instant::now();
    let simulated = config.simulation.is_some();
    let mut generation = None;
    let mut channels = Vec::new();
    loop {
        let state = lock()?;
        if cancel.check().is_err() {
            return Ok(());
        }
        let Source::Live(live) = &state.source else {
            return Ok(());
        };
        if !state.playing {
            drop(state);
            if stop.recv_timeout(Duration::from_millis(50)).is_ok() {
                return Ok(());
            }
            continue;
        }
        let memory = state.memory();
        if generation != Some(live.generation) {
            generation = Some(live.generation);
            poller.reset();
            channels = Session::polled(
                &state.channels,
                &state.indices,
                false,
                memory,
                state.trigger.as_ref(),
            )
            .into_iter()
            .cloned()
            .collect();
        }
        let index = state.index;
        drop(state);
        let selected = channels.iter().collect::<Vec<_>>();
        let result = poller.poll(&selected, memory, 0.);
        let mut state = lock()?;
        if cancel.check().is_err() {
            return Ok(());
        }
        if !state.playing {
            continue;
        }
        let Source::Live(live) = &mut state.source else {
            return Ok(());
        };
        if generation != Some(live.generation) {
            continue;
        }
        let mut sample = result?;
        sample.timestamp_ms = if simulated {
            index as f64 * 100.
        } else {
            origin.elapsed().as_secs_f64() * 1000.
        };
        live.fallback = poller.fallback.is_some();
        if sample.values.is_empty() {
            return Err(poller
                .fallback
                .unwrap_or_else(|| "No readable DS2 channels.".into()));
        }
        live.observe();
        live.overlay = std::mem::take(&mut poller.overlay);
        let armed = state.trigger.is_some();
        state.accept(sample)?;
        if armed && state.trigger.is_none() {
            state.reset_poll();
        }
        drop(state);
        if simulated && stop.recv_timeout(Duration::from_millis(100)).is_ok() {
            return Ok(());
        }
    }
}
