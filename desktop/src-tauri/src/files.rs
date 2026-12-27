//! Native file access for selected local images. No path is supplied by a table.
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
use suite_engine::{
    Document, Target,
    checksum::{self, Family},
    same_path, write_file, xdf,
    xml::{self, ChecksumSupport},
};

pub(crate) enum Definition {
    Xml(Vec<xml::Definition>),
    Xdf(Box<xdf::Definition>, PathBuf),
}

pub(crate) fn is_xdf(path: &Path) -> bool {
    path.extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("xdf"))
}

pub(crate) fn parse(path: &Path) -> Result<Definition, String> {
    let source =
        fs::read_to_string(path).map_err(|e| format!("Could not read {}. {e}", path.display()))?;
    if is_xdf(path) {
        xdf::parse(&source).map(|def| Definition::Xdf(Box::new(def), path.to_owned()))
    } else {
        xml::parse(&source).map(Definition::Xml)
    }
}

impl Definition {
    fn identify(&self, image: &[u8]) -> Result<ChecksumSupport, String> {
        match self {
            // Bind correction to the primary section. An unsupported section
            // restricts the entire image, including overlapping table aliases.
            Self::Xml(defs) => {
                let (first, others) = defs.split_first().ok_or("Missing ROM definition.")?;
                let mut support = first.checksum_support(image)?;
                for other in others {
                    if let inspection @ ChecksumSupport::Inspection(_) =
                        other.checksum_support(image)?
                    {
                        support = inspection;
                    }
                }
                Ok(support)
            }
            Self::Xdf(def, _) => {
                def.validate_image(image, true)?;
                Ok(ChecksumSupport::Method(checksum::detect(image)))
            }
        }
    }

    fn open(&self, image: Vec<u8>, read_only: bool) -> Result<Document, String> {
        let mut tables = match self {
            Self::Xml(defs) => {
                let mut tables = Vec::new();
                for def in defs {
                    tables.extend(def.tables_for_image(&image)?);
                }
                tables
            }
            Self::Xdf(def, _) => def.tables.clone(),
        };
        if read_only {
            for table in &mut tables {
                table.locked = true;
            }
        }
        for_editor(image, tables)
    }
}

// Qt displays vertical curves as one row. Orient them before creating the
// document so we don't clone the whole library, image and history to do it.
pub fn for_editor(
    image: Vec<u8>,
    mut tables: Vec<suite_engine::Table>,
) -> Result<Document, String> {
    for t in &mut tables {
        if t.kind == suite_engine::Kind::Curve && t.cols == 1 {
            std::mem::swap(&mut t.rows, &mut t.cols);
            std::mem::swap(&mut t.x, &mut t.y);
        }
    }
    Document::with_tables(image, tables)
}

#[derive(Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct Recent {
    pub path: PathBuf,
    pub explicit: Option<(PathBuf, Option<String>, Option<usize>)>,
}

fn stamp(path: &Path) -> Option<(u64, std::time::SystemTime)> {
    let meta = fs::metadata(path).ok()?;
    Some((meta.len(), meta.modified().ok()?))
}

pub struct Source {
    pub number: usize,
    stamp: Option<(u64, std::time::SystemTime)>,
    pub flags: BTreeMap<usize, Vec<(String, usize)>>,
    pub path: PathBuf,
    pub definition: String,
    pub chosen_path: Option<PathBuf>,
    pub categories: Vec<String>,
    pub sections: Vec<String>,
    pub descriptions: Vec<String>,
    pub warnings: Vec<String>,
    hidden: Vec<bool>,
    levels: Vec<usize>,
    increments: Vec<[f64; 2]>,
    channels: Vec<[Option<String>; 3]>,
    // Explicit definition opens keep their original file and frame choice on F5.
    explicit: Option<(PathBuf, Option<String>, Option<usize>)>,
    selected: Definition,
    size: usize,
    support: ChecksumSupport,
    reference: Option<(PathBuf, Vec<u8>)>,
}

pub(crate) fn read(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| format!("Could not read {}. {e}", path.display()))
}

pub fn load(
    definition: &Path,
    image: &Path,
    xmlid: Option<&str>,
    frame: Option<usize>,
    reference: Option<&Path>,
) -> Result<(Source, Document), String> {
    let bytes = read(image)?;
    let definition = std::path::absolute(definition).map_err(|e| e.to_string())?;
    let selected = match parse(&definition)? {
        xdf @ Definition::Xdf(..) => {
            if xmlid.is_some() || frame.is_some() {
                return Err("XML ID and frame apply only to ROM XML.".into());
            }
            xdf
        }
        Definition::Xml(mut defs) if xmlid.is_none() && frame.is_none() => Definition::Xml(
            xml::take_catalog_match(&mut defs, &bytes)
                .ok_or("No definition matches this image.")?,
        ),
        Definition::Xml(mut defs) => {
            let index = xml::select(&defs, &bytes, xmlid, frame)?;
            Definition::Xml(vec![defs.swap_remove(index)])
        }
    };
    let (mut source, doc) = load_selected(selected, image, bytes, reference)?;
    source.explicit = Some((definition, xmlid.map(String::from), frame));
    Ok((source, doc))
}

fn frame_label(size: usize, image_size: usize) -> String {
    let kind = if size < image_size { "Partial" } else { "Full" };
    let units = if size.is_multiple_of(1024 * 1024) {
        format!("{} MB", size / (1024 * 1024))
    } else if size.is_multiple_of(1024) {
        format!("{} KB", size / 1024)
    } else {
        format!("{size} bytes")
    };
    format!("{kind} BIN ({units})")
}

pub(crate) fn load_selected(
    selected: Definition,
    image: &Path,
    bytes: Vec<u8>,
    reference: Option<&Path>,
) -> Result<(Source, Document), String> {
    let mut levels = Vec::new();
    let mut increments = Vec::new();
    let mut channels = Vec::new();
    let mut sections = Vec::new();
    let mut flags = BTreeMap::new();
    let (selected, label, metadata, mut warnings) = match selected {
        Definition::Xdf(mut def, path) => {
            let metadata = std::mem::take(&mut def.metadata)
                .into_iter()
                .enumerate()
                .map(|(i, m)| {
                    if let Some(bit) = m.flag_position {
                        flags.insert(i, vec![(def.tables[i].values.name.clone(), bit)]);
                    }
                    (m.category, m.description)
                })
                .collect::<Vec<_>>();
            let warnings = std::mem::take(&mut def.warnings);
            let title = def.title.clone();
            (Definition::Xdf(def, path), title, metadata, warnings)
        }
        Definition::Xml(mut defs) => {
            let mut labels = Vec::new();
            let mut metadata = Vec::new();
            let mut warnings = Vec::new();
            let dual = defs.len() == 2;
            for def in &mut defs {
                let section = def
                    .size
                    .filter(|_| dual)
                    .map(|n| frame_label(n, bytes.len()));
                labels.push(match def.size {
                    Some(size) => format!("{} · {size} bytes", def.id),
                    None => def.id.clone(),
                });
                warnings.append(&mut def.warnings);
                for (meta, t) in std::mem::take(&mut def.metadata)
                    .into_iter()
                    .zip(&mut def.tables)
                {
                    levels.push(meta.user_level);
                    if let Some((name, bits)) = meta.flags {
                        t.values.name = name;
                        flags.insert(metadata.len(), bits);
                    }
                    increments.push(meta.increments);
                    let mut names = [meta.logparam, meta.x_logparam, meta.y_logparam];
                    if t.kind == suite_engine::Kind::Curve && t.cols == 1 {
                        names.swap(1, 2);
                    }
                    channels.push(names);
                    if let Some(section) = &section {
                        sections.push(section.clone());
                        t.values.name.push_str(&format!(" [{section}]"));
                    }
                    metadata.push((meta.category, meta.description));
                }
            }
            (
                Definition::Xml(defs),
                labels.join(" + "),
                metadata,
                warnings,
            )
        }
    };
    let (categories, descriptions) = metadata
        .into_iter()
        .map(|(cat, desc)| (cat.unwrap_or_default(), desc.unwrap_or_default()))
        .unzip();
    let support = selected.identify(&bytes)?;
    if let ChecksumSupport::Inspection(method) = &support {
        warnings.push(format!("Read-only · Unsupported XML checksum method {method}. Checksums are unverified. Editing and saving are disabled."));
    }
    let size = bytes.len();
    let doc = selected.open(bytes, matches!(support, ChecksumSupport::Inspection(_)))?;
    let mut hidden = match &selected {
        Definition::Xml(defs) if defs.len() == 2 => {
            let (primary, secondary) = doc.tables().split_at(defs[0].tables.len());
            let mut hidden = vec![false; primary.len()];
            hidden.extend(xml::repeated_data(
                (&defs[0], primary),
                (&defs[1], secondary),
                size,
            ));
            hidden
        }
        _ => Vec::new(),
    };
    for (&first, bits) in &flags {
        hidden.resize(doc.tables().len(), false);
        hidden[first + 1..first + bits.len()].fill(true);
    }
    let mut source = Source {
        number: 0,
        stamp: stamp(image),
        flags,
        path: std::path::absolute(image).map_err(|e| e.to_string())?,
        definition: label,
        chosen_path: None,
        categories,
        sections,
        descriptions,
        levels,
        increments,
        channels,
        warnings,
        hidden,
        explicit: None,
        selected,
        size,
        support,
        reference: None,
    };
    if let Some(path) = reference {
        source.attach_reference(&doc, path)?;
    }
    Ok((source, doc))
}

impl Source {
    pub fn read_only(&self) -> bool {
        matches!(self.support, ChecksumSupport::Inspection(_))
    }
    fn family(&self) -> Option<Family> {
        match self.support {
            ChecksumSupport::Method(family) => family,
            ChecksumSupport::Inspection(_) => None,
        }
    }
    pub fn recent(&self) -> Recent {
        Recent {
            path: self.path.clone(),
            explicit: self.explicit.clone(),
        }
    }
    pub fn changed_on_disk(&self) -> bool {
        self.stamp != stamp(&self.path)
    }
    pub fn maf_preset(&self) -> Option<&'static str> {
        match self.family() {
            Some(Family::Ms41) => Some("MS41"),
            Some(Family::Ms43) => Some("MS43"),
            _ => None,
        }
    }

    pub fn definition_path(&self) -> Option<&Path> {
        match &self.selected {
            Definition::Xdf(_, path) => Some(path),
            Definition::Xml(_) => self
                .explicit
                .as_ref()
                .map(|(path, _, _)| path.as_path())
                .or(self.chosen_path.as_deref()),
        }
    }

    pub fn definition_table(&self, index: usize) -> Option<&suite_engine::Table> {
        match &self.selected {
            Definition::Xml(defs) => defs.iter().flat_map(|d| &d.tables).nth(index),
            Definition::Xdf(def, _) => def.tables.get(index),
        }
    }

    pub fn flag_word(&self, mut index: usize, len: usize) -> Option<(usize, suite_engine::Field)> {
        match &self.selected {
            Definition::Xdf(def, _) => def.flag_word(index).map(|word| (word.address, word)),
            Definition::Xml(defs) => {
                for def in defs {
                    if index < def.tables.len() {
                        return Some((def.flag_word_address(index)?, def.flag_word(index, len)?));
                    }
                    index -= def.tables.len();
                }
                None
            }
        }
    }

    pub fn flag_value(&self, mut index: usize, image: &[u8]) -> Option<f64> {
        match &self.selected {
            Definition::Xdf(def, _) => def.flag_value(index, image),
            Definition::Xml(defs) => {
                for def in defs {
                    if index < def.tables.len() {
                        return def.flag_value(index, image);
                    }
                    index -= def.tables.len();
                }
                None
            }
        }
    }

    pub fn definition_address(&self, index: usize, target: Target) -> Option<usize> {
        let original = self.definition_table(index)?;
        // for_editor presents a vertical curve as a row. Undo only that transpose.
        let target = if original.kind == suite_engine::Kind::Curve && original.cols == 1 {
            match target {
                Target::Cell(r, c) => Target::Cell(c, r),
                Target::X(i) => Target::Y(i),
                Target::Y(i) => Target::X(i),
            }
        } else {
            target
        };
        original.storage_address(target)
    }

    pub fn hidden(&self, i: usize) -> bool {
        self.hidden.get(i).copied().unwrap_or(false)
    }
    pub fn level(&self, i: usize) -> usize {
        self.levels.get(i).copied().unwrap_or(1)
    }
    pub fn increments(&self, i: usize) -> Option<[f64; 2]> {
        self.increments.get(i).copied()
    }
    pub fn channels(&self, i: usize) -> [Option<String>; 3] {
        self.channels.get(i).cloned().unwrap_or_default()
    }
    pub fn axis_channels(&self, i: usize) -> [Option<&str>; 2] {
        self.channels
            .get(i)
            .map_or([None; 2], |[_, x, y]| [x.as_deref(), y.as_deref()])
    }
    pub fn uses_library(&self) -> bool {
        self.explicit.is_none()
    }

    pub fn restore_reference(&mut self, doc: &Document, previous: &Source) {
        if self.needs_reference()
            && let Some((path, _)) = &previous.reference
        {
            // A missing or incompatible reference is requested again at Save.
            let _ = self.attach_reference(doc, path);
        }
    }

    pub fn reload(&mut self) -> Result<Document, String> {
        if let Some((path, id, frame)) = &self.explicit {
            let (mut source, doc) = load(path, &self.path, id.as_deref(), *frame, None)?;
            if self.read_only() && !source.read_only() {
                return Err("Read-only inspection changed. Reopen the image to edit it.".into());
            }
            source.restore_reference(&doc, self);
            source.number = self.number;
            *self = source;
            return Ok(doc);
        }
        let bytes = read(&self.path)?;
        if bytes.len() != self.size || self.selected.identify(&bytes)? != self.support {
            return Err("Image size or checksum family changed. Open the file again.".into());
        }
        let doc = self.selected.open(bytes, self.read_only())?;
        self.stamp = stamp(&self.path);
        if let Some((path, _)) = self.reference.take() {
            // A missing or incompatible reference is requested again at Save.
            let _ = self.attach_reference(&doc, &path);
        }
        Ok(doc)
    }

    pub fn attach_reference(&mut self, doc: &Document, path: &Path) -> Result<(), String> {
        if self.read_only() {
            return Err("Read-only inspection cannot use a checksum reference.".into());
        }
        let full = read(path)?;
        checksum::validate_reference(doc.bytes(), &full)?;
        self.reference = Some((std::path::absolute(path).map_err(|e| e.to_string())?, full));
        Ok(())
    }

    fn reference_bytes(&self) -> Option<&[u8]> {
        self.reference.as_ref().map(|(_, full)| full.as_slice())
    }

    pub fn can_reference(&self) -> bool {
        self.family() == Some(Family::Ms43) && self.size == 0x10000
    }

    pub fn needs_reference(&self) -> bool {
        self.can_reference() && self.reference.is_none()
    }

    pub fn copy_to(&self, doc: &Document, destination: &Path) -> Result<String, String> {
        self.check_destination(destination)?;
        let output;
        let bytes = if let Some(family) = self.family() {
            output = checksum::correct(family, doc.bytes(), self.reference_bytes())?;
            &output[..]
        } else {
            doc.bytes()
        };
        write_file(destination, bytes).map_err(|e| format!("Save copy failed. {e}"))?;
        Ok(self.verification(bytes).0)
    }

    fn check_destination(&self, destination: &Path) -> Result<(), String> {
        if self.read_only() {
            return Err(
                "Read-only inspection. Saving is disabled for this XML checksum method.".into(),
            );
        }
        self.protect_reference(destination)
    }

    pub(super) fn protect_reference(&self, destination: &Path) -> Result<(), String> {
        if self
            .reference
            .as_ref()
            .is_some_and(|(path, _)| same_path(path, destination))
        {
            return Err(
                "Choose a different output file to preserve the full checksum reference.".into(),
            );
        }
        Ok(())
    }

    pub fn save<'a>(
        &mut self,
        doc: &mut Document,
        draft: impl IntoIterator<Item = (Target, &'a str)>,
        raw: bool,
        save_as: Option<&Path>,
    ) -> Result<(), String> {
        // A Save As path has already gone through the native overwrite prompt.
        let destination = save_as.unwrap_or(&self.path);
        self.check_destination(destination)?;
        let method = self.family().map(|family| (family, self.reference_bytes()));
        doc.persist(draft, raw, method, |candidate, baseline| {
            if save_as.is_some() {
                write_file(destination, candidate)
            } else {
                suite_engine::write_file_if_unchanged(destination, candidate, baseline)
            }
        })?;
        if let Some(path) = save_as {
            self.path = path.to_owned();
        }
        self.stamp = stamp(&self.path);
        Ok(())
    }

    pub fn status(&self, doc: &Document) -> (String, Vec<checksum::Region>) {
        if self.needs_reference() {
            return (
                "MS43 · Choose the matching full BIN before saving".into(),
                vec![],
            );
        }
        // As in Qt, the stored checksums describe the saved image until Save.
        if self.family().is_some() && doc.dirty() {
            return ("Checksum pending".into(), vec![]);
        }
        self.verification(doc.bytes())
    }

    fn verification(&self, bytes: &[u8]) -> (String, Vec<checksum::Region>) {
        if let ChecksumSupport::Inspection(method) = &self.support {
            return (
                format!("Read-only · Unsupported XML checksum method {method}"),
                vec![],
            );
        }
        let Some(family) = self.family() else {
            return ("No checksum method for this definition".into(), vec![]);
        };
        let report = checksum::report(family, bytes, self.reference_bytes());
        if report.ok() {
            return ("Checksums verified".into(), report.regions);
        }
        let summary = report
            .regions
            .iter()
            .filter(|region| matches!(region.status, "mismatch" | "unavailable"))
            .map(|r| format!("{} {} · {}", r.name, r.status, r.detail))
            .collect::<Vec<_>>()
            .join(" · ");
        (summary, report.regions)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use suite_engine::Target::Cell;
    use tempfile::tempdir;

    const XML: &str = r#"<rom><romid><xmlid>UNIT</xmlid><internalidaddress>0</internalidaddress><internalidstring>OK</internalidstring><filesize>64</filesize></romid>
      <table name="Value" category="Demo" description="Example" type="1D" storageaddress="08"><scaling expression="x*2" format="0"/></table>
      <table name="Identity" type="1D" storageaddress="00"/>
    </rom>"#;

    #[test]
    fn unsupported_xml_checksums_are_inspection_only_including_reload_and_copy() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("source.bin");
        let dest = dir.path().join("copy.bin");
        let def = dir.path().join("source.xml");
        let input = XML.replace("</romid>", r#"</romid><checksum type="vendor"/>"#);
        fs::write(&def, &input).unwrap();
        let mut bytes = [0; 64];
        bytes[..2].copy_from_slice(b"OK");
        bytes[8] = 12;
        fs::write(&path, bytes).unwrap();
        let (mut src, mut doc) = load(&def, &path, None, None, None).unwrap();
        assert!(src.read_only());
        assert!(src.warnings.iter().any(|w| w.contains("vendor")));
        assert!(src.status(&doc).0.contains("Read-only"));
        assert_eq!(doc.read(Cell(0, 0)).unwrap().real, 24.);
        assert!(doc.tables().iter().all(|t| t.locked));
        assert!(doc.edit(Cell(0, 0), "26").is_err());
        for output in [None, Some(dest.as_path())] {
            assert!(
                src.save(&mut doc, None, false, output)
                    .unwrap_err()
                    .contains("Read-only")
            );
        }
        assert!(src.copy_to(&doc, &dest).is_err());
        assert!(!dest.exists());
        assert_eq!(fs::read(&path).unwrap(), bytes);
        let mut reloaded = src.reload().unwrap();
        assert!(reloaded.tables().iter().all(|t| t.locked));
        assert!(src.save(&mut reloaded, None, true, None).is_err());
        let (mut library, _) =
            load_selected(parse(&def).unwrap(), &path, bytes.to_vec(), None).unwrap();
        assert!(library.reload().unwrap().tables().iter().all(|t| t.locked));
        for invalid in [
            input.replace("vendor", "ms41"),
            input.replace("vendor", "ms42"),
            input.replace("vendor", "ms43"),
            input.replace(">OK<", ">NO<"),
            input.replace(">64<", ">32<"),
            input.replace("address=\"08\"", "address=\"80\""),
        ] {
            fs::write(&def, invalid).unwrap();
            assert!(load(&def, &path, None, None, None).is_err());
            assert!(src.reload().is_err());
        }
        fs::write(&def, XML).unwrap();
        assert!(src.reload().is_err());
        assert!(src.read_only());
        assert!(!load(&def, &path, None, None, None).unwrap().0.read_only());
    }

    #[test]
    fn audit_recent_remembers_the_original_directory_for_image_and_definition() {
        let d = tempfile::tempdir_in(".").unwrap();
        let relative = Path::new(d.path().file_name().unwrap());
        let def = relative.join("demo.xml");
        let path = relative.join("source.bin");
        let mut bytes = [0; 64];
        bytes[..2].copy_from_slice(b"OK");
        fs::write(&def, XML).unwrap();
        fs::write(&path, bytes).unwrap();
        let (src, _) = load(&def, &path, None, None, None).unwrap();
        let recent = src.recent();
        assert_eq!(recent.path, std::path::absolute(&path).unwrap());
        assert_eq!(
            recent.explicit.unwrap().0,
            std::path::absolute(&def).unwrap()
        );
    }

    #[test]
    fn audit_in_place_save_checks_bytes_even_with_identical_timestamp_and_length() {
        let d = tempdir().unwrap();
        let def = d.path().join("demo.xml");
        let path = d.path().join("source.bin");
        let mut bytes = [0; 64];
        bytes[..2].copy_from_slice(b"OK");
        fs::write(&def, XML).unwrap();
        fs::write(&path, bytes).unwrap();
        let (mut src, mut doc) = load(&def, &path, None, None, None).unwrap();
        doc.edit_raw(Cell(0, 0), 4).unwrap();
        let stamp = src.stamp.unwrap().1;
        bytes[54] = 19;
        fs::write(&path, bytes).unwrap();
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(stamp)
            .unwrap();
        assert!(!src.changed_on_disk());
        let draft = Some((Cell(0, 0), "8"));
        let error = src.save(&mut doc, draft, true, None).unwrap_err();
        assert!(error.contains("changed on disk"));
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert!(doc.dirty() && doc.can_undo());
        assert_eq!(doc.bytes()[8], 4);
        src.save(&mut doc, draft, true, Some(&path)).unwrap();
        assert_eq!(fs::read(&path).unwrap()[8], 8);
        assert!(!doc.dirty());
        fs::remove_file(&path).unwrap();
        assert!(
            src.save(&mut doc, draft, true, None)
                .unwrap_err()
                .contains("changed on disk")
        );
        assert!(!path.exists());
    }

    #[test]
    fn audit_copy_reports_checksum_of_copy_without_committing_unsaved_work() {
        let d = tempdir().unwrap();
        let path = d.path().join("cal1.bin");
        let dest = d.path().join("copy.bin");
        let definition = d.path().join("cal1.xml");
        let xml = XML.replace("<filesize>64", "<submodel>MS41.1</submodel><filesize>24kb");
        fs::write(&definition, xml).unwrap();
        let mut bytes = vec![0; 0x6000];
        bytes[..2].copy_from_slice(b"OK");
        fs::write(&path, &bytes).unwrap();
        let (src, mut doc) = load(&definition, &path, None, None, None).unwrap();
        doc.edit_raw(Cell(0, 0), 30).unwrap();
        let status = src.copy_to(&doc, &dest).unwrap();
        assert!(status.contains("calibration checksum table"));
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(fs::read(&dest).unwrap(), doc.bytes());
        assert!(doc.dirty());
        assert_eq!(src.status(&doc).0, "Checksum pending");
    }

    #[test]
    fn save_replaces_the_current_file_and_save_as_sets_the_next_reload_path() {
        let d = tempdir().unwrap();
        let def = d.path().join("demo.xml");
        let path = d.path().join("source.bin");
        let dest = d.path().join("copy.bin");
        let mut original = vec![0; 64];
        original[..2].copy_from_slice(b"OK");
        fs::write(&def, XML).unwrap();
        fs::write(&path, &original).unwrap();
        let (mut src, mut doc) = load(&def, &path, None, None, None).unwrap();
        assert_eq!(src.categories[0], "Demo");
        assert_eq!(src.descriptions[0], "Example");
        assert!(src.warnings.is_empty());
        assert!(src.status(&doc).0.contains("No checksum"));
        let draft = Some((Cell(0, 0), "20"));
        src.save(&mut doc, draft, false, None).unwrap();
        original[8] = 10;
        assert!(!doc.dirty());
        assert_eq!(doc.bytes(), original);
        assert_eq!(src.path, path);
        fs::write(&dest, b"replace").unwrap();
        src.save(&mut doc, Some((Cell(0, 0), "22")), false, Some(&dest))
            .unwrap();
        assert_eq!(doc.bytes()[8], 11);
        assert!(!doc.dirty());
        assert_eq!(src.path, dest);
        assert_eq!(fs::read(&path).unwrap(), original);
        assert_eq!(fs::read(&dest).unwrap(), doc.bytes());
        let mut external = original.clone();
        external[8] = 12;
        fs::write(&dest, &external).unwrap();
        let fresh = src.reload().unwrap();
        assert_eq!(fresh.tables(), doc.tables());
        assert_eq!(fresh.bytes()[8], 12);
        external[0] = 0;
        fs::write(&dest, &external).unwrap();
        assert!(src.reload().is_err());
        // Simulate a missed focus notification. Saving must recheck the disk.
        external.push(1);
        fs::write(&dest, &external).unwrap();
        let err = src
            .save(&mut doc, Some((Cell(0, 0), "30")), true, None)
            .unwrap_err();
        assert!(err.contains("changed on disk"));
        assert_eq!(fs::read(&dest).unwrap(), external);
        fs::write(&dest, &original).unwrap();
        doc = src.reload().unwrap();
        doc.select(1).unwrap();
        // Python checks the definition at load time, not again at Save.
        src.save(&mut doc, Some((Cell(0, 0), "0")), true, None)
            .unwrap();
        assert_eq!(fs::read(&dest).unwrap()[0], 0);
        assert!(src.reload().is_err());
    }

    #[test]
    fn ms41_missing_checksum_table_still_saves_edits_without_claiming_verification() {
        let d = tempdir().unwrap();
        let path = d.path().join("cal1.bin");
        let definition = d.path().join("cal1.xml");
        let xml = XML.replace("<filesize>64", "<submodel>MS41.1</submodel><filesize>24kb");
        fs::write(&definition, xml).unwrap();
        let mut expected = vec![0; 0x6000];
        expected[..2].copy_from_slice(b"OK");
        fs::write(&path, &expected).unwrap();
        let (mut source, mut doc) = load(&definition, &path, None, None, None).unwrap();
        source
            .save(&mut doc, Some((Cell(0, 0), "30")), true, None)
            .unwrap();
        expected[8] = 30;
        assert!(fs::read(&path).unwrap() == expected);
        assert!(source.status(&doc).0.contains("calibration checksum table"));
        assert!(!doc.dirty());
    }

    #[test]
    fn xdf_checks_the_selected_size_before_read_and_after_external_changes() {
        let d = tempdir().unwrap();
        let def = d.path().join("example.XDF");
        let path = d.path().join("source.bin");
        fs::write(&def,r#"<XDFFORMAT><XDFHEADER><deftitle>Demo</deftitle><REGION type="0xFFFFFFFF" size="8"/></XDFHEADER>
         <XDFCONSTANT><title>Value</title><EMBEDDEDDATA mmedaddress="2" mmedelementsizebits="8"/></XDFCONSTANT></XDFFORMAT>"#).unwrap();
        fs::write(&path, [0; 8]).unwrap();
        let (mut source, _) = load(&def, &path, None, None, None).unwrap();
        assert_eq!(source.definition, "Demo");
        assert!(load(&def, &path, Some("ID"), None, None).is_err());
        fs::write(&path, [0; 9]).unwrap();
        assert!(source.reload().is_err());
    }

    const MS43: &str = r#"<rom><romid><xmlid>Test</xmlid><internalidaddress>8</internalidaddress>
        <internalidstring>430055</internalidstring><filesize>64kb</filesize></romid>
        <table name="Example" type="1D" sizex="2" storageaddress="40"/>
        <table name="Monitor" type="1D" storagetype="uint32" storageaddress="2FFC"/>
       </rom>"#;

    fn ms43_pair() -> (Vec<u8>, Vec<u8>) {
        let mut partial = vec![0; 0x10000];
        partial[8..14].copy_from_slice(b"430055");
        partial[0x20..0x26].copy_from_slice(b"111430");
        partial[0x3fe2] = 1;
        partial[0x3fe4..0x3fe8].copy_from_slice(&0x70040_u32.to_le_bytes());
        partial[0x3fe8..0x3fec].copy_from_slice(&0x70048_u32.to_le_bytes());
        let mut full = vec![0; 0x80000];
        full[0x6ffcc..0x6ffd2].copy_from_slice(b"111430");
        full[0x6ffba..0x6ffc0].copy_from_slice(b"430055");
        for (n, addr) in [0x70040_u32, 0x70044, 0x70044, 0x70048].iter().enumerate() {
            let offset = 0x6fdce + n * 4;
            full[offset..offset + 4].copy_from_slice(&addr.to_le_bytes());
        }
        (partial, full)
    }

    #[test]
    fn checksum_status_tracks_saved_bytes_and_reference_after_undo() {
        let d = tempdir().unwrap();
        let path = d.path().join("partial.bin");
        let reference = d.path().join("full.bin");
        let def = d.path().join("cal.xml");
        let (partial, mut full) = ms43_pair();
        fs::write(&def, MS43).unwrap();
        fs::write(&path, &partial).unwrap();
        fs::write(&reference, &full).unwrap();
        let (mut src, mut doc) = load_selected(
            parse(&def).unwrap(),
            &path,
            partial.clone(),
            Some(&reference),
        )
        .unwrap();
        assert!(src.status(&doc).1.iter().any(|r| r.status == "mismatch"));
        src.save(&mut doc, None, false, None).unwrap();
        assert_eq!(src.status(&doc).0, "Checksums verified");
        doc.edit_raw(Cell(0, 0), 9).unwrap();
        assert_eq!(src.status(&doc).0, "Checksum pending");
        let copy = d.path().join("copy.bin");
        assert_eq!(src.copy_to(&doc, &copy).unwrap(), "Checksums verified");
        assert!(checksum::report(Family::Ms43, &fs::read(copy).unwrap(), Some(&full)).ok());
        assert!(doc.dirty());
        doc.undo().unwrap();
        assert_eq!(src.status(&doc).0, "Checksums verified");

        // Same software and calibration, different monitor seed.
        full[0x6fdb8] = 1;
        fs::write(&reference, &full).unwrap();
        src.attach_reference(&doc, &reference).unwrap();
        assert!(src.status(&doc).0.contains("Calibration monitor"));
        src.save(&mut doc, None, false, None).unwrap();
        assert_eq!(src.status(&doc).0, "Checksums verified");
        fs::write(&path, partial).unwrap();
        let fresh = src.reload().unwrap();
        assert!(src.status(&fresh).1.iter().any(|r| r.status == "mismatch"));
    }

    #[test]
    fn ms43_partial_requires_a_valid_reference_and_keeps_both_inputs_unchanged() {
        let d = tempdir().unwrap();
        let path = d.path().join("source.bin");
        let reference = d.path().join("full.bin");
        let def = d.path().join("cal.xml");
        let dest = d.path().join("verified.bin");
        let (partial, full) = ms43_pair();
        fs::write(&def, MS43).unwrap();
        fs::write(&path, &partial).unwrap();
        let (mut src, mut doc) = load(&def, &path, None, None, None).unwrap();
        let draft = Some((Cell(0, 0), "9"));
        assert!(src.save(&mut doc, draft, true, Some(&dest)).is_err());
        assert_eq!(doc.bytes(), partial);
        assert!(!dest.exists());
        let mut wrong = full.clone();
        wrong[0x6ffba] = 0;
        fs::write(&reference, wrong).unwrap();
        assert!(load(&def, &path, None, None, Some(&reference)).is_err());
        fs::write(&reference, &full).unwrap();
        let (mut src, mut doc) = load(&def, &path, None, None, Some(&reference)).unwrap();
        src.save(&mut doc, draft, true, Some(&dest)).unwrap();
        assert_eq!(doc.bytes()[0x40], 9);
        assert!(checksum::report(Family::Ms43, doc.bytes(), Some(&full)).ok());
        assert_eq!(fs::read(&dest).unwrap(), doc.bytes());
        assert_eq!(fs::read(&path).unwrap(), partial);
        assert_eq!(fs::read(&reference).unwrap(), full);
    }

    #[test]
    fn ms43_corrects_stored_values_and_preserves_pending_work_on_write_failure() {
        let d = tempdir().unwrap();
        let path = d.path().join("source.bin");
        let reference = d.path().join("reference.bin");
        let def = d.path().join("example.xml");
        let output = d.path().join("copy.bin");
        let (partial, full) = ms43_pair();
        fs::write(&path, &partial).unwrap();
        fs::write(&reference, &full).unwrap();
        fs::write(&def, MS43).unwrap();
        fs::write(&output, b"replace").unwrap();
        let (mut src, mut doc) = load(&def, &path, None, None, Some(&reference)).unwrap();
        doc.edit_raw(Cell(0, 0), 5).unwrap();
        assert_eq!(src.status(&doc).0, "Checksum pending");
        assert!(src.status(&doc).1.is_empty());
        let edited = doc.bytes().to_vec();
        let draft = Some((Cell(0, 1), "9"));
        for target in [d.path(), &reference] {
            assert!(src.save(&mut doc, draft, true, Some(target)).is_err());
            assert_eq!(doc.bytes(), edited);
            assert!(doc.can_undo() && doc.dirty());
            assert_eq!(src.path, path);
        }
        doc.edit_raw(Cell(0, 1), 9).unwrap();
        doc.select(1).unwrap();
        // Checksum stores are finalized by the checksum manager after user edits.
        src.save(&mut doc, Some((Cell(0, 0), "99")), true, Some(&output))
            .unwrap();
        let mut expected = partial.clone();
        expected[0x40..0x42].copy_from_slice(&[5, 9]);
        expected[0x2ffc..0x3000].copy_from_slice(&0x0905_u32.to_le_bytes());
        // Independent bitwise CRC16 of [05 09 00 00 00 00 00 00 00], seed 3535.
        expected[0x3fe0..0x3fe2].copy_from_slice(&0x4057_u16.to_le_bytes());
        assert_eq!(fs::read(&output).unwrap(), expected);
        assert_eq!(src.path, output);
        let reopened = src.reload().unwrap();
        assert_eq!(reopened.bytes(), expected);
        assert_eq!(src.status(&reopened).0, "Checksums verified");
        assert!(!reopened.dirty() && !doc.dirty());
        assert_eq!(fs::read(&path).unwrap(), partial);
        assert_eq!(fs::read(&reference).unwrap(), full);

        // F5 reopens the reference from disk. A stale full image prompts on
        // the next Save without preventing a valid calibration from loading.
        fs::write(&reference, b"changed").unwrap();
        let mut fresh = src.reload().unwrap();
        assert!(src.needs_reference());
        assert!(src.save(&mut fresh, None, false, Some(&output)).is_err());
        assert_eq!(fs::read(&output).unwrap(), expected);
        fs::write(&reference, &full).unwrap();
        src.attach_reference(&fresh, &reference).unwrap();
        assert!(!src.needs_reference());
    }
}
