use suite_engine::{
    Document, Field, Kind, Storage, Table,
    Target::{Cell, X},
    analysis::{self, Request},
    checksum::Family,
    operations::{Operation, Selection},
};

fn one(address: usize, storage: Storage, locked: bool) -> Table {
    Table {
        rows: 1,
        cols: 1,
        kind: Kind::Scalar,
        locked,
        x: Field::index("x"),
        y: Field::index("y"),
        values: Field {
            address,
            storage,
            ..Field::index("unit")
        },
    }
}

#[test]
fn overlapping_mapped_cells_and_shared_axes_block_every_transaction_before_writing() {
    let mut curve = one(0, Storage::U8, false);
    curve.kind = Kind::Curve;
    curve.cols = 4;
    curve.x.storage = Storage::U8;
    curve.x.address = 4;
    let mut locked = one(
        6,
        Storage::Mapped {
            storage: Box::new(Storage::U16Le),
            offsets: vec![6, 2],
        },
        true,
    );
    locked.x.storage = Storage::U8;
    locked.x.address = 5;
    let image = vec![0, 10, 20, 30, 0, 10, 20, 30];
    let plain = Document::new(image.clone(), curve.clone()).unwrap();
    let mut doc = Document::with_tables(image.clone(), vec![curve, locked]).unwrap();
    let a = Cell(0, 0);
    let b = Cell(0, 2);
    assert!(doc.read(a).unwrap().editable);
    for target in [b, X(1), X(2)] {
        assert!(!doc.read(target).unwrap().editable);
        assert!(doc.edit_raw(target, 33).is_err());
        assert!(doc.edit_group(&[(a, "33"), (target, "33")]).is_err());
        assert!(
            doc.save(Some((target, "33")), |_| panic!("unexpected save"))
                .is_err()
        );
        assert!(
            doc.save_raw(Some((target, 33)), |_| panic!("unexpected save"))
                .is_err()
        );
    }
    assert!(doc.paste(a, "1\t2\t3").is_err());
    assert!(doc.paste_raw(a, "[Selection2D]\n1\t2\t3").is_err());
    assert!(
        doc.transform(Selection::new(0, 0, 0, 3), Operation::Add, 1., false)
            .is_err()
    );
    let req = Request {
        operation: "edit".into(),
        source: vec![0., 11., 22., 30.],
        ..Default::default()
    };
    let p = analysis::preview(&plain, &req).unwrap();
    assert!(analysis::preview(&doc, &req).is_err());
    assert!(analysis::apply(&mut doc, &p).is_err());
    assert!(!doc.dirty() && !doc.can_undo() && !doc.can_redo());
    assert_eq!(doc.bytes(), image);
    doc.revert_point().unwrap();
    doc.edit(a, "8").unwrap();
    doc.revert().unwrap();
    assert_eq!(doc.bytes(), image);
    doc.undo().unwrap();
    assert_eq!(doc.bytes()[0], 8);
    doc.redo().unwrap();
    assert_eq!(doc.bytes(), image);
}

#[test]
fn independent_named_bits_and_their_history_do_not_change_a_locked_bit() {
    let mut bit = one(0, Storage::Bit(1), false);
    bit.kind = Kind::Switch(vec![(0, "Off".into()), (1, "On".into())]);
    let mut locked = bit.clone();
    locked.values.storage = Storage::Bit(0);
    locked.locked = true;
    let mut doc =
        Document::with_tables(vec![1], vec![bit, one(0, Storage::U8, false), locked]).unwrap();
    let cell = Cell(0, 0);
    assert!(doc.read(cell).unwrap().editable);
    doc.edit(cell, "On").unwrap();
    assert_eq!(doc.bytes(), [3]);
    doc.select(1).unwrap();
    assert!(!doc.read(cell).unwrap().editable);
    assert!(doc.edit_raw(cell, 0).is_err());
    doc.select(0).unwrap();
    doc.undo().unwrap();
    assert_eq!(doc.bytes(), [1]);
    doc.redo().unwrap();
    assert_eq!(doc.bytes(), [3]);
    doc.save(None, |copy| {
        assert_eq!(copy, [3]);
        Ok(())
    })
    .unwrap();
    doc.undo().unwrap();
    assert_eq!(doc.bytes(), [1]);
    assert!(!doc.table_dirty(2));
}

#[test]
fn checksum_finalization_owns_its_slot_but_direct_edits_stay_locked() {
    let mut bytes = vec![0; 0x6000];
    bytes[..4].copy_from_slice(&[0x4e, 0, 0xff, 0xff]);
    bytes[0x50..0x52].fill(0xff);
    let lock = one(0x4e, Storage::U16Le, true);
    let mut doc =
        Document::with_tables(bytes.clone(), vec![one(12, Storage::U8, false), lock]).unwrap();
    doc.select(1).unwrap();
    assert!(doc.edit_raw(Cell(0, 0), 20).is_err());
    let expected = suite_engine::checksum::correct(Family::Ms41, &bytes, None).unwrap();
    assert_ne!(bytes[0x4e..0x50], expected[0x4e..0x50]);
    doc.persist(None, false, Some((Family::Ms41, None)), |saved, _| {
        assert_eq!(saved, expected);
        Ok(())
    })
    .unwrap();
    assert_eq!(doc.bytes(), expected);
    assert!(!doc.dirty());
    assert!(doc.edit_raw(Cell(0, 0), 20).is_err());
}
