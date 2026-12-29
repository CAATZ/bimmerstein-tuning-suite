//! The WebView selects session documents by ID. It never supplies a filesystem path.
#[path = "../../../tests/parity/cal1.rs"]
mod cal1;
pub mod imports;
pub mod raw_compare;
#[path = "../../../tests/parity/workspace.rs"]
mod workspace;

use crate::catalog::{self, Opened};
use crate::files::{self, Source};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
use suite_engine::logger;
use suite_engine::{Document, Field, Kind, Target};
use suite_engine::{
    analysis,
    operations::{Calculation, Donor, ImportMode, MathEdit, Operation, Selection},
};

#[derive(Deserialize)]
pub struct Draft {
    selection: Option<Selection>,
    row: Option<usize>,
    col: Option<usize>,
    text: String,
    #[serde(default)]
    raw: bool,
}

fn selected<T>(
    doc: &Document,
    row: Option<usize>,
    col: Option<usize>,
    selection: Option<&Selection>,
    map: impl Fn(Target) -> T,
) -> Result<Vec<T>, String> {
    if let Some(area) = selection {
        return Ok(area
            .positions(doc.table())?
            .map(|(r, c)| map(Target::Cell(r, c)))
            .collect());
    }
    let target = match (row, col) {
        (Some(r), Some(c)) => Target::Cell(r, c),
        (None, Some(c)) => Target::X(c),
        (Some(r), None) => Target::Y(r),
        _ => return Err("Choose a cell or breakpoint.".into()),
    };
    Ok(vec![map(target)])
}

impl Draft {
    fn edits(&self, doc: &Document) -> Result<Vec<(Target, &str)>, String> {
        selected(doc, self.row, self.col, self.selection.as_ref(), |target| {
            (target, self.text.as_str())
        })
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Action {
    Scalar {
        index: usize,
        text: Option<String>,
    },
    Flag {
        offset: usize,
        on: bool,
    },
    Edit {
        draft: Draft,
    },
    Paste {
        row: usize,
        col: usize,
        text: String,
    },
    Save {
        draft: Option<Draft>,
        as_name: Option<String>,
    },
    Transform {
        #[serde(flatten)]
        edit: MathEdit,
    },
    Checkpoint,
    Revert,
    #[serde(rename = "revert_selection")]
    RevertSelection {
        row: Option<usize>,
        col: Option<usize>,
        selection: Option<Selection>,
    },
    Undo,
    Redo,
    Select {
        index: usize,
    },
    RawPaste {
        row: usize,
        col: usize,
        text: String,
    },
    Reopen {
        #[serde(default)]
        discard: bool,
    },
}

#[derive(Serialize)]
struct Flag {
    name: String,
    position: usize,
    on: bool,
    editable: bool,
}

#[derive(Serialize)]
struct SwitchWord {
    current: String,
    saved: String,
    endian: &'static str,
    definition_address: usize,
    offsets: Vec<usize>,
}

#[derive(Default, Serialize)]
pub struct WindowTable {
    unit: String,
    x_unit: String,
    y_unit: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    scalar: Option<(String, f64, bool)>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    flags: Vec<Flag>,
    #[serde(skip_serializing_if = "Option::is_none")]
    word: Option<SwitchWord>,
    x: Vec<Value>,
    y: Vec<Value>,
    cells: Vec<Vec<Value>>,
}

#[derive(Serialize)]
struct Change {
    row: Option<usize>,
    col: Option<usize>,
    value: Value,
}

#[derive(Serialize)]
pub struct View {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    patches: BTreeMap<usize, Vec<Change>>,
    id: usize,
    name: String,
    revision: u64,
    dirty: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pasted: Option<Vec<usize>>,
    undo_depth: usize,
    can_undo: bool,
    can_redo: bool,
    pub(crate) table: String,
    active: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tables: Vec<Entry>,
    dirty_tables: Vec<usize>,
    checkpoints: Vec<usize>,
    since_checkpoint: Vec<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    report: Option<suite_engine::EditReport>,
    choices: Vec<String>,
    choice_bytes: Vec<String>,
    unit: String,
    storage: String,
    // Only integer table data can be edited as raw bit patterns.
    raw_signed: Option<bool>,
    step: f64,
    fine_increment: f64,
    coarse_increment: f64,
    scale: String,
    range: String,
    raw_range: String,
    reference: bool,
    read_only: bool,
    external: bool,
    path: String,
    needs_reference: bool,
    can_reference: bool,
    definition: String,
    definition_path: Option<String>,
    definition_method: Option<&'static str>,
    size: usize,
    checksum: String,
    regions: Vec<suite_engine::checksum::Region>,
    warnings: Vec<String>,
    description: String,
    channels: [Option<String>; 3],
    x_label: String,
    y_label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    folded_volts: Option<Vec<f64>>,
    x_unit: String,
    y_unit: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    flags: Vec<Flag>,
    #[serde(skip_serializing_if = "Option::is_none")]
    word: Option<SwitchWord>,
    x: Vec<Value>,
    y: Vec<Value>,
    cells: Vec<Vec<Value>>,
}

#[derive(Serialize)]
struct Entry {
    address: Option<usize>,
    rows: usize,
    cols: usize,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    section: Option<String>,
    hidden: bool,
    category: String,
    level: usize,
    kind: &'static str,
    locked: bool,
}

#[derive(Serialize)]
struct Value {
    address: Option<usize>,
    definition_address: Option<usize>,
    endian: &'static str,
    raw: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    original_raw: Option<i64>,
    real: f64,
    original_real: f64,
    editable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    change: Option<&'static str>,
    width: usize,
    text: String,
    original: String,
}

#[derive(Serialize)]
pub struct MafDestination {
    flow_unit: Option<&'static str>,
    mode: analysis::MafMode,
    volts_from_definition: bool,
    volts: Vec<f64>,
    preset: Option<&'static str>,
}

struct Rom {
    name: String,
    revision: u64,
    doc: Document,
    source: Option<Source>,
    reference: bool,
}

impl Rom {
    fn flags(&self, index: usize) -> &[(String, usize)] {
        self.source
            .as_ref()
            .and_then(|s| s.flags.get(&index))
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    fn value(&self, index: usize, target: Target) -> Result<Value, String> {
        let t = &self.doc.tables()[index];
        let v = self.doc.read_from(index, target)?;
        let storage = match target {
            Target::X(_) => &t.x.storage,
            Target::Y(_) => &t.y.storage,
            Target::Cell(..) => &t.values.storage,
        };
        Ok(Value {
            real: v.real,
            original_real: v.original_real,
            original_raw: v.original_raw.filter(|_| v.changed),
            // The Qt grid compares stored values, even on descending scales.
            change: v.changed.then_some(if v.raw > v.original_raw {
                "increase"
            } else {
                "decrease"
            }),
            editable: v.editable,
            width: storage.width(),
            endian: storage.endian(),
            address: v.address,
            definition_address: match &self.source {
                Some(source) => source.definition_address(index, target),
                None => v.address, // Synthetic and XDF inspection tables use direct offsets.
            },
            raw: v.raw,
            text: v.text,
            original: v.original,
        })
    }

    fn switch_word(&self, index: usize) -> Option<SwitchWord> {
        let t = &self.doc.tables()[index];
        if !matches!(t.kind, Kind::Switch(_)) {
            return None;
        }
        let word = self
            .source
            .as_ref()
            .and_then(|s| s.flag_word(index, self.doc.bytes().len()));
        let field = word.as_ref().map_or(&t.values, |(_, field)| field);
        let endian = field.storage.endian();
        let (current, saved) = self.doc.word_bytes(field)?;
        let hex = |mut bytes: Vec<u8>| {
            if endian == "little" {
                bytes.reverse();
            }
            bytes.iter().map(|b| format!("{b:02X}")).collect::<String>()
        };
        Some(SwitchWord {
            current: hex(current),
            saved: hex(saved),
            endian,
            definition_address: word.as_ref().map_or_else(
                || {
                    self.source
                        .as_ref()
                        .and_then(|s| s.definition_address(index, Target::Cell(0, 0)))
                        .unwrap_or(field.address)
                },
                |(address, _)| *address,
            ),
            offsets: field.word_offsets()?,
        })
    }

    fn window_table(&self, index: usize) -> Result<WindowTable, String> {
        let t = self.doc.tables().get(index).ok_or("Unknown table.")?;
        Ok(WindowTable {
            unit: t.values.unit.clone(),
            x_unit: t.x.unit.clone(),
            y_unit: t.y.unit.clone(),
            scalar: matches!(t.kind, Kind::Scalar).then(|| {
                (
                    t.values.unit.clone(),
                    t.values.step.abs(),
                    self.doc.can_undo_at(index),
                )
            }),
            word: self.switch_word(index),
            flags: self
                .flags(index)
                .iter()
                .enumerate()
                .map(|(offset, (name, position))| {
                    let v = self.doc.read_from(index + offset, Target::Cell(0, 0))?;
                    Ok::<_, String>(Flag {
                        name: name.clone(),
                        position: *position,
                        on: v.raw == Some(1),
                        editable: v.editable,
                    })
                })
                .collect::<Result<_, _>>()?,
            x: (0..t.cols)
                .map(|c| self.value(index, Target::X(c)))
                .collect::<Result<_, _>>()?,
            y: (0..t.rows)
                .map(|r| self.value(index, Target::Y(r)))
                .collect::<Result<_, _>>()?,
            cells: (0..t.rows)
                .map(|r| {
                    (0..t.cols)
                        .map(|c| self.value(index, Target::Cell(r, c)))
                        .collect()
                })
                .collect::<Result<_, _>>()?,
        })
    }

    // Read the same bytes through each open definition, including mapped axes
    // and curves that lay out the active table's values in a different order.
    fn changes(&self, index: usize, bytes: &[usize]) -> Result<Vec<Change>, String> {
        let t = &self.doc.tables()[index];
        let mut values = Vec::new();
        let mut collect =
            |field: &Field, count: usize, target: &dyn Fn(usize) -> Target| -> Result<(), String> {
                for i in field.affected_cells(count, bytes) {
                    let position = target(i);
                    let (row, col) = match position {
                        Target::X(c) => (None, Some(c)),
                        Target::Y(r) => (Some(r), None),
                        Target::Cell(r, c) => (Some(r), Some(c)),
                    };
                    values.push(Change {
                        row,
                        col,
                        value: self.value(index, position)?,
                    });
                }
                Ok(())
            };
        collect(&t.x, t.cols, &Target::X)?;
        collect(&t.y, t.rows, &Target::Y)?;
        collect(&t.values, t.rows * t.cols, &|i| {
            Target::Cell(i / t.cols, i % t.cols)
        })?;
        Ok(values)
    }

    fn view(&self, id: usize) -> Result<View, String> {
        self.snapshot(id, true, BTreeMap::new())
    }

    // Table names, categories and access levels belong to the definition.
    // Edits return only affected values and the dirty table indices.
    fn snapshot(
        &self,
        id: usize,
        include_directory: bool,
        patches: BTreeMap<usize, Vec<Change>>,
    ) -> Result<View, String> {
        let t = self.doc.table();
        let label = |field: &Field| {
            if field.unit.is_empty() {
                field.name.clone()
            } else {
                format!("{} ({})", field.name, field.unit)
            }
        };
        let WindowTable {
            x,
            y,
            cells,
            flags,
            word,
            ..
        } = if patches.is_empty() {
            self.window_table(self.doc.active())?
        } else {
            WindowTable::default()
        };
        let (choices, choice_bytes) = t
            .switch_choices()
            .map(|(label, bytes)| {
                let hex = bytes
                    .iter()
                    .map(|b| format!("{b:02X}"))
                    .collect::<Vec<_>>()
                    .join(" ");
                (label.to_owned(), hex)
            })
            .unzip();
        let step = t.values.step.abs();
        // Step direction comes from the button or key, even on descending scales.
        let [fine_increment, coarse_increment] = self
            .source
            .as_ref()
            .and_then(|source| source.increments(self.doc.active()))
            .unwrap_or([step, 2. * step])
            .map(f64::abs);
        let (checksum, regions) = self
            .source
            .as_ref()
            .map(|s| s.status(&self.doc))
            .unwrap_or_default();
        let dirty = self.doc.dirty();
        let mut dirty_tables = Vec::new();
        let mut checkpoints = Vec::new();
        let mut since_checkpoint = Vec::new();
        for i in 0..self.doc.tables().len() {
            // A revert point is independent of disk, even when Undo restores every byte.
            if dirty
                && (self.doc.unsaved(i)
                    || (1..self.flags(i).len()).any(|offset| self.doc.unsaved(i + offset)))
            {
                dirty_tables.push(i);
            }
            if self.doc.has_checkpoint(i) {
                checkpoints.push(i);
                if (0..self.flags(i).len().max(1)).any(|offset| self.doc.table_dirty(i + offset)) {
                    since_checkpoint.push(i);
                }
            }
        }
        Ok(View {
            patches,
            flags,
            word,
            id,
            name: self.source.as_ref().map_or_else(
                || self.name.clone(),
                |s| format!("{} · R{}", self.name, s.number),
            ),
            revision: self.revision,
            dirty,
            pasted: None,
            undo_depth: self.doc.undo_depth(),
            can_undo: self.doc.can_undo(),
            reference: self.reference,
            read_only: self.source.as_ref().is_some_and(Source::read_only),
            external: self.source.is_some(),
            path: self
                .source
                .as_ref()
                .map(|s| s.path.display().to_string())
                .unwrap_or_default(),
            needs_reference: self.source.as_ref().is_some_and(Source::needs_reference),
            can_reference: self.source.as_ref().is_some_and(Source::can_reference),
            definition_method: self.source.as_ref().map(|s| {
                if s.chosen_path.is_some() {
                    "Selected from library"
                } else if s.uses_library() {
                    "Automatic library match"
                } else {
                    "Specified definition file"
                }
            }),
            definition_path: self
                .source
                .as_ref()
                .and_then(Source::definition_path)
                .map(|p| p.display().to_string()),
            definition: self
                .source
                .as_ref()
                .map(|s| s.definition.clone())
                .unwrap_or_default(),
            size: self.doc.bytes().len(),
            checksum,
            regions,
            warnings: self
                .source
                .as_ref()
                .map(|s| s.warnings.clone())
                .unwrap_or_default(),
            channels: self
                .source
                .as_ref()
                .map(|s| s.channels(self.doc.active()))
                .unwrap_or_default(),
            description: self
                .source
                .as_ref()
                .and_then(|s| s.descriptions.get(self.doc.active()))
                .cloned()
                .unwrap_or_default(),
            can_redo: self.doc.can_redo(),
            active: self.doc.active(),
            dirty_tables,
            checkpoints,
            since_checkpoint,
            report: None,
            tables: if include_directory {
                self.doc
                    .tables()
                    .iter()
                    .enumerate()
                    .map(|(i, table)| Entry {
                        address: self
                            .source
                            .as_ref()
                            .and_then(|s| s.definition_address(i, Target::Cell(0, 0)))
                            .or_else(|| table.storage_address(Target::Cell(0, 0))),
                        rows: table.rows,
                        cols: table.cols,
                        name: table.values.name.clone(),
                        section: self
                            .source
                            .as_ref()
                            .and_then(|s| s.sections.get(i))
                            .cloned(),
                        hidden: self.source.as_ref().is_some_and(|s| s.hidden(i)),
                        level: self.source.as_ref().map(|s| s.level(i)).unwrap_or(1),
                        category: self
                            .source
                            .as_ref()
                            .and_then(|s| s.categories.get(i))
                            .cloned()
                            .unwrap_or_default(),
                        kind: match table.kind {
                            Kind::Map => "3D",
                            Kind::Curve => "2D",
                            Kind::Scalar => "Scalar",
                            Kind::Switch(_) => "Switch",
                        },
                        locked: table.locked,
                    })
                    .collect()
            } else {
                Vec::new()
            },
            choices,
            choice_bytes,
            raw_signed: t
                .values
                .storage
                .bounds()
                .filter(|&(_, high)| high > 1 && !matches!(t.kind, Kind::Switch(_)))
                .map(|(low, _)| low < 0),
            storage: match t.kind {
                Kind::Switch(_) => format!("{} byte(s)", t.values.storage.width()),
                _ => format!("{:?}", t.values.storage.base()),
            },
            step,
            fine_increment,
            coarse_increment,
            scale: {
                let mut expression = if t.values.step == 1. {
                    "x".into()
                } else {
                    format!("{}*x", t.values.step)
                };
                if t.values.bias != 0. {
                    expression.push_str(&format!("{:+}", t.values.bias));
                }
                expression
            },
            raw_range: t
                .values
                .storage
                .bounds()
                .map(|(lo, hi)| format!("{lo} … {hi}"))
                .unwrap_or_default(),
            range: t
                .values
                .storage
                .bounds()
                .map(|(lo, hi)| {
                    let (lo, hi) = if t.values.step < 0. {
                        (hi, lo)
                    } else {
                        (lo, hi)
                    };
                    let endpoint = |n| {
                        let real = t.values.real(n);
                        let text = t.values.format(real);
                        if text.parse::<f64>().is_ok_and(|v| v != real) {
                            return real.to_string();
                        }
                        text
                    };
                    format!("{} … {}", endpoint(lo), endpoint(hi))
                })
                .unwrap_or_default(),
            table: t.values.name.clone(),
            unit: t.values.unit.clone(),
            x_label: label(&t.x),
            y_label: label(&t.y),
            // Only a unique, storage-matched voltage curve defines a physical
            // coordinate here. Ordinary maps and ambiguous aliases keep X and Y.
            folded_volts: if t.rows > 1
                && t.cols > 1
                && t.rows * t.cols == 256
                && analysis::maf_flow_unit(&t.values.unit).is_some()
            {
                analysis::destination_volts(&self.doc).ok().flatten()
            } else {
                None
            },
            x_unit: t.x.unit.clone(),
            y_unit: t.y.unit.clone(),
            x,
            y,
            cells,
        })
    }
}

#[derive(Serialize)]
pub struct Review {
    token: u64,
    preview: analysis::Preview,
}

#[derive(Deserialize)]
pub struct SourceAdjustment {
    source: Vec<f64>,
    selected: Vec<usize>,
    operation: Operation,
    amount: f64,
}

#[derive(Deserialize)]
pub struct StudioOperation {
    strength: Option<u8>,
    token: Option<u64>,
    source: Vec<f64>,
    operation: String,
    selected: Vec<usize>,
}

#[derive(Serialize)]
pub struct RevisedPreview {
    limited: Vec<analysis::LimitedCell>,
    changed_cells: Vec<usize>,
    token: u64,
    values: Vec<f64>,
    changed: usize,
    can_undo: bool,
    can_redo: bool,
}

#[derive(Serialize)]
pub struct ImageComparison {
    #[serde(flatten)]
    bytes: ByteComparison,
    tables: TableComparison,
}

#[derive(Default, Serialize)]
struct TableComparison {
    equal: Vec<String>,
    different: Vec<String>,
    missing: Vec<String>,
    right_only: Vec<String>,
    pairs: BTreeMap<String, (usize, usize, String)>,
}

impl Rom {
    fn different_parts(&self, i: usize, other: &Self, j: usize) -> String {
        if self.flags(i).is_empty() && other.flags(j).is_empty() {
            return self
                .doc
                .calibration_differences(i, &other.doc, j)
                .join(", ");
        }
        // Compare the original calibrated word once, even if the two
        // definitions expose different subsets or orders of checkboxes.
        let value = |rom: &Self, index| {
            if !rom.flags(index).is_empty() {
                return rom.source.as_ref()?.flag_value(index, rom.doc.bytes());
            }
            let table = &rom.doc.tables()[index];
            if table.rows * table.cols != 1 {
                return None;
            }
            Some(rom.doc.read_from(index, Target::Cell(0, 0)).ok()?.real)
        };
        if value(self, i).is_some_and(|v| Some(v) == value(other, j)) {
            String::new()
        } else {
            "Switch word".into()
        }
    }

    // Python's name lookup keeps the first definition in section priority
    // order. Use the original dimensions before the grid transposes Y curves.
    fn named_tables(&self) -> impl Iterator<Item = (&str, (usize, bool))> {
        let mut seen = std::collections::HashSet::new();
        let mut next = 0;
        self.doc
            .tables()
            .iter()
            .enumerate()
            .filter_map(move |(i, t)| {
                if i < next {
                    return None;
                }
                next = i + self.flags(i).len();
                let original = self
                    .source
                    .as_ref()
                    .and_then(|s| s.definition_table(i))
                    .unwrap_or(t);
                let mut name = original.values.name.as_str();
                if let Some(section) = self.source.as_ref().and_then(|s| s.sections.get(i)) {
                    name = name.strip_suffix(&format!(" [{section}]")).unwrap_or(name);
                }
                let vertical = original.kind == Kind::Curve && original.cols == 1;
                seen.insert(name).then_some((name, (i, vertical)))
            })
    }
}

pub type ByteDiff = (usize, Option<u8>, Option<u8>);
#[derive(Serialize)]
struct ByteComparison {
    blocks: usize,
    last: Option<usize>,
    different: usize,
    sizes: [usize; 2],
    first: Option<usize>,
}

fn filename(path: &Path) -> Result<String, String> {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(String::from)
        .ok_or("Choose a file with a valid name.".into())
}

pub enum CorrectionSource {
    Recent(Box<logger::View>),
    Recording(logger::Interval),
}

struct Pending {
    owner: usize,
    revision: u64,
    preview: analysis::Preview,
    replay: Option<CorrectionSource>,
}

fn same_replay(a: &logger::View, b: &logger::View) -> bool {
    b.connected
        && !b.playing
        && b.error.is_empty()
        && a.session == b.session
        && a.source == b.source
        && a.count == b.count
        && a.ecu == b.ecu
        && a.rows
            .iter()
            .map(|r| (&r.id, &r.units))
            .eq(b.rows.iter().map(|r| (&r.id, &r.units)))
        && a.samples
            .iter()
            .map(|s| (s.timestamp_ms, &s.values))
            .eq(b.samples.iter().map(|s| (s.timestamp_ms, &s.values)))
}

pub struct Session {
    donors: imports::Donors,
    serial: u64,
    generation: u64,
    review: Option<Pending>,
    choosing: Option<catalog::Pending>,
    dir: PathBuf,
    roms: Vec<Rom>,
    last_number: usize,
}

impl Session {
    pub fn empty(dir: &Path) -> Self {
        Self {
            donors: imports::Donors::default(),
            serial: 0,
            generation: 0,
            review: None,
            choosing: None,
            dir: dir.to_owned(),
            roms: Vec::new(),
            last_number: 0,
        }
    }

    /// Import only the explicitly requested tables into a disposable comparison document.
    /// Native arguments, never WebView input. No file operation targets the source.
    pub fn inspect(
        &mut self,
        definition: &Path,
        image: &Path,
        names: &[String],
    ) -> Result<(), String> {
        if names.is_empty() {
            return Err("Choose at least one table for inspection.".into());
        }
        let bytes = fs::read(image).map_err(|e| e.to_string())?;
        let xml = fs::read_to_string(definition).map_err(|e| e.to_string())?;
        let def = suite_engine::xdf::parse(&xml)?;
        def.validate_image(&bytes, false)?;
        let mut tables = Vec::new();
        for name in names {
            let mut matching = def.tables.iter().filter(|t| t.values.name == *name);
            let table = matching
                .next()
                .ok_or_else(|| format!("Missing table {name}."))?
                .clone();
            if matching.next().is_some() {
                return Err(format!("Ambiguous table {name}."));
            }
            tables.push(table);
        }
        let doc = files::for_editor(bytes, tables)?;
        let name = "Reference comparison.bin";
        fs::File::create_new(self.dir.join(name))
            .and_then(|mut file| file.write_all(doc.bytes()))
            .map_err(|e| e.to_string())?;
        self.roms.push(Rom {
            name: name.into(),
            revision: 0,
            doc,
            reference: true,
            source: None,
        });
        Ok(())
    }

    pub fn new(dir: &Path) -> io::Result<Self> {
        let mut roms = Vec::new();
        for (name, second) in [("cal1.bin", false), ("cal1b.bin", true)] {
            let path = dir.join(name);
            fs::File::create_new(&path)?.write_all(&cal1::image(second))?;
            let doc = cal1::open(fs::read(&path)?).map_err(io::Error::other)?;
            roms.push(Rom {
                name: name.into(),
                revision: 0,
                doc,
                reference: false,
                source: None,
            });
        }
        let path = dir.join(workspace::NAME);
        fs::File::create_new(&path)?.write_all(&workspace::image())?;
        roms.push(Rom {
            name: workspace::NAME.into(),
            revision: 0,
            reference: false,
            source: None,
            doc: Document::with_tables(fs::read(path)?, workspace::tables())
                .map_err(io::Error::other)?,
        });
        Ok(Self {
            roms,
            ..Self::empty(dir)
        })
    }

    pub fn ensure_saved_for_install(&self) -> Result<(), String> {
        if self.roms.iter().any(|rom| rom.doc.dirty()) {
            return Err("Save or resolve the remaining ROM edits before installing.".into());
        }
        Ok(())
    }

    pub fn documents(&self) -> Result<Vec<View>, String> {
        self.roms
            .iter()
            .enumerate()
            .map(|(id, rom)| rom.view(id))
            .collect()
    }

    pub fn window_table(
        &self,
        id: usize,
        revision: u64,
        index: usize,
    ) -> Result<Option<WindowTable>, String> {
        let rom = self.roms.get(id).ok_or("Unknown document.")?;
        // An edit immediately followed by Save can overtake a background repaint.
        // Its replacement is already on the way. Never display stale bytes or
        // overwrite the save result with an error from the obsolete read.
        if revision < rom.revision {
            return Ok(None);
        }
        if revision != rom.revision {
            return Err("This document has changed. Refresh the window.".into());
        }
        rom.window_table(index).map(Some)
    }

    pub fn load_catalog(
        &mut self,
        paths: &[PathBuf],
        image: &Path,
        reference: Option<&Path>,
    ) -> Result<Opened, String> {
        self.choosing = None;
        if let Some(id) = self.open_path(image) {
            return self.reuse(id, reference).map(Opened::ready);
        }
        self.resolve_catalog(paths, image, reference, None)
    }

    pub fn reload_image(
        &mut self,
        paths: &[PathBuf],
        id: usize,
        revision: u64,
        table: &str,
        discard: bool,
    ) -> Result<Opened, String> {
        self.choosing = None;
        let rom = self.current(id, revision, table)?;
        if rom.doc.dirty() && !discard {
            return Err("Save or discard changes before reloading.".into());
        }
        if let Some(source) = &rom.source
            && source.uses_library()
            && !paths.is_empty()
        {
            let path = source.path.clone();
            return self.resolve_catalog(paths, &path, None, Some((id, revision)));
        }
        self.run(id, revision, table, Action::Reopen { discard })
            .map(Opened::ready)
    }

    fn resolve_catalog(
        &mut self,
        paths: &[PathBuf],
        image: &Path,
        reference: Option<&Path>,
        replacing: Option<(usize, u64)>,
    ) -> Result<Opened, String> {
        let bytes = files::read(image)?;
        match catalog::resolve(paths, &bytes)? {
            catalog::Selection::Auto(definition) => {
                let (source, doc) = files::load_selected(definition, image, bytes, reference)?;
                self.register(source, doc, replacing).map(Opened::ready)
            }
            catalog::Selection::Choose(choices, multiple) => {
                let labels = choices.iter().map(|c| c.label.clone()).collect();
                self.choosing = Some(catalog::Pending {
                    image: image.to_owned(),
                    replacing,
                    reference: reference.map(Path::to_owned),
                    choices,
                });
                Ok(Opened {
                    image: Some(image.to_owned()),
                    view: None,
                    choices: labels,
                    multiple,
                })
            }
        }
    }

    pub fn choose_catalog(&mut self, index: usize) -> Result<View, String> {
        let pending = self
            .choosing
            .as_ref()
            .ok_or("Open a ROM to choose a definition.")?;
        let choice = pending
            .choices
            .get(index)
            .ok_or("Choose a definition from the list.")?;
        let definition = choice.select()?;
        let bytes = files::read(&pending.image)?;
        let (mut source, doc) = files::load_selected(
            definition,
            &pending.image,
            bytes,
            pending.reference.as_deref(),
        )?;
        source.chosen_path = Some(choice.path.clone());
        let view = self.register(source, doc, pending.replacing)?;
        self.choosing = None;
        Ok(view)
    }

    // Duplicate paths retain unsaved state. Native handles never traverse IPC.
    pub fn load(
        &mut self,
        definition: &Path,
        image: &Path,
        xmlid: Option<&str>,
        frame: Option<usize>,
        reference: Option<&Path>,
    ) -> Result<View, String> {
        self.choosing = None;
        if let Some(id) = self.open_path(image) {
            return self.reuse(id, reference);
        }
        let (source, doc) = files::load(definition, image, xmlid, frame, reference)?;
        self.register(source, doc, None)
    }

    fn reuse(&mut self, id: usize, reference: Option<&Path>) -> Result<View, String> {
        let rom = &self.roms[id];
        if let Some(full) = reference {
            let table = rom.doc.table().values.name.clone();
            return self.attach_reference(id, rom.revision, &table, full);
        }
        rom.view(id)
    }

    fn register(
        &mut self,
        mut source: Source,
        doc: Document,
        replacing: Option<(usize, u64)>,
    ) -> Result<View, String> {
        let name = filename(&source.path)?;
        let (id, revision) = if let Some((id, revision)) = replacing {
            let previous = self
                .roms
                .get(id)
                .filter(|r| r.revision == revision)
                .and_then(|r| r.source.as_ref())
                .ok_or("The ROM changed while choosing a definition.")?;
            if previous.read_only() && !source.read_only() {
                return Err("Read-only inspection changed. Reopen the image to edit it.".into());
            }
            source.restore_reference(&doc, previous);
            source.number = previous.number;
            (id, revision + 1)
        } else {
            self.last_number += 1;
            source.number = self.last_number;
            (self.roms.len(), self.generation)
        };
        let rom = Rom {
            name,
            revision,
            doc,
            reference: false,
            source: Some(source),
        };
        let view = rom.view(id)?;
        if replacing.is_some() {
            self.roms[id] = rom;
        } else {
            self.roms.push(rom);
        }
        Ok(view)
    }

    fn open_path(&self, path: &Path) -> Option<usize> {
        self.roms.iter().position(|rom| {
            rom.source
                .as_ref()
                .is_some_and(|s| suite_engine::same_path(&s.path, path))
        })
    }

    // An attached reference can be in use without being an open document.
    fn protect_other_references(&self, id: usize, path: &Path) -> Result<(), String> {
        for (other, rom) in self.roms.iter().enumerate() {
            if other != id
                && let Some(source) = &rom.source
            {
                source.protect_reference(path)?;
            }
        }
        Ok(())
    }

    pub fn recent(&self, id: usize) -> Option<files::Recent> {
        self.roms.get(id)?.source.as_ref().map(Source::recent)
    }
    pub fn disk_changes(&self) -> Vec<usize> {
        self.roms
            .iter()
            .enumerate()
            .filter_map(|(i, r)| r.source.as_ref()?.changed_on_disk().then_some(i))
            .collect()
    }
    pub fn save_copy(
        &self,
        id: usize,
        revision: u64,
        table: &str,
        path: &Path,
    ) -> Result<String, String> {
        let rom = self.current(id, revision, table)?;
        if self.open_path(path).is_some() {
            return Err("Choose a copy name separate from the open files.".into());
        }
        self.protect_other_references(id, path)?;
        let source = rom.source.as_ref().ok_or("Choose an imported ROM.")?;
        source.copy_to(&rom.doc, path)
    }
    pub fn save_path(&self, id: usize) -> Result<PathBuf, String> {
        self.roms
            .get(id)
            .and_then(|rom| rom.source.as_ref())
            .map(|s| s.path.clone())
            .ok_or("Choose an imported ROM.".into())
    }

    pub fn preview_math(
        &self,
        id: usize,
        revision: u64,
        table: &str,
        edit: &MathEdit,
    ) -> Result<Calculation, String> {
        self.current(id, revision, table)?.doc.preview_math(edit)
    }

    pub fn shared_tables(
        &self,
        id: usize,
        revision: u64,
        table: &str,
        row: Option<usize>,
        col: Option<usize>,
    ) -> Result<Vec<usize>, String> {
        let at = match (row, col) {
            (Some(r), Some(c)) => Target::Cell(r, c),
            (Some(r), None) => Target::Y(r),
            (None, Some(c)) => Target::X(c),
            _ => return Ok(vec![]),
        };
        self.current(id, revision, table)?.doc.shared_tables(at)
    }

    pub fn history(
        &self,
        id: usize,
        revision: u64,
        table: &str,
    ) -> Result<Vec<(&'static str, usize)>, String> {
        Ok(self
            .current(id, revision, table)?
            .doc
            .undo_steps()
            .collect())
    }

    pub fn table_text(&self, id: usize, revision: u64, table: &str) -> Result<String, String> {
        self.current(id, revision, table)?.doc.table_text()
    }

    pub fn descriptions(&self) -> Vec<&[String]> {
        self.roms
            .iter()
            .map(|rom| {
                rom.source
                    .as_ref()
                    .map_or(&[][..], |s| s.descriptions.as_slice())
            })
            .collect()
    }

    fn current(&self, id: usize, revision: u64, table: &str) -> Result<&Rom, String> {
        let rom = self.roms.get(id).ok_or("Unknown document.")?;
        if rom.revision != revision || rom.doc.table().values.name != table {
            return Err("This table has changed. Select it again before editing.".into());
        }
        Ok(rom)
    }

    pub fn attach_reference(
        &mut self,
        id: usize,
        revision: u64,
        table: &str,
        path: &Path,
    ) -> Result<View, String> {
        self.current(id, revision, table)?;
        let rom = &mut self.roms[id];
        rom.source
            .as_mut()
            .ok_or("Choose an imported ROM.")?
            .attach_reference(&rom.doc, path)?;
        self.saved_view(id, false)
    }

    pub fn close(
        &mut self,
        id: usize,
        revision: u64,
        table: &str,
        discard: bool,
    ) -> Result<u64, String> {
        let rom = self.current(id, revision, table)?;
        if rom.doc.dirty() && !discard {
            return Err("Save or discard your changes before closing this ROM.".into());
        }
        // Removing one position can reuse several IDs. A new revision must exceed
        // every old revision, including that of the removed document.
        self.generation = self.roms.iter().map(|r| r.revision).max().unwrap() + 1;
        self.roms.remove(id);
        for remaining in &mut self.roms {
            remaining.revision = self.generation;
        }
        self.review = None;
        // Surviving documents keep their definitions, selections and table values.
        Ok(self.generation)
    }

    pub fn export(
        &mut self,
        id: usize,
        revision: u64,
        table: &str,
        draft: Option<Draft>,
        path: &Path,
    ) -> Result<View, String> {
        self.current(id, revision, table)?;
        let name = filename(path)?;
        if self.open_path(path).is_some_and(|other| other != id) {
            return Err("That file is already open. Choose another name.".into());
        }
        self.protect_other_references(id, path)?;
        let rom = &mut self.roms[id];
        let pending = draft
            .as_ref()
            .map(|d| d.edits(&rom.doc))
            .transpose()?
            .unwrap_or_default();
        let raw = draft.as_ref().is_some_and(|d| d.raw);
        let source = rom.source.as_mut().ok_or("Choose an imported ROM.")?;
        source.save(&mut rom.doc, pending, raw, Some(path))?;
        rom.name = name;
        self.saved_view(id, draft.is_some())
    }

    // A draft-free Save (including its reference selection) leaves Studio edits local.
    fn saved_view(&mut self, id: usize, had_draft: bool) -> Result<View, String> {
        let rom = &mut self.roms[id];
        if !had_draft
            && let Some(review) = &mut self.review
            && review.owner == id
            && review.revision == rom.revision
            && review.preview.refresh_after_save(&rom.doc)
        {
            review.revision += 1;
        }
        rom.revision += 1;
        rom.view(id)
    }

    pub fn maf_destination(
        &self,
        id: usize,
        revision: u64,
        table: &str,
    ) -> Result<MafDestination, String> {
        let rom = self.current(id, revision, table)?;
        let mode = analysis::maf_mode(&rom.doc)?;
        let volts = analysis::destination_volts(&rom.doc)?;
        Ok(MafDestination {
            flow_unit: analysis::maf_flow_unit(&rom.doc.table().values.unit),
            mode,
            volts_from_definition: volts.is_some(),
            volts: volts.unwrap_or_else(analysis::canonical_volts),
            preset: rom.source.as_ref().and_then(Source::maf_preset),
        })
    }

    pub fn preview(
        &mut self,
        id: usize,
        revision: u64,
        table: &str,
        request: &analysis::Request,
    ) -> Result<Review, String> {
        let preview = analysis::preview(&self.current(id, revision, table)?.doc, request)?;
        if request.operation == "padding" {
            // Detection only queries the region. Token zero never owns a review.
            return Ok(Review { token: 0, preview });
        }
        Ok(self.remember(id, revision, preview, None))
    }

    pub fn preview_correction(
        &mut self,
        id: usize,
        revision: u64,
        table: &str,
        report: &analysis::corrections::Report,
        source: CorrectionSource,
    ) -> Result<Review, String> {
        self.review = None;
        let preview =
            analysis::corrections::preview(&self.current(id, revision, table)?.doc, report)?;
        Ok(self.remember(id, revision, preview, Some(source)))
    }

    fn remember(
        &mut self,
        owner: usize,
        revision: u64,
        preview: analysis::Preview,
        replay: Option<CorrectionSource>,
    ) -> Review {
        self.serial += 1;
        self.review = Some(Pending {
            owner,
            revision,
            preview: preview.clone(),
            replay,
        });
        Review {
            token: self.serial,
            preview,
        }
    }

    fn pending(
        &mut self,
        id: usize,
        revision: u64,
        table: &str,
        token: u64,
    ) -> Result<(&mut Rom, &mut Pending), String> {
        self.current(id, revision, table)?;
        let review = self.review.as_mut().ok_or("Preview the result first.")?;
        if review.owner != id || review.revision != revision || token != self.serial {
            return Err("The preview expired. Review it again.".into());
        }
        Ok((&mut self.roms[id], review))
    }

    pub fn discard_preview(&mut self, token: u64) {
        if token == self.serial {
            self.review = None;
        }
    }

    fn studio_result(
        &mut self,
        id: usize,
        revision: u64,
        table: &str,
        token: u64,
    ) -> Result<(&Document, &mut analysis::Preview), String> {
        let (rom, review) = self.pending(id, revision, table, token)?;
        if review.replay.is_some() {
            return Err("A logger correction cannot be edited in Map Studio.".into());
        }
        Ok((&rom.doc, &mut review.preview))
    }

    pub fn adjust_studio(
        &self,
        id: usize,
        revision: u64,
        table: &str,
        request: &SourceAdjustment,
    ) -> Result<analysis::AdjustedSource, String> {
        let rom = self.current(id, revision, table)?;
        analysis::adjust_source(
            &rom.doc,
            &request.source,
            &request.selected,
            request.operation,
            request.amount,
        )
    }

    pub fn studio_operation(
        &mut self,
        id: usize,
        revision: u64,
        table: &str,
        request: StudioOperation,
    ) -> Result<analysis::Output, String> {
        if let Some(token) = request.token {
            let (doc, preview) = self.studio_result(id, revision, table, token)?;
            preview.result_review(
                doc,
                &request.operation,
                request.selected,
                request.strength.unwrap_or(100),
            )
        } else {
            let rom = self.current(id, revision, table)?;
            if request.operation == "edit" {
                // Validate the local Source without replacing a pending Result or its Undo.
                let checked = analysis::preview(
                    &rom.doc,
                    &analysis::Request {
                        operation: request.operation,
                        source: request.source,
                        selected: request.selected,
                        ..Default::default()
                    },
                )?;
                return Ok(analysis::Output {
                    values: checked.values,
                    marked: checked.marked,
                    limited: checked.limited,
                });
            }
            analysis::source_review(
                &rom.doc,
                request.source,
                &request.operation,
                request.selected,
                request.strength.unwrap_or(100),
            )
        }
    }

    pub fn revise_preview(
        &mut self,
        id: usize,
        revision: u64,
        table: &str,
        token: u64,
        action: analysis::ResultAction,
    ) -> Result<RevisedPreview, String> {
        let (doc, p) = self.studio_result(id, revision, table, token)?;
        p.revise(doc, action)?;
        let updated = RevisedPreview {
            token: token + 1,
            values: p.values.clone(),
            limited: p.limited.clone(),
            changed_cells: p.changed_cells.clone(),
            changed: p.changed,
            can_undo: p.can_undo(),
            can_redo: p.can_redo(),
        };
        self.serial = updated.token;
        Ok(updated)
    }

    pub fn apply_preview(
        &mut self,
        id: usize,
        revision: u64,
        table: &str,
        token: u64,
        replay: &mut logger::Replay,
    ) -> Result<View, String> {
        let (rom, review) = self.pending(id, revision, table, token)?;
        if let Some(source) = &review.replay {
            // A CSV interval has immutable samples, independent of the playback cursor.
            let current = match source {
                CorrectionSource::Recording(interval) => replay.interval(interval).is_ok(),
                CorrectionSource::Recent(previous) => {
                    same_replay(previous, &replay.update(logger::Action::Status)?)
                }
            };
            if !current {
                self.review = None;
                return Err("Logger samples changed. Calculate the correction again.".into());
            }
        }
        analysis::apply(&mut rom.doc, &review.preview)?;
        if review.preview.changed != 0 {
            rom.revision += 1;
        }
        self.review = None;
        self.roms[id].view(id)
    }

    fn compared_rom(&self, id: usize, revision: u64) -> Result<&Rom, String> {
        self.roms
            .get(id)
            .filter(|r| r.revision == revision)
            .ok_or_else(|| "An image changed. Select the files again.".into())
    }
    pub fn diff_bytes(
        &self,
        id: usize,
        revision: u64,
        source: usize,
        source_revision: u64,
        start: usize,
    ) -> Result<Vec<ByteDiff>, String> {
        let a = self.compared_rom(id, revision)?.doc.bytes();
        let b = self.compared_rom(source, source_revision)?.doc.bytes();
        Ok(raw_compare::page(a, b, start))
    }

    pub fn compare_images(
        &self,
        id: usize,
        revision: u64,
        source: usize,
        source_revision: u64,
    ) -> Result<ImageComparison, String> {
        let left = self.compared_rom(id, revision)?;
        let right = self.compared_rom(source, source_revision)?;
        let mut names = right.named_tables().collect::<BTreeMap<_, _>>();
        let mut tables = TableComparison::default();
        for (name, (i, vertical)) in left.named_tables() {
            let Some((j, other_vertical)) = names.remove(name) else {
                tables.missing.push(name.into());
                continue;
            };
            let detail = if vertical != other_vertical {
                "Orientation".into()
            } else {
                left.different_parts(i, right, j)
            };
            let group = if detail.is_empty() {
                &mut tables.equal
            } else {
                &mut tables.different
            };
            group.push(name.to_owned());
            tables.pairs.insert(name.to_owned(), (i, j, detail));
        }
        tables.right_only = names.into_keys().map(str::to_owned).collect();
        Ok(ImageComparison {
            tables,
            bytes: Self::compare_bytes(left.doc.bytes(), right.doc.bytes()),
        })
    }

    fn compare_bytes(a: &[u8], b: &[u8]) -> ByteComparison {
        let mut first = None;
        let mut last = None;
        let mut blocks = 0;
        let mut different = 0;
        for i in 0..a.len().max(b.len()) {
            if a.get(i) != b.get(i) {
                first.get_or_insert(i);
                if last.is_none_or(|n| n + 1 != i) {
                    blocks += 1;
                }
                last = Some(i);
                different += 1;
            }
        }
        ByteComparison {
            last,
            blocks,
            different,
            sizes: [a.len(), b.len()],
            first,
        }
    }

    #[cfg(test)]
    pub fn open(&self, id: usize) -> Result<View, String> {
        self.roms.get(id).ok_or("Choose an open ROM.")?.view(id)
    }

    pub fn run(
        &mut self,
        id: usize,
        revision: u64,
        table: &str,
        action: Action,
    ) -> Result<View, String> {
        self.run_with_windows(id, revision, table, action, &[])
    }

    pub fn run_with_windows(
        &mut self,
        id: usize,
        revision: u64,
        table: &str,
        action: Action,
        windows: &[usize],
    ) -> Result<View, String> {
        let current = self.current(id, revision, table)?;
        if matches!(action, Action::Save { .. })
            && let Some(source) = &current.source
        {
            self.protect_other_references(id, &source.path)?;
        }
        if let Action::Save {
            as_name: Some(name),
            ..
        } = &action
        {
            if self.roms.iter().enumerate().any(|(other, rom)| {
                other != id && rom.source.is_none() && rom.name.eq_ignore_ascii_case(name)
            }) {
                return Err("That file is already open. Choose another name.".into());
            }
            if !matches!(name.as_str(), "cal1.bin" | "cal1b.bin" | "copy.bin") {
                return Err("Choose a temporary CAL1 destination.".into());
            }
        }
        let rom = &mut self.roms[id];
        let mut pasted = None;
        let mut report = None;
        let edited = match &action {
            Action::Undo => Some(true),
            Action::Edit { .. }
            | Action::RevertSelection { .. }
            | Action::Redo
            | Action::Paste { .. }
            | Action::RawPaste { .. }
            | Action::Transform { .. } => Some(false),
            _ => None,
        };
        match action {
            Action::Scalar { index, text } => {
                if !rom
                    .doc
                    .tables()
                    .get(index)
                    .is_some_and(|t| matches!(t.kind, Kind::Scalar))
                {
                    return Err("Select a scalar.".into());
                }
                // Keep the original grid active on both success and input errors.
                let active = rom.doc.active();
                rom.doc.select(index)?;
                let edited = match text {
                    Some(value) => rom
                        .doc
                        .edit_report([(Target::Cell(0, 0), value.as_str())], false)
                        .map(Some),
                    None => rom.doc.undo().map(|_| None),
                };
                rom.doc.select(active)?;
                report = edited?;
            }
            Action::Transform { edit } => report = Some(rom.doc.apply_math(&edit)?),
            Action::RevertSelection {
                row,
                col,
                selection,
            } => {
                let targets = selected(&rom.doc, row, col, selection.as_ref(), |t| t)?;
                rom.doc.revert_selection(targets)?;
            }
            Action::Flag { offset, on } => {
                if offset >= rom.flags(rom.doc.active()).len() {
                    return Err("Unknown flag.".into());
                }
                rom.doc.edit_flag(rom.doc.active() + offset, on)?;
            }
            Action::Checkpoint | Action::Revert => {
                let count = rom.flags(rom.doc.active()).len().max(1);
                if matches!(action, Action::Checkpoint) {
                    rom.doc.set_revert_points(count)?;
                } else {
                    rom.doc.revert_group(count)?;
                }
                rom.doc.clear_undo_history();
            }
            Action::Select { index } => rom.doc.select(index)?,
            Action::Edit { draft } => {
                report = Some(rom.doc.edit_report(draft.edits(&rom.doc)?, draft.raw)?)
            }
            Action::RawPaste { row, col, text } => {
                let (targets, details) =
                    rom.doc.paste_report(Target::Cell(row, col), &text, true)?;
                pasted = Some(targets);
                report = Some(details);
            }
            Action::Paste { row, col, text } => {
                let (targets, details) =
                    rom.doc.paste_report(Target::Cell(row, col), &text, false)?;
                pasted = Some(targets);
                report = Some(details);
            }
            Action::Redo => rom.doc.redo()?,
            Action::Undo => rom.doc.undo()?,
            Action::Save { draft, as_name } => {
                if rom.reference {
                    return Err("Reference comparison only. Saving is disabled.".into());
                }
                let name = as_name.unwrap_or_else(|| rom.name.clone());
                let pending = draft
                    .as_ref()
                    .map(|d| d.edits(&rom.doc))
                    .transpose()?
                    .unwrap_or_default();
                let raw = draft.as_ref().is_some_and(|d| d.raw);
                if let Some(source) = &mut rom.source {
                    source.save(&mut rom.doc, pending, raw, None)?;
                    return self.saved_view(id, draft.is_some());
                }
                rom.doc.persist(pending, raw, None, |bytes, _| {
                    suite_engine::write_file(&self.dir.join(&name), bytes)
                })?;
                rom.name = name;
                return self.saved_view(id, draft.is_some());
            }
            Action::Reopen { discard } => {
                if rom.doc.dirty() && !discard {
                    return Err("Save or discard changes before reloading.".into());
                }
                if let Some(source) = &mut rom.source {
                    rom.doc = source.reload()?;
                    rom.revision += 1;
                    return rom.view(id);
                } else {
                    let bytes = fs::read(self.dir.join(&rom.name)).map_err(|e| e.to_string())?;
                    if bytes.len() != rom.doc.bytes().len() {
                        return Err("Image size changed.".into());
                    }
                    let mut fresh = Document::with_tables(bytes, rom.doc.tables().to_vec())?;
                    fresh.select(rom.doc.active())?;
                    rom.doc = fresh;
                }
            }
        }
        rom.revision += 1;
        let mut patches = BTreeMap::new();
        if !matches!(rom.doc.table().kind, Kind::Switch(_))
            && let Some(bytes) = edited.and_then(|undo| rom.doc.last_edit_bytes(undo))
        {
            for index in std::iter::once(rom.doc.active()).chain(windows.iter().copied()) {
                if index < rom.doc.tables().len() && !patches.contains_key(&index) {
                    patches.insert(index, rom.changes(index, &bytes)?);
                }
            }
        }
        let mut view = rom.snapshot(id, false, patches)?;
        view.pasted = pasted;
        view.report = report;
        Ok(view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_scalar_keeps_active_table_and_own_undo() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let a = session.open(2).unwrap();
        let edit = |s: &str| Action::Scalar {
            index: 2,
            text: Some(s.to_owned()),
        };
        assert!(session.run(2, a.revision, &a.table, edit("oops")).is_err());
        let b = session.run(2, a.revision, &a.table, edit("1.233")).unwrap();
        assert_eq!(a.table, b.table);
        assert!(b.dirty && !b.can_undo && b.dirty_tables.contains(&2));
        assert_eq!(
            session.roms[2]
                .doc
                .read_from(2, Target::Cell(0, 0))
                .unwrap()
                .raw,
            Some(1233)
        );
        let reset = session
            .run(
                2,
                b.revision,
                &a.table,
                Action::Scalar {
                    index: 2,
                    text: None,
                },
            )
            .unwrap();
        assert!(!reset.dirty);
    }

    fn raw_draft(text: &str) -> Draft {
        Draft {
            selection: None,
            row: Some(0),
            col: Some(0),
            text: text.into(),
            raw: true,
        }
    }

    #[test]
    fn only_paste_replies_include_the_touched_cells_independently_of_undo_depth() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let action = Action::Paste {
            row: 0,
            col: 0,
            text: "[Selection3D]\n-16.50\tx\nx\t7.50".into(),
        };
        let pasted = session.run(0, 0, "Ignition", action).unwrap();
        assert_eq!(pasted.pasted, Some(vec![0, 3]));
        assert_eq!(pasted.undo_depth, 1);
        let same = Action::RawPaste {
            row: 1,
            col: 0,
            text: "30\t42".into(),
        };
        let raw = session.run(0, pasted.revision, "Ignition", same).unwrap();
        assert_eq!(raw.pasted, Some(vec![2, 3]));
        assert_eq!(raw.undo_depth, 1);
        let undo = session
            .run(0, raw.revision, "Ignition", Action::Undo)
            .unwrap();
        let reply = serde_json::to_value(undo).unwrap();
        assert!(reply.get("pasted").is_none());
        assert_eq!(reply["undo_depth"], 0);
    }

    #[test]
    fn copy_and_disk_events_do_not_replace_the_open_file_or_undo_state() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Session::empty(dir.path());
        let (image, def, copy) = (
            dir.path().join("test.bin"),
            dir.path().join("test.xml"),
            dir.path().join("test copy.bin"),
        );
        fs::write(&image, b"OK00").unwrap();
        fs::write(&def, TEST_XML).unwrap();
        let a = s.load(&def, &image, None, None, None).unwrap();
        let b = s
            .run(
                0,
                a.revision,
                &a.table,
                Action::Edit {
                    draft: raw_draft("42"),
                },
            )
            .unwrap();
        assert!(s.save_copy(0, b.revision, &a.table, &image).is_err());
        assert_eq!(
            s.save_copy(0, b.revision, &a.table, &copy).unwrap(),
            "No checksum method for this definition"
        );
        assert_eq!(fs::read(&image).unwrap(), b"OK00");
        assert_eq!(fs::read(&copy).unwrap(), b"OK*0");
        assert_eq!(s.save_path(0).unwrap(), image);
        assert!(s.current(0, b.revision, &a.table).unwrap().doc.can_undo());
        assert!(s.open(0).unwrap().dirty && s.disk_changes().is_empty());
        fs::write(&image, b"changed").unwrap();
        assert_eq!(s.disk_changes(), vec![0]);
        let c = s.load(&def, &copy, None, None, None).unwrap();
        assert!(s.save_copy(0, b.revision, &a.table, &copy).is_err());
        s.close(0, b.revision, &a.table, true).unwrap();
        assert_eq!(s.open(0).unwrap().name, c.name);
    }

    #[test]
    fn export_rejects_non_integer_raw_drafts_before_writing_or_advancing_the_revision() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let image = dir.path().join("example.bin");
        let output = dir.path().join("export.bin");
        let def = dir.path().join("example.xml");
        fs::write(&image, b"OK00").unwrap();
        fs::write(&def, TEST_XML).unwrap();
        let v = session.load(&def, &image, None, None, None).unwrap();
        for text in ["1.6", "1e9", "NaN"] {
            assert!(
                session
                    .export(v.id, v.revision, &v.table, Some(raw_draft(text)), &output)
                    .is_err()
            );
            assert!(!output.exists());
            let same = session.current(v.id, v.revision, &v.table).unwrap();
            assert!(!same.doc.dirty());
        }
        session
            .export(v.id, v.revision, &v.table, Some(raw_draft("9")), &output)
            .unwrap();
        assert_eq!(fs::read(&output).unwrap(), b"OK\x090");
        assert_eq!(fs::read(&image).unwrap(), b"OK00");
    }

    const TEST_XML: &str = r#"<rom><romid><xmlid>TEST</xmlid><internalidaddress>0</internalidaddress>
        <internalidstring>OK</internalidstring></romid>
        <table name="Unit" type="1D" storageaddress="2"/></rom>"#;

    #[test]
    fn inspector_keeps_definition_offsets_for_a_transposed_curve_in_a_full_image() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::empty(dir.path());
        let xml = dir.path().join("curve.xml");
        let bin = dir.path().join("full.bin");
        fs::write(&xml, r#"<rom><romid><xmlid>TEST</xmlid><submodel>MS41.1</submodel>
          <internalidaddress>10</internalidaddress><internalidstring>OK</internalidstring><filesize>24kb</filesize></romid>
          <table name="Curve" type="2D" sizey="2" storageaddress="3FFF" storagetype="uint16" endian="big">
            <scaling expression="x*2" format="0x0000"/>
            <table type="Y Axis" name="Load" storageaddress="201" storagetype="uint16" endian="little"/>
          </table></rom>"#).unwrap();
        let mut image = vec![0; 0x40000];
        image[0x14010..0x14012].copy_from_slice(b"OK");
        image[0x17fff] = 0x12;
        image[0x10000] = 0x34;
        fs::write(&bin, image).unwrap();
        let v = session.load(&xml, &bin, None, None, None).unwrap();
        let first = &v.cells[0][0];
        assert_eq!(first.raw, Some(0x1234));
        assert_eq!(first.endian, "big");
        assert_eq!(first.address, Some(0x17fff));
        assert_eq!(first.definition_address, Some(0x3fff));
        assert_eq!(v.cells[0][1].address, Some(0x10001));
        assert_eq!(v.cells[0][1].definition_address, Some(0x4001));
        assert_eq!(v.x[1].address, Some(0x14203));
        assert_eq!(v.x[1].definition_address, Some(0x203));
        assert_eq!(v.x[1].endian, "little");
        assert_eq!(v.y[0].address, None);
        assert_eq!(v.y[0].definition_address, None);
        assert_eq!(v.y[0].endian, "");
    }

    #[test]
    fn inspector_presets_preserve_byte_order_padding_and_long_patterns() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let demo = session
            .run(0, 0, "Ignition", Action::Select { index: 1 })
            .unwrap();
        assert_eq!(demo.choice_bytes, ["02", "FF"]);
        assert_eq!(demo.cells[0][0].endian, "");
        let xml = dir.path().join("switch.xml");
        let bin = dir.path().join("switch.bin");
        fs::write(
            &xml,
            r#"<rom><romid><xmlid>TEST</xmlid><internalidstring>OK</internalidstring></romid>
          <table name="Word" type="Switch" storageaddress="2" storagetype="uint16" endian="little">
            <state name="On" data="00 0A"/><state name="Off" data="AB 00"/>
          </table>
          <table name="Long" type="Switch" storageaddress="4">
            <state name="Set" data="01 02 03 04 FD"/><state name="Clear" data="00 00 00 00 00"/>
          </table></rom>"#,
        )
        .unwrap();
        fs::write(&bin, b"OK\x00\x0A\x00\x00\x00\x00\x00").unwrap();
        let word = session.load(&xml, &bin, None, None, None).unwrap();
        assert_eq!(word.choices, ["On", "Off"]);
        assert_eq!(word.choice_bytes, ["00 0A", "AB 00"]);
        let long = session
            .run(
                word.id,
                word.revision,
                &word.table,
                Action::Select { index: 1 },
            )
            .unwrap();
        assert_eq!(long.choice_bytes, ["01 02 03 04 FD", "00 00 00 00 00"]);
        assert_eq!(long.cells[0][0].endian, "");
    }

    #[test]
    fn folded_surface_uses_the_matching_curve_voltage_not_row_plus_column() {
        let dir = tempfile::tempdir().unwrap();
        let session = Session::new(dir.path()).unwrap();
        assert!(session.open(0).unwrap().folded_volts.is_none());
        let folded = session.open(2).unwrap();
        let axis = folded.folded_volts.unwrap();
        assert_eq!(axis.len(), 256);
        assert_eq!(axis[15], 15. / 51.);
        assert_eq!(axis[255], 5.);
    }

    #[test]
    fn maf_destination_distinguishes_defined_voltage_from_standard_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let folded = session.open(2).unwrap();
        for (from_definition, endpoint) in [(true, 5.), (false, 4.98)] {
            if !from_definition {
                let mut tables = workspace::tables();
                tables.truncate(1); // Keep the folded grid without its matching voltage curve.
                session.roms[2].doc = Document::with_tables(workspace::image(), tables).unwrap();
            }
            let target = session
                .maf_destination(folded.id, folded.revision, &folded.table)
                .unwrap();
            assert_eq!(target.volts[255], endpoint);
            assert_eq!(
                serde_json::json!(target)["volts_from_definition"],
                from_definition
            );
        }
    }

    #[test]
    fn view_uses_xml_edit_increments_and_absolute_xdf_or_demo_step() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let demo = session.open(0).unwrap();
        assert_eq!([demo.fine_increment, demo.coarse_increment], [0.75, 1.5]);

        let xml = dir.path().join("rom.xml");
        let a = dir.path().join("a.bin");
        fs::write(&a, b"OK00").unwrap();
        fs::write(&xml, TEST_XML.replace("/></rom>",
            r#"><scaling expression="x*16" fineincrement="-3" coarseincrement="-12"/></table></rom>"#)).unwrap();
        let view = session.load(&xml, &a, None, None, None).unwrap();
        assert_eq!(view.step, 16.);
        assert_eq!([view.fine_increment, view.coarse_increment], [3., 12.]);

        let xdf = dir.path().join("rom.xdf");
        let b = dir.path().join("b.bin");
        fs::write(&b, b"OK00").unwrap();
        fs::write(
            &xdf,
            r#"<XDFFORMAT><XDFHEADER><REGION type="0xFFFFFFFF" size="4"/></XDFHEADER>
          <XDFCONSTANT><title>Value</title><EMBEDDEDDATA mmedaddress="2" mmedelementsizebits="8"/>
          <MATH equation="10-X*0.125"/></XDFCONSTANT></XDFFORMAT>"#,
        )
        .unwrap();
        let view = session.load(&xdf, &b, None, None, None).unwrap();
        assert_eq!([view.fine_increment, view.coarse_increment], [0.125, 0.25]);
    }

    #[test]
    fn imported_save_and_save_as_use_the_selected_path_even_with_identical_names() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::empty(dir.path());
        assert!(session.documents().unwrap().is_empty());
        let def = dir.path().join("rom.xml");
        fs::write(&def, TEST_XML).unwrap();
        let [a, b, c] = ["a", "b", "c"].map(|folder| {
            let folder = dir.path().join(folder);
            fs::create_dir(&folder).unwrap();
            let path = folder.join("rom.bin");
            fs::write(&path, b"OK00").unwrap();
            path
        });
        let first = session.load(&def, &a, None, None, None).unwrap();
        let second = session.load(&def, &b, None, None, None).unwrap();
        assert_ne!(first.id, second.id);
        assert_eq!(
            session.open(second.id).unwrap().path,
            b.display().to_string()
        );
        let save = |text| Action::Save {
            draft: Some(raw_draft(text)),
            as_name: None,
        };
        let saved = session
            .run(second.id, second.revision, &second.table, save("65"))
            .unwrap();
        assert!(!saved.dirty);
        assert_eq!(fs::read(&b).unwrap(), b"OKA0");
        assert!(
            session
                .export(saved.id, saved.revision, &saved.table, None, &a)
                .is_err()
        );
        let renamed = session
            .export(saved.id, saved.revision, &saved.table, None, &c)
            .unwrap();
        assert_eq!(session.save_path(renamed.id).unwrap(), c);
        assert_eq!(fs::read(&c).unwrap(), b"OKA0");
        session
            .run(renamed.id, renamed.revision, &renamed.table, save("66"))
            .unwrap();
        assert_eq!(fs::read(&c).unwrap(), b"OKB0");
        assert_eq!(fs::read(&b).unwrap(), b"OKA0");
        assert_eq!(fs::read(&a).unwrap(), b"OK00");
        assert_eq!(
            session.load(&def, &c, None, None, None).unwrap().id,
            second.id
        );
    }

    #[test]
    fn confirmed_reload_restores_the_image_and_last_close_returns_an_empty_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::empty(dir.path());
        let def = dir.path().join("rom.xml");
        let path = dir.path().join("rom.bin");
        fs::write(&def, TEST_XML).unwrap();
        fs::write(&path, b"OK00").unwrap();
        let first = session.load(&def, &path, None, None, None).unwrap();
        let edited = session
            .run(
                first.id,
                first.revision,
                &first.table,
                Action::Edit {
                    draft: raw_draft("42"),
                },
            )
            .unwrap();
        assert!(edited.dirty);
        let mut reload = |discard| {
            session.run(
                edited.id,
                edited.revision,
                &edited.table,
                Action::Reopen { discard },
            )
        };
        assert!(reload(false).is_err());
        let reloaded = reload(true).unwrap();
        assert!(!reloaded.dirty);
        assert_eq!(reloaded.cells[0][0].raw, Some(b'0'.into()));
        session
            .close(reloaded.id, reloaded.revision, &reloaded.table, false)
            .unwrap();
        assert!(session.roms.is_empty());
    }

    #[test]
    fn studio_adjustment_of_source_keeps_result_token_and_history_independent() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let request = analysis::Request {
            operation: "edit".into(),
            ..Default::default()
        };
        let preview = session.preview(0, 0, "Ignition", &request).unwrap();
        let mut adjustment = SourceAdjustment {
            source: vec![0., -9., -1.5, 12.],
            selected: vec![0, 3],
            operation: Operation::Increment,
            amount: 0.75,
        };
        let source = session
            .adjust_studio(0, 0, "Ignition", &adjustment)
            .unwrap();
        assert!(source.edited);
        assert_eq!(source.values, [0.75, -9., -1.5, 12.75]);
        adjustment.operation = Operation::Divide;
        adjustment.amount = 0.;
        assert!(
            session
                .adjust_studio(0, 0, "Ignition", &adjustment)
                .is_err()
        );
        let action = serde_json::from_str(
            r#"{"kind":"adjust","operation":"percent","amount":-50,"selected":[3]}"#,
        )
        .unwrap();
        let edited = session
            .revise_preview(0, 0, "Ignition", preview.token, action)
            .unwrap();
        assert_eq!(edited.values, [-16.5, -9., -1.5, 3.]);
        assert_eq!(edited.changed, 1);
        let restored = session
            .revise_preview(0, 0, "Ignition", edited.token, analysis::ResultAction::Undo)
            .unwrap();
        assert_eq!(restored.values, preview.preview.values);
        assert!(!restored.can_undo && restored.can_redo);
        assert!(!session.roms[0].doc.dirty());
    }

    #[test]
    fn studio_source_reviews_leave_the_pending_result_and_its_undo_intact() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let request = analysis::Request {
            operation: "edit".into(),
            ..Default::default()
        };
        let original = session.preview(0, 0, "Ignition", &request).unwrap();
        let edited = session
            .revise_preview(
                0,
                0,
                "Ignition",
                original.token,
                analysis::ResultAction::Edit {
                    changes: vec![(0, 0.)],
                },
            )
            .unwrap();
        let edit = serde_json::from_str(
            r#"{"token":null,"source":[-12,-9,-9,-9],"operation":"edit","selected":[0]}"#,
        )
        .unwrap();
        let checked = session.studio_operation(0, 0, "Ignition", edit).unwrap();
        assert_eq!(checked.values[0], -12.);
        let repair = || {
            serde_json::from_str(
                r#"{"token":null,"source":[0,-9,-9,-9],"operation":"repair","selected":[0]}"#,
            )
            .unwrap()
        };
        let reviewed = session
            .studio_operation(0, 0, "Ignition", repair())
            .unwrap();
        assert_eq!(reviewed.values, [-9.; 4]);
        assert!(
            session
                .studio_operation(0, 1, "Ignition", repair())
                .is_err()
        );
        let mut invalid = repair();
        invalid.source.pop();
        assert!(session.studio_operation(0, 0, "Ignition", invalid).is_err());
        let restored = session
            .revise_preview(0, 0, "Ignition", edited.token, analysis::ResultAction::Undo)
            .unwrap();
        assert_eq!(restored.values, original.preview.values);
        assert!(!restored.can_undo && restored.can_redo);
        assert!(!session.roms[0].doc.dirty());
    }

    fn result_tool(token: u64, operation: &str, selected: Vec<usize>) -> StudioOperation {
        StudioOperation {
            strength: None,
            token: Some(token),
            source: vec![],
            operation: operation.into(),
            selected,
        }
    }

    #[test]
    fn result_edits_keep_the_last_valid_preview_and_expire_stale_tokens() {
        use analysis::ResultAction;
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let mut replay = logger::Replay::demo(dir.path().to_owned()).unwrap();
        let mut request = analysis::Request {
            operation: "edit".into(),
            ..Default::default()
        };
        let first = session.preview(0, 0, "Ignition", &request).unwrap().token;
        let edit = serde_json::from_str(r#"{"kind":"edit","changes":[[0,1],[3,3]]}"#).unwrap();
        let edited = session
            .revise_preview(0, 0, "Ignition", first, edit)
            .unwrap();
        assert_ne!(first, edited.token);
        assert!(edited.can_undo && !edited.can_redo);
        assert_eq!(edited.values, [0.75, -9., -1.5, 3.]);
        assert_eq!(edited.changed, 2);
        assert!(!session.roms[0].doc.dirty());
        let token = edited.token;
        let proposed = session
            .studio_operation(0, 0, "Ignition", result_tool(token, "repair", vec![0]))
            .unwrap();
        assert_eq!(proposed.marked, [0]);
        assert_ne!(proposed.values, edited.values);
        assert!(
            session
                .studio_operation(0, 0, "Ignition", result_tool(first, "smooth", vec![]))
                .is_err()
        );
        for (id, revision, stale) in [(1, 0, token), (0, 1, token), (0, 0, first)] {
            assert!(
                session
                    .revise_preview(id, revision, "Ignition", stale, ResultAction::Undo)
                    .is_err()
            );
        }
        let invalid = ResultAction::Edit {
            changes: vec![(0, f64::NAN)],
        };
        assert!(
            session
                .revise_preview(0, 0, "Ignition", token, invalid)
                .is_err()
        );
        assert!(
            session
                .apply_preview(0, 0, "Ignition", first, &mut replay)
                .is_err()
        );
        session.discard_preview(first);
        request.source = vec![f64::INFINITY; 4];
        assert!(session.preview(0, 0, "Ignition", &request).is_err());
        let padding = session
            .preview(
                0,
                0,
                "Ignition",
                &analysis::Request {
                    operation: "padding".into(),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(padding.preview.marked, [0, 1, 2, 3]);
        assert!(
            session
                .apply_preview(0, 0, "Ignition", padding.token, &mut replay)
                .is_err()
        );
        let undone = session
            .revise_preview(0, 0, "Ignition", token, ResultAction::Undo)
            .unwrap();
        assert!(undone.can_redo && !undone.can_undo);
        assert_eq!(undone.changed, 0);
        let redone = session
            .revise_preview(0, 0, "Ignition", undone.token, ResultAction::Redo)
            .unwrap();
        assert_eq!(redone.values, edited.values);
        let capped = session
            .revise_preview(
                0,
                0,
                "Ignition",
                redone.token,
                ResultAction::Edit {
                    changes: vec![(0, 999.)],
                },
            )
            .unwrap();
        assert_eq!(capped.values[0], 167.25);
        assert_eq!(capped.limited.len(), 1);
        assert_eq!(capped.limited[0].requested, 999.);
        assert_eq!(capped.limited[0].stored, 167.25);
        let restored = session
            .revise_preview(0, 0, "Ignition", capped.token, ResultAction::Undo)
            .unwrap();
        assert_eq!(restored.values, edited.values);
        assert!(restored.limited.is_empty());
        request.source = vec![999.; 4];
        let restricted = session.preview(0, 0, "Ignition", &request).unwrap();
        assert_eq!(restricted.preview.values, [167.25; 4]);
        assert_eq!(restricted.preview.limited.len(), 4);
        request.source = vec![0.; 4];
        let next = session.preview(0, 0, "Ignition", &request).unwrap();
        for token in [redone.token, next.token] {
            assert!(
                session
                    .revise_preview(0, 0, "Ignition", token, ResultAction::Undo)
                    .is_err()
            );
        }
        session.discard_preview(next.token);
        assert!(session.review.is_none());
        assert!(!session.roms[0].doc.dirty());
    }

    #[test]
    fn studio_save_preserves_only_the_current_local_result() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let request = analysis::Request {
            operation: "edit".into(),
            ..Default::default()
        };
        let save = |draft| Action::Save {
            draft,
            as_name: None,
        };
        let preview = session.preview(0, 0, "Ignition", &request).unwrap();
        let edit = analysis::ResultAction::Edit {
            changes: vec![(0, 6.)],
        };
        let local = session
            .revise_preview(0, 0, "Ignition", preview.token, edit)
            .unwrap();
        let saved = session.run(0, 0, "Ignition", save(None)).unwrap();
        assert_eq!(
            fs::read(dir.path().join("cal1.bin")).unwrap(),
            cal1::image(false)
        );
        assert!(!saved.dirty && !saved.can_undo);
        let undo = || analysis::ResultAction::Undo;
        assert!(
            session
                .revise_preview(0, 0, "Ignition", local.token, undo())
                .is_err()
        );
        let undone = session
            .revise_preview(0, saved.revision, "Ignition", local.token, undo())
            .unwrap();
        assert!(undone.can_redo);
        assert_eq!(undone.values, preview.preview.values);

        let edited = session
            .run(0, saved.revision, "Ignition", save(Some(raw_draft("41"))))
            .unwrap();
        let saved = session
            .run(0, edited.revision, "Ignition", save(None))
            .unwrap();
        assert!(
            session
                .revise_preview(
                    0,
                    saved.revision,
                    "Ignition",
                    undone.token,
                    analysis::ResultAction::Redo
                )
                .is_err()
        );
    }

    #[test]
    fn unchanged_studio_apply_consumes_only_its_own_token() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let mut replay = logger::Replay::demo(dir.path().to_owned()).unwrap();
        let mut request = analysis::Request {
            operation: "edit".into(),
            ..Default::default()
        };
        let old = session.preview(0, 0, "Ignition", &request).unwrap();
        request.operation = "snapshot".into();
        session.preview(0, 0, "Ignition", &request).unwrap();
        assert!(
            session
                .apply_preview(0, 0, "Ignition", old.token, &mut replay)
                .is_err()
        );
        request.operation = "edit".into();
        let token = session.preview(0, 0, "Ignition", &request).unwrap().token;
        assert!(
            session
                .apply_preview(0, 1, "Ignition", token, &mut replay)
                .is_err()
        );
        let view = session
            .apply_preview(0, 0, "Ignition", token, &mut replay)
            .unwrap();
        assert_eq!(view.revision, 0);
        assert!(!view.dirty && !view.can_undo && !view.can_redo);
        assert_eq!(view.cells[0][0].real, -16.5);
        assert!(session.review.is_none());
        assert!(
            session
                .apply_preview(0, 0, "Ignition", token, &mut replay)
                .is_err()
        );
    }

    #[test]
    fn rejected_studio_apply_retains_the_editable_result_for_retry() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let mut replay = logger::Replay::demo(dir.path().to_owned()).unwrap();
        // The first two bytes hold both the RPM axis and the first data row.
        let mut table = cal1::ignition();
        table.x.address = table.values.address;
        let image = cal1::image(false);
        session.roms[0].doc = Document::new(image.clone(), table).unwrap();
        let request = analysis::Request {
            operation: "resample".into(),
            x: vec![384., 640.],
            quantize_axes: true,
            ..Default::default()
        };
        let original = session.preview(0, 0, "Ignition", &request).unwrap();
        let edit = analysis::ResultAction::Edit {
            changes: vec![(0, 0.)],
        };
        let conflict = session
            .revise_preview(0, 0, "Ignition", original.token, edit)
            .unwrap();
        let error = session
            .apply_preview(0, 0, "Ignition", conflict.token, &mut replay)
            .err()
            .unwrap();
        assert!(error.contains("Conflicting edits"));
        assert_eq!(session.roms[0].doc.bytes(), image);
        assert!(!session.roms[0].doc.can_undo());
        let retry = session
            .revise_preview(
                0,
                0,
                "Ignition",
                conflict.token,
                analysis::ResultAction::Undo,
            )
            .unwrap();
        assert_eq!(retry.values, original.preview.values);
        let view = session
            .apply_preview(0, 0, "Ignition", retry.token, &mut replay)
            .unwrap();
        assert_eq!(view.x[0].real, 384.);
        assert_eq!(view.cells[0][0].real, -15.);
        assert_eq!(view.undo_depth, 1);
        session
            .run(0, view.revision, "Ignition", Action::Undo)
            .unwrap();
        assert_eq!(session.roms[0].doc.bytes(), image);
    }

    #[test]
    fn result_preview_applies_source_and_result_together() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let mut replay = logger::Replay::demo(dir.path().to_owned()).unwrap();
        let request = analysis::Request {
            operation: "edit".into(),
            source: vec![0.; 4],
            ..Default::default()
        };
        let original = session.preview(0, 0, "Ignition", &request).unwrap();
        let edit = analysis::ResultAction::Edit {
            changes: vec![(0, 3.), (3, 6.)],
        };
        let updated = session
            .revise_preview(0, 0, "Ignition", original.token, edit)
            .unwrap();
        let view = session
            .apply_preview(0, 0, "Ignition", updated.token, &mut replay)
            .unwrap();
        assert_eq!(
            &session.roms[0].doc.bytes()[0x140..0x144],
            &[36, 32, 32, 40]
        );
        assert_eq!(updated.changed, 3);
        assert!(view.dirty && session.review.is_none());
        assert_eq!(view.undo_depth, 1);
        let fresh = analysis::Request {
            operation: "edit".into(),
            ..Default::default()
        };
        let second = session
            .preview(0, view.revision, "Ignition", &fresh)
            .unwrap();
        assert_eq!(second.preview.source, updated.values);
        let edit = analysis::ResultAction::Edit {
            changes: vec![(0, 6.), (1, 3.)],
        };
        let revised = session
            .revise_preview(0, 1, "Ignition", second.token, edit)
            .unwrap();
        let after = session
            .apply_preview(0, 1, "Ignition", revised.token, &mut replay)
            .unwrap();
        assert_eq!(after.undo_depth, 2);
        let undo = session
            .run(0, after.revision, "Ignition", Action::Undo)
            .unwrap();
        let same = session
            .preview(0, undo.revision, "Ignition", &fresh)
            .unwrap();
        assert_eq!(same.preview.values, updated.values);
        let matched = session
            .apply_preview(0, undo.revision, "Ignition", same.token, &mut replay)
            .unwrap();
        assert!(matched.dirty && matched.can_redo);
        assert_eq!(matched.undo_depth, 1);
        assert_eq!(matched.revision, undo.revision);
        let redo = session
            .run(0, matched.revision, "Ignition", Action::Redo)
            .unwrap();
        assert_eq!(
            &session.roms[0].doc.bytes()[0x140..0x144],
            &[40, 36, 32, 40]
        );
        let undo = session
            .run(0, redo.revision, "Ignition", Action::Undo)
            .unwrap();
        assert!(
            !session
                .run(0, undo.revision, "Ignition", Action::Undo)
                .unwrap()
                .dirty
        );
    }

    #[test]
    fn logger_reconnect_invalidates_review_even_when_readings_repeat() {
        let dir = tempfile::tempdir().unwrap();
        let mut replay = logger::Replay::demo(dir.path().to_owned()).unwrap();
        let before = replay.update(logger::Action::Step).unwrap();
        replay.update(logger::Action::Disconnect).unwrap();
        replay.update(logger::Action::Connect).unwrap();
        let after = replay.update(logger::Action::Step).unwrap();
        assert_eq!(before.samples[0].values, after.samples[0].values);
        assert!(!same_replay(&before, &after));
    }

    #[test]
    fn replacing_the_csv_invalidates_a_fixed_correction_even_with_matching_rows() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let mut replay = logger::Replay::demo(dir.path().to_owned()).unwrap();
        let load = || logger::Action::LoadCsv {
            csv: "Time (s),Speed [P9] (mph)\n0,0\n5,60\n".into(),
        };
        let interval = logger::Interval {
            session: replay.update(load()).unwrap().session,
            first: 0,
            last: 1,
            units: vec![("P9".into(), "mph".into())],
        };
        let candidate = analysis::preview(
            &session.roms[0].doc,
            &analysis::Request {
                operation: "edit".into(),
                source: vec![0.; 4],
                ..Default::default()
            },
        )
        .unwrap();
        replay.update(logger::Action::Step).unwrap();
        assert!(replay.interval(&interval).is_ok());
        let review = session.remember(0, 0, candidate, Some(CorrectionSource::Recording(interval)));
        replay.update(load()).unwrap();
        assert!(
            session
                .apply_preview(0, 0, "Ignition", review.token, &mut replay)
                .is_err()
        );
        assert!(!session.roms[0].doc.dirty());
    }

    #[test]
    fn stale_or_replayed_corrections_leave_the_grid_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let mut replay = logger::Replay::demo(dir.path().to_owned()).unwrap();
        let initial = replay.update(logger::Action::Step).unwrap();
        let candidate = analysis::preview(
            &session.roms[0].doc,
            &analysis::Request {
                operation: "edit".into(),
                source: vec![0.; 4],
                ..Default::default()
            },
        )
        .unwrap();
        let stale = session.remember(
            0,
            0,
            candidate.clone(),
            Some(CorrectionSource::Recent(Box::new(initial))),
        );
        let latest = replay.update(logger::Action::Step).unwrap();
        assert!(
            session
                .apply_preview(0, 0, "Ignition", stale.token, &mut replay)
                .is_err()
        );
        assert!(!session.roms[0].doc.dirty());
        let valid = session.remember(
            0,
            0,
            candidate,
            Some(CorrectionSource::Recent(Box::new(latest))),
        );
        assert!(
            session
                .studio_operation(0, 0, "Ignition", result_tool(valid.token, "smooth", vec![]))
                .is_err()
        );
        assert!(
            session
                .revise_preview(
                    0,
                    0,
                    "Ignition",
                    valid.token,
                    analysis::ResultAction::Edit {
                        changes: vec![(1, 3.)],
                    }
                )
                .is_err()
        );
        assert!(
            session
                .apply_preview(0, 0, "Ignition", valid.token, &mut replay)
                .unwrap()
                .dirty
        );
        assert!(
            session
                .apply_preview(0, 1, "Ignition", valid.token, &mut replay)
                .is_err()
        );
        assert!(!session.run(0, 1, "Ignition", Action::Undo).unwrap().dirty);
    }

    #[test]
    fn close_protects_unsaved_documents_and_invalidates_stale_ids_and_previews() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let def = dir.path().join("example.xml");
        fs::write(&def, TEST_XML).unwrap();
        let add = |session: &mut Session, name: &str| {
            let path = dir.path().join(name);
            fs::write(&path, b"OK00").unwrap();
            session.load(&def, &path, None, None, None).unwrap()
        };
        let a = add(&mut session, "first.bin");
        let b = add(&mut session, "second.bin");
        let edited = session
            .run(
                a.id,
                a.revision,
                &a.table,
                Action::Edit {
                    draft: raw_draft("55"),
                },
            )
            .unwrap();
        session
            .preview(
                0,
                0,
                "Ignition",
                &analysis::Request {
                    operation: "snapshot".into(),
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(session.close(0, 0, "Unknown table", true).is_err());
        assert!(session.close(a.id, a.revision, &a.table, true).is_err());
        assert!(
            session
                .close(a.id, edited.revision, &a.table, false)
                .is_err()
        );
        assert!(session.review.is_some());
        let generation = session
            .close(a.id, edited.revision, &a.table, true)
            .unwrap();
        assert!(session.review.is_none());
        assert!(generation > edited.revision);
        let views = session.documents().unwrap();
        assert_eq!(views.len(), 4);
        assert!(views.iter().all(|v| v.revision == generation));
        assert_eq!(views[a.id].name, b.name);
        assert!(session.current(a.id, edited.revision, &a.table).is_err());
        let c = add(&mut session, "third.bin");
        assert_eq!(c.id, b.id);
        assert!(session.current(b.id, b.revision, &b.table).is_err());
        let next = session.close(c.id, c.revision, &c.table, false).unwrap();
        assert!(next > generation);
        assert_eq!(session.roms.len(), 4);
        assert_eq!(fs::read(dir.path().join("first.bin")).unwrap(), b"OK00");
    }

    #[test]
    fn late_reference_attachment_preserves_work_and_checks_the_selected_image() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let def = dir.path().join("example.xml");
        let image = dir.path().join("cal.bin");
        let reference = dir.path().join("full.bin");
        let output = dir.path().join("edited.bin");
        let mut partial = vec![0; 0x10000];
        partial[..2].copy_from_slice(b"OK");
        partial[8..14].copy_from_slice(b"430055");
        partial[0x20..0x26].copy_from_slice(b"111430");
        partial[0x3fe2] = 1;
        partial[0x3fe4..0x3fe8].copy_from_slice(&0x70040_u32.to_le_bytes());
        partial[0x3fe8..0x3fec].copy_from_slice(&0x70048_u32.to_le_bytes());
        let curve = TEST_XML.replace(r#"type="1D""#, r#"type="2D" sizex="2""#);
        fs::write(&def, curve).unwrap();
        fs::write(&image, &partial).unwrap();
        let mut full = vec![0; 0x80000];
        full[0x6ffcc..0x6ffd2].copy_from_slice(b"111430");
        for (n, addr) in [0x70040_u32, 0x70044, 0x70044, 0x70048].iter().enumerate() {
            let offset = 0x6fdce + n * 4;
            full[offset..offset + 4].copy_from_slice(&addr.to_le_bytes());
        }
        fs::write(&reference, &full).unwrap();
        let a = session.load(&def, &image, None, None, None).unwrap();
        assert!(a.needs_reference);
        assert!(a.can_reference);
        let edited = session
            .run(
                a.id,
                a.revision,
                &a.table,
                Action::Edit {
                    draft: raw_draft("42"),
                },
            )
            .unwrap();
        let request = analysis::Request {
            operation: "edit".into(),
            source: vec![43., 0.],
            ..Default::default()
        };
        let local = session
            .preview(a.id, edited.revision, &a.table, &request)
            .unwrap();
        assert!(
            session
                .attach_reference(a.id, edited.revision, &a.table, &reference)
                .is_err()
        );
        assert!(
            session
                .load(&def, &image, None, None, Some(&reference))
                .is_err()
        );
        assert!(
            session
                .export(a.id, edited.revision, &a.table, None, &output)
                .is_err()
        );
        assert!(!output.exists());
        full[0x6ffba..0x6ffc0].copy_from_slice(b"430055");
        fs::write(&reference, &full).unwrap();
        assert!(
            session
                .attach_reference(a.id, a.revision, &a.table, &reference)
                .is_err()
        );
        let attached = session
            .load(&def, &image, None, None, Some(&reference))
            .unwrap();
        assert_eq!(attached.id, a.id);
        assert!(!attached.needs_reference);
        assert!(attached.can_reference);
        assert!(attached.revision > edited.revision && attached.dirty && attached.can_undo);
        assert_eq!(attached.cells[0][0].raw, Some(42));
        let direct = session
            .attach_reference(a.id, attached.revision, &a.table, &reference)
            .unwrap();
        let exported = session
            .export(a.id, direct.revision, &a.table, None, &output)
            .unwrap();
        assert!(!exported.dirty);
        // Finalizing the checksum must leave the local Result available for Apply.
        let mut replay = logger::Replay::demo(dir.path().to_owned()).unwrap();
        let applied = session
            .apply_preview(a.id, exported.revision, &a.table, local.token, &mut replay)
            .unwrap();
        assert_eq!(applied.cells[0][0].raw, Some(43));
        assert!(applied.dirty);
        assert_eq!(fs::read(output).unwrap()[2], 42);
        assert_eq!(fs::read(image).unwrap(), partial);
        assert_eq!(fs::read(&reference).unwrap(), full);

        // Another document must not export over the attached checksum reference.
        let other_image = dir.path().join("other.bin");
        let other_def = dir.path().join("other.xml");
        fs::write(&other_image, b"OK012345").unwrap();
        fs::write(&other_def, TEST_XML).unwrap();
        let b = session
            .load(&other_def, &other_image, None, None, None)
            .unwrap();
        let alias = dir.path().join("sub/../full.bin");
        fs::create_dir(dir.path().join("sub")).unwrap();
        assert!(
            session
                .save_copy(b.id, b.revision, &b.table, &alias)
                .is_err()
        );
        assert!(
            session
                .export(b.id, b.revision, &b.table, None, &reference)
                .is_err()
        );
        assert_eq!(fs::read(&reference).unwrap(), full);
        assert_eq!(session.save_path(b.id).unwrap(), other_image);
        let copy = dir.path().join("other-copy.bin");
        session
            .save_copy(b.id, b.revision, &b.table, &copy)
            .unwrap();
        assert_eq!(fs::read(copy).unwrap(), b"OK012345");

        // The full file can also be open as an editable document.
        let full_def = TEST_XML
            .replace(">0</internalidaddress>", ">6ffba</internalidaddress>")
            .replace(">OK<", ">430055<");
        fs::write(&other_def, full_def).unwrap();
        let c = session
            .load(&other_def, &reference, None, None, None)
            .unwrap();
        let err = session
            .run(
                c.id,
                c.revision,
                &c.table,
                Action::Save {
                    draft: Some(raw_draft("12")),
                    as_name: None,
                },
            )
            .err()
            .unwrap();
        assert!(err.contains("checksum reference"));
        assert_eq!(fs::read(&reference).unwrap(), full);
    }

    #[test]
    fn clean_image_can_differ_from_a_table_checkpoint() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let edit = |text| Action::Edit {
            draft: raw_draft(text),
        };
        session.run(0, 0, "Ignition", edit("42")).unwrap();
        session.run(0, 1, "Ignition", Action::Checkpoint).unwrap();
        let clean = session.run(0, 2, "Ignition", edit("10")).unwrap();
        assert!(!clean.dirty && clean.dirty_tables.is_empty());
        assert_eq!(clean.checkpoints, [0]);
        assert_eq!(clean.since_checkpoint, [0]);
        let restored = session.run(0, 3, "Ignition", Action::Undo).unwrap();
        assert_eq!(restored.dirty_tables, [0]);
        assert!(restored.since_checkpoint.is_empty());
    }

    #[test]
    fn revert_selection_restores_only_chosen_cells_and_breakpoints_with_undo() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let table = "Ignition";
        let run = |s: &mut Session, revision, action| {
            s.run(0, revision, table, serde_json::from_value(action).unwrap())
                .unwrap()
        };
        run(
            &mut session,
            0,
            serde_json::json!({
                "kind":"rawpaste", "row":0, "col":0, "text":"50\t51\n52\t53"
            }),
        );
        let restored = run(
            &mut session,
            1,
            serde_json::json!({
                "kind":"revert_selection", "row":1, "col":1,
                "selection":{"top":0,"left":0,"bottom":1,"right":1,"cells":[0,3]}
            }),
        );
        assert_eq!(restored.patches[&0].len(), 2);
        assert_eq!(
            &session.roms[0].doc.bytes()[0x140..0x144],
            &[10, 51, 52, 40]
        );
        assert_eq!(session.roms[0].doc.undo_depth(), 2);
        session.run(0, 2, table, Action::Undo).unwrap();
        assert_eq!(
            &session.roms[0].doc.bytes()[0x140..0x144],
            &[50, 51, 52, 53]
        );
        session.run(0, 3, table, Action::Redo).unwrap();
        let axis = |value| Action::Edit {
            draft: Draft {
                col: None,
                row: Some(1),
                ..raw_draft(value)
            },
        };
        session.run(0, 4, table, axis("70")).unwrap();
        session.run(0, 5, table, Action::Checkpoint).unwrap();
        session.run(0, 6, table, axis("80")).unwrap();
        let point = run(
            &mut session,
            7,
            serde_json::json!({
                "kind":"revert_selection", "row":1, "col":null
            }),
        );
        assert!(point.dirty && point.since_checkpoint.is_empty());
        assert_eq!(point.patches[&0][0].value.raw, Some(70));
        let undone = session.run(0, 8, table, Action::Undo).unwrap();
        assert!(undone.can_undo && undone.can_redo);
        assert_eq!(undone.patches[&0][0].value.raw, Some(80));
    }

    #[test]
    fn revert_point_updates_cell_and_axis_originals_and_resets_grid_history() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let table = "Ignition";
        let mut draft = raw_draft("40");
        draft.row = Some(1);
        session.run(0, 0, table, Action::Edit { draft }).unwrap();
        let mut rpm = raw_draft("70");
        rpm.row = None;
        session
            .run(0, 1, table, Action::Edit { draft: rpm })
            .unwrap();
        let point = session.run(0, 2, table, Action::Checkpoint).unwrap();
        assert!(!point.can_undo && !point.can_redo && point.dirty);
        assert_eq!(point.cells[1][0].original, "6.00");
        assert_eq!(point.x[0].original, "2240");
        assert_eq!(point.dirty_tables, vec![0]);
        assert_eq!(point.checkpoints, vec![0]);
        assert!(point.since_checkpoint.is_empty());
        session
            .run(
                0,
                3,
                table,
                Action::Edit {
                    draft: raw_draft("42"),
                },
            )
            .unwrap();
        let reverted = session.run(0, 4, table, Action::Revert).unwrap();
        assert!(!reverted.can_undo && !reverted.can_redo && reverted.dirty);
        assert_eq!(reverted.cells[0][0].raw, Some(10));
        assert_eq!(reverted.cells[1][0].raw, Some(40));
        assert_eq!(reverted.x[0].raw, Some(70));
        let saved = session
            .run(
                0,
                5,
                table,
                Action::Save {
                    draft: None,
                    as_name: None,
                },
            )
            .unwrap();
        assert!(!saved.dirty);
        let mut expected = cal1::image(false);
        expected[0x142] = 40;
        expected[0x200] = 70;
        assert_eq!(fs::read(dir.path().join("cal1.bin")).unwrap(), expected);
    }

    #[test]
    fn typed_selection_is_one_edit_including_direct_save() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let initial = session.open(0).unwrap();
        let draft = || {
            serde_json::from_value(serde_json::json!({
                "row":0, "col":0, "raw":true, "text":"42",
                "selection":{"top":0,"left":0,"bottom":1,"right":1,"cells":[0,3]}
            }))
            .unwrap()
        };
        let edited = session
            .run(0, 0, &initial.table, Action::Edit { draft: draft() })
            .unwrap();
        let values = &edited.patches[&0];
        assert_eq!(values.len(), 2);
        assert_eq!(values[0].value.raw, Some(42));
        assert_eq!(values[1].value.raw, Some(42));
        let undone = session.run(0, 1, &initial.table, Action::Undo).unwrap();
        assert!(!undone.dirty);
        let saved = session
            .run(
                0,
                2,
                &initial.table,
                Action::Save {
                    draft: Some(draft()),
                    as_name: None,
                },
            )
            .unwrap();
        assert!(!saved.dirty);
        let mut expected = cal1::image(false);
        expected[0x140] = 42;
        expected[0x143] = 42;
        assert_eq!(fs::read(dir.path().join("cal1.bin")).unwrap(), expected);
    }

    #[test]
    fn sparse_edits_skip_untouched_cells_in_both_layouts() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let initial = session.open(2).unwrap();
        let draft = serde_json::from_value(serde_json::json!({
            "row":0, "col":0, "raw":true, "text":"42",
            "selection":{"top":0,"left":0,"bottom":15,"right":15,"cells":[0,255]}
        }))
        .unwrap();
        for (revision, action) in [
            (0, Action::Edit { draft }),
            (1, Action::Undo),
            (2, Action::Redo),
        ] {
            let result = session
                .run_with_windows(2, revision, &initial.table, action, &[1, 2])
                .unwrap();
            for (index, row, col) in [(0, 15, 15), (1, 0, 255)] {
                let values = &result.patches[&index];
                assert_eq!(values.len(), 2);
                assert_eq!((values[0].row, values[0].col), (Some(0), Some(0)));
                assert_eq!((values[1].row, values[1].col), (Some(row), Some(col)));
                let last = if revision == 1 {
                    initial.cells[15][15].raw
                } else {
                    Some(42)
                };
                assert_eq!(values[1].value.raw, last);
            }
            assert!(result.patches[&2].is_empty());
        }
    }

    #[test]
    fn linked_edits_send_only_the_affected_values_in_one_revision() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let initial = session.open(2).unwrap();
        let draft = Draft {
            row: Some(2),
            col: Some(4),
            ..raw_draft("42")
        };
        for (revision, action, expected) in [
            (0, Action::Edit { draft }, Some(42)),
            (1, Action::Undo, initial.cells[2][4].raw),
            (2, Action::Redo, Some(42)),
        ] {
            let result = session
                .run_with_windows(2, revision, &initial.table, action, &[1, 2])
                .unwrap();
            assert_eq!(result.revision, revision + 1);
            let response = serde_json::to_value(result).unwrap();
            for (index, row, col) in [("0", 2, 4), ("1", 0, 36)] {
                let values = response["patches"][index].as_array().unwrap();
                assert_eq!(values.len(), 1);
                assert_eq!(values[0]["row"], row);
                assert_eq!(values[0]["col"], col);
                assert_eq!(values[0]["value"]["raw"], expected.unwrap());
                if revision == 1 {
                    assert!(values[0]["value"]["change"].is_null());
                } else {
                    assert_eq!(values[0]["value"]["change"], "decrease");
                }
            }
            assert_eq!(response["patches"]["2"], serde_json::json!([]));
            assert_eq!(response["cells"], serde_json::json!([]));
        }
    }

    #[test]
    fn edits_reuse_the_directory_and_report_every_dirty_alias() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let initial = session.open(2).unwrap();
        let name = &initial.table;
        let edited = session
            .run(
                2,
                0,
                name,
                Action::Edit {
                    draft: raw_draft("42"),
                },
            )
            .unwrap();
        let response = serde_json::to_value(&edited).unwrap();
        assert!(
            response.get("tables").is_none(),
            "The definition list did not change"
        );
        assert_eq!(response["dirty_tables"], serde_json::json!([0, 1]));
        assert_eq!(response["patches"]["0"][0]["value"]["raw"], 42);
        assert_eq!(response["patches"]["0"][0]["value"]["change"], "increase");
        assert_eq!(edited.patches[&0].len(), 1);
        assert!(edited.cells.is_empty());
        assert!(edited.x.is_empty() && edited.y.is_empty());
        let undo = session.run(2, 1, name, Action::Undo).unwrap();
        assert_eq!(undo.patches[&0][0].value.raw, initial.cells[0][0].raw);
        assert!(undo.cells.is_empty());
        assert_eq!(
            serde_json::to_value(undo).unwrap()["dirty_tables"],
            serde_json::json!([])
        );
        assert_eq!(session.open(2).unwrap().tables.len(), initial.tables.len());
    }

    #[test]
    fn only_the_edited_axis_is_resent_until_save() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let x = Draft {
            row: None,
            ..raw_draft("72")
        };
        let changed = session
            .run(0, 0, "Ignition", Action::Edit { draft: x })
            .unwrap();
        let axis = &changed.patches[&0];
        assert_eq!(axis.len(), 1);
        assert_eq!(
            (axis[0].row, axis[0].col, axis[0].value.raw),
            (None, Some(0), Some(72))
        );
        assert!(changed.x.is_empty() && changed.y.is_empty() && changed.cells.is_empty());
        let saved = session
            .run(
                0,
                1,
                "Ignition",
                Action::Save {
                    draft: None,
                    as_name: None,
                },
            )
            .unwrap();
        assert_eq!(saved.x[0].original, "2304");
        assert_eq!(saved.y.len(), 2);
        assert_eq!(saved.cells[1][0].text, "-1.50");
    }

    #[test]
    fn tiled_window_reads_are_revision_checked_and_do_not_switch_the_active_table() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let grid = session.window_table(0, 0, 0).unwrap().unwrap();
        let view = session.open(0).unwrap();
        let snapshot = serde_json::to_value(&grid).unwrap();
        assert_eq!(snapshot["x_unit"], view.x_unit);
        assert_eq!(snapshot["y_unit"], view.y_unit);
        assert_eq!((grid.y.len(), grid.x.len()), (2, 2));
        assert_eq!(grid.x[0].real, 1600.0);
        assert_eq!(
            grid.cells
                .iter()
                .flatten()
                .map(|v| v.text.as_str())
                .collect::<Vec<_>>(),
            ["-16.50", "-9.00", "-1.50", "6.00"]
        );
        assert_eq!(grid.cells[1][0].real, -1.5);
        let other = session.window_table(0, 0, 1).unwrap().unwrap();
        assert_eq!(other.cells.len(), 1);
        assert_eq!(session.roms[0].doc.active(), 0);
        assert!(session.window_table(0, 1, 0).is_err());
        assert!(session.window_table(0, 0, 99).is_err());
        assert!(session.window_table(99, 0, 0).is_err());
        session
            .run(
                0,
                0,
                "Ignition",
                Action::Save {
                    draft: None,
                    as_name: None,
                },
            )
            .unwrap();
        assert!(session.window_table(0, 0, 1).unwrap().is_none());
        assert!(session.window_table(0, 1, 1).unwrap().is_some());
        assert!(session.run(0, 0, "Ignition", Action::Undo).is_err());
    }

    #[test]
    fn compare_images_checks_both_axes_and_the_working_copy() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let report = session.compare_images(0, 0, 1, 0).unwrap();
        assert_eq!(report.tables.different, ["Ignition"]);
        assert_eq!(report.tables.equal, ["Feature"]);
        assert!(report.tables.missing.is_empty());
        let draft = Draft {
            row: Some(0),
            col: Some(1),
            ..raw_draft("99")
        };
        session
            .run(0, 0, "Ignition", Action::Edit { draft })
            .unwrap();
        assert!(session.compare_images(0, 0, 1, 0).is_err());
        let equal = session.compare_images(0, 1, 1, 0).unwrap();
        assert_eq!(equal.tables.equal, ["Ignition", "Feature"]);
        assert_eq!(equal.bytes.different, 0);
        let draft = Draft {
            row: None,
            ..raw_draft("80")
        };
        session
            .run(0, 1, "Ignition", Action::Edit { draft })
            .unwrap();
        let changed = session.compare_images(0, 2, 1, 0).unwrap();
        assert_eq!(changed.tables.different, ["Ignition"]);
        assert_eq!(changed.bytes.first, Some(0x200));
        assert_eq!(changed.tables.pairs["Ignition"], (0, 0, "X axis".into()));
        assert_eq!(
            fs::read(dir.path().join("cal1.bin")).unwrap(),
            cal1::image(false)
        );
    }

    #[test]
    fn compare_images_respects_definition_orientation_and_preferred_section() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::empty(dir.path());
        let def = dir.path().join("defs.xml");
        let full = dir.path().join("full.bin");
        let partial = dir.path().join("partial.bin");
        let primary = r#"<rom><romid><xmlid>TEST</xmlid><submodel>MS41.1</submodel>
          <internalidaddress>0</internalidaddress><internalidstring>OK</internalidstring><filesize>24kb</filesize></romid>
          <table name="Value [rpm]" type="1D" storageaddress="10"/>
          <table name="Curve" type="2D" sizey="2" storageaddress="12">
            <table type="Y Axis" name="Load" storageaddress="20"/>
          </table></rom>"#;
        let secondary = primary
            .replace("24kb", "256kb")
            .replace("TEST", "FULL")
            .replace("Curve", "Full only");
        let mut image = vec![0; 0x40000];
        image[..2].copy_from_slice(b"OK");
        image[0x14000..0x14002].copy_from_slice(b"OK");
        image[0x10] = 5;
        fs::write(&full, &image).unwrap();
        fs::write(&partial, &image[0x14000..0x1a000]).unwrap();
        fs::write(&def, format!("<roms>{primary}{secondary}</roms>")).unwrap();
        session.load(&def, &full, None, None, None).unwrap();
        fs::write(
            &def,
            primary
                .replace("Y Axis", "X Axis")
                .replace("sizey", "sizex"),
        )
        .unwrap();
        session.load(&def, &partial, None, None, None).unwrap();
        let report = session.compare_images(0, 0, 1, 0).unwrap();
        assert_eq!(report.tables.equal, ["Value [rpm]"]);
        assert_eq!(report.tables.different, ["Curve"]);
        assert_eq!(report.tables.missing, ["Full only"]);
        assert!(
            session
                .compare_images(1, 0, 0, 0)
                .unwrap()
                .tables
                .missing
                .is_empty()
        );
    }

    #[test]
    fn compare_images_reads_the_complete_flag_word_including_undeclared_bits() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::empty(dir.path());
        for (extension, source) in [
            (
                "xml",
                r#"<rom><romid><xmlid>Flags</xmlid><internalidaddress>0</internalidaddress>
              <internalidstring>OK</internalidstring><filesize>64</filesize></romid>
              <table type="BitwiseSwitch" name="Options" storageaddress="10" storagetype="uint16" endian="big">
                <bit name="Low" position="1"/>
              </table></rom>"#,
            ),
            (
                "xdf",
                r#"<XDFFORMAT><XDFHEADER><binsize>64</binsize></XDFHEADER>
              <XDFFLAG><title>Options</title><EMBEDDEDDATA mmedaddress="16" mmedelementsizebits="16"/>
              <mask>2</mask></XDFFLAG></XDFFORMAT>"#,
            ),
        ] {
            let def = dir.path().join(format!("flags.{extension}"));
            fs::write(&def, source).unwrap();
            for high in [0, 4] {
                let path = dir.path().join(format!("{extension}-{high}.bin"));
                let mut image = [0u8; 64];
                image[..2].copy_from_slice(b"OK");
                image[0x10] = high;
                fs::write(&path, image).unwrap();
                session.load(&def, &path, None, None, None).unwrap();
            }
        }
        for (a, b) in [(0, 1), (2, 3)] {
            let result = session.compare_images(a, 0, b, 0).unwrap();
            assert_eq!(result.tables.different, ["Options"]);
            assert!(result.tables.equal.is_empty());
        }
        assert_eq!(
            session.compare_images(1, 0, 3, 0).unwrap().tables.equal,
            ["Options"]
        );
    }

    #[test]
    fn audit_big_endian_group_reports_word_origin_not_its_first_flag_byte() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::empty(dir.path());
        let def = dir.path().join("flags.xml");
        fs::write(&def, r#"<rom><romid><xmlid>FLAGS</xmlid><internalidaddress>0</internalidaddress>
          <internalidstring>OK</internalidstring><filesize>64</filesize></romid>
          <table type="BitwiseSwitch" name="Options" storageaddress="20" storagetype="uint16" endian="big">
            <bit name="Low" position="1"/><bit name="High" position="15"/>
          </table></rom>"#).unwrap();
        let bin = dir.path().join("flags.bin");
        let mut bytes = [0u8; 64];
        bytes[..2].copy_from_slice(b"OK");
        bytes[32..34].copy_from_slice(&[0x80, 0x20]);
        fs::write(&bin, bytes).unwrap();
        let result = session.load(&def, &bin, None, None, None).unwrap();
        let view = serde_json::to_value(result).unwrap();
        assert_eq!(view["word"]["current"], "8020");
        assert_eq!(view["word"]["endian"], "big");
        assert_eq!(view["word"]["definition_address"], 32);
        assert_eq!(view["word"]["offsets"], serde_json::json!([32, 33]));
        assert_eq!(view["can_reference"], false);
    }

    #[test]
    fn compare_images_counts_a_group_once_and_checks_its_second_bit() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::empty(dir.path());
        let def = dir.path().join("flags.xml");
        fs::write(
            &def,
            r#"<rom><romid><xmlid>FLAGS</xmlid><internalidaddress>0</internalidaddress>
          <internalidstring>OK</internalidstring><filesize>64</filesize></romid>
          <table type="BitwiseSwitch" name="Options" storageaddress="10">
            <bit name="Low" position="1"/><bit name="High" position="7"/>
          </table></rom>"#,
        )
        .unwrap();
        for name in ["a.bin", "b.bin"] {
            let path = dir.path().join(name);
            let mut bytes = [0u8; 64];
            bytes[..2].copy_from_slice(b"OK");
            fs::write(&path, bytes).unwrap();
            session.load(&def, &path, None, None, None).unwrap();
        }
        let flag = Action::Flag {
            offset: 1,
            on: true,
        };
        session.run(0, 0, "Options", flag).unwrap();
        let report = session.compare_images(0, 1, 1, 0).unwrap();
        assert_eq!(report.tables.different, ["Options"]);
        assert!(report.tables.equal.is_empty());
        session.run(0, 1, "Options", Action::Checkpoint).unwrap();
        session
            .run(
                0,
                2,
                "Options",
                Action::Flag {
                    offset: 0,
                    on: true,
                },
            )
            .unwrap();
        session
            .run(
                0,
                3,
                "Options",
                Action::Flag {
                    offset: 1,
                    on: false,
                },
            )
            .unwrap();
        let reverted = session.run(0, 4, "Options", Action::Revert).unwrap();
        assert!(reverted.flags[1].on && !reverted.flags[0].on);
        assert!(!reverted.can_undo);
    }

    #[test]
    fn compare_images_reports_byte_ranges_and_different_sizes() {
        let dir = tempfile::tempdir().unwrap();
        let session = Session::new(dir.path()).unwrap();
        let report = session.compare_images(0, 0, 1, 0).unwrap();
        assert_eq!(report.bytes.different, 1);
        assert_eq!(report.bytes.first, Some(0x141));
        assert_eq!(report.bytes.blocks, 1);
        assert_eq!(report.bytes.last, Some(0x141));
        let short = session.compare_images(0, 0, 2, 0).unwrap();
        assert_eq!(short.bytes.last, Some(cal1::image(false).len() - 1));
        assert!(short.bytes.blocks > 1);
        assert!(short.tables.right_only.contains(&"Correction".into()));
        let page = session.diff_bytes(0, 0, 1, 0, 0).unwrap();
        assert_eq!(page, vec![(0x141, Some(20), Some(99))]);
        assert!(session.compare_images(0, 0, 1, 55).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn blocked_replace_keeps_the_disk_and_original_unchanged() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let path = dir.path().join("cal1.bin");
        // Allow reads, but hold the destination against replacement.
        let handle = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&path)
            .unwrap();
        let save = || Action::Save {
            draft: Some(Draft {
                selection: None,
                raw: false,
                row: Some(1),
                col: Some(0),
                text: "6.00".into(),
            }),
            as_name: None,
        };
        assert!(session.run(0, 0, "Ignition", save()).is_err());
        let unchanged = session.open(0).unwrap();
        assert_eq!(unchanged.cells[1][0].original, "-1.50");
        assert!(!unchanged.dirty && !unchanged.can_undo);
        assert_eq!(fs::read(&path).unwrap(), cal1::image(false));
        drop(handle);
        let saved = session.run(0, 0, "Ignition", save()).unwrap();
        assert_eq!(saved.cells[1][0].original, "6.00");
        assert_eq!(fs::read(&path).unwrap()[0x142], 40);
    }

    #[test]
    fn opening_twice_reuses_the_document_and_save_as_protects_other_rom() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let a = session.open(0).unwrap();
        let b = session.open(1).unwrap();
        assert_ne!(a.id, b.id);
        let save_as = |name: &str| Action::Save {
            draft: Some(Draft {
                selection: None,
                raw: false,
                row: Some(0),
                col: Some(0),
                text: "34.50".into(),
            }),
            as_name: Some(name.to_owned()),
        };
        for name in ["cal1b.bin", "CAL1B.BIN", "../cal1.bin"] {
            assert!(session.run(a.id, 0, "Ignition", save_as(name)).is_err());
        }
        assert_eq!(session.open(a.id).unwrap().name, "cal1.bin");
        assert_eq!(session.roms.len(), 3);
        let copy = session
            .run(a.id, 0, "Ignition", save_as("copy.bin"))
            .unwrap();
        assert_eq!(copy.name, "copy.bin");
        assert_eq!(session.open(a.id).unwrap().name, "copy.bin");
        let mut expected = cal1::image(false);
        expected[0x140] = 78;
        assert_eq!(fs::read(dir.path().join("copy.bin")).unwrap(), expected);
        assert_eq!(
            fs::read(dir.path().join("cal1.bin")).unwrap(),
            cal1::image(false)
        );
        assert_eq!(
            fs::read(dir.path().join("cal1b.bin")).unwrap(),
            cal1::image(true)
        );
    }

    #[test]
    fn update_guard_preserves_unsaved_documents() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        session.ensure_saved_for_install().unwrap();
        let before = fs::read(dir.path().join("cal1.bin")).unwrap();
        session
            .run(
                0,
                0,
                "Ignition",
                Action::Edit {
                    draft: Draft {
                        selection: None,
                        raw: false,
                        row: Some(1),
                        col: Some(0),
                        text: "6".into(),
                    },
                },
            )
            .unwrap();
        assert!(session.ensure_saved_for_install().is_err());
        assert_eq!(fs::read(dir.path().join("cal1.bin")).unwrap(), before);
    }

    #[test]
    fn reject_stale_or_wrong_requests_and_dirty_reload() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let edit = || Action::Edit {
            draft: Draft {
                selection: None,
                raw: false,
                row: Some(1),
                col: Some(0),
                text: "6".into(),
            },
        };
        assert!(session.run(99, 0, "Ignition", edit()).is_err());
        assert!(session.run(0, 0, "Load", edit()).is_err());
        let edited = session.run(0, 0, "Ignition", edit()).unwrap();
        assert!(edited.dirty);
        let save = || Action::Save {
            draft: None,
            as_name: None,
        };
        assert!(session.run(0, 0, "Ignition", save()).is_err());
        assert!(
            session
                .run(
                    0,
                    edited.revision,
                    "Ignition",
                    Action::Reopen { discard: false }
                )
                .is_err()
        );
        assert_eq!(
            fs::read(dir.path().join("cal1.bin")).unwrap(),
            cal1::image(false)
        );
        let saved = session.run(0, edited.revision, "Ignition", save()).unwrap();
        assert!(!saved.dirty);
        let mut expected = cal1::image(false);
        expected[0x142] = 40;
        assert_eq!(fs::read(dir.path().join("cal1.bin")).unwrap(), expected);
        let reopened = session
            .run(
                0,
                saved.revision,
                "Ignition",
                Action::Reopen { discard: false },
            )
            .unwrap();
        assert_eq!(reopened.cells[1][0].original, "6.00");
        assert!(!reopened.can_undo);
        assert!(session.run(0, saved.revision, "Ignition", edit()).is_err());
    }
}
