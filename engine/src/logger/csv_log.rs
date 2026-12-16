use super::{Channel, Sample};
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    time::SystemTime,
};

pub fn new_file(dir: &Path, stem: &str, extension: &str) -> Result<(PathBuf, File), String> {
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_millis();
    create_unique(dir, &format!("{stem}_{stamp}"), extension)
}

fn create_unique(dir: &Path, stem: &str, extension: &str) -> Result<(PathBuf, File), String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    for index in 1u64.. {
        let suffix = if index == 1 {
            String::new()
        } else {
            format!("_{index}")
        };
        let path = dir.join(format!("{stem}{suffix}.{extension}"));
        match File::create_new(&path) {
            Ok(file) => return Ok((path, file)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("Could not create a new output file".into())
}

#[cfg(windows)]
fn recording_file(dir: &Path, stem: &str) -> Result<(PathBuf, File), String> {
    let mut now = windows_sys::Win32::Foundation::SYSTEMTIME::default();
    // SAFETY: GetLocalTime writes only the supplied SYSTEMTIME.
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut now) };
    let stamp = format!(
        "{:04}{:02}{:02}_{:02}{:02}{:02}",
        now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond
    );
    create_unique(dir, &format!("{stem}_{stamp}"), "csv")
}

#[cfg(not(windows))]
fn recording_file(dir: &Path, stem: &str) -> Result<(PathBuf, File), String> {
    new_file(dir, stem, "csv")
}

fn number(value: f64) -> String {
    let text = format!("{value:?}");
    // Python uses a signed, at least two-digit exponent.
    if let Some((mantissa, exponent)) = text.split_once('e') {
        return format!("{mantissa}e{:+03}", exponent.parse::<i32>().unwrap());
    }
    text
}

pub struct Recorder {
    pub path: PathBuf,
    pub count: usize,
    pub waiting: bool,
    start: Option<f64>,
    keys: Vec<String>,
    file: csv::Writer<File>,
}

impl Recorder {
    #[cfg(test)]
    pub(super) fn fail_flush(&mut self) {
        self.file = csv::Writer::from_writer(File::open(&self.path).unwrap());
    }

    pub fn start(
        dir: &Path,
        channels: &[&Channel],
        absolute: bool,
        name: &str,
    ) -> Result<Self, String> {
        if channels.is_empty() {
            return Err("Select at least one available channel.".into());
        }
        if name.contains(['/', '\\', ':']) {
            return Err("Enter a log name without a folder path.".into());
        }
        let stem = if name.is_empty() {
            "ecueditorlog".into()
        } else {
            format!("ecueditorlog_{name}")
        };
        let (path, handle) = recording_file(dir, &stem)?;
        let mut file = csv::WriterBuilder::new()
            .terminator(csv::Terminator::CRLF)
            .from_writer(handle);
        let time = if absolute { "Time" } else { "Time (msec)" };
        file.write_record(
            std::iter::once(time.to_owned()).chain(
                channels
                    .iter()
                    .map(|c| format!("{} ({}) [{}]", c.name, c.conversion().units, c.id)),
            ),
        )
        .map_err(|e| e.to_string())?;
        file.flush().map_err(|e| e.to_string())?;
        Ok(Self {
            path,
            count: 0,
            waiting: true,
            start: absolute.then_some(0.),
            keys: channels.iter().map(|c| c.id.clone()).collect(),
            file,
        })
    }
    pub fn write(&mut self, sample: &Sample) -> Result<(), String> {
        let t = sample.timestamp_ms - *self.start.get_or_insert(sample.timestamp_ms);
        let row = std::iter::once(number(t)).chain(self.keys.iter().map(|key| {
            sample
                .values
                .get(key)
                .map(|v| number(*v))
                .unwrap_or_default()
        }));
        self.file
            .write_record(row)
            .map_err(|e| format!("Could not write {} — {e}", self.path.display()))?;
        self.count += 1;
        if self.waiting && self.keys.iter().any(|key| sample.values.contains_key(key)) {
            self.waiting = false;
        }
        Ok(())
    }
    pub fn flush(&mut self) -> Result<(), String> {
        self.file
            .flush()
            .map_err(|e| format!("Could not finish {} — {e}", self.path.display()))
    }
}

#[test]
fn recording_reports_failed_buffered_writes_and_final_flush() {
    let temp = tempfile::tempdir().unwrap();
    let channels = super::source::Source::demo().unwrap();
    let mut recorder = Recorder::start(temp.path(), &[&channels[0]], true, "").unwrap();
    let path = recorder.path.clone();
    let header = fs::read(&path).unwrap();
    // A real, read-only file handle makes both failure paths reproducible without filling a disk.
    recorder.fail_flush();
    let row = Sample {
        timestamp_ms: 101.,
        values: Default::default(),
    };
    recorder.write(&row).unwrap();
    assert!(
        recorder
            .flush()
            .unwrap_err()
            .contains(path.to_str().unwrap())
    );
    recorder.file = csv::WriterBuilder::new()
        .buffer_capacity(2)
        .from_writer(File::open(&path).unwrap());
    assert!(
        recorder
            .write(&row)
            .unwrap_err()
            .contains(path.to_str().unwrap())
    );
    assert_eq!(fs::read(path).unwrap(), header);
}

#[test]
fn recording_suffix_never_replaces_an_existing_log() {
    let temp = tempfile::tempdir().unwrap();
    let stem = "ecueditorlog_20261212_210030";
    let existing = temp.path().join(format!("{stem}.csv"));
    fs::write(&existing, "keep").unwrap();
    for n in 2..=3 {
        let (next, _) = create_unique(temp.path(), stem, "csv").unwrap();
        assert_eq!(next, temp.path().join(format!("{stem}_{n}.csv")));
    }
    assert_eq!(fs::read_to_string(existing).unwrap(), "keep");
}
