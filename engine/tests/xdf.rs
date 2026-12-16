use suite_engine::{Document, Kind, Storage, Target, xdf};

fn sheet(header: &str, items: &str) -> String {
    format!("<XDFFORMAT><XDFHEADER>{header}</XDFHEADER>{items}</XDFFORMAT>")
}

const SPEED: &str = r#"<XDFCONSTANT><title>Speed</title>
  <CATEGORYMEM category="1"/><description>Example</description>
  <EMBEDDEDDATA mmedaddress="8" mmedelementsizebits="16" mmedtypeflags="3"/>
  <units>rpm</units><decimalpl>1</decimalpl>
  <MATH equation="(A - 3)*2"><VAR id="A"/></MATH></XDFCONSTANT>"#;

#[test]
fn generic_requires_explicit_selection_and_edits_only_scaled_signed_word() {
    let xml = sheet(
        r#"<CATEGORY index="0" name="Limits"/><BASEOFFSET offset="0x10"/>"#,
        SPEED,
    );
    let def = xdf::parse(&xml).unwrap();
    let mut original = vec![0; 26];
    original[24..].copy_from_slice(&(-2i16).to_le_bytes());
    assert!(def.validate_image(&original, false).is_err());
    assert!(def.validate_image(&original[..25], true).is_err());
    def.validate_image(&original, true).unwrap();
    assert_eq!(def.metadata[0].category.as_deref(), Some("Limits"));
    assert_eq!(def.metadata[0].description.as_deref(), Some("Example"));
    let mut doc = Document::with_tables(original.clone(), def.tables).unwrap();
    assert_eq!(doc.read(Target::Cell(0, 0)).unwrap().text, "-10.0");
    doc.edit(Target::Cell(0, 0), "12").unwrap();
    original[24..].copy_from_slice(&9i16.to_le_bytes());
    assert_eq!(doc.bytes(), original);
}

#[test]
fn full_and_partial_identity_require_matching_hardware_and_software() {
    for (title, sw, hw, partial, program, hardware, base) in [
        (
            "MS42 01100C6",
            b"0110C6",
            b"111011",
            0x8000,
            0x50036,
            0x50048,
            0x48000,
        ),
        (
            "MS430069", b"430069", b"111430", 0x10000, 0x6ffba, 0x6ffcc, 0x70000,
        ),
    ] {
        for size in [partial, 0x80000] {
            let offset = if size == partial { 0 } else { base };
            let hw_at = if size == partial { 0x20 } else { hardware };
            let header = format!(
                r#"<REGION type="0xFFFFFFFF" size="{size}"/><deftitle>{title}</deftitle><BASEOFFSET offset="{offset}"/>"#
            );
            let def = xdf::parse(&sheet(&header, SPEED)).unwrap();
            assert_eq!(def.tables[0].values.address, offset + 8);
            let mut bytes = vec![0; size];
            bytes[hw_at..hw_at + 6].copy_from_slice(hw);
            bytes[offset + 8..offset + 14].copy_from_slice(sw);
            if size != partial {
                assert!(def.validate_image(&bytes, true).is_err());
                bytes[program..program + 6].copy_from_slice(sw);
            }
            def.validate_image(&bytes, false).unwrap();
            bytes[hw_at] ^= 1;
            assert!(def.validate_image(&bytes, false).is_err());
            bytes[hw_at] ^= 1;
            bytes[offset + 8] ^= 1;
            assert!(def.validate_image(&bytes, true).is_err());
            assert!(def.validate_image(&bytes[..size - 1], true).is_err());
        }
    }
}

#[test]
fn linked_axis_shares_storage_and_literal_labels_ignore_inactive_addresses() {
    let items = r#"
    <XDFTABLE><title>Map</title>
      <XDFAXIS id="x"><EMBEDDEDDATA mmedaddress="255"/><indexcount>2</indexcount>
        <LABEL index="1" value="0.75"/><LABEL index="0" value="0.25"/><MATH equation="X*10"/>
      </XDFAXIS>
      <XDFAXIS id="y"><embedinfo type="3" linkobjid="0x30"/><units>rpm</units></XDFAXIS>
      <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="4" mmedrowcount="3" mmedcolcount="2"/></XDFAXIS>
    </XDFTABLE>
    <XDFTABLE uniqueid="48"><title>Breakpoints</title>
      <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="16" mmedrowcount="3"/><MATH equation="X*32"/></XDFAXIS>
    </XDFTABLE>"#;
    let def = xdf::parse(&sheet("<baseoffset>-4</baseoffset>", items)).unwrap();
    assert_eq!(def.tables.len(), 2);
    assert_eq!(def.tables[0].x.storage, Storage::Fixed(vec![0.25, 0.75]));
    assert_eq!(def.tables[0].y.unit, "rpm");
    assert_eq!(def.tables[0].kind, Kind::Map);
    let mut doc = Document::with_tables((0..15).collect(), def.tables).unwrap();
    assert_eq!(doc.read(Target::Cell(2, 1)).unwrap().raw, Some(5));
    assert!(doc.edit(Target::X(0), "5").is_err());
    doc.edit(Target::Y(1), "640").unwrap();
    assert_eq!(doc.read_from(1, Target::Cell(1, 0)).unwrap().raw, Some(20));
    assert_eq!(doc.bytes()[13], 20);
    doc.undo().unwrap();
    assert_eq!(doc.bytes()[13], 13);
}

#[test]
fn binary_regions_and_inconsistent_or_dangerous_layouts_are_refused() {
    for header in [
        "<baseoffset>1</baseoffset><BASEOFFSET offset='1'/>",
        "<BASEOFFSET offset='2' subtract='-1'/>",
        "<REGION type='0xffffffff' startaddress='1' size='256'/>",
        "<REGION type='0xffffffff' size='256'/><REGION type='0xffffffff' size='256'/>",
        "<binsize>0</binsize>",
    ] {
        assert!(xdf::parse(&sheet(header, SPEED)).is_err(), "{header}");
    }
    for item in [
        "<XDFCONSTANT><title>X</title><EMBEDDEDDATA mmedaddress='0' mmedbitoffset='8'/></XDFCONSTANT>",
        "<XDFTABLE><title>X</title><XDFAXIS id='z'><EMBEDDEDDATA mmedaddress='0' mmedcolcount='2' mmedmajorstridebits='16'/></XDFAXIS></XDFTABLE>",
        "<XDFTABLE><title>X</title><XDFAXIS id='x'><indexcount>2</indexcount></XDFAXIS><XDFAXIS id='z'><EMBEDDEDDATA mmedaddress='0' mmedcolcount='3'/></XDFAXIS></XDFTABLE>",
        "<XDFTABLE><title>X</title><XDFAXIS id='x'><indexcount>2</indexcount><embedinfo type='3' linkobjid='4'/></XDFAXIS><XDFAXIS id='z'><EMBEDDEDDATA mmedaddress='0'/></XDFAXIS></XDFTABLE>",
        "<XDFFLAG><title>Bad</title><EMBEDDEDDATA mmedaddress='0'/><mask>3</mask></XDFFLAG>",
    ] {
        assert!(xdf::parse(&sheet("", item)).is_err(), "{item}");
    }
    for math in ["X*X", "X/0", "1", "X+A", "A+X", "1/(A+1)"] {
        assert!(
            xdf::parse(&sheet("", &SPEED.replace("(A - 3)*2", math))).is_err(),
            "{math}"
        );
    }
    let dtd = format!("<!DOCTYPE root [<!ENTITY foo 'Bar'>]>{}", sheet("", SPEED));
    assert!(xdf::parse(&dtd).is_err());
}

#[test]
fn duplicate_titles_are_distinct_and_invalid_entries_get_warnings() {
    let items = format!(
        "{SPEED}{SPEED}{SPEED}<XDFPATCH><title>Patch</title></XDFPATCH><XDFCONSTANT><title>Outside</title><EMBEDDEDDATA mmedaddress='24'/></XDFCONSTANT>"
    );
    let def = xdf::parse(&sheet("<binsize>16</binsize>", &items)).unwrap();
    assert_eq!(
        def.tables
            .iter()
            .map(|t| t.values.name.as_str())
            .collect::<Vec<_>>(),
        ["Speed", "Speed [0x8]", "Speed [0x8] (2)"]
    );
    assert_eq!(def.warnings.len(), 2);
    assert!(def.warnings[0].contains("Patch"));
    assert!(def.warnings[1].contains("Outside"));
}

#[test]
fn text_values_and_empty_links_report_separately_without_losing_valid_entries() {
    let bad = r#"<XDFCONSTANT><title>Version</title><EMBEDDEDDATA mmedaddress="1"/><outputtype>4</outputtype></XDFCONSTANT>
        <XDFTABLE><title>Curve</title>
          <XDFAXIS id="x"><indexcount>2</indexcount><embedinfo type="3"/></XDFAXIS>
          <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="4" mmedcolcount="2"/></XDFAXIS>
        </XDFTABLE>"#;
    let def = xdf::parse(&sheet("<binsize>16</binsize>", &format!("{bad}{SPEED}"))).unwrap();
    assert_eq!(def.tables.len(), 1);
    assert_eq!(def.tables[0].values.name, "Speed");
    assert_eq!(
        def.warnings,
        [
            "Version: unsupported XDF output type 4",
            "Curve: invalid axis link ''"
        ]
    );
}

#[test]
fn manual_text_direct_and_packed_column_major_axes() {
    let xml = r#"<XDFTABLE><title>Map</title>
      <XDFAXIS id="x"><outputtype>4</outputtype><LABEL index="0" value="01"/><LABEL index="1" value="02"/></XDFAXIS>
      <XDFAXIS id="y"><embedinfo type="1"/><EMBEDDEDDATA mmedrowcount="3" mmedaddress="12" mmedminorstridebits="48"/><MATH equation="x*4"/></XDFAXIS>
      <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0" mmedelementsizebits="16" mmedtypeflags="6"/><outputtype>3</outputtype></XDFAXIS>
    </XDFTABLE>"#;
    let def = xdf::parse(&sheet("<binsize>15</binsize>", xml)).unwrap();
    let mut doc = Document::with_tables((0..15).collect(), def.tables).unwrap();
    assert_eq!(doc.read(Target::X(0)).unwrap().text, "01");
    assert_eq!(doc.read(Target::Y(2)).unwrap().real, 56.);
    assert_eq!(doc.read(Target::Cell(1, 1)).unwrap().text, "0x0908");
    doc.edit(Target::Cell(1, 1), "0xABCD").unwrap();
    assert_eq!(&doc.bytes()[8..10], &[0xcd, 0xab]);
    doc.undo().unwrap();
    assert_eq!(doc.bytes(), &(0..15).collect::<Vec<u8>>());
}

#[test]
fn flags_preserve_every_unrelated_bit_and_check_word_bounds() {
    for (flags, mask, bits, expected) in [
        (0, 0x8000u32, 16, [0x92, 0x34, 0x56, 0x78]),
        (2, 0x8000, 16, [0x12, 0xb4, 0x56, 0x78]),
        (2, 0x80000000, 32, [0x12, 0x34, 0x56, 0xf8]),
        (0, 4, 8, [0x16, 0x34, 0x56, 0x78]),
    ] {
        let item = format!(
            "<XDFFLAG><title>Display</title><mask>{mask}</mask><EMBEDDEDDATA mmedaddress='0' mmedelementsizebits='{bits}' mmedtypeflags='{flags}'/></XDFFLAG>"
        );
        let def = xdf::parse(&sheet("", &item)).unwrap();
        let image = vec![0x12, 0x34, 0x56, 0x78];
        assert!(def.validate_image(&image[..bits / 8 - 1], true).is_err());
        let mut doc = Document::with_tables(image.clone(), def.tables).unwrap();
        doc.edit(Target::Cell(0, 0), "On").unwrap();
        assert_eq!(doc.bytes(), expected);
        doc.undo().unwrap();
        assert_eq!(doc.bytes(), image);
    }
}

#[test]
fn ambiguous_family_match_needs_explicit_choice() {
    let xml = sheet(
        "<deftitle>MS430069</deftitle><binsize>65536</binsize>",
        SPEED,
    );
    let definitions = [
        xdf::parse(&xml).unwrap(),
        xdf::parse(&xml.replace("Speed", "Alternative")).unwrap(),
    ];
    let mut bytes = vec![0; 65536];
    bytes[8..14].copy_from_slice(b"430069");
    bytes[0x20..0x26].copy_from_slice(b"111430");
    assert_eq!(xdf::select(&definitions[..1], &bytes, None).unwrap(), 0);
    assert!(xdf::select(&definitions, &bytes, None).is_err());
    assert_eq!(xdf::select(&definitions, &bytes, Some(1)).unwrap(), 1);
    bytes[8] = b'X';
    assert!(xdf::select(&definitions, &bytes, Some(1)).is_err());
}

#[test]
fn thirty_two_bit_fields_preserve_full_unsigned_and_signed_ranges() {
    for (flags, text, expected) in [
        (0, "4294967295", [0xff; 4]),
        (1, "-2147483648", [0x80, 0, 0, 0]),
        (2, "2147483648", [0, 0, 0, 0x80]),
        (3, "2147483647", [0xff, 0xff, 0xff, 0x7f]),
    ] {
        let item = format!(
            "<XDFCONSTANT><title>Counter</title><decimalpl>0</decimalpl><EMBEDDEDDATA mmedaddress='1' mmedelementsizebits='32' mmedtypeflags='{flags}'/></XDFCONSTANT>"
        );
        let def = xdf::parse(&sheet("", &item)).unwrap();
        let mut doc = Document::with_tables(vec![0; 6], def.tables).unwrap();
        doc.edit(Target::Cell(0, 0), text).unwrap();
        assert_eq!(doc.read(Target::Cell(0, 0)).unwrap().text, text);
        assert_eq!(&doc.bytes()[1..5], &expected);
        assert_eq!(doc.bytes()[0], 0);
        assert_eq!(doc.bytes()[5], 0);
    }
}
