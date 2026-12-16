#[path = "../../tests/parity/cal1.rs"]
mod cal1;
use suite_engine::{Document, Field, Kind, Target::Cell};

#[test]
fn tagged_selection_preserves_source_scale_when_destination_mode_changes() {
    let mut doc = cal1::open(cal1::image(false)).unwrap();
    let first = Cell(0, 0);
    doc.paste(first, "[RawSelection3D]\r\n10\t20").unwrap();
    doc.paste_raw(first, "[Selection3D]\n-16.50\t-9.00")
        .unwrap();
    assert!(!doc.dirty() && !doc.can_undo());
    doc.paste(first, "[RawSelection1D]\n11\tx").unwrap();
    assert_eq!(&doc.bytes()[0x140..0x142], &[11, 20]);
    doc.paste_raw(first, "[Selection1D]\n-16.50").unwrap();
    assert!(!doc.dirty());
    doc.paste_raw(first, "12\t13").unwrap();
    assert_eq!(&doc.bytes()[0x140..0x142], &[12, 13]);
}

#[test]
fn excel_selection_padding_preserves_scale_and_one_step_undo() {
    let original = cal1::image(false);
    let mut adjusted = original.clone();
    adjusted[0x140..0x144].copy_from_slice(&[11, 21, 31, 41]);
    let mut doc = cal1::open(adjusted.clone()).unwrap();
    let excel = "[Selection3D]\t\r\n-16.5\t-9\r\n-1.5\t6\r\n";
    let (cells, report) = doc.paste_report(Cell(0, 0), excel, false).unwrap();
    assert_eq!(cells, [0, 1, 2, 3]);
    assert_eq!(report.changed, 4);
    assert_eq!(doc.bytes(), original);
    assert_eq!(doc.undo_depth(), 1);
    doc.undo().unwrap();
    assert_eq!(doc.bytes(), adjusted);
    assert!(!doc.dirty());
}

#[test]
fn selection_header_padding_accepts_only_empty_trailing_columns() {
    let mut doc = cal1::open(cal1::image(false)).unwrap();
    let first = Cell(0, 0);
    assert!(doc.paste(first, "[Selection3D]\t7\n6").is_err());
    assert!(doc.paste(first, "[RawSelection2D]\tlabel\t\n7").is_err());
    assert!(!doc.dirty() && !doc.can_undo());
    doc.paste(first, "[RawSelection2D]\t\t\n\t21").unwrap();
    assert_eq!(&doc.bytes()[0x140..0x142], &[10, 21]);
    doc.paste_raw(first, "[Selection1D]\t\n\t-9").unwrap();
    assert!(!doc.dirty());
}

#[test]
fn copy_table_preserves_subdecimal_cells_stored_axes_and_fixed_breakpoints() {
    let mut table = cal1::ignition();
    table.values.step = 0.001;
    table.values.bias = 0.;
    table.values.decimals = 1;
    table.x.step = 0.001;
    table.x.decimals = 0;
    table.y.storage = suite_engine::Storage::Fixed(vec![0.3, 4.7]);
    table.y.decimals = 0;
    let mut doc = Document::new(cal1::image(false), table).unwrap();
    let text = doc.table_text().unwrap();
    assert_eq!(
        text,
        "[Table3D]\n\t0.05\t0.06\n0.3\t0.01\t0.02\n4.7\t0.03\t0.04"
    );
    doc.edit_raw(Cell(0, 0), 15).unwrap();
    doc.edit_raw(suite_engine::Target::X(0), 51).unwrap();
    doc.paste_raw(Cell(1, 1), &text).unwrap();
    assert!(!doc.dirty());
    assert!(doc.paste(Cell(0, 0), &text.replace("4.7", "4.9")).is_err());
}

#[test]
fn labelled_selection_pastes_scaled_data_without_headings_or_breakpoint_edits() {
    let mut doc = cal1::open(cal1::image(false)).unwrap();
    let full = "[SelectionAxes]\t1600\t1920\r\n1\t-16.50\t-9.00\r\n2\t-1.50\t6.00";
    let partial = "[SelectionAxes]\t1920\n2\t6.00";
    assert_eq!(
        doc.paste_block(Cell(0, 0), full, false).unwrap(),
        [0, 1, 2, 3]
    );
    assert_eq!(doc.paste_block(Cell(1, 1), partial, true).unwrap(), [3]);
    assert!(!doc.dirty() && !doc.can_undo());
    let (touched, report) = doc.paste_report(Cell(1, 1), full, true).unwrap();
    assert_eq!(touched, [3]);
    assert_eq!(report.skipped, 3);
    assert_eq!(doc.bytes()[0x143], 10);
    doc.undo().unwrap();
    assert!(!doc.dirty());
    assert_eq!(
        doc.paste_block(Cell(0, 0), "[SelectionAxes]\ta\tb\nrow\t\t-9.00", false)
            .unwrap(),
        [1]
    );
    assert_eq!(
        doc.paste_block(Cell(0, 0), "\t20\n30\t40", true).unwrap(),
        [1, 2, 3]
    );
    assert!(!doc.dirty());
}

#[test]
fn map_paste_is_absolute_and_atomic_including_both_axes() {
    let mut doc = cal1::open(cal1::image(false)).unwrap();
    let original = doc.bytes().to_vec();
    let text = "[Table3D]\n\t1600\t1920\n1\t-16.50\t-9.00\n2\t-1.50\t6.00";
    assert_eq!(doc.table_text().unwrap(), text);
    doc.paste(Cell(1, 1), text).unwrap();
    assert!(!doc.dirty() && !doc.can_undo());
    let edit = text.replace("1600", "2240").replace("2\t-1.50", "3\t6.75");
    assert!(doc.paste(Cell(0, 0), &edit.replace("6.00", "?")).is_err());
    assert_eq!(doc.bytes(), original);
    doc.paste_raw(Cell(1, 1), &edit.replace('\n', "\r\n"))
        .unwrap();
    assert_eq!(doc.bytes()[0x200], 70);
    assert_eq!(doc.bytes()[0x211], 3);
    assert_eq!(doc.bytes()[0x142], 41);
    doc.undo().unwrap();
    assert_eq!(doc.bytes(), original);
}

#[test]
fn paste_reports_visible_destinations_including_unchanged_cells_but_not_gaps() {
    let mut doc = cal1::open(cal1::image(false)).unwrap();
    let start = Cell(0, 0);
    let original = doc.table_text().unwrap();
    let cells = doc.paste_block(Cell(1, 1), &original, false).unwrap();
    assert_eq!(cells, [0, 1, 2, 3]);
    assert_eq!(doc.undo_depth(), 0);

    let selection = "[Selection3D]\n-16.50\tx\n?\t7.50";
    assert_eq!(doc.paste_block(start, selection, false).unwrap(), [0, 3]);
    assert_eq!(doc.undo_depth(), 1);
    let raw = doc.paste_block(start, "\t20\r\n30\t42", true).unwrap();
    assert_eq!(raw, [1, 2, 3]);
    assert_eq!(doc.undo_depth(), 1);
    assert!(doc.paste_block(start, "0\tbad", false).is_err());
    assert_eq!(doc.undo_depth(), 1);
    doc.undo().unwrap();
    assert_eq!(doc.undo_depth(), 0);
    assert!(!doc.dirty());
    let clipped = doc.paste_block(Cell(0, 1), "20\t99\n40\t99", true).unwrap();
    assert_eq!(clipped, [1, 3]);
    assert!(doc.paste_block(start, "x\t", true).unwrap().is_empty());
    assert!(doc.paste_raw(start, "x\t").is_err());
    assert!(doc.can_redo());
}

#[test]
fn vertical_curve_and_fixed_breakpoints() {
    let mut table = cal1::ignition();
    table.kind = Kind::Curve;
    table.x = Field::index("");
    table.cols = 1;
    table.y.storage = suite_engine::Storage::Fixed(vec![1., 2.]);
    let mut doc = Document::new(cal1::image(false), table).unwrap();
    let text = doc.table_text().unwrap();
    assert_eq!(text, "[Table2D]\n1\t2\n-16.50\t-9.00");
    assert!(
        doc.paste(Cell(0, 0), &text.replace("1\t2", "2\t3"))
            .is_err()
    );
    assert!(!doc.dirty());
    doc.paste(Cell(1, 0), &text.replace("-16.50", "-9"))
        .unwrap();
    assert_eq!(&doc.bytes()[0x140..0x142], &[20, 20]);
    doc.undo().unwrap();
    assert!(!doc.dirty());
}
