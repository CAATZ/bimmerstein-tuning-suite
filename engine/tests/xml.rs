use suite_engine::{
    Document, Kind, Storage,
    Target::{Cell, X, Y},
    xml,
};

const FIXTURE: &str = r#"
<roms>
 <rom><romid><xmlid>BASE</xmlid><submodel>MS41.1</submodel></romid>
 <table type="3D" name="Ignition" storageaddress="100" sizex="2" sizey="2" category="Spark">
    <scaling units="deg" expression="x*.75-24" format="0.00"/>
    <table type="X Axis" storageaddress="200" name="RPM"><scaling units="rpm" expression="x*32" format="0"/></table>
    <table type="Y Axis" name="Load" storageaddress="210"><scaling units="%" expression="x" format="0"/></table>
 </table>
 <table type="Switch" name="Feature" storageaddress="300"><state name="On" data="01"/><state name="Off" data="FF"/></table>
 <table type="BitwiseSwitch" name="Flags" storageaddress="310"><bit name="Enable" position="2"/></table>
 <table name="Deprecated" type="1D" storageaddress="345"/>
 </rom>
 <rom base="base"><romid><xmlid>CAL1</xmlid><filesize>24kb</filesize>
  <internalidaddress>10</internalidaddress><internalidstring>0x4B41</internalidstring></romid>
 <table name="ignition" storageaddress="140"><table type="X Axis" storageaddress="220"/></table>
 <table name="Feature"><state name="ON" data="02"/></table>
 <table name="Deprecated" omit="true"/>
 </rom>
</roms>"#;

#[test]
fn edit_increments_inherit_independently_and_reset_for_default_scale() {
    let defs = xml::parse(
        r#"<roms>
      <rom><romid><xmlid>BASE</xmlid></romid>
        <table name="A" type="1D" storageaddress="01">
          <scaling expression="x*16" fineincrement=".25" increment="4"/>
        </table>
        <table name="B" type="1D" storageaddress="02">
          <scaling category="metric" fineincrement="3" coarseincrement="5"/>
        </table>
        <table name="C" type="1D" storageaddress="03"/>
      </rom>
      <rom base="BASE"><romid><xmlid>CHILD</xmlid></romid>
        <table name="A"><scaling increment="6" coarseincrement="8"/></table>
        <table name="B"><scaling fineincrement=".5"/></table>
      </rom>
    </roms>"#,
    )
    .unwrap();
    let base = &defs[0].metadata;
    let child = &defs[1].metadata;
    assert_eq!(base[0].increments, [0.25, 4.]);
    assert_eq!(base[1].increments, [3., 5.]);
    assert_eq!(base[2].increments, [1., 2.]);
    assert_eq!(child[0].increments, [0.25, 8.]);
    assert_eq!(child[1].increments, [0.5, 2.]);
}

#[test]
fn resolve_exact_id_and_repeat_first_save_from_xml() {
    let defs = xml::parse(FIXTURE).unwrap();
    let mut bytes = vec![0; 0x6000];
    bytes[0x10..0x12].copy_from_slice(b"KA");
    bytes[0x140..0x144].copy_from_slice(&[10, 20, 30, 40]);
    bytes[0x220..0x222].copy_from_slice(&[50, 60]);
    bytes[0x300] = 2;
    let def = xml::resolve(&defs, &bytes, None).unwrap();
    assert_eq!(def.id, "CAL1");
    assert_eq!(def.internal_id.as_deref(), Some("0x4B41"));
    assert_eq!(
        def.checksum_family(&bytes).unwrap(),
        Some(suite_engine::checksum::Family::Ms41)
    );
    assert_eq!(def.tables.len(), 3);
    let mut doc =
        Document::with_tables(bytes.clone(), def.tables_for_image(&bytes).unwrap()).unwrap();
    assert_eq!(doc.table().values.name, "ignition");
    assert_eq!(doc.table().x.name, "RPM");
    assert_eq!(doc.read(X(0)).unwrap().text, "1600");
    assert_eq!(doc.read(Cell(1, 0)).unwrap().text, "-1.50");
    bytes[0x142] = 40;
    doc.save(Some((Cell(1, 0), "6.00")), |actual| {
        assert_eq!(actual, bytes);
        Ok(())
    })
    .unwrap();
    assert_eq!(doc.read_from(1, Cell(0, 0)).unwrap().text, "ON");
    doc.select(2).unwrap();
    doc.edit(Cell(0, 0), "On").unwrap();
    assert_eq!(doc.bytes()[0x310], 4);
    bytes[0x10] = b'k';
    assert!(def.checksum_family(&bytes).is_err());
    assert!(xml::resolve(&defs, &bytes, Some("CAL1")).is_err());
}

#[test]
fn unsupported_or_contradictory_checksum_type_does_not_fall_back_to_a_native_method() {
    let mut bytes = vec![0; 0x6000];
    bytes[0x10..0x12].copy_from_slice(b"KA");
    for ty in ["custom", "ms42"] {
        let xml = FIXTURE.replace("</romid>", &format!(r#"</romid><checksum type="{ty}"/>"#));
        let defs = xml::parse(&xml).unwrap();
        let def = xml::resolve(&defs, &bytes, None).unwrap();
        assert!(def.checksum_family(&bytes).is_err());
        if ty == "custom" {
            assert_eq!(
                def.checksum_support(&bytes).unwrap(),
                xml::ChecksumSupport::Inspection("custom".into())
            );
            let mut other = bytes.clone();
            other[0x10] = 0;
            assert!(def.checksum_support(&other).is_err());
            assert!(def.checksum_support(&bytes[..100]).is_err());
            let forced = defs.into_iter().nth(1).unwrap().force_load();
            assert!(forced.checksum_support(&bytes).is_err());
        } else {
            assert!(def.checksum_support(&bytes).is_err());
        }
    }
}

#[test]
fn ms41_cal_mapping_is_per_byte_and_requires_the_matched_family() {
    let source = FIXTURE.replace(
        "storageaddress=\"140\"",
        "storageaddress=\"3fff\" storagetype=\"uint16\"",
    );
    let defs = xml::parse(&source).unwrap();
    let mut image = vec![0; 0x40000];
    image[0x14010..0x14012].copy_from_slice(b"KA");
    let def = xml::resolve(&defs, &image, None).unwrap();
    let mut doc =
        Document::with_tables(image.clone(), def.tables_for_image(&image).unwrap()).unwrap();
    doc.edit_raw(Cell(0, 0), 0x1234).unwrap();
    image[0x17fff] = 0x34;
    image[0x10000] = 0x12;
    assert_eq!(doc.bytes(), image);
    let generic = xml::parse(&source.replace("MS41.1", "MS410")).unwrap();
    assert!(xml::resolve(&generic, &image, None).is_err());
    let full = xml::parse(&source.replace("24kb", "256kb").replace(">10<", ">14010<")).unwrap();
    let direct = xml::resolve(&full, &image, None)
        .unwrap()
        .tables_for_image(&image)
        .unwrap();
    assert_eq!(direct[0].values.address, 0x3fff);
}

fn definition(id: &str, table: &str) -> String {
    format!(
        r#"<rom><romid><xmlid>{id}</xmlid><filesize>64</filesize><internalidaddress>0</internalidaddress><internalidstring>OK</internalidstring></romid>{table}</rom>"#
    )
}

#[test]
fn catalog_wildcards_and_explicit_choice_keep_their_image_frame() {
    let t = r#"<table name="A" type="1D" storageaddress="02"/>"#;
    let bytes = [0; 64];
    let mut defs = xml::parse(&definition("Example", t)).unwrap();
    assert!(xml::take_catalog_match(&mut defs, &bytes).is_none());
    let d = defs.pop().unwrap();
    assert!(d.tables_for_image(&bytes).is_err());
    let manual = d.force_load();
    assert!(manual.tables_for_image(&bytes).is_ok());
    assert!(manual.tables_for_image(&bytes[..63]).is_err());
    assert!(!manual.matches(&bytes));

    let mut wildcard = xml::parse(
        &definition("Any", t)
            .replace(">0<", ">-1<")
            .replace(">OK<", ">force<"),
    )
    .unwrap();
    assert!(xml::take_catalog_match(&mut wildcard, &bytes[..63]).is_none());
    assert!(xml::take_catalog_match(&mut wildcard, &bytes).is_some());
}

#[test]
fn catalog_uses_two_sections_only_for_independent_ms41_matches() {
    let partial = definition(
        "Partial",
        r#"<table name="A" type="1D" storageaddress="02"/>"#,
    )
    .replace("<filesize>64", "<submodel>MS41.1</submodel><filesize>24kb");
    let full = partial.replace("24kb", "256kb").replace("Partial", "Full");
    let source = format!("<roms>{partial}{full}</roms>");
    let mut bytes = vec![0; 0x40000];
    bytes[..2].copy_from_slice(b"OK");
    let mut defs = xml::parse(&source).unwrap();
    let selected = xml::take_catalog_match(&mut defs, &bytes).unwrap();
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0].id, "Full");
    bytes[0x14000..0x14002].copy_from_slice(b"OK");
    let mut defs = xml::parse(&source.replace("MS41.1", "Other")).unwrap();
    let selected = xml::take_catalog_match(&mut defs, &bytes).unwrap();
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0].id, "Full");
}

const PAIRED: &str = r#"<roms>
  <rom><romid><xmlid>Base</xmlid></romid>
    <table type="1D" name="A"/><table type="1D" name="B"/><table type="1D" name="C"/>
    <table type="3D" name="Curve" sizex="2" sizey="2" flipx="true">
      <table type="X Axis" name="Speed" storageaddress="30"/>
      <table type="Static Y Axis"><data>Hot</data><data>Cold</data></table>
    </table>
  </rom>
  <rom base="Base"><romid><xmlid>Proof</xmlid><filesize>32kb</filesize>
    <internalidstring>ABC</internalidstring><memmodel>cal</memmodel></romid>
    <table name="A" storageaddress="10"/><table name="B" storageaddress="11"/>
    <table name="C" storageaddress="12"/>
    <!-- partial -->
  </rom>
  <rom base="Base"><romid><xmlid>proof</xmlid><filesize>512kb</filesize>
    <internalidstring>ABC</internalidstring></romid>
    <table name="A" storageaddress="48010"/><table name="B" storageaddress="48011"/>
    <table name="C" storageaddress="48012"/>
    <!-- full -->
  </rom>
  <rom base="Base"><romid><xmlid>Target</xmlid><filesize>32kb</filesize>
    <internalidstring>T</internalidstring><memmodel>cal</memmodel></romid>
    <table name="Curve" storageaddress="20"/>
  </rom>
  <rom><romid><xmlid>Target</xmlid><filesize>512kb</filesize>
    <internalidaddress>48008</internalidaddress><internalidstring>T</internalidstring></romid>
    <table type="1D" name="Program" storageaddress="1000"/>
  </rom>
</roms>"#;

#[test]
fn catalog_maps_inherited_partial_using_a_proven_sibling_frame() {
    let mut image = vec![0; 0x80000];
    image[0x48008] = b'T';
    let mut defs = xml::parse(PAIRED).unwrap();
    let sections = xml::take_catalog_match(&mut defs, &image).unwrap();
    assert_eq!(sections.len(), 2);
    let [partial, full] = sections.as_slice() else {
        unreachable!()
    };
    assert_eq!(partial.size, Some(0x8000));
    assert_eq!(partial.tables[0].storage_address(Cell(0, 0)), Some(0x22));
    let mut tables = partial.tables_for_image(&image).unwrap();
    tables.extend(full.tables_for_image(&image).unwrap());
    let mut doc = Document::with_tables(image.clone(), tables).unwrap();
    assert_eq!(doc.read(Y(0)).unwrap().text, "Hot");
    doc.edit_raw(Cell(0, 0), 23).unwrap();
    doc.edit_raw(X(1), 41).unwrap();
    doc.select(1).unwrap();
    doc.edit_raw(Cell(0, 0), 12).unwrap();
    image[0x48022] = 23;
    image[0x48031] = 41;
    image[0x1000] = 12;
    assert!(doc.bytes() == image);
    image[0x48008] = 0;
    assert!(partial.tables_for_image(&image).is_err());
    assert!(partial.tables_for_image(&image[..0x8000]).is_err());

    let mut direct = vec![0; 0x8000];
    direct[0] = b'T';
    let mut defs = xml::parse(PAIRED).unwrap();
    let sections = xml::take_catalog_match(&mut defs, &direct).unwrap();
    assert_eq!(sections.len(), 1);
    let t = &sections[0].tables_for_image(&direct).unwrap()[0];
    assert_eq!(t.storage_address(Cell(0, 0)), Some(0x22));
}

#[test]
fn catalog_does_not_guess_sparse_conflicting_or_unrelated_frames() {
    let mut image = vec![0; 0x80000];
    image[0x48008] = b'T';
    let extra = |source: &str, partial: &str, full: &str| {
        source
            .replace("<!-- partial -->", partial)
            .replace("<!-- full -->", full)
    };
    let d = r#"<table type="1D" name="D" storageaddress="13"/>"#;
    let conflict = extra(PAIRED, d, &d.replace("13", "49013"));
    for source in [
        PAIRED.replace("48012", "12"),
        PAIRED.replace("48012", "48013"),
        PAIRED.replacen(">cal<", ">other<", 1),
        PAIRED.replacen(">T<", ">U<", 1),
        PAIRED.replace("48012", "7ffff"),
        conflict, // Only three of four addresses agree.
    ] {
        let mut defs = xml::parse(&source).unwrap();
        let sections = xml::take_catalog_match(&mut defs, &image).unwrap();
        assert_eq!(sections.len(), 1);
        assert_eq!(sections[0].size, Some(0x80000));
    }
    // Exactly four of five is enough. Expanding the extra flag into two
    // editor entries must not inflate the number of supporting tables.
    let flags = r#"<table name="E" type="BitwiseSwitch" storageaddress="14"><bit name="x" position="0"/><bit name="y" position="1"/></table>"#;
    let sparse = PAIRED.replace("48012", "49012");
    for (other, expected) in [(d, 2), ("", 1)] {
        let more = format!("{other}{flags}");
        let source = extra(
            &sparse,
            &more,
            &more.replace("13", "48013").replace("14", "48014"),
        );
        let mut defs = xml::parse(&source).unwrap();
        assert_eq!(
            xml::take_catalog_match(&mut defs, &image).unwrap().len(),
            expected
        );
    }
}

#[test]
fn require_explicit_choice_for_competing_ids_and_force() {
    let table = r#"<table name="A" type="1D" storageaddress="02"/>"#;
    let mut bytes = vec![0; 64];
    bytes[..2].copy_from_slice(b"ok");
    let defs = xml::parse(&format!(
        "<roms>{}{}</roms>",
        definition("ONE", table),
        definition("TWO", table)
    ))
    .unwrap();
    assert!(xml::resolve(&defs, &bytes, None).is_err());
    assert_eq!(xml::resolve(&defs, &bytes, Some("two")).unwrap().id, "TWO");
    let force = xml::parse(
        &definition("Manual", table)
            .replace(">0<", ">-1<")
            .replace(">OK<", ">force<"),
    )
    .unwrap();
    assert!(xml::resolve(&force, &bytes, None).is_err());
    assert!(xml::resolve(&force, &bytes, Some("manual")).is_ok());
    assert!(xml::resolve(&force, &bytes[..63], Some("manual")).is_err());
}

#[test]
fn preserve_2d_axis_scale_across_role_changes() {
    let base = definition(
        "B",
        r#"<table name="Curve" type="2D" sizey="2" storagetype="int8" storageaddress="02">
        <table type="X Axis" name="Voltage" storageaddress="08" storagetype="uint16" endian="big">
         <scaling units="V" expression="x*.01" format="0.00"/></table></table>"#,
    );
    let leaf=definition("A",r#"<table name="curve"><table type="Y Axis" storageaddress="10"><scaling units="Volts"/></table></table>"#).replace("<rom>","<rom base=\"B\">");
    let defs = xml::parse(&format!("<roms>{base}{leaf}</roms>")).unwrap();
    let t = &defs[1].tables[0];
    assert_eq!(t.kind, Kind::Curve);
    assert_eq!((t.rows, t.cols), (2, 1));
    assert_eq!(t.y.storage.base(), &Storage::U16Be);
    assert_eq!(t.y.unit, "Volts");
    assert_eq!(t.y.address, 0x10);
    assert_eq!(t.y.step, 0.01);
}

#[test]
fn static_labels_and_storage_orientation() {
    let xml = definition(
        "Map",
        r#"<table name="Profile" type="3D" sizex="2" sizey="3" storageaddress="10" swapxy="true" flipx="true">
      <table type="Static X Axis"><data>Cold</data><data>Hot</data></table>
      <table type="Static Y Axis"><data>10</data><data>20</data><data>30</data></table></table>"#,
    );
    let def = xml::parse(&xml).unwrap().remove(0);
    let mut doc = Document::with_tables(vec![0; 64], def.tables).unwrap();
    assert_eq!(doc.read(X(1)).unwrap().text, "Hot");
    assert_eq!(doc.read(Y(1)).unwrap().real, 20.);
    doc.edit_raw(Cell(1, 0), 1).unwrap();
    assert_eq!(doc.bytes()[0x14], 1);
}

#[test]
fn reject_malformed_definition_and_out_of_bounds_layout() {
    for body in [
        r#"<table type="1D" name="bad" storageaddress="3f" storagetype="uint16"/>"#,
        r#"<table type="3D" name="bad" storageaddress="10" sizex="2"/>"#,
        r#"<table type="1D" name="bad" storageaddress="ffffffffffffffff" />"#,
        r#"<table type="3D" name="bad" storageaddress="10" sizex="18446744073709551615" sizey="8"/>"#,
        r#"<table type="1D" name="bad" storageaddress="10"><scaling expression="x*x"/></table>"#,
        r#"<table type="1D" name="bad" storageaddress="10"><scaling expression="x" to_byte="x+10"/></table>"#,
    ] {
        assert!(xml::parse(&definition("bad", body)).is_err(), "{body}");
    }
    for invalid in [
        FIXTURE.replace("base=\"base\"", "base=\"CAL1\""),
        FIXTURE.replace("base=\"base\"", "base=\"missing\""),
        FIXTURE.replace("0x4B41", "0xZ"),
        FIXTURE.replace("24kb", "0kb"),
    ] {
        assert!(xml::parse(&invalid).is_err());
    }
}

#[test]
fn xml_rounds_expression_results_to_five_places_before_rendering_and_editing() {
    let source = definition(
        "TEST",
        r#"
       <table name="Spark" type="2D" sizey="2" storageaddress="02">
         <scaling expression="(x*.375)-23.6" to_byte="(x+23.6)/.375" format="0.00"/>
         <table type="Y Axis" storageaddress="06"><scaling expression="x*.47" format="0.0"/></table>
       </table>
       <table name="Negative" type="1D" storageaddress="08">
         <scaling expression="-1*(x-128)*(200/255)" format="0"/></table>
       <table name="Documented" type="1D" storageaddress="09"/>
       <table name="Inverse" type="1D" storageaddress="0A">
         <scaling expression="x/3" to_byte="x*3" format="0.000000"/></table>
       <table name="Positive" type="1D" storageaddress="08">
         <scaling expression="(128-x)*.375" format="0"/></table>"#,
    );
    let mut bytes = vec![0; 64];
    bytes[2] = 103;
    bytes[3] = 49;
    bytes[6] = 5;
    bytes[8] = 128;
    bytes[10] = 1;
    let mut doc =
        Document::with_tables(bytes, xml::parse(&source).unwrap().remove(0).tables).unwrap();
    assert_eq!(doc.read(Cell(0, 0)).unwrap().text, "15.03");
    assert_eq!(doc.read(Cell(1, 0)).unwrap().text, "-5.22");
    assert_eq!(doc.read(Y(0)).unwrap().text, "2.4");
    assert_eq!(doc.read_from(1, Cell(0, 0)).unwrap().text, "-0");
    assert_eq!(doc.read_from(4, Cell(0, 0)).unwrap().text, "0");
    assert_eq!(doc.tables()[2].values.unit, "raw value");
    doc.select(3).unwrap();
    assert_eq!(doc.read(Cell(0, 0)).unwrap().text, "0.333330");
    doc.edit(Cell(0, 0), "0.833334").unwrap();
    assert_eq!(doc.bytes()[10], 2); // explicit inverse rounds to 2.50000 before ties-to-even
}

#[test]
fn arbitrary_length_named_switches_are_checked_and_edited_as_one_transaction() {
    let source = definition(
        "TEST",
        r#"
      <table type="Switch" name="Long" storageaddress="08">
        <state name="Original" data="00 00 00 00 00 00 00"/>
        <state name="New" data="00 01 02 03 04 05 06"/>
      </table>
      <table type="1D" name="Last" storageaddress="0E"/>"#,
    );
    let def = xml::parse(&source).unwrap().remove(0);
    assert!(def.warnings.is_empty());
    let mut doc = Document::with_tables(vec![0; 64], def.tables).unwrap();
    let cell = Cell(0, 0);
    assert_eq!(doc.table().values.storage.width(), 7);
    let original = doc.read(cell).unwrap();
    assert_eq!(original.text, "Original");
    assert_eq!(original.raw, None);
    assert!(doc.edit_raw(cell, 1).is_err());
    assert!(doc.paste_raw(cell, "3").is_err());
    assert!(!doc.dirty());
    doc.revert_point().unwrap();
    doc.edit(cell, "New").unwrap();
    assert_eq!(&doc.bytes()[7..16], &[0, 0, 1, 2, 3, 4, 5, 6, 0]);
    assert_eq!(doc.read(cell).unwrap().text, "New");
    assert!(doc.table_dirty(0) && doc.table_dirty(1));
    doc.undo().unwrap();
    assert!(!doc.dirty());
    doc.redo().unwrap();
    doc.select(1).unwrap();
    doc.edit_raw(cell, 42).unwrap();
    doc.select(0).unwrap();
    assert!(!doc.can_undo());
    assert_eq!(doc.read(cell).unwrap().text, "Unknown");
    doc.revert().unwrap();
    assert!(!doc.dirty());
    assert!(xml::parse(&source.replace("address=\"08\"", "address=\"3e\"")).is_err());
}
