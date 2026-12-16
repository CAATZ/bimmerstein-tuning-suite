#[path = "../../tests/parity/cal1.rs"]
mod cal1;
use suite_engine::{Document, Field, Kind, Storage, Table, Target};

fn document(table: Table) -> Document {
    Document::new(cal1::image(false), table).unwrap()
}

#[test]
fn compare_images_reads_working_values_and_both_axes_without_selecting_a_table() {
    let mut left = cal1::open(cal1::image(false)).unwrap();
    let mut right = cal1::open(cal1::image(false)).unwrap();
    left.select(1).unwrap();
    for target in [Target::Cell(0, 0), Target::X(1), Target::Y(0)] {
        right.edit_raw(target, 8).unwrap();
        assert!(!left.same_calibration(0, &right, 0));
        assert!(right.same_calibration(1, &left, 1));
        right.undo().unwrap();
        assert!(left.same_calibration(0, &right, 0));
    }
    assert_eq!((left.active(), right.active()), (1, 0));
    assert!(!left.dirty());
}

#[test]
fn compare_images_uses_exact_engineering_values_and_axis_presence() {
    let left = document(cal1::ignition());
    let mut table = cal1::ignition();
    table.x.name = "Other label".into();
    table.x.storage = Storage::Fixed(vec![1600., 1920.]);
    table.y.storage = Storage::Fixed(vec![1., 2.]);
    assert!(left.same_calibration(0, &document(table.clone()), 0));
    table.values.bias += 0.0001;
    assert!(!left.same_calibration(0, &document(table.clone()), 0));
    table.values = cal1::ignition().values;
    table.y = Field::index("");
    assert!(!left.same_calibration(0, &document(table.clone()), 0));
    table.x = Field::index("");
    let grid = document(table.clone());
    table.x.storage = Storage::Fixed(vec![0., 1.]);
    assert!(!grid.same_calibration(0, &document(table.clone()), 0));
    table.x.storage = Storage::Labels(vec!["Cold".into(), "Hot".into()]);
    let labels = document(table.clone());
    assert!(labels.same_calibration(0, &document(table.clone()), 0));
    table.x.storage = Storage::Labels(vec!["Cold".into(), "Warm".into()]);
    assert!(!labels.same_calibration(0, &document(table.clone()), 0));
    table.x = Field::index("");
    table.rows = 1;
    table.cols = 4;
    table.kind = Kind::Curve;
    assert!(!grid.same_calibration(0, &document(table), 0));
}

#[test]
fn compare_images_detects_different_unrecognized_switch_patterns() {
    let mut table = cal1::feature();
    table.kind = Kind::Switch(vec![(0, "Off".into()), (1, "On".into())]);
    table.values.storage = Storage::Patterns(vec![vec![0; 6], vec![1; 6]]);
    let left = document(table.clone());
    let mut bytes = cal1::image(false);
    bytes[0x305] = 42;
    let right = Document::new(bytes, table).unwrap();
    assert!(!left.same_calibration(0, &right, 0));
}
