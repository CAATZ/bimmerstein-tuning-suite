//! One working image per document. All layouts and axes read the same bytes.
pub mod analysis;
pub mod checksum;
mod clipboard;
mod edit;
pub use edit::EditReport;
mod compare;
pub mod dyno;
pub mod logger;
pub mod operations;
mod scale;
mod schema;
pub mod transport;
pub use scale::affine;
mod output;
pub mod xdf;
pub mod xml;
pub use output::{same_path, write_file, write_file_if_unchanged, write_stream};

pub use schema::{Field, Kind, Reading, Storage, Table, Target};
use std::{collections::VecDeque, io};

#[derive(Clone, Copy)]
struct Change {
    address: usize,
    before: u8,
    after: u8,
    mask: u8,
}

impl Change {
    fn write(&self, bytes: &mut [u8], value: u8) {
        bytes[self.address] = (bytes[self.address] & !self.mask) | (value & self.mask);
    }
}

type Group = Vec<Change>;
struct Step {
    changes: Group,
    name: &'static str,
}

// Protect storage across every view, including separately named axes. A locked
// switch protects its own bits while leaving independently masked flags editable.
fn lock_masks(tables: &[Table], len: usize) -> Vec<u8> {
    let mut masks = Vec::new();
    for t in tables.iter().filter(|t| t.locked) {
        if masks.is_empty() {
            masks.resize(len, 0);
        }
        for (field, n) in t.stored_fields() {
            for i in 0..n {
                if let Some(offsets) = field.offsets(i) {
                    for address in offsets {
                        masks[address] |= field.storage.mask();
                    }
                }
            }
        }
    }
    masks
}

fn writable(locks: &[u8], changes: &[Change]) -> bool {
    locks.is_empty() || changes.iter().all(|c| locks[c.address] & c.mask == 0)
}

#[derive(Default)]
struct History {
    // Values, X and Y in logical order, only for tables with a local baseline.
    revert: Option<Box<[u8]>>,
    undo: VecDeque<Step>,
    redo: VecDeque<Step>,
}

impl History {
    // A later edit through another table may own one of these bytes. Do not
    // overwrite it or partially restore a group. This includes both bytes of a word.
    fn current(stack: &VecDeque<Step>, bytes: &[u8], locks: &[u8]) -> bool {
        stack.back().is_some_and(|group| {
            writable(locks, &group.changes)
                && group
                    .changes
                    .iter()
                    .all(|c| (bytes[c.address] ^ c.after) & c.mask == 0)
        })
    }

    fn restore(
        source: &mut VecDeque<Step>,
        destination: &mut VecDeque<Step>,
        bytes: &mut [u8],
        locks: &[u8],
    ) -> Result<(), String> {
        if !Self::current(source, bytes, locks) {
            return Err("No matching edit to restore. Check other views of this table.".into());
        }
        let mut group = source.pop_back().unwrap();
        for c in &mut group.changes {
            c.write(bytes, c.before);
            std::mem::swap(&mut c.before, &mut c.after);
        }
        destination.push_back(group);
        Ok(())
    }
}

pub struct Document {
    tables: Vec<Table>,
    active: usize,
    saved: Vec<u8>,
    bytes: Vec<u8>,
    history: Vec<History>,
    locks: Vec<u8>,
}

impl Document {
    pub fn new(bytes: Vec<u8>, table: Table) -> Result<Self, String> {
        Self::with_tables(bytes, vec![table])
    }

    pub fn with_tables(bytes: Vec<u8>, tables: Vec<Table>) -> Result<Self, String> {
        if tables.is_empty() {
            return Err("The document needs at least one table.".into());
        }
        for table in &tables {
            table.validate(bytes.len())?;
        }
        let history = tables.iter().map(|_| History::default()).collect();
        Ok(Self {
            locks: lock_masks(&tables, bytes.len()),
            tables,
            active: 0,
            saved: bytes.clone(),
            bytes,
            history,
        })
    }

    pub fn tables(&self) -> &[Table] {
        &self.tables
    }

    pub fn active(&self) -> usize {
        self.active
    }

    pub fn select(&mut self, index: usize) -> Result<(), String> {
        if index >= self.tables.len() {
            return Err("Unknown table.".into());
        }
        self.active = index;
        Ok(())
    }

    pub fn table(&self) -> &Table {
        &self.tables[self.active]
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Raw bytes in logical field order, including unnamed flag bits and
    /// unrecognized switch patterns. Mapping is the definition's own mapping.
    pub fn word_bytes(&self, field: &Field) -> Option<(Vec<u8>, Vec<u8>)> {
        let offsets = field.offsets(0)?;
        if offsets.clone().any(|i| i >= self.bytes.len()) {
            return None;
        }
        Some(offsets.map(|i| (self.bytes[i], self.saved[i])).unzip())
    }

    pub fn shared_tables(&self, target: Target) -> Result<Vec<usize>, String> {
        let (field, position) = self.table().locate(target)?;
        let mut bytes: Vec<_> = field.offsets(position).into_iter().flatten().collect();
        if bytes.is_empty() {
            return Ok(Vec::new());
        }
        bytes.sort_unstable();
        Ok(self
            .tables
            .iter()
            .enumerate()
            .filter(|(index, t)| {
                *index != self.active
                    && t.stored_fields()
                        .into_iter()
                        .any(|(field, count)| !field.affected_cells(count, &bytes).is_empty())
            })
            .map(|(i, _)| i)
            .collect())
    }

    pub fn dirty(&self) -> bool {
        self.bytes != self.saved
    }

    pub fn unsaved(&self, index: usize) -> bool {
        self.tables
            .get(index)
            .is_some_and(|t| t.dirty(&self.bytes, &self.saved))
    }

    pub fn has_checkpoint(&self, index: usize) -> bool {
        self.history.get(index).is_some_and(|h| h.revert.is_some())
    }

    pub fn table_dirty(&self, index: usize) -> bool {
        self.tables
            .get(index)
            .is_some_and(|t| match &self.history[index].revert {
                Some(point) => {
                    t.stored_bytes()
                        .zip(point.iter())
                        .any(|((address, mask), original)| {
                            (self.bytes[address] ^ original) & mask != 0
                        })
                }
                None => t.dirty(&self.bytes, &self.saved),
            })
    }

    pub fn read(&self, target: Target) -> Result<Reading, String> {
        self.read_from(self.active, target)
    }

    pub fn read_from(&self, index: usize, target: Target) -> Result<Reading, String> {
        let table = self.tables.get(index).ok_or("Unknown table.")?;
        let mut value = table.read(
            target,
            &self.bytes,
            &self.saved,
            self.history[index].revert.as_deref(),
        )?;
        if value.editable && !self.locks.is_empty() {
            let (field, i) = table.locate(target)?;
            value.editable = field.offsets(i).is_some_and(|mut offsets| {
                offsets.all(|address| self.locks[address] & field.storage.mask() == 0)
            });
        }
        Ok(value)
    }

    fn append_change(
        &self,
        group: &mut Group,
        target: Target,
        text: &str,
        raw: bool,
        paste: bool,
    ) -> Result<EditReport, String> {
        let table = self.table();
        if table.locked {
            return Err("This table is locked.".into());
        }
        let (field, index) = table.locate(target)?;
        let offsets = field.offsets(index).ok_or("This axis is fixed.")?;
        let text = text.trim();
        let mut requested = None;
        let value = if let Some(presets) = table.presets(target) {
            if raw {
                return Err("Choose a named preset.".into());
            }
            presets
                .iter()
                .find(|(_, n)| n == text)
                .ok_or("Choose a named preset.")?
                .0
        } else {
            let number = field.parse_input(text, raw, paste)?;
            if !raw {
                let actual = field.real(field.read_storage(offsets.clone(), &self.bytes));
                if number == actual {
                    return Ok(EditReport::numeric(number, actual, false, false));
                }
            }
            let (code, limited) = field.store_number(number, raw)?;
            requested = Some((number, limited));
            code
        };
        let numeric;
        let encoded = if let Storage::Patterns(patterns) = field.storage.base() {
            patterns[value as usize].as_slice()
        } else {
            numeric = field.storage.encode(value);
            &numeric[..field.storage.width()]
        };
        let mask = field.storage.mask();
        let entries = offsets.zip(encoded).map(|(address, &after)| Change {
            address,
            before: self.bytes[address],
            after,
            mask,
        });
        let changed = entries.clone().any(|c| (c.before ^ c.after) & mask != 0);
        if changed {
            group.extend(entries);
        }
        Ok(match requested {
            Some((number, limited)) => EditReport::numeric(
                number,
                if raw { value as f64 } else { field.real(value) },
                limited,
                changed,
            ),
            None => EditReport::one(changed),
        })
    }

    fn validate_edits(&self, changes: &Group) -> Result<(), String> {
        if !writable(&self.locks, changes) {
            return Err("The selection shares storage with a locked table.".into());
        }
        Ok(())
    }

    fn apply(&mut self, changes: Group) -> Result<(), String> {
        self.apply_named(changes, "Edit")
    }

    fn apply_named(&mut self, changes: Group, name: &'static str) -> Result<(), String> {
        self.validate_edits(&changes)?;
        self.commit(changes, name);
        Ok(())
    }

    fn commit(&mut self, changes: Group, name: &'static str) {
        if changes.is_empty() {
            return;
        }
        for item in &changes {
            item.write(&mut self.bytes, item.after);
        }
        let history = &mut self.history[self.active];
        if history.undo.len() == 200 {
            history.undo.pop_front();
        }
        history.undo.push_back(Step { changes, name });
        history.redo.clear();
    }

    // Single-value callers can round-trip the formatted Reading unchanged.
    // Desktop drafts and self-describing clipboard blocks carry explicit values.
    fn display_draft<'a>(&self, target: Target, text: &'a str) -> Option<(Target, &'a str)> {
        let same = self
            .read(target)
            .is_ok_and(|v| v.editable && v.text == text.trim());
        (!same).then_some((target, text))
    }

    pub fn edit(&mut self, target: Target, text: &str) -> Result<(), String> {
        self.edit_values(self.display_draft(target, text), false)
    }

    /// A named bit has its own storage mask, but the group owns the undo stack.
    pub fn edit_flag(&mut self, index: usize, on: bool) -> Result<(), String> {
        let field = self.tables.get(index).ok_or("Unknown flag.")?;
        if !matches!(field.values.storage.base(), Storage::Bit(_)) {
            return Err("Expected a bit switch.".into());
        }
        let group = self.active;
        self.active = index;
        let changes =
            self.draft_changes([(Target::Cell(0, 0), if on { "On" } else { "Off" })], false);
        self.active = group;
        self.apply(changes?.0)
    }

    pub fn edit_group(&mut self, edits: &[(Target, &str)]) -> Result<(), String> {
        self.edit_values(edits.iter().copied(), false)
    }

    pub fn edit_values<'a>(
        &mut self,
        edits: impl IntoIterator<Item = (Target, &'a str)>,
        raw: bool,
    ) -> Result<(), String> {
        self.edit_report(edits, raw).map(|_| ())
    }

    pub fn edit_report<'a>(
        &mut self,
        edits: impl IntoIterator<Item = (Target, &'a str)>,
        raw: bool,
    ) -> Result<EditReport, String> {
        let (changes, report) = self.draft_changes(edits, raw)?;
        self.apply(changes)?;
        Ok(report)
    }

    fn draft_changes<'a>(
        &self,
        edits: impl IntoIterator<Item = (Target, &'a str)>,
        raw: bool,
    ) -> Result<(Group, EditReport), String> {
        let mut changes = Vec::new();
        let mut report = EditReport::default();
        for (target, text) in edits {
            report += self.append_change(&mut changes, target, text, raw, false)?;
        }
        Ok((Self::merge_changes(changes)?, report))
    }

    fn merge_changes(mut changes: Group) -> Result<Group, String> {
        changes.sort_unstable_by_key(|c| c.address);
        if changes.windows(2).any(|pair| {
            pair[0].address == pair[1].address
                && (pair[0].after != pair[1].after || pair[0].mask != pair[1].mask)
        }) {
            return Err("Conflicting edits to shared bytes.".into());
        }
        changes.dedup_by_key(|c| c.address);
        Ok(changes)
    }

    pub fn edit_raw(&mut self, target: Target, raw: i64) -> Result<(), String> {
        self.edit_values([(target, raw.to_string().as_str())], true)
    }

    pub fn paste(&mut self, target: Target, text: &str) -> Result<(), String> {
        // Legacy single-value callers can return a rounded Reading with extra
        // trailing zeros. The editor uses paste_report for explicit input.
        if matches!(target, Target::Cell(..))
            && !text.contains(['\t', '\n', '\r'])
            && let Ok(number) = text.trim().parse::<f64>()
            && self
                .read(target)
                .is_ok_and(|v| v.editable && v.text.parse::<f64>() == Ok(number))
        {
            return Ok(());
        }
        self.paste_nonempty(target, text, false)
    }

    pub fn paste_raw(&mut self, target: Target, text: &str) -> Result<(), String> {
        self.paste_nonempty(target, text, true)
    }

    fn paste_nonempty(&mut self, target: Target, text: &str, raw: bool) -> Result<(), String> {
        if self.paste_block(target, text, raw)?.is_empty() {
            return Err("No valid cells to paste.".into());
        }
        Ok(())
    }

    /// Return visible destinations in row-major order, including unchanged values.
    /// The grid selects the entire table for a table paste, excluding its axes.
    pub fn paste_block(
        &mut self,
        target: Target,
        text: &str,
        raw: bool,
    ) -> Result<Vec<usize>, String> {
        self.paste_report(target, text, raw)
            .map(|(touched, _)| touched)
    }

    pub fn paste_report(
        &mut self,
        target: Target,
        text: &str,
        raw: bool,
    ) -> Result<(Vec<usize>, EditReport), String> {
        let table = self.table();
        table.locate(target)?;
        if table.locked {
            return Err("This table is locked.".into());
        }
        let Target::Cell(row, col) = target else {
            return Err("Select a data cell to paste a block.".into());
        };
        if let Some((header, body)) = text.split_once(']')
            && matches!(header, "[Table3D" | "[Table2D" | "[Table1D")
        {
            let body = body.trim_start_matches(['\t', ' ']);
            let body = body
                .strip_prefix("\r\n")
                .or_else(|| body.strip_prefix('\n'))
                .unwrap_or(body);
            let cells = 0..table.rows * table.cols;
            let report = self.paste_table(row * table.cols + col, body)?;
            return Ok((cells.collect(), report));
        }
        let mut lines = text.lines().peekable();
        // Excel pads a selection tag with empty columns. Keep data rows untouched.
        let header = lines.peek().copied().unwrap_or_default();
        let (raw, tagged, axes) = match header.trim_end_matches('\t') {
            "[RawSelection3D]" | "[RawSelection2D]" | "[RawSelection1D]" => (true, true, false),
            "[Selection3D]" | "[Selection2D]" | "[Selection1D]" => (false, true, false),
            _ if header.starts_with("[SelectionAxes]\t") => (false, false, true),
            _ => (raw, false, false),
        };
        if tagged || axes {
            lines.next();
        }
        let mut changes = Vec::new();
        let mut touched = Vec::new();
        let mut report = EditReport::default();
        for (r, line) in (row..).zip(lines) {
            for (c, token) in (col..).zip(line.split('\t').skip(usize::from(axes))) {
                if r >= table.rows || c >= table.cols || matches!(token.trim(), "" | "x") {
                    report.skipped += 1;
                    continue;
                }
                match self.append_change(&mut changes, Target::Cell(r, c), token, raw, true) {
                    Ok(count) => {
                        report += count;
                        touched.push(r * table.cols + c)
                    }
                    Err(_) if tagged => report.skipped += 1,
                    Err(err) => return Err(err),
                }
            }
        }
        self.apply_named(changes, "Paste")?;
        Ok((touched, report))
    }

    pub fn clear_undo_history(&mut self) {
        let h = &mut self.history[self.active];
        h.undo.clear();
        h.redo.clear();
    }

    pub fn undo_steps(&self) -> impl Iterator<Item = (&'static str, usize)> + '_ {
        self.history[self.active].undo.iter().rev().map(|s| {
            (
                s.name,
                s.changes.iter().filter(|c| c.after != c.before).count(),
            )
        })
    }

    pub fn undo_depth(&self) -> usize {
        self.history[self.active].undo.len()
    }

    pub fn can_undo(&self) -> bool {
        self.can_undo_at(self.active)
    }
    pub fn can_undo_at(&self, index: usize) -> bool {
        self.history
            .get(index)
            .is_some_and(|h| History::current(&h.undo, &self.bytes, &self.locks))
    }

    /// Sorted physical offsets touched by the latest edit, including split words.
    /// Undo moves the group to Redo. A no-op may refresh the previous group.
    pub fn last_edit_bytes(&self, undone: bool) -> Option<Vec<usize>> {
        let history = &self.history[self.active];
        let group = if undone { &history.redo } else { &history.undo }.back()?;
        let mut bytes: Vec<_> = group.changes.iter().map(|c| c.address).collect();
        bytes.sort_unstable();
        Some(bytes)
    }

    pub fn can_redo(&self) -> bool {
        History::current(&self.history[self.active].redo, &self.bytes, &self.locks)
    }

    pub fn undo(&mut self) -> Result<(), String> {
        let h = &mut self.history[self.active];
        History::restore(&mut h.undo, &mut h.redo, &mut self.bytes, &self.locks)
    }

    pub fn redo(&mut self) -> Result<(), String> {
        let h = &mut self.history[self.active];
        History::restore(&mut h.redo, &mut h.undo, &mut self.bytes, &self.locks)
    }

    /// The caller replaces the file atomically. Only success advances history and Original.
    pub fn save(
        &mut self,
        draft: Option<(Target, &str)>,
        replace: impl FnOnce(&[u8]) -> io::Result<()>,
    ) -> Result<(), String> {
        let draft = draft.and_then(|(target, text)| self.display_draft(target, text));
        self.persist(draft, false, None, |candidate, _| replace(candidate))
    }

    pub fn save_raw(
        &mut self,
        draft: Option<(Target, i64)>,
        replace: impl FnOnce(&[u8]) -> io::Result<()>,
    ) -> Result<(), String> {
        let text = draft.map(|(p, v)| (p, v.to_string()));
        self.persist(
            text.as_ref().map(|(p, v)| (*p, v.as_str())),
            true,
            None,
            |candidate, _| replace(candidate),
        )
    }

    /// Supply both the completed candidate and the last loaded or saved bytes
    /// so an in-place writer can check its destination immediately before replacing it.
    pub fn persist<'a>(
        &mut self,
        draft: impl IntoIterator<Item = (Target, &'a str)>,
        raw: bool,
        checksum: Option<(checksum::Family, Option<&[u8]>)>,
        replace: impl FnOnce(&[u8], &[u8]) -> io::Result<()>,
    ) -> Result<(), String> {
        let (changes, _) = self.draft_changes(draft, raw)?;
        self.validate_edits(&changes)?;
        let mut candidate = self.bytes.clone();
        for item in &changes {
            item.write(&mut candidate, item.after);
        }
        if let Some((family, reference)) = checksum {
            // As in RomImage.save, checksum fields are finalized after all table edits.
            candidate = checksum::correct(family, &candidate, reference)?;
        }
        replace(&candidate, &self.saved).map_err(|err| format!("Save failed. {err}"))?;
        self.commit(changes, "Edit");
        self.bytes.copy_from_slice(&candidate);
        for history in &mut self.history {
            history.revert = None;
        }
        self.saved = candidate;
        Ok(())
    }
}
