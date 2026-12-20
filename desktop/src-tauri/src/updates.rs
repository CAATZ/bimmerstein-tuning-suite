//! Signed Windows updates for the Rust editor. The renderer can request
//! operations and read progress but cannot supply a URL, key, path or arguments.
mod feed;
#[cfg(windows)]
mod native;
#[cfg(test)]
mod tests;

use base64::prelude::*;
use feed::*;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
};
use tauri::State;

#[cfg(not(windows))]
mod native {
    use super::*;
    pub const PLATFORM: &str = "unsupported";
    pub fn installed() -> Option<PathBuf> {
        None
    }
    pub fn verify(_: &[u8], _: &[u8], _: &[u8]) -> bool {
        false
    }
    pub fn get(_: &str, _: &AtomicBool) -> Result<Box<dyn Read>, String> {
        Err("Windows only.".into())
    }
    pub fn open(_: &std::ffi::OsStr) -> Result<(), String> {
        Err("Windows only.".into())
    }
}

#[derive(Clone)]
enum Source {
    Public,
    Fixture(PathBuf),
    Disabled,
}

#[derive(Clone)]
struct Build {
    platform: &'static str,
    current: &'static str,
    installed: bool,
    cache: PathBuf,
    keys: Vec<Vec<u8>>,
    source: Source,
}

impl Build {
    fn local(config: &Path) -> Self {
        let pilot = std::env::var_os("BIMMERSTEIN_PILOT_CONFIG").is_some();
        let fixture = option_env!("BIMMERSTEIN_UPDATE_FIXTURE_KEY");
        let mut build = Self {
            platform: native::PLATFORM,
            current: env!("CARGO_PKG_VERSION"),
            installed: native::installed().is_some(),
            cache: config.join("updates"),
            keys: vec![],
            source: Source::Disabled,
        };
        if !cfg!(all(
            windows,
            any(target_arch = "x86", target_arch = "x86_64")
        )) {
            return build;
        }
        if let Some(test_key) = fixture {
            // A fixture build is incapable of contacting the live feed or
            // running Setup, even if later copied into an install directory.
            build.installed = false;
            if pilot
                && let Some(dir) = std::env::var_os("BIMMERSTEIN_UPDATE_FIXTURE_DIR")
                && Path::new(&dir).is_absolute()
            {
                // Exercise the installed UI in debug rehearsals only. Neither
                // prepare_launch nor launch_pending can run a fixture installer.
                build.installed = cfg!(debug_assertions)
                    && std::env::var_os("BIMMERSTEIN_UPDATE_FIXTURE_SETUP").is_some();
                build.source = Source::Fixture(dir.into());
                build.keys = parse_keys(test_key);
            }
        } else if !pilot && let Some(pins) = option_env!("BIMMERSTEIN_UPDATE_KEYS") {
            build.keys = parse_keys(pins);
            build.source = Source::Public;
        }
        build
    }

    fn open(
        &self,
        package: Option<&Package>,
        cancel: &AtomicBool,
    ) -> Result<Box<dyn Read>, String> {
        checkpoint(cancel)?;
        match &self.source {
            Source::Disabled => Err("Automatic updates are unavailable in this build.".into()),
            Source::Public => match package {
                None => native::get(FEED, cancel),
                Some(item) => native::get(
                    &format!("{RELEASES}/download/v{}/{}", item.version, item.filename),
                    cancel,
                ),
            },
            Source::Fixture(dir) => {
                let name = package.map_or("windows.json", |p| p.filename.as_str());
                Ok(Box::new(
                    File::open(dir.join(name)).map_err(|e| e.to_string())?,
                ))
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Phase {
    Disabled,
    Idle,
    Checking,
    Current,
    Available,
    Downloading,
    Verifying,
    Ready,
    Cancelled,
    Error,
}

#[derive(Serialize)]
pub struct Status {
    phase: Phase,
    current: &'static str,
    platform: &'static str,
    installed: bool,
    version: Option<String>,
    notes: String,
    filename: Option<String>,
    size: u64,
    received: u64,
    error: Option<String>,
}

struct Progress {
    phase: Phase,
    package: Option<Package>,
    error: Option<String>,
    received: u64,
    armed: bool,
    #[cfg(windows)]
    running: Option<std::os::windows::io::OwnedHandle>,
}

#[derive(Clone)]
pub struct Service {
    build: Arc<Build>,
    progress: Arc<Mutex<Progress>>,
    cancel: Arc<AtomicBool>,
}

fn checkpoint(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Acquire) {
        Err("Update cancelled.".into())
    } else {
        Ok(())
    }
}

fn verify_file(path: &Path, asset: &Asset, cancel: &AtomicBool) -> io::Result<File> {
    if !fs::symlink_metadata(path)?.file_type().is_file() {
        return Err(io::Error::other("Expected an update file."));
    }
    let mut options = File::options();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Deny writers and deletion while hashing and starting the verified file.
        options.share_mode(1); // FILE_SHARE_READ
    }
    let mut file = options.open(path)?;
    let invalid = || io::Error::other("Package verification failed. Download the update again.");
    if file.metadata()?.len() != asset.size {
        return Err(invalid());
    }
    let mut hasher = Sha256::new();
    let mut buf = vec![0; 128 * 1024];
    loop {
        checkpoint(cancel).map_err(io::Error::other)?;
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let hash = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    if hash != asset.sha256 {
        return Err(invalid());
    }
    Ok(file)
}

impl Service {
    pub fn new(config: &Path) -> Self {
        Self::with_build(Build::local(config))
    }

    pub fn check_startup(&self) -> io::Result<()> {
        #[cfg(windows)]
        if self.build.installed && !matches!(self.build.source, Source::Fixture(_)) {
            if self.state().running.is_none() {
                return Err(io::Error::other(
                    "Windows could not protect the running editor from replacement.",
                ));
            }
            native::check_setup()?;
        }
        Ok(())
    }

    fn with_build(build: Build) -> Self {
        let phase = if build.keys.is_empty() {
            Phase::Disabled
        } else {
            Phase::Idle
        };
        let progress = Progress {
            phase,
            package: None,
            received: 0,
            error: None,
            armed: false,
            #[cfg(windows)]
            running: if build.installed && !matches!(build.source, Source::Fixture(_)) {
                native::running_guard().ok()
            } else {
                None
            },
        };
        let service = Self {
            build: Arc::new(build),
            progress: Arc::new(Mutex::new(progress)),
            cancel: Arc::new(AtomicBool::new(false)),
        };
        // Cached metadata is never authoritative. Ignore a stale, damaged or
        // differently signed manifest, including after the editor is updated.
        if phase == Phase::Idle
            && let Ok(file) = File::open(service.build.cache.join("windows.json"))
            && let Ok(raw) = Self::read_manifest(file)
            && let Ok(Some(package)) = service.build.select(&raw)
        {
            let restored = service.offer(package);
            service.state().phase = restored;
        }
        service
    }

    fn state(&self) -> MutexGuard<'_, Progress> {
        self.progress.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn status(&self) -> Status {
        let state = self.state();
        let p = state.package.as_ref();
        Status {
            phase: state.phase,
            current: self.build.current,
            platform: self.build.platform,
            installed: self.build.installed,
            version: p.map(|p| p.version.clone()),
            notes: p.map(|p| p.notes.clone()).unwrap_or_default(),
            filename: p.map(|p| p.filename.clone()),
            size: p.map_or(0, |p| p.asset.size),
            received: state.received,
            error: state.error.clone(),
        }
    }

    fn begin(&self, download: bool) -> Result<(), String> {
        let mut s = self.state();
        if s.phase == Phase::Disabled {
            return Err("Check the release page for this build.".into());
        }
        if s.armed
            || matches!(
                s.phase,
                Phase::Checking | Phase::Downloading | Phase::Verifying
            )
        {
            return Err("An update operation is in progress.".into());
        }
        if download {
            if s.package.is_none() {
                return Err("Check for updates first.".into());
            }
            s.phase = Phase::Downloading;
        } else {
            s.phase = Phase::Checking;
        }
        self.cancel.store(false, Ordering::Release);
        s.received = 0;
        s.error = None;
        Ok(())
    }

    fn cancel(&self) {
        let s = self.state();
        if matches!(
            s.phase,
            Phase::Checking | Phase::Downloading | Phase::Verifying
        ) {
            self.cancel.store(true, Ordering::Release);
        }
    }

    fn read_manifest(input: impl Read) -> Result<Vec<u8>, String> {
        let mut raw = Vec::new();
        input
            .take(MAX_FEED as u64 + 1)
            .read_to_end(&mut raw)
            .map_err(|e| e.to_string())?;
        Ok(raw)
    }

    fn check(&self) -> Result<Phase, String> {
        let raw = Self::read_manifest(self.build.open(None, &self.cancel)?)?;
        checkpoint(&self.cancel)?;
        // Preserve the previous authenticated offer during network failure,
        // but never use it to mask a rejected or incompatible response.
        let selected = self
            .build
            .select(&raw)
            .inspect_err(|_| self.state().package = None)?;
        // Best effort. A read-only profile must still support release checks.
        if fs::create_dir_all(&self.build.cache).is_ok() {
            let _ = suite_engine::write_file(&self.build.cache.join("windows.json"), &raw);
        }
        let Some(package) = selected else {
            self.state().package = None;
            return Ok(Phase::Current);
        };
        Ok(self.offer(package))
    }

    fn offer(&self, package: Package) -> Phase {
        let ready = verify_file(
            &self.build.cache.join(&package.filename),
            &package.asset,
            &self.cancel,
        )
        .is_ok();
        let mut s = self.state();
        if ready {
            s.received = package.asset.size;
        }
        s.package = Some(package);
        if ready {
            Phase::Ready
        } else {
            Phase::Available
        }
    }

    fn download(&self) -> Result<Phase, String> {
        let package = self
            .state()
            .package
            .clone()
            .ok_or("Check for updates first.")?;
        let cache = &self.build.cache;
        let path = cache.join(&package.filename);
        checkpoint(&self.cancel)?;
        if verify_file(&path, &package.asset, &self.cancel).is_ok() {
            self.state().received = package.asset.size;
            return Ok(Phase::Ready);
        }
        fs::create_dir_all(cache).map_err(|e| e.to_string())?;
        let mut input = self.build.open(Some(&package), &self.cancel)?;
        let mut tmp = tempfile::Builder::new()
            .prefix("suite-")
            .suffix(".part")
            .tempfile_in(cache)
            .map_err(|e| e.to_string())?;
        let mut buf = vec![0; 128 * 1024];
        let mut received = 0;
        loop {
            checkpoint(&self.cancel)?;
            let n = input.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            received += n as u64;
            if received > package.asset.size {
                return Err("Update download was too large.".into());
            }
            tmp.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            self.state().received = received;
        }
        self.state().phase = Phase::Verifying;
        tmp.as_file().sync_all().map_err(|e| e.to_string())?;
        let tmp = tmp.into_temp_path();
        verify_file(&tmp, &package.asset, &self.cancel).map_err(|e| e.to_string())?;
        checkpoint(&self.cancel)?;
        tmp.persist(path).map_err(|e| e.to_string())?;
        Ok(Phase::Ready)
    }

    fn work(&self, download: bool) -> Result<(), String> {
        let result = if download {
            self.download()
        } else {
            self.check()
        };
        let fallback = if !download && result.is_err() && !self.cancel.load(Ordering::Acquire) {
            let saved = self.state().package.clone();
            saved.map(|package| self.offer(package))
        } else {
            None
        };
        let mut state = self.state();
        if self.cancel.load(Ordering::Acquire) {
            state.phase = Phase::Cancelled;
            return Ok(());
        }
        match result {
            Ok(phase) => {
                state.phase = phase;
                Ok(())
            }
            Err(error) => {
                state.phase = fallback.unwrap_or(Phase::Error);
                state.error = Some(error.clone());
                Err(error)
            }
        }
    }

    fn start(&self, download: bool) -> Result<(), String> {
        self.begin(download)?;
        let service = self.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let _ = service.work(download);
        });
        Ok(())
    }

    #[cfg(test)]
    fn run(&self, download: bool) -> Result<(), String> {
        self.begin(download)?;
        self.work(download)
    }

    fn verified_path(&self) -> Result<(PathBuf, File), String> {
        let mut s = self.state();
        let package = s
            .package
            .as_ref()
            .filter(|_| s.phase == Phase::Ready)
            .ok_or("Download and verify the update first.")?;
        let path = self.build.cache.join(&package.filename);
        match verify_file(&path, &package.asset, &AtomicBool::new(false)) {
            Ok(file) => Ok((path, file)),
            Err(_) => {
                // Retain the signed offer for retry without refreshing the feed.
                let error =
                    "The cached update is missing or could not be verified. Download it again.";
                s.phase = Phase::Available;
                s.received = 0;
                s.armed = false;
                s.error = Some(error.into());
                Err(error.into())
            }
        }
    }

    /// Called only by finish, after the ordinary unsaved-work and Logger guards.
    pub fn prepare_launch(&self) -> Result<(), String> {
        if !self.build.installed
            || !matches!(self.build.source, Source::Public)
            || native::installed().is_none()
        {
            return Err("Only a matching installed editor can start Setup.".into());
        }
        self.verified_path()?;
        let mut s = self.state();
        if s.phase != Phase::Ready {
            return Err("Check for updates again.".into());
        }
        s.armed = true;
        Ok(())
    }

    pub fn abort_launch(&self) {
        self.state().armed = false;
    }

    /// Consume the one-shot request after the app event loop returns. Setup
    /// runs visibly, in the current user's original installation directory.
    pub fn launch_pending(&self) -> io::Result<()> {
        {
            let mut s = self.state();
            if !std::mem::take(&mut s.armed) || !matches!(self.build.source, Source::Public) {
                return Ok(());
            }
            #[cfg(windows)]
            drop(s.running.take());
        }
        let root =
            native::installed().ok_or_else(|| io::Error::other("Editor installation changed."))?;
        let (setup, _read_lock) = self.verified_path().map_err(io::Error::other)?;
        let mut directory = std::ffi::OsString::from("/DIR=");
        directory.push(&root);
        std::process::Command::new(setup)
            .current_dir(&self.build.cache)
            .args(["/NOCLOSEAPPLICATIONS", "/NORESTART"])
            .arg(directory)
            .spawn()?;
        Ok(())
    }
}

#[tauri::command]
pub fn update_status(updater: State<'_, Service>) -> Status {
    updater.status()
}
#[tauri::command]
pub fn check_updates(updater: State<'_, Service>) -> Result<(), String> {
    updater.start(false)
}
#[tauri::command]
pub fn download_update(updater: State<'_, Service>) -> Result<(), String> {
    updater.start(true)
}
#[tauri::command]
pub fn cancel_update(updater: State<'_, Service>) {
    updater.cancel()
}
#[tauri::command]
pub async fn show_update(updater: State<'_, Service>) -> Result<(), String> {
    updater.verified_path()?;
    native::open(updater.build.cache.as_os_str())
}
#[tauri::command]
pub fn open_releases() -> Result<(), String> {
    native::open(RELEASES.as_ref())
}
