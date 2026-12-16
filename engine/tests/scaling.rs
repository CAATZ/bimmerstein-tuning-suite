use suite_engine::{Document, Field, Kind, Storage, Table, Target, affine};

#[test]
fn affine_inversion_accepts_only_nonconstant_finite_linear_maps() {
    assert_eq!(affine("(x - 32) * .75").unwrap(), (0.75, -24.));
    assert_eq!(affine("-(X+3) / 2 + 1e-3 * x").unwrap(), (-0.499, -1.5));
    assert_eq!(affine("X * (0x20 + 5) + .5").unwrap(), (37., 0.5));
    for expr in [
        "x*x",
        "x/x",
        "foo",
        "3",
        "x-x",
        "X/0",
        ")(",
        "X / 1e-400",
        "2X",
        "x + 1e999",
        "2e+ 3",
        "x+ 4 3",
    ] {
        assert!(affine(expr).is_err(), "{expr}");
    }
    assert!(affine(&format!("{}x{}", "(".repeat(200), ")".repeat(200))).is_err());
}

fn scalar(storage: Storage) -> Table {
    Table {
        rows: 1,
        cols: 1,
        kind: Kind::Scalar,
        locked: false,
        values: Field {
            storage,
            ..Field::index("Scalar")
        },
        x: Field::index("Column"),
        y: Field::index("Row"),
    }
}

#[test]
fn overlapping_flags_edit_and_undo_only_the_named_bit() {
    let flag = |bit| Table {
        kind: Kind::Switch(vec![(0, "Off".into()), (1, "On".into())]),
        ..scalar(Storage::Bit(bit))
    };
    assert!(Document::new(vec![0], flag(8)).is_err());
    let mut doc = Document::with_tables(vec![0b11111010], vec![flag(0), flag(2)]).unwrap();
    let cell = Target::Cell(0, 0);
    assert_eq!(doc.read(cell).unwrap().text, "Off");
    doc.edit(cell, "On").unwrap();
    assert_eq!(doc.bytes(), &[0b11111011]);
    assert!(!doc.table_dirty(1));
    doc.select(1).unwrap();
    doc.edit(cell, "On").unwrap();
    assert_eq!(doc.bytes(), &[0xff]);
    doc.select(0).unwrap();
    doc.undo().unwrap();
    assert_eq!(doc.bytes(), &[0xfe]);
    assert!(doc.table_dirty(1));
    assert!(!doc.table_dirty(0));
    doc.select(1).unwrap();
    doc.undo().unwrap();
    assert!(!doc.dirty());
}

#[test]
fn hex_input_preserves_byte_order_and_supports_plain_raw_scale() {
    let mut t = scalar(Storage::Hex(Box::new(Storage::U16Le)));
    t.x.storage = Storage::Labels(vec!["Left".into()]);
    let mut doc = Document::new(vec![0xe, 0], t).unwrap();
    assert_eq!(doc.read(Target::X(0)).unwrap().text, "Left");
    let cell = Target::Cell(0, 0);
    assert_eq!(doc.read(cell).unwrap().text, "0x000E");
    doc.edit(cell, "0x01FF").unwrap();
    assert_eq!(doc.bytes(), &[0xff, 1]);
    doc.edit(cell, "11").unwrap();
    assert_eq!(doc.bytes(), &[17, 0]);
    doc.edit_raw(cell, 11).unwrap();
    assert_eq!(doc.bytes(), &[11, 0]);
    assert!(doc.edit(cell, "0xZZ").is_err());
}

#[test]
fn strict_quantization_rejects_out_of_range_results_before_integer_cast() {
    let field = scalar(Storage::U32Le).values;
    assert_eq!(field.quantize_strict(0.5).unwrap(), 0);
    assert_eq!(field.quantize_strict(-0.5).unwrap(), 0);
    assert_eq!(field.quantize_strict(1.5).unwrap(), 2);
    assert_eq!(
        field.quantize_strict(4_294_967_295.4).unwrap(),
        4_294_967_295
    );
    for value in [-0.51, 4_294_967_295.5, f64::MAX, f64::INFINITY, f64::NAN] {
        assert!(field.quantize_strict(value).is_err());
    }
    let table = scalar(Storage::I8);
    assert_eq!(table.values.quantize_strict(-128.5).unwrap(), -128);
    assert!(table.values.quantize_strict(127.5).is_err());
    let mut doc = Document::new(vec![0], table).unwrap();
    doc.edit(Target::Cell(0, 0), "127.5").unwrap();
    assert_eq!(doc.bytes(), [127]);
}
