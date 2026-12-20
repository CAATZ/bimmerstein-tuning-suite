//! Settings for the development identity. The disposable WebView profile is separate.
use crate::catalog;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::{
    fs,
    path::{Path, PathBuf},
};
use suite_engine::logger::{Replay, Warning};
use tauri::State;

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Editor {
    appearance: String,
    compact: bool,
    viridis: bool,
    palette: String,
    ui_size: u8,
    colors: bool,
    font_size: u8,
    level: u8,
    show_details: bool,
    tree_width: f64,
    info_width: f64,
    #[serde(default = "legacy_layout")]
    layout: String,
    favorite_layouts: Vec<String>,
    favorites: Vec<String>,
    layouts: Vec<serde_json::Value>,
    layout_ratios: BTreeMap<String, f64>,
}
fn legacy_layout() -> String {
    "Studio".into()
}
impl Default for Editor {
    fn default() -> Self {
        Self {
            appearance: "Dark".into(),
            compact: false,
            viridis: false,
            palette: "Classic Rainbow".into(),
            ui_size: 100,
            colors: true,
            font_size: 11,
            level: 5,
            show_details: true,
            tree_width: 360.,
            info_width: 300.,
            layout: "Automatic".into(),
            favorite_layouts: vec![],
            favorites: vec![],
            layouts: vec![],
            layout_ratios: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub enum GaugeStyle {
    Digital,
    Needle,
    Horizontal,
    Vertical,
    Trend,
    Tachometer,
    Deviation,
    Dual,
    Switch,
}

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Dashboard {
    preset: String,
    order: Vec<String>,
    favorites: Vec<String>,
    sizes: BTreeMap<String, String>,
    paired: BTreeMap<String, String>,
}

fn legacy_editor() -> Editor {
    Editor {
        layout: legacy_layout(),
        ..Editor::default()
    }
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Config {
    updates: UpdatePrefs,
    #[serde(default = "legacy_editor")]
    editor: Editor,
    definitions: Vec<PathBuf>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    recent: Vec<crate::files::Recent>,
    window: Option<(u32, u32)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    logger_csv_dir: Option<PathBuf>,
    #[serde(
        deserialize_with = "read_channels",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    gauge_warnings: BTreeMap<String, Warning>,
    #[serde(
        deserialize_with = "read_channels",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    gauge_styles: BTreeMap<String, GaugeStyle>,
    dashboard: Dashboard,
}

// A bad channel setting must not discard other channels or the editor definition list.
fn read_channels<'de, D: serde::Deserializer<'de>, T: serde::de::DeserializeOwned>(
    data: D,
) -> Result<BTreeMap<String, T>, D::Error> {
    let serde_json::Value::Object(entries) = serde_json::Value::deserialize(data)? else {
        return Ok(BTreeMap::new());
    };
    Ok(entries
        .into_iter()
        .filter_map(|(id, value)| Some((id, serde_json::from_value(value).ok()?)))
        .collect())
}

pub struct Store {
    file: PathBuf,
    recovery: Option<String>,
    read_only: bool,
    config: Config,
    startup_paths: Vec<PathBuf>,
    draft: Vec<PathBuf>,
}

// Validate the saved group before the gallery can display or reopen any of its panes.
fn valid_layout(layout: &serde_json::Value) -> bool {
    let named = |v: &serde_json::Value| v.as_str().is_some_and(|s| !s.trim().is_empty());
    let positive = |v: &serde_json::Value| v.as_f64().is_some_and(|n| n > 0.);
    named(&layout["name"])
        && named(&layout["layout"])
        && layout["ratios"]
            .as_object()
            .is_some_and(|r| r.values().all(|v| v.is_number()))
        && layout["panes"].as_array().is_some_and(|panes| {
            panes.iter().all(|p| {
                named(&p["name"])
                    && matches!(p["kind"].as_str(), Some("3D" | "2D" | "Scalar" | "Switch"))
                    && p["rom"].is_u64()
                    && p["chart"].is_boolean()
                    && p["raw"].is_boolean()
                    && p.get("fit").is_none_or(|fit| fit.is_boolean())
                    && positive(&p["zoom"])
                    && p.get("bounds").is_none_or(|b| {
                        b["x"].is_number()
                            && b["y"].is_number()
                            && positive(&b["width"])
                            && positive(&b["height"])
                    })
            })
        })
}

fn read_config(bytes: &[u8]) -> serde_json::Result<(Config, bool)> {
    let mut root: serde_json::Value = serde_json::from_slice(bytes)?;
    let mut skipped = false;
    if let Some(layouts) = root.get_mut("editor").and_then(|e| e.get_mut("layouts")) {
        if let Some(entries) = layouts.as_array_mut() {
            let count = entries.len();
            entries.retain(valid_layout);
            skipped = entries.len() != count;
        } else {
            *layouts = serde_json::Value::Array(Vec::new());
            skipped = true;
        }
    }
    Ok((serde_json::from_value(root)?, skipped))
}

impl Store {
    pub fn load(dir: &Path) -> Self {
        Self::load_with_paths(dir, std::env::var_os("ECUEDITOR_DEFS").as_deref())
    }

    fn load_with_paths(dir: &Path, paths: Option<&std::ffi::OsStr>) -> Self {
        let file = dir.join("settings.json");
        let mut recovery = None;
        let mut read_only = false;
        let mut config: Config = match fs::read(&file) {
            Ok(bytes) => {
                use std::io::Write;
                let (config, issue) = match read_config(&bytes) {
                    Ok((config, false)) => (config, None),
                    Ok((config, true)) => (config, Some("Skipped invalid saved layouts.")),
                    Err(_) => (Config::default(), Some("Using defaults.")),
                };
                if let Some(issue) = issue {
                    let backup = file.with_extension("unreadable.json");
                    read_only = fs::File::create_new(&backup)
                        .and_then(|mut out| out.write_all(&bytes))
                        .is_err()
                        && fs::read(&backup).ok().as_ref() != Some(&bytes);
                    if !read_only {
                        recovery = Some(format!(
                            "{issue} Original settings preserved in {}",
                            backup.display()
                        ));
                    }
                }
                config
            }
            Err(e) => {
                read_only = e.kind() != std::io::ErrorKind::NotFound;
                Config::default()
            }
        };
        if read_only {
            recovery = Some(format!(
                "Cannot recover {}. Settings will not be saved this session.",
                file.display()
            ));
        }
        let e = &mut config.editor;
        if !matches!(
            e.appearance.as_str(),
            "Light" | "Dark" | "System" | "High contrast"
        ) {
            e.appearance = "Dark".into();
        }
        if !matches!(
            e.palette.as_str(),
            "Classic Rainbow" | "Viridis" | "BimmerStein" | "Cividis" | "Inferno"
        ) {
            e.palette = "Classic Rainbow".into();
        }
        if e.viridis && e.palette == "Classic Rainbow" {
            e.palette = "Viridis".into();
        }
        if !matches!(e.ui_size, 85 | 90 | 100 | 110 | 125 | 140 | 150) {
            e.ui_size = 100;
        }
        if !(7..=24).contains(&e.font_size) {
            e.font_size = 11;
        }
        if !(1..=5).contains(&e.level) {
            e.level = 5;
        }
        e.tree_width = e.tree_width.clamp(160., 600.);
        e.info_width = e.info_width.clamp(160., 600.);
        Self {
            file,
            recovery,
            read_only,
            config,
            // Saving other preferences must not persist an environment override.
            startup_paths: paths
                .into_iter()
                .flat_map(std::env::split_paths)
                .filter(|p| !p.to_string_lossy().trim().is_empty())
                .collect(),
            draft: vec![],
        }
    }
    pub fn appearance(&self) -> &str {
        &self.config.editor.appearance
    }

    pub fn window_size(&self) -> (u32, u32) {
        self.config
            .window
            .filter(|(w, h)| *w >= 420 && *h >= 320)
            .unwrap_or((1000, 700))
    }

    pub fn log_directory(&self) -> Option<PathBuf> {
        self.config.logger_csv_dir.clone()
    }

    pub fn remember_log_directory(&mut self, path: PathBuf) -> Result<(), String> {
        self.config.logger_csv_dir = Some(path);
        self.save()
    }

    pub fn remember_size(&mut self, size: (u32, u32)) -> Result<(), String> {
        if self.window_size() != size {
            self.config.window = Some(size);
            self.save()?;
        }
        Ok(())
    }

    pub fn recent(&self) -> &[crate::files::Recent] {
        &self.config.recent
    }
    pub fn has_environment_paths(&self) -> bool {
        !self.startup_paths.is_empty()
    }
    pub fn remember_file(&mut self, file: crate::files::Recent) -> Result<(), String> {
        if self.config.recent.first() == Some(&file) {
            return Ok(());
        }
        let old = self.config.recent.clone();
        self.config.recent.retain(|item| item.path != file.path);
        self.config.recent.insert(0, file);
        self.config.recent.truncate(12);
        self.save().inspect_err(|_| self.config.recent = old)
    }
    pub fn paths(&self) -> &[PathBuf] {
        if self.startup_paths.is_empty() {
            &self.config.definitions
        } else {
            &self.startup_paths
        }
    }
    fn save(&self) -> Result<(), String> {
        if self.read_only {
            return Err(self.recovery.clone().unwrap_or_default());
        }
        let json = serde_json::to_vec_pretty(&self.config).map_err(|e| e.to_string())?;
        fs::create_dir_all(self.file.parent().unwrap())
            .and_then(|()| suite_engine::write_file(&self.file, &json))
            .map_err(|e| format!("Could not save preferences. {e}"))
    }

    fn save_updates(&mut self, updates: UpdatePrefs) -> Result<(), String> {
        let before = std::mem::replace(&mut self.config.updates, updates);
        self.save().inspect_err(|_| self.config.updates = before)
    }

    fn save_editor(&mut self, editor: Editor) -> Result<(), String> {
        let previous = std::mem::replace(&mut self.config.editor, editor);
        self.save().inspect_err(|_| self.config.editor = previous)
    }
    fn save_warning(
        &mut self,
        replay: &Replay,
        id: String,
        warning: Option<Warning>,
    ) -> Result<(), String> {
        let mut warnings = self.config.gauge_warnings.clone();
        match warning {
            Some(warning) => {
                warnings.insert(id.clone(), replay.stored_warning(&id, warning)?);
            }
            None => {
                warnings.remove(&id);
            }
        }
        let previous = std::mem::replace(&mut self.config.gauge_warnings, warnings);
        self.save()
            .inspect_err(|_| self.config.gauge_warnings = previous)
    }
    fn reorder(&mut self, order: Vec<usize>) -> Result<(), String> {
        let paths = order
            .into_iter()
            .map(|i| {
                self.draft
                    .get(i)
                    .cloned()
                    .ok_or("Reload the definition list.")
            })
            .collect::<Result<_, _>>()?;
        let previous = std::mem::replace(&mut self.config.definitions, paths);
        if let Err(error) = self.save() {
            self.config.definitions = previous;
            return Err(error);
        }
        self.startup_paths.clear();
        Ok(())
    }
}
pub type Settings = Mutex<Store>;

#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct UpdatePrefs {
    automatic: bool,
    download: bool,
    checked: u64,
    attempted: u64,
    target: String,
}

impl Default for UpdatePrefs {
    fn default() -> Self {
        Self {
            automatic: true,
            download: false,
            checked: 0,
            attempted: 0,
            target: String::new(),
        }
    }
}

#[tauri::command]
pub fn update_preferences(
    settings: State<Settings>,
    prefs: Option<UpdatePrefs>,
) -> Result<UpdatePrefs, String> {
    let mut store = settings.lock().map_err(|_| "Settings unavailable.")?;
    if let Some(next) = prefs {
        store.save_updates(next)?;
    }
    Ok(store.config.updates.clone())
}
#[tauri::command]
pub fn dashboard(
    settings: State<Settings>,
    layout: Option<Dashboard>,
) -> Result<Dashboard, String> {
    let mut store = settings.lock().map_err(|_| "Settings unavailable.")?;
    if let Some(layout) = layout {
        let previous = std::mem::replace(&mut store.config.dashboard, layout);
        store
            .save()
            .inspect_err(|_| store.config.dashboard = previous)?;
    }
    Ok(store.config.dashboard.clone())
}
#[tauri::command]
pub fn display_threshold(
    replay: State<Mutex<Replay>>,
    id: String,
    warning: Warning,
) -> Result<Warning, String> {
    replay
        .lock()
        .map_err(|_| "Logger unavailable.")?
        .display_threshold(&id, warning)
}
#[tauri::command]
pub fn gauge_styles(
    settings: State<Settings>,
    styles: Option<BTreeMap<String, GaugeStyle>>,
) -> Result<BTreeMap<String, GaugeStyle>, String> {
    let mut store = settings.lock().map_err(|_| "Settings unavailable.")?;
    if let Some(styles) = styles {
        let previous = std::mem::replace(&mut store.config.gauge_styles, styles);
        store
            .save()
            .inspect_err(|_| store.config.gauge_styles = previous)?;
    }
    Ok(store.config.gauge_styles.clone())
}

#[tauri::command]
pub fn gauge_warnings(
    settings: State<Settings>,
    replay: State<Mutex<Replay>>,
    id: Option<String>,
    warning: Option<Warning>,
) -> Result<BTreeMap<String, Warning>, String> {
    let replay = replay.lock().map_err(|_| "Replay unavailable.")?;
    let mut store = settings.lock().map_err(|_| "Settings unavailable.")?;
    if let Some(id) = id {
        store.save_warning(&replay, id, warning)?;
    }
    replay.display_warnings(&store.config.gauge_warnings)
}
#[tauri::command]
pub fn preferences(settings: State<Settings>) -> Result<(Editor, bool, Option<String>), String> {
    let store = settings.lock().map_err(|_| "Settings unavailable.")?;
    Ok((
        store.config.editor.clone(),
        !store.paths().is_empty(),
        store.recovery.clone(),
    ))
}
#[tauri::command]
pub fn save_preferences(settings: State<Settings>, editor: Editor) -> Result<(), String> {
    settings
        .lock()
        .map_err(|_| "Settings unavailable.")?
        .save_editor(editor)
}

// Keep path selection native. Reordering and removal in the dialog use row indices.
#[tauri::command]
pub async fn definition_rows(
    settings: State<'_, Settings>,
    add: bool,
) -> Result<Vec<catalog::Status>, String> {
    let picked = if add {
        let Some(files) = rfd::AsyncFileDialog::new()
            .set_title("Add definition file")
            .add_filter("ECU definitions", &["xml", "xdf"])
            .pick_files()
            .await
        else {
            return Ok(vec![]);
        };
        Some(
            files
                .into_iter()
                .map(|f| f.path().to_owned())
                .collect::<Vec<_>>(),
        )
    } else {
        None
    };
    let paths = {
        let mut store = settings.lock().map_err(|_| "Settings unavailable.")?;
        if let Some(paths) = picked {
            store.draft.extend_from_slice(&paths);
            paths
        } else {
            store.draft = store.paths().to_vec();
            store.draft.clone()
        }
    };
    Ok(catalog::statuses(&paths))
}

#[tauri::command]
pub fn apply_definitions(settings: State<Settings>, order: Vec<usize>) -> Result<(), String> {
    settings
        .lock()
        .map_err(|_| "Settings unavailable.")?
        .reorder(order)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn upgrades_default_to_daily_notices_without_opted_out_downloads() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("settings.json"),
            r#"{"definitions":["saved.xml"]}"#,
        )
        .unwrap();
        let mut s = Store::load(dir.path());
        assert!(s.config.updates.automatic);
        assert!(!s.config.updates.download);
        s.save_updates(UpdatePrefs {
            automatic: false,
            ..Default::default()
        })
        .unwrap();
        s.remember_size((1000, 750)).unwrap();
        let restored = Store::load(dir.path());
        assert!(!restored.config.updates.automatic);
        assert_eq!(restored.config.definitions, [PathBuf::from("saved.xml")]);
    }
    #[test]
    fn recording_directory_persists_and_survives_unrelated_preferences() {
        let dir = tempfile::tempdir().unwrap();
        let logs = dir.path().join("new logs °C");
        let mut store = Store::load(dir.path());
        assert!(store.log_directory().is_none());
        store.remember_log_directory(logs.clone()).unwrap();
        store.remember_size((900, 600)).unwrap();
        assert_eq!(Store::load(dir.path()).log_directory(), Some(logs.clone()));
        let mut blocked = Store::load(&store.file);
        assert!(blocked.remember_log_directory(logs.clone()).is_err());
        assert_eq!(blocked.log_directory(), Some(logs));
    }
    #[test]
    fn environment_definitions_override_saved_order_until_an_explicit_apply() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("settings.json"),
            r#"{"definitions":["saved.xml"]}"#,
        )
        .unwrap();
        let paths = std::env::join_paths(["first.xdf", "", " ", "more defs.xml"]).unwrap();
        let mut store = Store::load_with_paths(dir.path(), Some(&paths));
        assert_eq!(
            store.paths(),
            [PathBuf::from("first.xdf"), PathBuf::from("more defs.xml")]
        );
        store.remember_size((1200, 800)).unwrap();
        let blank = std::env::join_paths(["", " "]).unwrap();
        assert_eq!(
            Store::load_with_paths(dir.path(), Some(&blank)).paths(),
            [PathBuf::from("saved.xml")]
        );
        store.draft = store.paths().to_vec();
        store.reorder(vec![1]).unwrap();
        assert_eq!(store.paths(), [PathBuf::from("more defs.xml")]);
        assert_eq!(
            Store::load_with_paths(dir.path(), None).paths(),
            store.paths()
        );
    }

    #[test]
    fn gauge_warning_survives_restart_unit_changes_and_clear() {
        use suite_engine::logger::Action;
        let dir = tempfile::tempdir().unwrap();
        let mut replay = Replay::demo(dir.path().into()).unwrap();
        let mut entries = replay.update(Action::Status).unwrap().entries;
        entries.iter_mut().find(|e| e.id == "ECT").unwrap().units = "°F".into();
        replay.update(Action::Select { entries }).unwrap();
        let limit = Warning {
            units: "°F".into(),
            value: 176.,
            below: false,
        };
        let mut store = Store::load(dir.path());
        store
            .save_warning(&replay, "ECT".into(), Some(limit))
            .unwrap();
        let mut restored = Store::load(dir.path());
        let value = &restored.config.gauge_warnings["ECT"];
        assert_eq!(value.units, "°C");
        assert!(!value.below && (value.value - 80.).abs() < 1e-10);
        let displayed = replay
            .display_warnings(&restored.config.gauge_warnings)
            .unwrap();
        assert!((displayed["ECT"].value - 176.).abs() < 1e-10);
        restored.save_warning(&replay, "ECT".into(), None).unwrap();
        assert!(Store::load(dir.path()).config.gauge_warnings.is_empty());
    }
    #[test]
    fn failed_appearance_save_keeps_the_previous_settings_for_retry() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::load(dir.path());
        let mut edited = store.config.editor.clone();
        edited.font_size = 17;
        // A competing directory makes replacement fail on every platform.
        fs::create_dir(&store.file).unwrap();
        assert!(store.save_editor(edited.clone()).is_err());
        assert_eq!(store.config.editor, Editor::default());
        fs::remove_dir(&store.file).unwrap();
        store.save_editor(edited.clone()).unwrap();
        assert_eq!(Store::load(dir.path()).config.editor, edited);
    }

    #[test]
    fn audit_bad_saved_layouts_are_preserved_without_discarding_valid_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let good = serde_json::json!({"name":"Boost", "layout":"Automatic", "ratios":{},
            "panes":[{"name":"Table", "kind":"3D", "rom":0, "zoom":100, "raw":false, "chart":false}]});
        let mut bad_pane = good.clone();
        bad_pane["panes"][0]["bounds"] = serde_json::json!({"height":0});
        let bytes = serde_json::to_vec(&serde_json::json!({"editor":{"fontSize":14,
            "layouts":[{}, good, bad_pane, null]}}))
        .unwrap();
        fs::write(&path, &bytes).unwrap();
        let mut store = Store::load(dir.path());
        assert_eq!(store.config.editor.layouts, [good.clone()]);
        assert_eq!(store.config.editor.font_size, 14);
        assert!(store.recovery.is_some());
        assert_eq!(fs::read(&path).unwrap(), bytes);
        store.remember_size((1100, 720)).unwrap();
        assert_eq!(
            fs::read(dir.path().join("settings.unreadable.json")).unwrap(),
            bytes
        );
        let restart = Store::load(dir.path());
        assert_eq!(restart.config.editor.layouts, [good]);
        assert!(restart.recovery.is_none());
    }

    #[test]
    fn draft_order_survives_restart_and_bad_settings_are_not_rewritten_at_startup() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = dir.path().join("settings.json");
        fs::write(&prefs, "malformed").unwrap();
        let mut data = Store::load(dir.path());
        assert_eq!(data.config.editor, Editor::default());
        assert_eq!(fs::read_to_string(&prefs).unwrap(), "malformed");
        let backup = dir.path().join("settings.unreadable.json");
        assert_eq!(fs::read_to_string(&backup).unwrap(), "malformed");
        assert!(data.recovery.is_some());
        assert_eq!(data.window_size(), (1000, 700));
        data.remember_size((1280, 720)).unwrap();
        assert_eq!(fs::read_to_string(&backup).unwrap(), "malformed");
        data.config.editor.font_size = 14;
        data.draft = vec!["a.xml".into(), "b.xdf".into(), "c.xml".into()];
        data.reorder(vec![2, 0]).unwrap();
        assert!(data.reorder(vec![5]).is_err());
        let after = Store::load(dir.path());
        assert_eq!(after.config.editor.font_size, 14);
        assert_eq!(after.window_size(), (1280, 720));
        assert_eq!(
            after.paths(),
            [PathBuf::from("c.xml"), PathBuf::from("a.xml")]
        );
    }
    #[test]
    fn recent_files_keep_last_use_order_and_explicit_definitions() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::load(dir.path());
        for name in ["a", "b", "a"] {
            store
                .remember_file(crate::files::Recent {
                    path: name.into(),
                    explicit: Some(("test.xml".into(), Some("4".into()), None)),
                })
                .unwrap();
        }
        let next = Store::load(dir.path());
        assert_eq!(next.recent().len(), 2);
        assert_eq!(next.recent()[0].path, PathBuf::from("a"));
        assert_eq!(
            next.recent()[1].explicit.as_ref().unwrap().1.as_deref(),
            Some("4")
        );
    }

    #[test]
    fn automatic_is_for_new_profiles_only() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::load(dir.path());
        assert_eq!(store.config.editor.layout, "Automatic");
        fs::write(&store.file, r#"{"definitions":[]}"#).unwrap();
        assert_eq!(Store::load(dir.path()).config.editor.layout, "Studio");
        fs::write(&store.file, r#"{"editor":{"treeWidth":385}}"#).unwrap();
        store = Store::load(dir.path());
        assert_eq!(store.config.editor.layout, "Studio");
        let mut edited = store.config.editor.clone();
        edited.layout = "Stacked".into();
        store.save_editor(edited.clone()).unwrap();
        assert_eq!(Store::load(dir.path()).config.editor, edited);
    }
    #[test]
    fn palettes_and_text_survive_restart_and_old_viridis_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("settings.json"),
            r#"{"editor":{"viridis":true,"fontSize":14}}"#,
        )
        .unwrap();
        let mut store = Store::load(dir.path());
        assert_eq!(store.config.editor.palette, "Viridis");
        let mut edited = store.config.editor.clone();
        edited.ui_size = 125;
        edited.viridis = false;
        edited.palette = "Cividis".into();
        edited.appearance = "High contrast".into();
        store.save_editor(edited.clone()).unwrap();
        assert_eq!(Store::load(dir.path()).config.editor, edited);
    }
    #[test]
    fn invalid_values_keep_valid_definitions() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("settings.json"),r#"{"definitions":["ok.xml"],"editor":{"appearance":"invalid","fontSize":33,"level":0},"gauge_warnings":{"ECT":{"units":"°C","value":"bad","below":false}},"gauge_styles":{"ECT":"Trend","RPM":"invalid"}}"#).unwrap();
        let data = Store::load(dir.path());
        assert_eq!(
            data.config.editor,
            Editor {
                layout: legacy_layout(),
                ..Editor::default()
            }
        );
        assert_eq!(data.paths(), [PathBuf::from("ok.xml")]);
        assert_eq!(data.config.gauge_styles.len(), 1);
        assert!(matches!(data.config.gauge_styles["ECT"], GaugeStyle::Trend));
    }
}
