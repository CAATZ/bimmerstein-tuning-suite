//! Donor BINs live only for the import dialog and never enter the ROM tree.
use super::*;

#[derive(Default)]
pub(super) struct Donors {
    files: Vec<Rom>,
    pending: Option<PendingDonor>,
}

struct PendingDonor {
    path: PathBuf,
    options: Vec<catalog::Choice>,
    matches: bool,
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum OpenedDonor {
    Loaded {
        file: usize,
        name: String,
        path: PathBuf,
    },
    Choose {
        choices: Vec<String>,
        matches: bool,
    },
}

#[derive(Deserialize)]
#[serde(untagged)]
enum DonorRef {
    Open { id: usize, revision: u64 },
    Browsed { file: usize },
}

#[derive(Deserialize)]
pub struct Pair {
    id: usize,
    revision: u64,
    table: String,
    donor: DonorRef,
}

#[derive(Deserialize)]
pub struct Request {
    pair: Pair,
    index: usize,
    mode: ImportMode,
    selection: Option<Selection>,
}

#[derive(Serialize)]
pub struct Candidate {
    index: usize,
    name: String,
    category: String,
    rows: usize,
    cols: usize,
    compatible: bool,
}

#[derive(Serialize)]
pub struct Preview {
    source: WindowTable,
    plan: Option<Donor>,
    error: Option<String>,
}

impl Rom {
    fn donor_axes<'a>(&'a self, donor: &'a Rom, index: usize) -> [Option<(&'a str, &'a str)>; 2] {
        let target = self
            .source
            .as_ref()
            .map_or([None; 2], |s| s.axis_channels(self.doc.active()));
        let source = donor
            .source
            .as_ref()
            .map_or([None; 2], |s| s.axis_channels(index));
        std::array::from_fn(|i| target[i].zip(source[i]))
    }

    // The editor turns vertical curves into rows, while the importer compares
    // original orientation before deciding whether two curves match.
    fn vertical(&self, index: usize) -> bool {
        self.source
            .as_ref()
            .and_then(|s| s.definition_table(index))
            .is_some_and(|t| t.kind == Kind::Curve && t.cols == 1 && t.rows > 1)
    }
}

impl Session {
    pub fn open_donor(
        &mut self,
        id: usize,
        paths: &[PathBuf],
        image: &Path,
    ) -> Result<OpenedDonor, String> {
        self.donors.pending = None;
        let target = self.roms.get(id).ok_or("Select a destination ROM.")?;
        let explicit = target
            .source
            .as_ref()
            .and_then(Source::definition_path)
            .map(Path::to_owned);
        let paths = if paths.is_empty() {
            explicit.as_slice()
        } else {
            paths
        };
        let bytes = files::read(image)?;
        match catalog::resolve(paths, &bytes)? {
            catalog::Selection::Auto(definition) => self.add_donor(image, bytes, definition),
            catalog::Selection::Choose(mut options, matches) => {
                if !matches {
                    // The main catalog also offers forced XML choices. Donor
                    // browse only offers explicitly selectable, in-bounds XDFs.
                    options.retain_mut(|choice| {
                        if !files::is_xdf(&choice.path) {
                            return false;
                        }
                        let Ok(files::Definition::Xdf(def, path)) = choice.select() else {
                            return false;
                        };
                        if def.internal_id().is_some() || def.validate_image(&bytes, true).is_err()
                        {
                            return false;
                        }
                        choice.label = format!("Generic XDF · {} — {}", def.title, path.display());
                        true
                    });
                    if options.is_empty() {
                        return Err("No definition matches this donor BIN.".into());
                    }
                }
                let choices = options.iter().map(|c| c.label.clone()).collect();
                self.donors.pending = Some(PendingDonor {
                    path: image.to_owned(),
                    options,
                    matches,
                });
                Ok(OpenedDonor::Choose { choices, matches })
            }
        }
    }

    fn add_donor(
        &mut self,
        image: &Path,
        bytes: Vec<u8>,
        definition: files::Definition,
    ) -> Result<OpenedDonor, String> {
        let (source, doc) = files::load_selected(definition, image, bytes, None)?;
        let name = filename(image)?;
        let file = self.donors.files.len();
        self.donors.files.push(Rom {
            name: name.clone(),
            revision: 0,
            doc,
            source: Some(source),
            reference: false,
        });
        Ok(OpenedDonor::Loaded {
            file,
            name,
            path: image.to_owned(),
        })
    }

    pub fn choose_donor(&mut self, index: usize) -> Result<OpenedDonor, String> {
        let pending = self
            .donors
            .pending
            .as_ref()
            .ok_or("Open a donor BIN first.")?;
        let selected = pending
            .options
            .get(index)
            .ok_or("Choose a matching definition.")?
            .select()?;
        let bytes = files::read(&pending.path)?;
        if let files::Definition::Xdf(def, _) = &selected {
            def.validate_image(&bytes, !pending.matches)?;
        }
        let path = pending.path.clone();
        let loaded = self.add_donor(&path, bytes, selected)?;
        self.donors.pending = None;
        Ok(loaded)
    }

    pub fn close_donors(&mut self) {
        self.donors = Donors::default();
    }

    fn import_pair(&self, pair: &Pair) -> Result<(&Rom, &Rom), String> {
        let target = self.current(pair.id, pair.revision, &pair.table)?;
        let donor = match pair.donor {
            DonorRef::Open { id, revision } => self
                .roms
                .get(id)
                .filter(|rom| id != pair.id && rom.revision == revision),
            DonorRef::Browsed { file } => self.donors.files.get(file),
        }
        .ok_or("Select a separate, current donor ROM.")?;
        Ok((target, donor))
    }

    pub fn donor_candidates(&self, pair: &Pair) -> Result<Vec<Candidate>, String> {
        let (target, donor) = self.import_pair(pair)?;
        let table = target.doc.table();
        let vertical = target.vertical(target.doc.active());
        let mut candidates = Vec::new();
        for (index, entry) in donor.doc.tables().iter().enumerate() {
            if matches!(entry.kind, Kind::Switch(_)) {
                continue;
            }
            let category = donor
                .source
                .as_ref()
                .and_then(|s| s.categories.get(index))
                .map_or("", String::as_str);
            candidates.push(Candidate {
                index,
                name: entry.values.name.clone(),
                category: category.to_owned(),
                rows: entry.rows,
                cols: entry.cols,
                compatible: vertical == donor.vertical(index)
                    && table
                        .check_donor(entry, target.donor_axes(donor, index))
                        .is_ok(),
            });
        }
        let key = |c: &Candidate| (!c.compatible, c.name != table.values.name);
        candidates.sort_by(|a, b| key(a).cmp(&key(b)).then_with(|| a.name.cmp(&b.name)));
        Ok(candidates)
    }

    fn proposal(target: &Rom, source: &Rom, request: &Request) -> Result<Donor, String> {
        if target.vertical(target.doc.active()) != source.vertical(request.index) {
            return Err("Donor and destination must use the same X/Y orientation.".into());
        }
        target.doc.propose_region(
            &source.doc,
            request.index,
            request.mode,
            target.donor_axes(source, request.index),
            request.selection.as_ref(),
        )
    }

    pub fn review_donor(&self, request: &Request) -> Result<Preview, String> {
        let (target, source) = self.import_pair(&request.pair)?;
        source
            .doc
            .tables()
            .get(request.index)
            .ok_or("Unknown donor calibration.")?;
        let (plan, error) = match Self::proposal(target, source, request) {
            Ok(plan) => (Some(plan), None),
            Err(error) => (None, Some(error)),
        };
        Ok(Preview {
            source: source.window_table(request.index)?,
            plan,
            error,
        })
    }

    pub fn apply_donor(&mut self, request: &Request) -> Result<View, String> {
        // Both open documents are revision checked. Browsed donors stay immutable.
        let (target, source) = self.import_pair(&request.pair)?;
        let plan = Self::proposal(target, source, request)?;
        let id = request.pair.id;
        let rom = &mut self.roms[id];
        rom.doc.import(&plan)?;
        rom.revision += 1;
        rom.view(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generic_donor_xdf_requires_an_explicit_choice_and_rechecks_size() {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("target.bin");
        let donor = dir.path().join("source.bin");
        fs::write(&image, [0, 0, 10, 0]).unwrap();
        fs::write(&donor, [0, 0, 25, 0]).unwrap();
        let paths = [
            "generic.xdf",
            "wrong-size.xdf",
            "wrong-id.xml",
            "out-of-bounds.xdf",
        ]
        .map(|file| dir.path().join(file));
        let xdf = r#"<XDFFORMAT><XDFHEADER><deftitle>Generic</deftitle>
          <REGION type="0xFFFFFFFF" size="4"/></XDFHEADER>
          <XDFCONSTANT><title>Gain</title><EMBEDDEDDATA mmedaddress="2" mmedelementsizebits="8"/>
          </XDFCONSTANT></XDFFORMAT>"#;
        fs::write(&paths[0], xdf).unwrap();
        fs::write(&paths[1], xdf.replace("size=\"4\"", "size=\"8\"")).unwrap();
        fs::write(
            &paths[2],
            r#"<rom><romid><xmlid>TEST</xmlid><internalidaddress>0</internalidaddress>
          <internalidstring>OK</internalidstring></romid>
          <table name="Gain" type="1D" storageaddress="2"/></rom>"#,
        )
        .unwrap();
        fs::write(&paths[3], xdf.replace("address=\"2\"", "address=\"8\"")).unwrap();
        let mut session = Session::empty(dir.path());
        session.load(&paths[0], &image, None, None, None).unwrap();
        assert!(session.open_donor(0, &paths[1..], &donor).is_err());
        let OpenedDonor::Choose {
            choices,
            matches: false,
        } = session.open_donor(0, &paths, &donor).unwrap()
        else {
            panic!("a generic XDF must never open automatically")
        };
        assert_eq!(choices.len(), 1);
        assert!(choices[0].contains("generic.xdf"));
        assert!(session.donors.files.is_empty());
        fs::write(&donor, [0, 1]).unwrap();
        assert!(session.choose_donor(0).is_err());
        assert!(session.donors.files.is_empty());
        fs::write(&donor, [0, 0, 25, 0]).unwrap();
        let OpenedDonor::Loaded { file, .. } = session.choose_donor(0).unwrap() else {
            panic!("expected a loaded donor")
        };
        assert_eq!(session.donors.files[file].doc.bytes(), &[0, 0, 25, 0]);
        assert_eq!(session.documents().unwrap().len(), 1);
        assert!(!session.roms[0].doc.dirty());
    }

    #[test]
    fn ambiguous_donor_uses_the_chosen_xdf_and_allows_retry() {
        let dir = tempfile::tempdir().unwrap();
        let paths = ["stock", "custom"].map(|name| {
            let folder = dir.path().join(name);
            fs::create_dir(&folder).unwrap();
            let path = folder.join("sample.xdf");
            let address = if name == "stock" { 2 } else { 3 };
            fs::write(
                &path,
                format!(
                    r#"<XDFFORMAT><XDFHEADER><deftitle>MS43 430069</deftitle>
                  <REGION type="0xFFFFFFFF" size="65536"/></XDFHEADER>
                  <XDFCONSTANT><title>Gain</title>
                  <EMBEDDEDDATA mmedaddress="{address}" mmedelementsizebits="8"/>
                  </XDFCONSTANT></XDFFORMAT>"#
                ),
            )
            .unwrap();
            path
        });
        let image = dir.path().join("target.bin");
        let donor = dir.path().join("source.bin");
        let mut bytes = vec![0; 65536];
        bytes[8..14].copy_from_slice(b"430069");
        bytes[32..38].copy_from_slice(b"111430");
        fs::write(&image, &bytes).unwrap();
        bytes[2..4].copy_from_slice(&[120, 121]);
        fs::write(&donor, &bytes).unwrap();
        let mut session = Session::empty(dir.path());
        session.load(&paths[0], &image, None, None, None).unwrap();
        let OpenedDonor::Choose {
            choices,
            matches: true,
        } = session.open_donor(0, &paths, &donor).unwrap()
        else {
            panic!("the two matching definitions must remain distinct")
        };
        assert_eq!(choices.len(), 2);
        assert!(choices[0].contains("stock") && choices[1].contains("custom"));
        assert!(session.donors.files.is_empty());

        // A failed read should leave the remaining definitions available.
        fs::remove_file(&paths[0]).unwrap();
        assert!(session.choose_donor(0).is_err());
        let OpenedDonor::Loaded { file, .. } = session.choose_donor(1).unwrap() else {
            panic!("expected a loaded donor")
        };
        assert!(session.choose_donor(1).is_err());
        let request = Request {
            pair: Pair {
                id: 0,
                revision: 0,
                table: "Gain".into(),
                donor: DonorRef::Browsed { file },
            },
            index: 0,
            selection: None,
            mode: ImportMode::Axes,
        };
        let preview = session.review_donor(&request).unwrap();
        assert_eq!(preview.source.cells[0][0].raw, Some(121));
        assert!(!session.roms[0].doc.dirty());
        let applied = session.apply_donor(&request).unwrap();
        assert_eq!(applied.cells[0][0].raw, Some(121));
        assert_eq!(session.documents().unwrap().len(), 1);
        assert!(fs::read(donor).unwrap() == bytes);
        assert_eq!(fs::read(image).unwrap()[2], 0);
    }

    #[test]
    fn donor_browse_filter_preview_apply_and_undo_leave_files_and_tabs_alone() {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("image.bin");
        let donor = dir.path().join("donor.bin");
        let def = dir.path().join("data.xml");
        fs::write(&image, b"OKabc").unwrap();
        fs::write(&donor, b"OKxyz").unwrap();
        fs::write(
            &def,
            r#"<rom><romid><xmlid>TEST</xmlid><internalidaddress>0</internalidaddress>
          <internalidstring>OK</internalidstring></romid>
          <table name="Gain" type="1D" storageaddress="2"/>
          <table name="Alternate" type="1D" category="Trims" storageaddress="3"/>
          <table name="Curve" type="2D" sizex="2" storageaddress="3"/></rom>"#,
        )
        .unwrap();
        let mut session = Session::empty(dir.path());
        session.load(&def, &image, None, None, None).unwrap();
        let opened = session.open_donor(0, &[], &donor).unwrap();
        let OpenedDonor::Loaded { file, .. } = opened else {
            panic!("expected a matched definition")
        };
        let pair = Pair {
            id: 0,
            revision: 0,
            table: "Gain".into(),
            donor: DonorRef::Browsed { file },
        };
        let list = session.donor_candidates(&pair).unwrap();
        assert_eq!(list[0].name, "Gain");
        assert_eq!(list[1].category, "Trims");
        assert!(!list[2].compatible);
        let request = Request {
            pair,
            index: list[1].index,
            selection: None,
            mode: ImportMode::Axes,
        };
        let preview = session.review_donor(&request).unwrap();
        assert_eq!(preview.source.cells[0][0].raw, Some(121));
        let change = &preview.plan.unwrap().changes[0];
        assert_eq!(change.real, 121.);
        assert_eq!(session.documents().unwrap().len(), 1);
        assert_eq!(session.roms[0].doc.active(), 0);
        assert!(!session.roms[0].doc.dirty());
        let applied = session.apply_donor(&request).unwrap();
        assert_eq!(applied.cells[0][0].raw, Some(121));
        assert!(session.apply_donor(&request).is_err());
        let undone = session
            .run(0, applied.revision, "Gain", Action::Undo)
            .unwrap();
        assert!(!undone.dirty);
        assert_eq!(fs::read(&donor).unwrap(), b"OKxyz");
        assert_eq!(fs::read(&image).unwrap(), b"OKabc");
        session.close_donors();
        assert!(session.donors.files.is_empty());
    }

    #[test]
    fn donor_matches_axes_by_logger_channel_when_both_definitions_supply_one() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.bin");
        let b = dir.path().join("b.bin");
        let def = dir.path().join("curves.xml");
        fs::write(&a, b"OK1234").unwrap();
        fs::write(&b, b"OK5634").unwrap();
        fs::write(
            &def,
            r#"<rom><romid><xmlid>TEST</xmlid><internalidaddress>0</internalidaddress>
          <internalidstring>OK</internalidstring></romid>
          <table name="A" type="2D" sizex="2" storageaddress="2">
            <table type="X Axis" name="Speed" logparam="RPM" storageaddress="4"/></table>
          <table name="B" type="2D" sizex="2" storageaddress="2">
            <table type="X Axis" name="Engine speed" logparam="rpm" storageaddress="4"/></table>
          <table name="C" type="2D" sizex="2" storageaddress="2">
            <table type="X Axis" name="Speed" logparam="VSS" storageaddress="4"/></table></rom>"#,
        )
        .unwrap();
        let mut session = Session::empty(dir.path());
        for file in [&a, &b] {
            session.load(&def, file, None, None, None).unwrap();
        }
        let pair = Pair {
            id: 0,
            revision: 0,
            table: "A".into(),
            donor: DonorRef::Open { id: 1, revision: 0 },
        };
        let choices = session.donor_candidates(&pair).unwrap();
        assert_eq!(
            choices
                .iter()
                .map(|c| (&*c.name, c.compatible))
                .collect::<Vec<_>>(),
            [("A", true), ("B", true), ("C", false)]
        );
        let mut req = Request {
            pair,
            index: 2,
            selection: None,
            mode: ImportMode::Axes,
        };
        assert!(session.apply_donor(&req).is_err());
        req.index = 1;
        assert!(session.apply_donor(&req).unwrap().dirty);
    }

    #[test]
    fn reviewed_import_rechecks_both_documents() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        let request = |revision| Request {
            pair: Pair {
                id: 0,
                revision: 0,
                table: "Ignition".into(),
                donor: DonorRef::Open { id: 1, revision },
            },
            index: 0,
            selection: None,
            mode: ImportMode::Exact,
        };
        let plan = session.review_donor(&request(0)).unwrap().plan.unwrap();
        assert_eq!(plan.changes.len(), 1);
        session.run(1, 0, "Ignition", Action::Checkpoint).unwrap();
        assert!(session.apply_donor(&request(0)).is_err());
        assert!(session.apply_donor(&request(1)).unwrap().dirty);
        assert!(session.apply_donor(&request(1)).is_err());
        assert!(!session.run(0, 1, "Ignition", Action::Undo).unwrap().dirty);
        assert!(!session.roms[1].doc.dirty());
    }

    #[test]
    fn donor_preview_reads_an_open_file_without_changing_its_active_table_or_reusing_stale_edits() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path()).unwrap();
        session
            .run(1, 0, "Ignition", Action::Select { index: 1 })
            .unwrap();
        let pair = Pair {
            id: 0,
            revision: 0,
            table: "Ignition".into(),
            donor: DonorRef::Open { id: 1, revision: 1 },
        };
        let list = session.donor_candidates(&pair).unwrap();
        assert_eq!(list.len(), 1);
        let request = Request {
            pair,
            index: 0,
            selection: None,
            mode: ImportMode::Exact,
        };
        let result = session.review_donor(&request).unwrap();
        assert_eq!(result.plan.unwrap().changes[0].result, "50.25");
        let src = session.open(1).unwrap();
        assert_eq!((src.active, src.revision), (1, 1));
        session
            .run(1, 1, &src.table, Action::Select { index: 0 })
            .unwrap();
        assert!(session.apply_donor(&request).is_err());
        assert!(!session.roms[0].doc.dirty());
    }
}
