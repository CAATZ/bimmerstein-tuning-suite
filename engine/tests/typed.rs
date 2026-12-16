use Target::{Cell, X, Y};
use suite_engine::{Document, Field, Kind, Storage, Table, Target};

fn map(rows: usize, cols: usize, storage: Storage) -> Table {
    Table {
        rows,
        cols,
        locked: false,
        kind: Kind::Map,
        values: Field {
            name: "Transfer".into(),
            unit: "kg/h".into(),
            storage,
            address: 3,
            step: 1.,
            bias: 0.,
            decimals: 0,
        },
        x: Field::index("Column"),
        y: Field::index("Row"),
    }
}

#[test]
fn set_and_paste_use_one_representation_and_report_storage_results() {
    let at = Cell(0, 0);
    let mut doc =
        Document::new(vec![0; 7], map(1, 4, Storage::Hex(Box::new(Storage::U8)))).unwrap();
    doc.edit(at, "10").unwrap();
    assert_eq!(doc.bytes()[3], 16);
    let report = doc
        .edit_report([(at, "0X10"), (Cell(0, 1), "ff")], false)
        .unwrap();
    assert_eq!((report.changed, report.unchanged), (1, 1));
    doc.edit_report([(at, "10"), (Cell(0, 1), "0x20")], true)
        .unwrap();
    assert_eq!(&doc.bytes()[3..5], &[10, 32]);
    assert!(doc.edit_report([(at, "3.2")], true).is_err());
    let (_, r) = doc
        .paste_report(at, "[RawSelection3D]\n10\t256\tx\t3.5", true)
        .unwrap();
    assert_eq!(
        (r.changed, r.unchanged, r.limited, r.rounded, r.skipped),
        (2, 1, 1, 1, 1)
    );
    doc.undo().unwrap();
    assert_eq!(&doc.bytes()[3..], &[10, 32, 0, 0]);
}

#[test]
fn signed_storage_clamping_and_endianness() {
    for (storage, low, high) in [
        (Storage::U8, vec![0], vec![255]),
        (Storage::I8, vec![128], vec![127]),
        (Storage::U16Le, vec![0, 0], vec![255, 255]),
        (Storage::U16Be, vec![0, 0], vec![255, 255]),
        (Storage::I16Le, vec![0, 128], vec![255, 127]),
        (Storage::I16Be, vec![128, 0], vec![127, 255]),
    ] {
        let mut doc = Document::new(vec![0; 3 + low.len() * 2], map(1, 2, storage)).unwrap();
        doc.paste(Cell(0, 0), "-1e9\t1e9").unwrap();
        assert_eq!(doc.bytes(), [vec![0; 3], low, high].concat());
        doc.undo().unwrap();
        assert!(!doc.dirty());
    }
}

#[test]
fn raw_commands_bypass_the_scale_without_bypassing_validation() {
    let mut t = map(1, 2, Storage::U16Be);
    t.values.step = 0.5;
    t.values.bias = -10.;
    let mut doc = Document::new(vec![0; 7], t).unwrap();
    doc.edit_raw(Cell(0, 0), 300).unwrap();
    assert_eq!(doc.read(Cell(0, 0)).unwrap().text, "140");
    assert!(doc.edit_raw(X(0), 5).is_err());
    assert!(doc.paste_raw(Cell(0, 0), "42\tbad").is_err());
    assert_eq!(doc.bytes()[3..], [1, 44, 0, 0]);
    doc.paste_raw(Cell(0, 0), "42\t65536").unwrap();
    assert_eq!(doc.bytes()[3..], [0, 42, 255, 255]);
    doc.undo().unwrap();
    doc.save_raw(Some((Cell(0, 1), 200)), |bytes| {
        assert_eq!(bytes[3..], [1, 44, 0, 200]);
        Ok(())
    })
    .unwrap();
    assert_eq!(doc.read(Cell(0, 1)).unwrap().original, "90");
    assert!(!doc.dirty());
}

#[test]
fn unchanged_rounded_scalar_is_byte_exact() {
    let mut table = map(1, 1, Storage::I16Be);
    table.kind = Kind::Scalar;
    table.values.step = 0.001;
    table.values.decimals = 1;
    let bytes = vec![0, 0, 0, 0xfb, 0x2e]; // -1234
    let mut doc = Document::new(bytes.clone(), table).unwrap();
    let cell = Cell(0, 0);
    assert_eq!(doc.read(cell).unwrap().text, "-1.2");
    doc.edit(cell, " -1.2 ").unwrap();
    doc.paste(cell, "-1.20").unwrap();
    doc.save(Some((cell, "-1.2")), |data| {
        assert_eq!(data, bytes);
        Ok(())
    })
    .unwrap();
    assert!(!doc.can_undo());
    doc.edit(cell, "-1.222").unwrap();
    let value = doc.read(cell).unwrap();
    assert_eq!(value.raw, Some(-1222));
    assert!(value.changed);
    assert_eq!(value.text, value.original);
}

#[test]
fn precise_paste_and_typed_values_in_the_same_display_bucket_are_real_edits() {
    let mut table = map(1, 1, Storage::I16Be);
    table.values.step = 0.001;
    table.values.decimals = 1;
    let mut doc = Document::new(vec![0, 0, 0, 0xfb, 0x2e], table).unwrap();
    let cell = Cell(0, 0);
    let (_, report) = doc.paste_report(cell, "-1.222", false).unwrap();
    assert_eq!((report.changed, report.unchanged), (1, 0));
    assert_eq!(doc.read(cell).unwrap().raw, Some(-1222));
    doc.paste(cell, "-1.20").unwrap();
    assert_eq!(
        doc.read(cell).unwrap().raw,
        Some(-1222),
        "unchanged legacy text"
    );
    let (_, report) = doc.paste_report(cell, "-1.20", false).unwrap();
    assert_eq!(report.changed, 1, "a spreadsheet value is an explicit edit");
    assert_eq!(doc.read(cell).unwrap().raw, Some(-1200));
    doc.undo().unwrap();
    doc.paste(cell, "[Selection1D]\n-1.2").unwrap();
    assert_eq!(
        doc.read(cell).unwrap().raw,
        Some(-1200),
        "explicit calibrated value"
    );
    doc.undo().unwrap();
    doc.edit_report([(cell, "-1.2")], false).unwrap();
    assert_eq!(doc.read(cell).unwrap().raw, Some(-1200));
    doc.undo().unwrap();
    doc.persist([(cell, "-1.2")], false, None, |bytes, _| {
        assert_eq!(&bytes[3..], &(-1200_i16).to_be_bytes());
        Ok(())
    })
    .unwrap();
}

#[test]
fn xml_tiny_scale_keeps_adjacent_raw_counts_distinct_and_reversible() {
    for step in [0.000001, -0.000001] {
        let mut table = map(
            1,
            2,
            Storage::XmlScaled {
                storage: Box::new(Storage::U8),
                inverse: true,
                negative_zero: false,
            },
        );
        table.values.step = step;
        let mut doc = Document::new(vec![0, 0, 0, 1, 2], table).unwrap();
        let a = doc.read(Cell(0, 0)).unwrap();
        let b = doc.read(Cell(0, 1)).unwrap();
        assert_eq!((a.real, b.real), (step, 2. * step));
        let text = doc.table_text().unwrap();
        doc.edit_raw(Cell(0, 0), 0).unwrap();
        doc.paste_raw(Cell(0, 0), &text).unwrap();
        assert_eq!(&doc.bytes()[3..], &[1, 2]);
    }
}

#[test]
fn folded_and_linear_views_share_working_data_and_guard_stale_undo() {
    let mut curve = map(256, 1, Storage::U16Le);
    curve.kind = Kind::Curve;
    curve.y.storage = Storage::Fixed((0..256).map(|i| i as f64 * 0.02).collect());
    curve.y.decimals = 2;
    let folded = map(16, 16, Storage::U16Le);
    let mut doc = Document::with_tables(vec![0; 515], vec![folded, curve]).unwrap();
    let p = Cell(15, 15);
    assert_eq!(doc.read(Y(15)).unwrap().text, "15");
    assert!(!doc.read(Y(15)).unwrap().editable);
    doc.paste(Cell(15, 14), "123\t513").unwrap();
    assert_eq!(doc.read(p).unwrap().address, Some(513));
    assert_eq!(&doc.bytes()[511..], &[123, 0, 1, 2]);
    assert!(doc.table_dirty(1));
    doc.select(1).unwrap();
    assert!(!doc.can_undo());
    assert_eq!(doc.read(Y(255)).unwrap().text, "5.10");
    assert_eq!(doc.read(Y(255)).unwrap().address, None);
    assert_eq!(doc.read(Cell(255, 0)).unwrap().text, "513");
    doc.edit(Cell(255, 0), "514").unwrap();
    doc.select(0).unwrap();
    assert!(!doc.can_undo());
    assert!(doc.undo().is_err());
    assert_eq!(&doc.bytes()[511..], &[123, 0, 2, 2]);
    doc.select(1).unwrap();
    doc.undo().unwrap();
    doc.select(0).unwrap();
    doc.undo().unwrap();
    assert!(!doc.dirty());
    doc.select(1).unwrap();
    assert!(!doc.can_redo());
    assert!(doc.redo().is_err());
}

#[test]
fn fixed_and_locked_edits_fail_before_any_write() {
    let mut t = map(2, 2, Storage::U8);
    t.y.storage = Storage::Fixed(vec![-5., 3.]);
    let mut locked = t.clone();
    locked.locked = true;
    let mut doc = Document::with_tables(vec![0; 7], vec![t, locked]).unwrap();
    let cell = Cell(0, 0);
    for p in [X(1), Y(1)] {
        assert!(doc.edit_group(&[(cell, "40"), (p, "2")]).is_err());
        assert!(
            doc.save(Some((p, "2")), |_| panic!("unexpected write"))
                .is_err()
        );
    }
    doc.select(1).unwrap();
    assert!(!doc.read(cell).unwrap().editable);
    assert!(doc.edit(cell, "3").is_err());
    assert!(doc.paste(cell, "[Selection3D]\n3").is_err());
    assert!(
        doc.save(Some((cell, "3")), |_| panic!("unexpected write"))
            .is_err()
    );
    assert!(!doc.dirty());
    assert!(!doc.can_undo());
}

#[test]
fn shared_axes_refresh_and_mixed_group_undo_as_one() {
    let mut t = map(2, 2, Storage::U8);
    t.x.storage = Storage::U8;
    t.x.step = 32.;
    let mut second = t.clone();
    second.values.address = 7;
    let mut doc = Document::with_tables(vec![0; 11], vec![t, second]).unwrap();
    doc.edit_group(&[(X(1), "2240"), (Cell(0, 1), "60")])
        .unwrap();
    assert_eq!(doc.read_from(1, X(1)).unwrap().text, "2240");
    assert_eq!(doc.read_from(1, Cell(0, 1)).unwrap().text, "0");
    assert!(doc.table_dirty(1));
    doc.undo().unwrap();
    assert!(!doc.dirty());
    assert!(!doc.table_dirty(1));
    assert!(!doc.can_undo());
}

#[test]
fn reject_malformed_layouts_before_decode() {
    assert!(Document::with_tables(vec![], vec![]).is_err());
    let mut t = map(2, 2, Storage::U16Be);
    assert!(Document::new(vec![0; 10], t.clone()).is_err());
    t.x.storage = Storage::Fixed(vec![1.]);
    assert!(Document::new(vec![0; 11], t.clone()).is_err());
    t.x.storage = Storage::Fixed(vec![1., f64::NAN]);
    assert!(Document::new(vec![0; 11], t).is_err());
    assert!(Document::new(vec![0; 11], map(usize::MAX, 1, Storage::U16Le)).is_err());
}

#[test]
fn mapped_words_read_write_and_undo_exact_physical_bytes() {
    let table = |offsets| {
        map(
            1,
            2,
            Storage::Mapped {
                storage: Box::new(Storage::U16Le),
                offsets,
            },
        )
    };
    for bad in [vec![1, 1, 2, 3], vec![1, 2, 3, 5], vec![1, 2, 3]] {
        assert!(Document::new(vec![0; 5], table(bad)).is_err());
    }
    let mut doc = Document::new(vec![0, 1, 2, 3, 4], table(vec![4, 1, 3, 2])).unwrap();
    let field = &doc.table().values;
    assert_eq!(field.affected_cells(2, &[1]), [0]);
    assert_eq!(field.affected_cells(2, &[2, 3]), [1]);
    assert_eq!(field.affected_cells(2, &[1, 3]), [0, 1]);
    let cell = Cell(0, 0);
    assert_eq!(doc.read(cell).unwrap().raw, Some(260));
    doc.edit_raw(cell, 0x0401).unwrap();
    assert_eq!(doc.bytes(), &[0, 4, 2, 3, 1]);
    let bytes = doc.last_edit_bytes(false).unwrap();
    assert_eq!(bytes, [1, 4]);
    assert_eq!(doc.table().values.affected_cells(2, &bytes), [0]);
    assert!(doc.table_dirty(0));
    doc.undo().unwrap();
    assert_eq!(doc.last_edit_bytes(true).unwrap(), bytes);
    assert!(!doc.dirty());
}

#[test]
fn signed_and_unsigned_dwords_preserve_all_bits() {
    for (storage, raw, expected) in [
        (Storage::I32Le, -2147483648, [0, 0, 0, 128]),
        (Storage::I32Be, -2147483648, [128, 0, 0, 0]),
        (Storage::U32Le, 0xfedcba98, [152, 186, 220, 254]),
        (Storage::U32Be, 0xfedcba98, [254, 220, 186, 152]),
    ] {
        assert!(Document::new(vec![0; 6], map(1, 1, storage.clone())).is_err());
        let mut doc = Document::new(vec![0; 7], map(1, 1, storage.clone())).unwrap();
        doc.edit_raw(Cell(0, 0), raw).unwrap();
        assert_eq!(doc.bytes()[3..], expected);
        assert_eq!(doc.read(Cell(0, 0)).unwrap().raw, Some(raw));
        doc.undo().unwrap();
        assert!(!doc.dirty());
        let mapped = Storage::Mapped {
            storage: Box::new(storage),
            offsets: vec![6, 1, 0, 3],
        };
        let mut doc = Document::new(vec![0; 7], map(1, 1, mapped)).unwrap();
        doc.edit(Cell(0, 0), &raw.to_string()).unwrap();
        assert_eq!([6, 1, 0, 3].map(|i| doc.bytes()[i]), expected);
    }
}
