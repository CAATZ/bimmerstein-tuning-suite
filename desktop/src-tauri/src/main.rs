#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod catalog;
mod files;
mod maf_catalog;
mod preferences;
use preferences::{Settings, Store};
use std::collections::VecDeque;
mod session;
mod updates;

use rfd::AsyncFileDialog;
use session::{Action, Draft, Review, Session, View, WindowTable, imports};
use std::path::PathBuf;
use std::sync::Mutex;
use suite_engine::{analysis, logger};
use tauri::Manager;
use tauri::{State, WebviewUrl, WebviewWindowBuilder};
struct Profile(PathBuf);
struct Recordings(PathBuf);

#[tauri::command]
async fn export_recording(
    name: String,
    dir: State<'_, Recordings>,
    replay: State<'_, Mutex<logger::Replay>>,
) -> Result<Option<String>, String> {
    let path = std::path::Path::new(&name);
    let ext = path.extension().and_then(|ext| ext.to_str()).unwrap_or("");
    let temporary = path.file_name() == Some(name.as_ref()) && !name.contains(':');
    if !matches!(ext, "csv" | "svg" | "xml" | "png" | "dyno")
        || (!temporary
            && !replay
                .lock()
                .map_err(|_| "Logger unavailable.")?
                .completed_output(&name))
    {
        return Err("Choose a recording or export from this session.".into());
    }
    let source = dir.0.join(&name);
    let Some(file) = AsyncFileDialog::new()
        .set_file_name(path.file_name().unwrap().to_string_lossy())
        .add_filter("Session file", &[ext])
        .save_file()
        .await
    else {
        return Ok(None);
    };
    let input = std::fs::File::open(source).map_err(|e| e.to_string())?;
    suite_engine::write_stream(file.path(), input).map_err(|e| e.to_string())?;
    Ok(Some(file.path().to_string_lossy().into_owned()))
}

#[tauri::command]
async fn choose_log_directory(
    settings: State<'_, Settings>,
    replay: State<'_, Mutex<logger::Replay>>,
) -> Result<(), String> {
    let folder = AsyncFileDialog::new()
        .set_title("Set Log Directory")
        .pick_folder()
        .await;
    apply_log_directory(folder.map(|f| f.path().to_owned()), &settings, &replay)
}

fn apply_log_directory(
    directory: Option<PathBuf>,
    settings: &Settings,
    replay: &Mutex<logger::Replay>,
) -> Result<(), String> {
    let Some(path) = directory else {
        return Ok(());
    };
    replay
        .lock()
        .map_err(|_| "Logger unavailable.")?
        .set_log_directory(Some(path.clone()))?;
    settings
        .lock()
        .map_err(|_| "Settings unavailable.")?
        .remember_log_directory(path)
}

#[test]
fn recording_directory_cancel_keeps_the_previous_selection() {
    let dir = tempfile::tempdir().unwrap();
    let replay = Mutex::new(logger::Replay::demo(dir.path().join("session")).unwrap());
    let settings = Mutex::new(Store::load(dir.path()));
    let logs = dir.path().join("selected");
    apply_log_directory(Some(logs.clone()), &settings, &replay).unwrap();
    apply_log_directory(None, &settings, &replay).unwrap();
    let view = replay
        .lock()
        .unwrap()
        .update(logger::Action::Status)
        .unwrap();
    assert_eq!(view.log_dir, Some(logs.clone()));
    assert_eq!(Store::load(dir.path()).log_directory(), Some(logs));
}

#[tauri::command(async)]
fn dyno(
    action: suite_engine::dyno::Action,
    dir: State<Recordings>,
    replay: State<Mutex<logger::Replay>>,
    interval: Option<logger::Interval>,
) -> Result<suite_engine::dyno::Reply, String> {
    match (interval, action) {
        (Some(range), action) => action.run_interval(&recorded(&replay, &range)?),
        (None, suite_engine::dyno::Action::Save { run }) => replay
            .lock()
            .map_err(|_| "Logger unavailable.")?
            .save_dyno_run(&run)
            .map(suite_engine::dyno::Reply::File),
        (None, action) => action.run(&dir.0),
    }
}

// Limit SVG/IPC work only after calculating the full statistics or fitting the model.
fn scatter(points: &mut Vec<(f64, f64)>) {
    if points.len() <= 1024 {
        return;
    }
    let last = points.len() - 1;
    for i in 1..1024 {
        points[i] = points[i * last / 1023];
    }
    points.truncate(1024);
}

#[tauri::command(async)]
fn afr(
    actual: String,
    target: String,
    replay: State<Mutex<logger::Replay>>,
    interval: Option<logger::Interval>,
) -> Result<analysis::afr::Report, String> {
    let mut report = if let Some(range) = interval {
        let data = recorded(&replay, &range)?;
        analysis::afr::compare(data.samples(), &actual, &target)?
    } else {
        let view = logger(replay, logger::Action::Status)?;
        analysis::afr::compare(&view.samples, &actual, &target)?
    };
    scatter(&mut report.points);
    Ok(report)
}

#[tauri::command]
fn diff_bytes(
    session: State<Mutex<Session>>,
    id: usize,
    revision: u64,
    source: usize,
    source_revision: u64,
    start: usize,
) -> Result<Vec<session::ByteDiff>, String> {
    session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .diff_bytes(id, revision, source, source_revision, start)
}

#[tauri::command]
fn compare_images(
    session: State<Mutex<Session>>,
    id: usize,
    revision: u64,
    source: usize,
    source_revision: u64,
) -> Result<session::ImageComparison, String> {
    session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .compare_images(id, revision, source, source_revision)
}

#[tauri::command]
fn window_table(
    session: State<Mutex<Session>>,
    id: usize,
    revision: u64,
    index: usize,
) -> Result<Option<WindowTable>, String> {
    session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .window_table(id, revision, index)
}

#[tauri::command]
fn close_rom(
    session: State<Mutex<Session>>,
    id: usize,
    revision: u64,
    table: &str,
    discard: bool,
) -> Result<u64, String> {
    session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .close(id, revision, table, discard)
}

#[tauri::command]
async fn attach_reference(
    session: State<'_, Mutex<Session>>,
    id: usize,
    revision: u64,
    table: String,
) -> Result<Option<View>, String> {
    let Some(path) = AsyncFileDialog::new()
        .set_title("Select matching full ROM")
        .add_filter("Full ROM", &["bin", "hex", "rom"])
        .pick_file()
        .await
    else {
        return Ok(None);
    };
    session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .attach_reference(id, revision, &table, path.path())
        .map(Some)
}

#[tauri::command]
fn documents(session: State<Mutex<Session>>) -> Result<Vec<View>, String> {
    session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .documents()
}

#[tauri::command]
fn reload_image(
    session: State<Mutex<Session>>,
    settings: State<Settings>,
    id: usize,
    revision: u64,
    table: &str,
    discard: bool,
) -> Result<catalog::Opened, String> {
    let paths = settings
        .lock()
        .map_err(|_| "Settings unavailable.")?
        .paths()
        .to_vec();
    session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .reload_image(&paths, id, revision, table, discard)
}

#[tauri::command]
fn apply(
    session: State<Mutex<Session>>,
    id: usize,
    revision: u64,
    table: &str,
    action: Action,
    windows: Vec<usize>,
) -> Result<View, String> {
    session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .run_with_windows(id, revision, table, action, &windows)
}

#[tauri::command]
fn preview_math(
    session: State<Mutex<Session>>,
    id: usize,
    revision: u64,
    table: &str,
    edit: suite_engine::operations::MathEdit,
) -> Result<suite_engine::operations::Calculation, String> {
    session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .preview_math(id, revision, table, &edit)
}

#[tauri::command]
fn shared_tables(
    session: State<Mutex<Session>>,
    id: usize,
    revision: u64,
    table: &str,
    row: Option<usize>,
    col: Option<usize>,
) -> Result<Vec<usize>, String> {
    session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .shared_tables(id, revision, table, row, col)
}

#[tauri::command]
fn history(
    session: State<Mutex<Session>>,
    id: usize,
    revision: u64,
    table: &str,
) -> Result<Vec<(&'static str, usize)>, String> {
    session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .history(id, revision, table)
}

#[tauri::command]
fn table_text(
    session: State<Mutex<Session>>,
    id: usize,
    revision: u64,
    table: &str,
) -> Result<String, String> {
    session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .table_text(id, revision, table)
}

#[tauri::command]
fn table_descriptions(session: State<Mutex<Session>>) -> Result<Vec<Vec<String>>, String> {
    Ok(session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .descriptions()
        .into_iter()
        .map(<[String]>::to_vec)
        .collect())
}

#[derive(Default)]
struct StartupImages(VecDeque<(PathBuf, Option<PathBuf>)>);

impl StartupImages {
    fn add(
        &mut self,
        images: impl IntoIterator<Item = PathBuf>,
        reference: Option<&std::path::Path>,
    ) {
        self.0.extend(
            images
                .into_iter()
                .map(|path| (path, reference.map(|p| p.to_owned()))),
        );
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
enum OpenSource {
    Dialog,
    Queue,
    CancelQueue,
}

#[tauri::command]
fn recent_files(
    session: State<Mutex<Session>>,
    settings: State<Settings>,
    remember: Option<usize>,
) -> Result<Vec<PathBuf>, String> {
    let entry = if let Some(id) = remember {
        session
            .lock()
            .map_err(|_| "Document session unavailable.")?
            .recent(id)
    } else {
        None
    };
    let mut store = settings.lock().map_err(|_| "Settings unavailable.")?;
    if let Some(file) = entry {
        store.remember_file(file)?;
    }
    Ok(store.recent().iter().map(|r| r.path.clone()).collect())
}

#[tauri::command]
fn open_recent(
    session: State<Mutex<Session>>,
    settings: State<Settings>,
    index: usize,
) -> Result<catalog::Opened, String> {
    let (file, paths) = {
        let store = settings.lock().map_err(|_| "Settings unavailable.")?;
        (
            store
                .recent()
                .get(index)
                .cloned()
                .ok_or("Select a recent file.")?,
            store.paths().to_vec(),
        )
    };
    if file.path.is_relative()
        || file
            .explicit
            .as_ref()
            .is_some_and(|(def, _, _)| def.is_relative())
    {
        return Err("This recent entry lacks its original folder. Use Open to select the BIN and its definition again.".into());
    }
    let mut session = session
        .lock()
        .map_err(|_| "Document session unavailable.")?;
    if let Some((def, xml, frame)) = file.explicit {
        session
            .load(&def, &file.path, xml.as_deref(), frame, None)
            .map(catalog::Opened::ready)
    } else {
        session.load_catalog(&paths, &file.path, None)
    }
}

#[tauri::command]
fn disk_changes(session: State<Mutex<Session>>) -> Result<Vec<usize>, String> {
    Ok(session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .disk_changes())
}

#[tauri::command]
fn environment_definitions(settings: State<Settings>) -> Result<bool, String> {
    Ok(settings
        .lock()
        .map_err(|_| "Settings unavailable.")?
        .has_environment_paths())
}

#[test]
fn a_drop_keeps_the_startup_reference_with_its_own_images() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = Session::empty(dir.path());
    let mut queue = StartupImages::default();
    let args = [
        "--open",
        "first.bin",
        "--reference",
        "full.bin",
        "--open",
        "second.bin",
    ]
    .map(str::to_owned);
    startup(&mut session, &args, &mut queue).unwrap();
    queue.add([PathBuf::from("drop.bin")], None);
    for name in ["first.bin", "second.bin"] {
        assert_eq!(
            queue.0.pop_front(),
            Some((name.into(), Some("full.bin".into())))
        );
    }
    assert_eq!(queue.0.pop_front(), Some(("drop.bin".into(), None)));
    assert!(queue.0.is_empty());
}

#[tauri::command]
async fn open_image(
    session: State<'_, Mutex<Session>>,
    settings: State<'_, Settings>,
    images: State<'_, Mutex<StartupImages>>,
    source: OpenSource,
) -> Result<Option<catalog::Opened>, String> {
    if matches!(source, OpenSource::CancelQueue) {
        images
            .lock()
            .map_err(|_| "ROM files unavailable.")?
            .0
            .clear();
        return Ok(None);
    }
    if matches!(source, OpenSource::Dialog) {
        let Some(files) = AsyncFileDialog::new()
            .set_title("Open ROM")
            .add_filter("Calibration image", &["bin", "hex", "rom"])
            .add_filter("All files", &["*"])
            .pick_files()
            .await
        else {
            return Ok(None);
        };
        let mut queue = images.lock().map_err(|_| "ROM files unavailable.")?;
        queue.add(files.into_iter().map(|file| file.path().to_owned()), None);
    }
    let (image, reference) = {
        let mut queue = images.lock().map_err(|_| "ROM files unavailable.")?;
        let Some(item) = queue.0.pop_front() else {
            return Ok(None);
        };
        item
    };
    let paths = settings
        .lock()
        .map_err(|_| "Settings unavailable.")?
        .paths()
        .to_vec();
    session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .load_catalog(&paths, &image, reference.as_deref())
        .map(Some)
}

#[tauri::command]
fn choose_definition(session: State<Mutex<Session>>, index: usize) -> Result<View, String> {
    session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .choose_catalog(index)
}

#[tauri::command]
async fn load_rom(
    session: State<'_, Mutex<Session>>,
    xmlid: Option<String>,
    frame: Option<usize>,
    with_reference: bool,
) -> Result<Option<View>, String> {
    let Some(def) = AsyncFileDialog::new()
        .set_title("Choose a definition")
        .add_filter("Definitions", &["xml", "xdf"])
        .pick_file()
        .await
    else {
        return Ok(None);
    };
    let bin = || AsyncFileDialog::new().add_filter("Calibration image", &["bin", "hex", "rom"]);
    let Some(image) = bin().set_title("Open a ROM").pick_file().await else {
        return Ok(None);
    };
    let reference = if with_reference {
        let Some(file) = bin()
            .set_title("Choose the matching full ROM")
            .pick_file()
            .await
        else {
            return Ok(None);
        };
        Some(file)
    } else {
        None
    };
    session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .load(
            def.path(),
            image.path(),
            xmlid.as_deref(),
            frame,
            reference.as_ref().map(|f| f.path()),
        )
        .map(Some)
}

#[derive(serde::Serialize)]
#[serde(untagged)]
enum Exported {
    Saved(Box<View>),
    Copied { copy_checksum: String },
}

#[tauri::command]
async fn export_rom(
    session: State<'_, Mutex<Session>>,
    id: usize,
    revision: u64,
    table: String,
    draft: Option<Draft>,
    copy: Option<bool>,
) -> Result<Option<Exported>, String> {
    let copy = copy.unwrap_or(false);
    let current = session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .save_path(id)?;
    let Some(file) = AsyncFileDialog::new()
        .set_title(if copy { "Save Copy As" } else { "Save ROM As" })
        .add_filter("Calibration image", &["bin", "hex", "rom"])
        .add_filter("All files", &["*"])
        .set_directory(current.parent().unwrap_or(&current))
        .set_file_name(if copy {
            format!(
                "{} copy.{}",
                current.file_stem().unwrap_or_default().to_string_lossy(),
                current
                    .extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or("bin")
            )
        } else {
            current
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        })
        .save_file()
        .await
    else {
        return Ok(None);
    };
    let mut session = session
        .lock()
        .map_err(|_| "Document session unavailable.")?;
    if copy {
        let copy_checksum = session.save_copy(id, revision, &table, file.path())?;
        Ok(Some(Exported::Copied { copy_checksum }))
    } else {
        session
            .export(id, revision, &table, draft, file.path())
            .map(|view| Some(Exported::Saved(Box::new(view))))
    }
}

#[tauri::command]
async fn open_donor(
    session: State<'_, Mutex<Session>>,
    settings: State<'_, Settings>,
    id: usize,
) -> Result<Option<imports::OpenedDonor>, String> {
    let Some(image) = AsyncFileDialog::new()
        .set_title("Open Donor BIN")
        .add_filter("Calibration image", &["bin", "hex", "rom"])
        .add_filter("All files", &["*"])
        .pick_file()
        .await
    else {
        return Ok(None);
    };
    let paths = settings
        .lock()
        .map_err(|_| "Settings unavailable.")?
        .paths()
        .to_vec();
    session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .open_donor(id, &paths, image.path())
        .map(Some)
}

#[tauri::command]
fn choose_donor(
    session: State<Mutex<Session>>,
    index: usize,
) -> Result<imports::OpenedDonor, String> {
    session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .choose_donor(index)
}

#[tauri::command]
fn close_donors(session: State<Mutex<Session>>) -> Result<(), String> {
    session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .close_donors();
    Ok(())
}

#[tauri::command]
fn donor_candidates(
    session: State<Mutex<Session>>,
    pair: imports::Pair,
) -> Result<Vec<imports::Candidate>, String> {
    session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .donor_candidates(&pair)
}

#[tauri::command]
fn review_donor(
    session: State<Mutex<Session>>,
    request: imports::Request,
) -> Result<imports::Preview, String> {
    session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .review_donor(&request)
}

#[tauri::command]
fn apply_donor(session: State<Mutex<Session>>, request: imports::Request) -> Result<View, String> {
    session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .apply_donor(&request)
}

#[tauri::command]
fn maf_destination(
    session: State<Mutex<Session>>,
    id: usize,
    revision: u64,
    table: &str,
) -> Result<session::MafDestination, String> {
    session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .maf_destination(id, revision, table)
}

#[tauri::command]
fn preview(
    session: State<Mutex<Session>>,
    id: usize,
    revision: u64,
    table: &str,
    request: analysis::Request,
) -> Result<Review, String> {
    session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .preview(id, revision, table, &request)
}

#[tauri::command]
fn adjust_studio(
    session: State<Mutex<Session>>,
    id: usize,
    revision: u64,
    table: &str,
    request: session::SourceAdjustment,
) -> Result<analysis::AdjustedSource, String> {
    session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .adjust_studio(id, revision, table, &request)
}

#[tauri::command]
fn studio_operation(
    session: State<Mutex<Session>>,
    id: usize,
    revision: u64,
    table: &str,
    request: session::StudioOperation,
) -> Result<analysis::Output, String> {
    session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .studio_operation(id, revision, table, request)
}

#[tauri::command]
fn revise_preview(
    session: State<Mutex<Session>>,
    id: usize,
    revision: u64,
    table: &str,
    token: u64,
    action: analysis::ResultAction,
) -> Result<session::RevisedPreview, String> {
    session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .revise_preview(id, revision, table, token, action)
}

#[tauri::command]
fn discard_preview(session: State<Mutex<Session>>, token: u64) -> Result<(), String> {
    session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .discard_preview(token);
    Ok(())
}

#[derive(serde::Deserialize)]
struct AnalysisSource {
    session: usize,
    count: usize,
    interval: Option<logger::Interval>,
}

fn correction_report(
    replay: &Mutex<logger::Replay>,
    request: &analysis::corrections::Request,
    source: AnalysisSource,
) -> Result<(session::CorrectionSource, analysis::corrections::Report), String> {
    let view = replay
        .lock()
        .map_err(|_| "Logger unavailable.")?
        .update(logger::Action::Status)?;
    let fixed = view.total.is_some() && source.interval.is_some();
    if (!fixed && (!view.connected || view.playing)) || !view.error.is_empty() {
        return Err("Pause the logger before analyzing samples.".into());
    }
    if view.session != source.session
        || (!fixed && view.count != source.count)
        || source
            .interval
            .as_ref()
            .is_some_and(|i| i.session != source.session)
    {
        return Err("Logger data changed. Analyze the samples again.".into());
    }
    let report = if let Some(interval) = &source.interval {
        let data = recorded(replay, interval)?;
        analysis::corrections::calculate_with_units(
            data.samples(),
            request,
            data.units
                .iter()
                .map(|(id, unit)| (id.as_str(), unit.as_str())),
        )?
    } else {
        analysis::corrections::calculate_with_units(
            &view.samples,
            request,
            view.rows.iter().map(|r| (r.id.as_str(), r.units.as_str())),
        )?
    };
    let origin = match source.interval {
        Some(interval) if fixed => session::CorrectionSource::Recording(interval),
        _ => session::CorrectionSource::Recent(Box::new(view)),
    };
    Ok((origin, report))
}

#[tauri::command(async)]
fn corrections(
    replay: State<Mutex<logger::Replay>>,
    request: analysis::corrections::Request,
    source: AnalysisSource,
) -> Result<analysis::corrections::Report, String> {
    let (_, mut report) = correction_report(&replay, &request, source)?;
    scatter(&mut report.points);
    Ok(report)
}

#[tauri::command(async)]
fn preview_correction(
    session: State<Mutex<Session>>,
    replay: State<Mutex<logger::Replay>>,
    id: usize,
    revision: u64,
    table: &str,
    request: analysis::corrections::Request,
    source: AnalysisSource,
) -> Result<Review, String> {
    let (origin, report) = correction_report(&replay, &request, source)?;
    session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .preview_correction(id, revision, table, &report, origin)
}

#[tauri::command]
fn apply_preview(
    replay: State<Mutex<logger::Replay>>,
    session: State<Mutex<Session>>,
    id: usize,
    revision: u64,
    table: &str,
    token: u64,
) -> Result<View, String> {
    let mut replay = replay.lock().map_err(|_| "Replay unavailable.")?;
    session
        .lock()
        .map_err(|_| "Document session unavailable.")?
        .apply_preview(id, revision, table, token, &mut replay)
}

#[tauri::command(async)]
fn logger_ports(adapter: String) -> Result<Vec<String>, String> {
    suite_engine::transport::ports(&adapter).map_err(|e| e.to_string())
}

fn recorded(
    replay: &Mutex<logger::Replay>,
    interval: &logger::Interval,
) -> Result<logger::Recording, String> {
    replay
        .lock()
        .map_err(|_| "Logger unavailable.")?
        .interval(interval)
}

#[tauri::command(async)]
fn graph_overview(
    replay: State<Mutex<logger::Replay>>,
    interval: Option<logger::Interval>,
    csv: Option<String>,
) -> Result<logger::Overview, String> {
    let data = if let Some(input) = csv {
        logger::Recording::from_csv(&input)?
    } else {
        recorded(&replay, &interval.ok_or("Choose a recording.")?)?
    };
    Ok(data.overview())
}
#[tauri::command(async)]
fn interval_stats(
    replay: State<Mutex<logger::Replay>>,
    interval: logger::Interval,
) -> Result<Vec<logger::Statistic>, String> {
    Ok(recorded(&replay, &interval)?.statistics())
}
#[tauri::command(async)]
fn graph_csv(
    replay: State<Mutex<logger::Replay>>,
    interval: logger::Interval,
    save: bool,
) -> Result<Option<String>, String> {
    if save {
        replay
            .lock()
            .map_err(|_| "Logger unavailable.")?
            .save_graph_csv(&interval)?;
        Ok(None)
    } else {
        recorded(&replay, &interval)?.graph_csv().map(Some)
    }
}

#[tauri::command]
fn logger_dyno_input(replay: State<Mutex<logger::Replay>>) -> Result<(String, usize), String> {
    replay
        .lock()
        .map_err(|_| "Logger unavailable.")?
        .dyno_input()
}

#[tauri::command(async)]
fn logger(
    replay: State<Mutex<logger::Replay>>,
    action: logger::Action,
) -> Result<logger::View, String> {
    replay
        .lock()
        .map_err(|_| "Replay unavailable.")?
        .update(action)
}

// Let the two bundled pages reuse a renderer for the same app origin.
// This is a runtime preference, not a limit on WebView2 processes.
const WEBVIEW_ARGS: &str =
    "--process-per-site --js-flags=--optimize-for-size --disable-features=msWebOOUI,msPdfOOUI";

fn window_builder<'a>(
    app: &'a tauri::AppHandle,
    label: &str,
) -> Result<WebviewWindowBuilder<'a, tauri::Wry, tauri::AppHandle>, &'static str> {
    use tauri::window::Color;

    // Match the root backgrounds in style.css before either window can paint.
    let (color, class) = {
        let settings = app.state::<Settings>();
        let store = settings.lock().map_err(|_| "Settings unavailable.")?;
        match store.appearance() {
            "High contrast" => (Color(0, 0, 0, 255), "contrast"),
            "Light" => (Color(245, 246, 248, 255), "light"),
            #[cfg(windows)]
            "System" if system_is_light() => (Color(245, 246, 248, 255), "light"),
            _ => (Color(14, 17, 22, 255), ""),
        }
    };
    let mut builder = WebviewWindowBuilder::new(app, label, WebviewUrl::default())
        .background_color(color)
        // WebView2 can briefly paint its own system-colored blank document.
        // Reveal the local page on navigation completion, without a timer.
        .visible(false)
        .on_page_load(|window, page| {
            if page.event() == tauri::webview::PageLoadEvent::Finished {
                let _ = window.show();
            }
        })
        .additional_browser_args(WEBVIEW_ARGS)
        .data_directory(app.state::<Profile>().0.clone());
    if !class.is_empty() {
        // Set the root theme before showing the page. Svelte loads the rest
        // of the preferences asynchronously.
        builder = builder.initialization_script(format!(
            "document.addEventListener('DOMContentLoaded', () => document.documentElement.classList.add('{class}'), {{ once: true }});"
        ));
    }
    Ok(builder)
}

#[cfg(windows)]
fn system_is_light() -> bool {
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|key| key.get_value::<u32, _>("AppsUseLightTheme"))
        .unwrap_or(1)
        != 0
}

#[tauri::command]
async fn show_logger(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(w) = app.get_webview_window("logger") {
        w.unminimize().map_err(|e| e.to_string())?;
        return w.set_focus().map_err(|e| e.to_string());
    }
    window_builder(&app, "logger")?
        .title("BimmerStein Tuning Suite · Logger")
        .inner_size(1280., 800.)
        .min_inner_size(540., 390.)
        .prevent_overflow_with_margin(tauri::LogicalSize::new(32., 32.))
        .center()
        .build()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn recording_active(replay: State<Mutex<logger::Replay>>) -> Result<bool, String> {
    replay
        .lock()
        .map_err(|_| "Logger unavailable.")?
        .recording()
}

fn idle_for_update(replay: &mut logger::Replay) -> Result<(), String> {
    let view = replay.update(logger::Action::Status)?;
    if view.recording || view.armed {
        return Err("Stop file logging and disarm the recording trigger in Logger.".into());
    }
    if view.capture.is_some() {
        return Err("Finish or cancel the Dyno or elapsed-time capture in Logger.".into());
    }
    if view.recording_error.is_some() {
        return Err(
            "Review the recording error in Logger and close the log before installing.".into(),
        );
    }
    if view.connecting || view.port.is_some() && view.connected {
        return Err("Disconnect the live adapter in Logger before installing.".into());
    }
    if view.playing {
        return Err("Pause playback in Logger before installing.".into());
    }
    Ok(())
}

#[test]
fn update_guard_requires_idle_logger() {
    use logger::Action;
    let dir = tempfile::tempdir().unwrap();
    let mut replay = logger::Replay::idle(dir.path().into());
    idle_for_update(&mut replay).unwrap();
    replay.update(Action::Demo).unwrap();
    replay.update(Action::Play { speed: 1. }).unwrap();
    assert!(idle_for_update(&mut replay).unwrap_err().contains("Pause"));
    replay.update(Action::Pause).unwrap();
    idle_for_update(&mut replay).unwrap();
    replay
        .set_log_directory(Some(dir.path().join("logs")))
        .unwrap();
    replay
        .update(Action::Record {
            name: "test".into(),
            absolute: false,
            trigger: None,
            below: false,
            threshold: 0.,
        })
        .unwrap();
    assert!(
        idle_for_update(&mut replay)
            .unwrap_err()
            .contains("logging")
    );
    replay.disconnect().unwrap();
}

#[tauri::command]
fn update_idle(replay: State<Mutex<logger::Replay>>) -> Result<(), String> {
    idle_for_update(&mut *replay.lock().map_err(|_| "Logger unavailable.")?)
}

#[tauri::command]
async fn finish(app: tauri::AppHandle, install: Option<bool>) -> Result<(), String> {
    let updater = app.state::<updates::Service>();
    let installing = install == Some(true);
    if installing {
        updater.prepare_launch()?;
    }
    let close = || -> Result<(), String> {
        if installing {
            app.state::<Mutex<Session>>()
                .lock()
                .map_err(|_| "Editor unavailable.")?
                .ensure_saved_for_install()?;
        }
        let state = app.state::<Mutex<logger::Replay>>();
        let mut replay = state.lock().map_err(|_| "Replay unavailable.")?;
        if installing {
            idle_for_update(&mut replay)?;
        }
        replay.disconnect()
    };
    if let Err(e) = close() {
        if installing {
            updater.abort_launch();
        }
        return Err(e);
    }
    // Store logical dimensions only. A maximized or minimized frame is not a preferred size.
    if let Some(main) = app.get_webview_window("main")
        && matches!(main.is_maximized(), Ok(false))
        && matches!(main.is_minimized(), Ok(false))
        && let (Ok(size), Ok(scale)) = (main.inner_size(), main.scale_factor())
        && let Ok(mut settings) = app.state::<Settings>().lock()
    {
        let size = size.to_logical::<u32>(scale);
        if let Err(error) = settings.remember_size((size.width, size.height)) {
            eprintln!("{error}");
        }
    }
    for label in ["logger", "main"] {
        if let Some(window) = app.get_webview_window(label) {
            if let Err(error) = window.destroy() {
                if installing {
                    updater.abort_launch();
                }
                return Err(error.to_string());
            }
        }
    }
    Ok(())
}

fn startup(
    session: &mut Session,
    args: &[String],
    queue: &mut StartupImages,
) -> Result<(), String> {
    match args {
        [] => Ok(()),
        [flag, definition, image, names @ ..] if flag == "--inspect" => {
            session.inspect(definition.as_ref(), image.as_ref(), names)
        }
        _ => {
            let mut definition = None;
            let mut images: Vec<&std::path::Path> = Vec::new();
            let mut frame = None;
            let mut xmlid = None;
            let mut reference: Option<&std::path::Path> = None;
            for pair in args.chunks(2) {
                let [flag, val] = pair else {
                    return Err("Missing file or option value.".into());
                };
                match flag.as_str() {
                    "--def" => definition = Some(val.as_ref()),
                    "--open" => images.push(val.as_ref()),
                    "--xmlid" => xmlid = Some(val.as_str()),
                    "--frame" => {
                        frame = Some(val.parse().map_err(|_| "Supply the frame size in bytes.")?)
                    }
                    "--reference" => reference = Some(val.as_ref()),
                    _ => return Err(format!("Unrecognized option {flag}.")),
                }
            }
            if images.is_empty() {
                return Err("Supply --open IMAGE.".into());
            }
            let Some(definition) = definition else {
                if frame.is_some() || xmlid.is_some() {
                    return Err("Use --def to specify --frame or --xmlid.".into());
                }
                queue.add(images.into_iter().map(PathBuf::from), reference);
                return Ok(());
            };
            for image in images {
                session.load(definition, image, xmlid, frame, reference)?;
            }
            Ok(())
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let result = run();
    if let Err(error) = &result
        && !cfg!(debug_assertions)
        && std::env::var_os("BIMMERSTEIN_PILOT_CONFIG").is_none()
    {
        rfd::MessageDialog::new()
            .set_title("BimmerStein Tuning Suite")
            .set_level(rfd::MessageLevel::Error)
            .set_description(error.to_string())
            .show();
    }
    result
}

#[cfg(target_vendor = "win7")]
fn check_webview() -> Result<(), Box<dyn std::error::Error>> {
    let runtime = std::env::current_exe()?.with_file_name("WebView2");
    let repair = "The included WebView2 runtime is missing or damaged. Run the Windows 7 installer again to repair it.";
    let arch = if cfg!(target_arch = "x86") {
        "x86"
    } else {
        "x64"
    };
    if !runtime.join("msedgewebview2.exe").is_file()
        || !runtime.join("msedge.dll").is_file()
        || !runtime
            .join("EBWebView")
            .join(arch)
            .join("EmbeddedBrowserWebView.dll")
            .is_file()
    {
        return Err(repair.into());
    }
    // SAFETY: Windows permits process environment changes. Select the runtime before
    // the version probe and before Tauri starts any editor or Logger webviews.
    unsafe { std::env::set_var("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER", runtime) };
    let version = tauri::webview_version().map_err(|_| repair)?;
    if !version.starts_with("109.") {
        return Err(repair.into());
    }
    Ok(())
}

#[cfg(not(target_vendor = "win7"))]
fn check_webview() -> Result<(), Box<dyn std::error::Error>> {
    tauri::webview_version().map_err(|error| {
        format!(
            "WebView2 is unavailable. Install Microsoft Edge WebView2 Runtime and try again. {error}"
        )
    })?;
    Ok(())
}

// A browser process can retain a file after the last window closes. Only
// retry sessions explicitly retired by their owner, never another live copy.
fn new_session_dir(root: &std::path::Path) -> std::io::Result<tempfile::TempDir> {
    std::fs::create_dir_all(root)?;
    for entry in std::fs::read_dir(root)?.flatten() {
        let marker = entry.path();
        if marker.extension().is_none_or(|ext| ext != "pending")
            || !entry.file_type().is_ok_and(|t| t.is_file())
            || !marker
                .file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|s| {
                    s.strip_prefix("session-").is_some_and(|id| {
                        id.len() == 6 && id.bytes().all(|b| b.is_ascii_alphanumeric())
                    })
                })
        {
            continue;
        }
        let retired = marker.with_extension("");
        if std::fs::remove_dir_all(&retired).is_ok() || matches!(retired.try_exists(), Ok(false)) {
            let _ = std::fs::remove_file(marker);
        }
    }
    tempfile::Builder::new()
        .prefix("session-")
        .rand_bytes(6)
        .tempdir_in(root)
}

fn retire_session(dir: tempfile::TempDir, retries: u8) -> std::io::Result<()> {
    for _ in 0..retries {
        std::thread::sleep(std::time::Duration::from_millis(100));
        if std::fs::remove_dir_all(dir.path()).is_ok() {
            return Ok(());
        }
    }
    match std::fs::remove_dir_all(dir.path()) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        // Sharing violation, lock violation, or a directory still receiving writes.
        Err(e) if cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33 | 145)) => {
            std::fs::File::create_new(dir.path().with_extension("pending"))?;
            Ok(())
        }
        Err(e) => Err(e),
    }
}

#[cfg(windows)]
#[test]
fn locked_profile_is_cleaned_on_next_launch_without_touching_live_sessions() {
    use std::os::windows::fs::OpenOptionsExt;
    let root = tempfile::tempdir().unwrap();
    let live = new_session_dir(root.path()).unwrap();
    let closing = new_session_dir(root.path()).unwrap();
    let path = closing.path().to_owned();
    let lock = std::fs::File::options()
        .create_new(true)
        .write(true)
        .share_mode(0)
        .open(path.join("cache"))
        .unwrap();
    retire_session(closing, 0).unwrap();
    let second = new_session_dir(root.path()).unwrap();
    assert!(path.exists());
    drop(lock);
    let _next = new_session_dir(root.path()).unwrap();
    assert!(!path.exists() && !path.with_extension("pending").exists());
    assert!(live.path().exists() && second.path().exists());
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    // Tauri panics on failure inside its setup hook. Report a missing
    // dependency before opening the disposable profile or loading any ROM.
    check_webview()?;
    let context = tauri::generate_context!();
    let dir = new_session_dir(&std::env::temp_dir().join("BimmerStein"))?;
    let args: Vec<_> = std::env::args().skip(1).collect();
    let config_dir = match std::env::var_os("BIMMERSTEIN_PILOT_CONFIG") {
        Some(p) if p.is_empty() || p == ":temporary:" => dir.path().to_owned(),
        Some(p) => PathBuf::from(p),
        None => std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| dir.path().to_owned())
            .join(&context.config().identifier),
    };
    let mut queue = StartupImages::default();
    let session = if args == ["--demo"] {
        Session::new(dir.path())?
    } else {
        let mut session = Session::empty(dir.path());
        startup(&mut session, &args, &mut queue)?;
        session
    };
    let profile = dir.path().join("webview");
    if std::env::var_os("BIMMERSTEIN_PILOT_CONFIG").is_some() {
        println!("PILOT_DIR={}", dir.path().display());
    }
    let settings = Store::load(&config_dir);
    let replay = logger::Replay::idle(dir.path().join("recordings"));
    let log_dir = settings.log_directory().or_else(|| {
        // Disposable test profiles keep the session directory unless explicitly configured.
        if std::env::var_os("BIMMERSTEIN_PILOT_CONFIG").is_none() {
            std::env::home_dir()
        } else {
            None
        }
    });
    replay.set_log_directory(log_dir)?;
    let (w, h) = settings.window_size();
    let updater = updates::Service::new(&config_dir);
    updater.check_startup()?;
    let app = tauri::Builder::default()
        .manage(updater.clone())
        .manage(Mutex::new(session::raw_compare::Files::default()))
        .manage(Mutex::new(session))
        .manage(Mutex::new(queue))
        .manage(Mutex::new(settings))
        .manage(maf_catalog::Catalog(
            config_dir.join("maf-transfer-functions.json"),
        ))
        .manage(Profile(profile))
        .manage(Recordings(dir.path().join("recordings")))
        .manage(Mutex::new(replay))
        .invoke_handler(tauri::generate_handler![
            documents,
            attach_reference,
            close_rom,
            window_table,
            compare_images,
            session::raw_compare::open_raw_compare,
            session::raw_compare::diff_raw_bytes,
            session::raw_compare::close_raw_compare,
            preferences::update_preferences,
            update_idle,
            updates::update_status,
            updates::check_updates,
            updates::download_update,
            updates::cancel_update,
            updates::show_update,
            updates::open_releases,
            diff_bytes,
            reload_image,
            apply,
            maf_destination,
            preview,
            adjust_studio,
            studio_operation,
            revise_preview,
            discard_preview,
            apply_preview,
            corrections,
            preview_correction,
            open_donor,
            choose_donor,
            close_donors,
            donor_candidates,
            review_donor,
            apply_donor,
            preferences::preferences,
            maf_catalog::maf_transfers,
            maf_catalog::save_maf_transfers,
            maf_catalog::export_transfers,
            preferences::save_preferences,
            preferences::gauge_warnings,
            preferences::gauge_styles,
            preferences::dashboard,
            preferences::display_threshold,
            preferences::definition_rows,
            preferences::apply_definitions,
            table_text,
            preview_math,
            history,
            shared_tables,
            table_descriptions,
            open_image,
            recent_files,
            open_recent,
            disk_changes,
            environment_definitions,
            choose_definition,
            load_rom,
            export_rom,
            logger,
            logger_ports,
            graph_overview,
            graph_csv,
            interval_stats,
            logger_dyno_input,
            dyno,
            afr,
            export_recording,
            choose_log_directory,
            show_logger,
            recording_active,
            finish
        ])
        .on_window_event(|window, event| match (window.label(), event) {
            ("logger", tauri::WindowEvent::CloseRequested { api, .. }) => {
                // A failed flush must remain visible, even if only Logger closes.
                let closed = window.state::<Mutex<logger::Replay>>().lock()
                    .map_err(|_|"Logger unavailable.".to_string())
                    .and_then(|mut replay|replay.disconnect());
                if let Err(error) = closed {
                    api.prevent_close();
                    if let Some(logger) = window.get_webview_window("logger") {
                        let detail = serde_json::json!(format!("Recording could not be finalized. {error}"));
                        let _ = logger.eval(format!("window.dispatchEvent(new CustomEvent('logger-close-error',{{detail:{detail}}}))"));
                    }
                }
            }
            ("main",tauri::WindowEvent::DragDrop(tauri::DragDropEvent::Drop{paths,..}))=>{
                if let Some(main)=window.get_webview_window("main"){
                    if let Ok(mut queue)=window.state::<Mutex<StartupImages>>().lock(){
                        queue.add(paths.iter().cloned(),None);
                    }
                    let _=main.eval("window.dispatchEvent(new Event('romdrop'))");
                }
            }
            ("main", tauri::WindowEvent::CloseRequested { api, .. }) => {
                if let Some(main) = window.get_webview_window("main")
                    && main
                        .eval("window.dispatchEvent(new Event('requestclose'))")
                        .is_ok()
                {
                    api.prevent_close();
                }
            }
            _ => {}
        })
        .setup(move |app| {
            window_builder(app.handle(), "main")?
                .title("BimmerStein Tuning Suite · Rust Preview")
                .inner_size(w as f64, h as f64)
                .min_inner_size(420., 320.)
                .prevent_overflow_with_margin(tauri::LogicalSize::new(32., 32.))
                .center()
                .build()?;
            Ok(())
        })
        .build(context)?;
    app.run_return(|_, _| {});
    let cleanup = retire_session(dir, 80);
    updater.launch_pending()?;
    Ok(cleanup?)
}
