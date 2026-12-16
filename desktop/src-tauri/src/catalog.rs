//! User-ordered definition library. A bad file is a row error, never a global failure.
use crate::files::{self, Definition};
use crate::session::View;
use serde::Serialize;
use std::path::PathBuf;

#[derive(Serialize)]
pub struct Status {
    pub path: PathBuf,
    pub rom_count: usize,
    pub warnings: Vec<String>,
    pub size: u64,
    pub format: &'static str,
    pub error: Option<String>,
}

pub fn statuses(paths: &[PathBuf]) -> Vec<Status> {
    paths
        .iter()
        .map(|path| {
            let (rom_count, warnings, error) = match files::parse(path) {
                Ok(Definition::Xml(roms)) => (
                    roms.len(),
                    roms.into_iter().flat_map(|rom| rom.warnings).collect(),
                    None,
                ),
                Ok(Definition::Xdf(def, _)) => (1, def.warnings, None),
                Err(error) => (0, Vec::new(), Some(error)),
            };
            Status {
                path: path.clone(),
                size: std::fs::metadata(path).map_or(0, |m| m.len()),
                format: if files::is_xdf(path) { "XDF" } else { "XML" },
                rom_count,
                warnings,
                error,
            }
        })
        .collect()
}

#[derive(Serialize)]
pub struct Opened {
    pub image: Option<PathBuf>,
    pub view: Option<View>,
    pub choices: Vec<String>,
    pub multiple: bool,
}

impl Opened {
    pub fn ready(view: View) -> Self {
        Self {
            image: None,
            view: Some(view),
            choices: Vec::new(),
            multiple: false,
        }
    }
}

// Keep only the paths and candidate identities while the chooser is open.
// The WebView returns a list index, never an arbitrary filename.
pub struct Pending {
    pub image: PathBuf,
    pub replacing: Option<(usize, u64)>,
    pub reference: Option<PathBuf>,
    pub choices: Vec<Choice>,
}

pub struct Choice {
    pub label: String,
    pub path: PathBuf,
    xml: Option<(String, Option<usize>)>,
}

impl Choice {
    pub fn select(&self) -> Result<Definition, String> {
        match (files::parse(&self.path)?, &self.xml) {
            (xdf @ Definition::Xdf(..), None) => Ok(xdf),
            (Definition::Xml(defs), Some((id, size))) => defs
                .into_iter()
                .find(|d| d.id == *id && d.size == *size)
                .map(|d| Definition::Xml(vec![d.force_load()]))
                .ok_or_else(|| "The selected definition has changed. Open the ROM again.".into()),
            _ => Err("The definition format changed. Open the ROM again.".into()),
        }
    }
}

pub enum Selection {
    Auto(Definition),
    Choose(Vec<Choice>, bool),
}

pub fn resolve(paths: &[PathBuf], image: &[u8]) -> Result<Selection, String> {
    let mut fallback = Vec::new();
    let mut matches = Vec::new();
    let mut first_xdf = None;
    for (index, path) in paths.iter().enumerate() {
        if first_xdf.is_some() && !files::is_xdf(path) {
            continue;
        }
        match files::parse(path) {
            Ok(Definition::Xml(mut defs)) => {
                // Read later XMLs only if an MS41 match needs the opposite frame.
                let later = paths[index + 1..]
                    .iter()
                    .filter(|path| !files::is_xdf(path))
                    .filter_map(|path| match files::parse(path) {
                        Ok(Definition::Xml(defs)) => Some(defs),
                        _ => None,
                    })
                    .flatten();
                if let Some(sections) =
                    suite_engine::xml::take_library_match(&mut defs, image, later)
                {
                    return Ok(Selection::Auto(Definition::Xml(sections)));
                }
                for def in defs {
                    let label = match def.size {
                        Some(n) => format!("{} ({n} bytes)", def.id),
                        None => def.id.clone(),
                    };
                    fallback.push(Choice {
                        label,
                        path: path.clone(),
                        xml: Some((def.id, def.size)),
                    });
                }
            }
            Ok(Definition::Xdf(def, file)) => {
                let choice = Choice {
                    label: format!("{} — {}", def.title, path.display()),
                    path: path.clone(),
                    xml: None,
                };
                if def.validate_image(image, false).is_ok() {
                    if !matches
                        .iter()
                        .any(|c: &Choice| suite_engine::same_path(&c.path, path))
                    {
                        matches.push(choice);
                        first_xdf.get_or_insert(Definition::Xdf(def, file));
                    }
                } else {
                    fallback.push(choice);
                }
            }
            _ => continue,
        }
    }
    if let Some(def) = first_xdf {
        return Ok(if matches.len() == 1 {
            Selection::Auto(def)
        } else {
            Selection::Choose(matches, true)
        });
    }
    if fallback.is_empty() {
        return Err("Add a valid XML or XDF in Definition Manager to open this BIN.".into());
    }
    // Stable order keeps the highest priority file for a repeated XML ID and frame.
    fallback.sort_by(|a, b| a.label.cmp(&b.label));
    fallback.dedup_by(|a, b| a.label == b.label);
    for choice in &mut fallback {
        choice.label = format!("{} — {}", choice.label, choice.path.display());
    }
    Ok(Selection::Choose(fallback, false))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::Session;
    use std::fs;

    const XML: &str = r#"<rom><romid><xmlid>Test</xmlid><internalidaddress>0</internalidaddress>
        <internalidstring>OK</internalidstring><filesize>8</filesize></romid>
        <table name="Value" type="1D" storageaddress="2"/></rom>"#;
    const XDF: &str = r#"<XDFFORMAT><XDFHEADER><deftitle>Example</deftitle>
        <REGION type="0xFFFFFFFF" size="8"/></XDFHEADER>
        <XDFCONSTANT><title>Value</title><EMBEDDEDDATA mmedaddress="2" mmedelementsizebits="8"/></XDFCONSTANT>
        </XDFFORMAT>"#;

    #[test]
    fn xml_uses_list_order_skips_bad_files_and_reuses_open_document() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::empty(dir.path());
        let paths = ["bad.xml", "second.xml", "first.xml"].map(|f| dir.path().join(f));
        fs::write(&paths[0], "<bad>").unwrap();
        fs::write(&paths[1], XML.replace("Value", "Second")).unwrap();
        fs::write(&paths[2], XML).unwrap();
        let status = statuses(&paths);
        assert!(status[0].error.is_some());
        assert_eq!(status[1].rom_count, 1);
        let image = dir.path().join("demo.bin");
        fs::write(&image, b"OK123456").unwrap();
        let opened = session.load_catalog(&paths, &image, None).unwrap();
        assert_eq!(opened.view.unwrap().table, "Second");
        let again = session.load_catalog(&paths[2..], &image, None).unwrap();
        assert_eq!(again.view.unwrap().table, "Second");
        assert_eq!(session.documents().unwrap().len(), 1);
    }

    #[test]
    fn no_match_requires_selection_and_preserves_frame_validation() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::empty(dir.path());
        let paths = ["generic.xml", "manual.xdf"].map(|f| dir.path().join(f));
        fs::write(
            &paths[0],
            XML.replace("<internalidstring>OK</internalidstring>", ""),
        )
        .unwrap();
        fs::write(&paths[1], XDF).unwrap();
        let image = dir.path().join("demo.bin");
        fs::write(&image, [0; 8]).unwrap();
        let prompt = session.load_catalog(&paths, &image, None).unwrap();
        assert!(prompt.view.is_none() && !prompt.multiple);
        assert_eq!(prompt.image.as_ref(), Some(&image));
        assert_eq!(prompt.choices.len(), 2);
        assert!(session.documents().unwrap().is_empty());
        let pick = prompt
            .choices
            .iter()
            .position(|c| c.contains("Test"))
            .unwrap();
        session.choose_catalog(pick).unwrap();
        let other = dir.path().join("next.bin");
        fs::write(&other, [0; 8]).unwrap();
        session.load_catalog(&paths[1..], &other, None).unwrap();
        session.choose_catalog(0).unwrap();
        let short = dir.path().join("short.bin");
        fs::write(&short, [0; 7]).unwrap();
        session.load_catalog(&paths[..1], &short, None).unwrap();
        assert!(session.choose_catalog(0).is_err());
        assert_eq!(session.documents().unwrap().len(), 2);
    }

    #[test]
    fn dual_ms41_selects_one_validated_section_per_frame_and_shares_bytes() {
        use suite_engine::Target::Cell;
        let dir = tempfile::tempdir().unwrap();
        let def = dir.path().join("both.xml");
        let image = dir.path().join("full.bin");
        let partial = XML
            .replace("Test", "Cal")
            .replace("<filesize>8", "<submodel>MS41.1</submodel><filesize>24kb")
            .replace("storageaddress=\"2\"", "storageaddress=\"5E00\"");
        let full = partial
            .replace("Cal", "Whole")
            .replace("24kb", "256kb")
            .replace(">0<", ">14000<")
            .replace("5E00", "11E00");
        fs::write(
            &def,
            format!(
                "<roms>{full}{partial}{}</roms>",
                partial.replace("Cal", "Backup")
            ),
        )
        .unwrap();
        let mut bytes = vec![0; 0x40000];
        for (start, end) in [(0x634e, 0x2103u32), (0x6352, 0x4003), (0x6356, 0x20003)] {
            bytes[start..start + 4].copy_from_slice(&end.to_le_bytes());
        }
        bytes[0x14000..0x14002].copy_from_slice(b"OK");
        bytes[0x11E00] = 40;
        let bytes = suite_engine::checksum::correct_ms41(&bytes, true).unwrap();
        fs::write(&image, &bytes).unwrap();
        let Selection::Auto(selected) = resolve(std::slice::from_ref(&def), &bytes).unwrap() else {
            panic!()
        };
        let (mut source, mut doc) =
            files::load_selected(selected, &image, bytes.clone(), None).unwrap();
        assert_eq!(doc.tables().len(), 2);
        assert_eq!(doc.tables()[0].values.name, "Value [Partial BIN (24 KB)]");
        assert_eq!(doc.tables()[1].values.name, "Value [Full BIN (256 KB)]");
        assert_eq!(source.definition_address(0, Cell(0, 0)), Some(0x5E00));
        assert_eq!(source.definition_address(1, Cell(0, 0)), Some(0x11E00));
        // Both stay editable, but the ROM tree only shows the preferred footprint.
        assert!(!source.hidden(0));
        assert!(source.hidden(1));
        let copy = dir.path().join("copy.bin");
        source
            .save(&mut doc, Some((Cell(0, 0), "60")), true, Some(&copy))
            .unwrap();
        doc.select(1).unwrap();
        assert_eq!(doc.read(Cell(0, 0)).unwrap().raw, Some(60));
        assert_eq!(source.reload().unwrap().tables(), doc.tables());
        assert!(fs::read(&image).unwrap() == bytes);
        let mut expected = bytes;
        expected[0x11E00] = 60;
        assert!(fs::read(&copy).unwrap() == expected);
        let (_, single) = files::load(&def, &image, Some("Whole"), Some(0x40000), None).unwrap();
        assert_eq!(single.tables().len(), 1);
    }

    #[test]
    fn section_counts_use_whole_flag_words_and_keep_partial_overlaps_visible() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sections.xml");
        fs::write(&path,r#"<roms>
          <rom><romid><xmlid>Partial</xmlid><submodel>MS41</submodel><filesize>24kb</filesize>
            <internalidaddress>0</internalidaddress><internalidstring>OK</internalidstring></romid>
            <table name="Options" type="BitwiseSwitch" storageaddress="20" storagetype="uint16">
              <bit name="Low" position="0"/><bit position="1"/>
            </table>
          </rom>
          <rom><romid><xmlid>Full</xmlid><submodel>MS41</submodel><filesize>256kb</filesize>
            <internalidaddress>14000</internalidaddress><internalidstring>OK</internalidstring></romid>
            <table name="Word alias" type="1D" storageaddress="14020" storagetype="uint16"/>
            <table name="First byte" type="1D" storageaddress="14020"/>
            <table name="Same word" type="BitwiseSwitch" storageaddress="14020" storagetype="uint16">
              <bit name="High" position="12"/>
            </table>
          </rom></roms>"#).unwrap();
        let mut image = vec![0; 0x40000];
        image[0x14000..0x14002].copy_from_slice(b"OK");
        let Selection::Auto(selected) = resolve(&[path], &image).unwrap() else {
            panic!()
        };
        let (source, doc) =
            files::load_selected(selected, &dir.path().join("example.bin"), image, None).unwrap();
        assert_eq!(doc.tables().len(), 5);
        assert_eq!(
            (0..5).filter(|&i| !source.hidden(i)).collect::<Vec<_>>(),
            [0, 3]
        );
    }

    #[test]
    fn ms41_sections_take_the_first_match_per_frame_across_files() {
        let dir = tempfile::tempdir().unwrap();
        let paths = ["whole.xml", "cal.xml", "later.xml"].map(|f| dir.path().join(f));
        let partial = XML
            .replace("Test", "Cal")
            .replace("<filesize>8", "<submodel>MS41</submodel><filesize>24kb");
        let full = partial.replace("Cal", "Full").replace("24kb", "256kb");
        fs::write(&paths[0], full).unwrap();
        fs::write(&paths[1], &partial).unwrap();
        fs::write(&paths[2], partial.replace("Cal", "Later")).unwrap();
        let mut image = vec![0; 0x40000];
        image[..2].copy_from_slice(b"OK");
        image[0x14000..0x14002].copy_from_slice(b"OK");
        let selected = |order: &[PathBuf], bytes: &[u8]| {
            let Selection::Auto(Definition::Xml(defs)) = resolve(order, bytes).unwrap() else {
                panic!()
            };
            defs.into_iter().map(|d| d.id).collect::<Vec<_>>()
        };
        assert_eq!(selected(&paths, &image), ["Cal", "Full"]);
        let reversed = [paths[2].clone(), paths[0].clone(), paths[1].clone()];
        assert_eq!(selected(&reversed, &image), ["Later", "Full"]);
        image[0x14000] = 0;
        assert_eq!(selected(&paths, &image), ["Full"]);
        fs::write(&paths[0], XML.replace("<filesize>8</filesize>", "")).unwrap();
        image[0x14000] = b'O';
        assert_eq!(selected(&paths, &image), ["Test"]);
    }

    #[test]
    fn generic_dual_frame_reports_declared_addresses_and_saves_physical_alias() {
        use suite_engine::Target::Cell;
        let dir = tempfile::tempdir().unwrap();
        let def = dir.path().join("frames.xml");
        let bin = dir.path().join("full.bin");
        let rom = |size: &str, base: usize| {
            format!(
                r#"<rom><romid><xmlid>Test</xmlid><internalidaddress>{base:x}</internalidaddress>
                <internalidstring>OK</internalidstring><filesize>{size}</filesize></romid>
                <table name="Value" type="1D" storageaddress="{:x}"/>
                <table name="Item3" type="1D" storageaddress="{:x}"/>
                <table name="Item4" type="1D" storageaddress="{:x}"/></rom>"#,
                base + 2,
                base + 3,
                base + 4
            )
        };
        fs::write(
            &def,
            format!("<roms>{}{}</roms>", rom("32kb", 0), rom("512kb", 0x48000)),
        )
        .unwrap();
        let mut bytes = vec![0; 0x80000];
        bytes[0x48000..0x48002].copy_from_slice(b"OK");
        fs::write(&bin, &bytes).unwrap();
        let Selection::Auto(selected) = resolve(std::slice::from_ref(&def), &bytes).unwrap() else {
            panic!()
        };
        let (mut source, mut doc) =
            files::load_selected(selected, &bin, bytes.clone(), None).unwrap();
        assert_eq!(doc.tables()[0].values.name, "Value [Partial BIN (32 KB)]");
        assert_eq!(doc.tables()[3].values.name, "Value [Full BIN (512 KB)]");
        assert_eq!(source.definition_address(0, Cell(0, 0)), Some(2));
        assert!(source.hidden(3));
        source
            .save(&mut doc, Some((Cell(0, 0), "17")), true, None)
            .unwrap();
        bytes[0x48002] = 17;
        assert!(fs::read(&bin).unwrap() == bytes);
        let reloaded = source.reload().unwrap();
        assert_eq!(reloaded.read_from(3, Cell(0, 0)).unwrap().raw, Some(17));
        let (_, auto) = files::load(&def, &bin, None, None, None).unwrap();
        assert_eq!(auto.tables(), reloaded.tables());
        let (_, explicit) = files::load(&def, &bin, None, Some(0x80000), None).unwrap();
        assert_eq!(explicit.tables().len(), 3);
    }

    #[test]
    fn matching_xdfs_need_choice_even_when_the_filename_is_identical() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::empty(dir.path());
        let paths = ["stock", "custom"].map(|name| {
            let folder = dir.path().join(name);
            fs::create_dir(&folder).unwrap();
            let path = folder.join("sample.xdf");
            fs::write(
                &path,
                XDF.replace("Example", "MS43 430069")
                    .replace("size=\"8\"", "size=\"65536\"")
                    .replace("Value", name),
            )
            .unwrap();
            path
        });
        let image = dir.path().join("demo.bin");
        let mut bytes = vec![0; 65536];
        bytes[8..14].copy_from_slice(b"430069");
        bytes[32..38].copy_from_slice(b"111430");
        fs::write(&image, &bytes).unwrap();
        let prompt = session.load_catalog(&paths, &image, None).unwrap();
        assert!(prompt.view.is_none() && prompt.multiple);
        assert_eq!(prompt.choices.len(), 2);
        assert_ne!(prompt.choices[0], prompt.choices[1]);
        assert!(session.documents().unwrap().is_empty());
        let picked = session.choose_catalog(1).unwrap();
        assert_eq!(picked.table, "custom");
        assert_eq!(
            serde_json::to_value(picked).unwrap()["definition_path"],
            paths[1].to_string_lossy().as_ref()
        );
        assert!(session.choose_catalog(1).is_err());
        assert!(fs::read(&image).unwrap() == bytes);

        let wrong = dir.path().join("mismatch.bin");
        bytes[13] = b'8';
        fs::write(&wrong, &bytes).unwrap();
        let options = session.load_catalog(&paths, &wrong, None).unwrap();
        assert!(options.view.is_none() && !options.multiple);
        assert!(session.choose_catalog(0).is_err());
        assert_eq!(session.documents().unwrap().len(), 1);

        let mut duplicate = Session::empty(dir.path());
        let same = [paths[0].clone(), paths[0].clone()];
        let auto = duplicate.load_catalog(&same, &image, None).unwrap();
        assert_eq!(auto.view.unwrap().table, "stock");
    }
}
