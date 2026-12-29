#[path = "../../tests/parity/workspace.rs"]
mod workspace;
use suite_engine::{
    Document, Target,
    operations::{Operation, Selection},
};

fn sample() -> Document {
    assert!(workspace::NAME.ends_with(".bin"));
    Document::with_tables(workspace::image(), workspace::tables()).unwrap()
}

#[test]
fn optional_math_preview_uses_storage_and_each_operation_is_one_step() {
    use suite_engine::{Field, Kind, Storage, Table, operations::MathEdit};
    let t = Table {
        rows: 3,
        cols: 3,
        values: Field {
            storage: Storage::U8,
            ..Field::index("Map")
        },
        x: Field {
            storage: Storage::Fixed(vec![0., 1., 4.]),
            ..Field::index("X")
        },
        y: Field::index("Y"),
        kind: Kind::Map,
        locked: false,
    };
    let initial = vec![0, 0, 40, 10, 110, 50, 20, 0, 60];
    let mut d = Document::new(initial.clone(), t).unwrap();
    for (op, amount, end, want) in [
        ("horizontal", 0, 0, 20),
        ("vertical", 0, 0, 0),
        ("interpolate", 0, 0, 20),
        ("rampx", 0, 120, 60),
        ("rampy", 0, 100, 50),
        ("row", 0, 0, 0),
        ("column", 0, 0, 10),
        ("smooth", 100, 0, 15),
        ("normalize", 10, 210, 210),
        ("clamp", 15, 99, 99),
        ("blend", 100, 0, 15),
        ("add", 250, 0, 255),
    ] {
        let index = if op == "blend" { 1 } else { 0 };
        let area = Selection::new(index, index, 2 - index, 2 - index);
        let edit = MathEdit {
            selection: area,
            operation: serde_json::from_value(op.into()).unwrap(),
            amount: amount as f64,
            end: end as f64,
            raw: true,
            text: None,
        };
        let preview = d.preview_math(&edit).unwrap();
        assert_eq!(d.bytes(), initial);
        assert_eq!(d.undo_depth(), 0);
        let report = d.apply_math(&edit).unwrap();
        assert_eq!(report.changed, preview.report.changed);
        assert_eq!(d.bytes()[4], want, "{op}");
        assert_eq!(d.undo_depth(), 1);
        for (i, _, after) in preview.values {
            assert_eq!(d.bytes()[i] as f64, after);
        }
        if op == "add" {
            assert_eq!(report.limited, 6);
        }
        d.undo().unwrap();
        assert_eq!(d.bytes(), initial);
    }
}

#[test]
fn revert_selection_restores_exact_words_and_preserves_unrelated_history() {
    let mut d = sample();
    let a = Target::Cell(0, 0);
    let b = Target::Cell(0, 1);
    d.edit_raw(a, 257).unwrap();
    d.revert_point().unwrap();
    d.edit_raw(a, 258).unwrap();
    d.edit_raw(b, 1234).unwrap();
    let prior = d.bytes().to_vec();
    assert!(d.revert_selection([a, Target::X(0)]).is_err());
    assert_eq!(d.bytes(), prior);
    d.revert_selection([a]).unwrap();
    assert_eq!(d.read(a).unwrap().raw, Some(257));
    assert_eq!(d.read(b).unwrap().raw, Some(1234));
    assert_eq!(d.undo_steps().next(), Some(("Revert selection", 1)));
    d.revert_selection([a]).unwrap();
    d.undo().unwrap();
    assert_eq!(d.bytes(), prior);
    d.redo().unwrap();
    // The alternate view changed only the high byte of the restored word.
    d.select(1).unwrap();
    d.edit_raw(a, 513).unwrap();
    d.select(0).unwrap();
    assert!(!d.can_undo());
}

#[test]
fn local_revert_moves_original_without_losing_pending_file_bytes_or_alias_baselines() {
    let mut d = sample();
    let p = Target::Cell(0, 1);
    d.edit_raw(p, 100).unwrap();
    d.revert_point().unwrap();
    let reading = d.read(p).unwrap();
    assert_eq!(reading.original_raw, Some(100));
    assert!(!reading.changed && !d.table_dirty(0));
    assert!(d.dirty() && d.table_dirty(1));
    assert_eq!(d.read_from(1, p).unwrap().original_raw, Some(0));
    d.edit_raw(p, 0).unwrap();
    assert!(!d.dirty() && d.table_dirty(0));
    assert!(d.read(p).unwrap().changed);
    d.revert().unwrap();
    assert_eq!(d.read(p).unwrap().raw, Some(100));
    d.save(None, |image| {
        assert_eq!(image[0x402], 100);
        Ok(())
    })
    .unwrap();
    assert!(!d.dirty() && !d.table_dirty(0) && !d.table_dirty(1));
    assert_eq!(d.read_from(1, p).unwrap().original_raw, Some(100));
}

#[test]
fn arithmetic_is_atomic_and_uses_displayed_scale() {
    let mut d = sample();
    let area = Selection::new(0, 1, 0, 3);
    assert!(
        d.transform(area.clone(), Operation::Divide, 0., false)
            .is_err()
    );
    assert!(!d.dirty());
    d.transform(area.clone(), Operation::Add, 1., false)
        .unwrap();
    assert_eq!(d.read(Target::Cell(0, 2)).unwrap().raw, Some(17));
    d.undo().unwrap();
    assert!(!d.dirty());
    d.transform(area.clone(), Operation::Set, 8., true).unwrap();
    assert_eq!(d.read(Target::Cell(0, 3)).unwrap().real, 0.5);
    d.revert_point().unwrap();
    d.transform(area.clone(), Operation::Multiply, 2., false)
        .unwrap();
    d.revert().unwrap();
    assert_eq!(d.read(Target::Cell(0, 3)).unwrap().real, 0.5);
    assert!(d.dirty());
    d.save(None, |_| Ok(())).unwrap();
    assert!(!d.dirty());
}

#[test]
fn irregular_axis_interpolation_uses_coordinates_and_supports_padding() {
    let mut d = sample();
    d.select(3).unwrap();
    d.transform(
        Selection::new(0, 0, 2, 2),
        Operation::Interpolate,
        0.,
        false,
    )
    .unwrap();
    // (800-500)/(1300-500) and (5-0)/(10-0)
    assert_eq!(d.read(Target::Cell(1, 1)).unwrap().raw, Some(8));
    d.undo().unwrap();
    assert!(!d.dirty());
    d.transform(
        Selection::new(0, 4, 1, 7),
        Operation::Interpolate,
        0.,
        false,
    )
    .unwrap();
    assert_eq!(
        d.read(Target::Cell(0, 6)).unwrap().raw,
        d.read(Target::Cell(0, 7)).unwrap().raw
    );
    d.undo().unwrap();
    assert!(
        d.transform(
            Selection::new(0, 6, 1, 7),
            Operation::Interpolate,
            0.,
            false
        )
        .is_err()
    );
    assert!(
        d.transform(Selection::new(0, 0, 999, 1), Operation::Set, 0., false)
            .is_err()
    );
    assert!(!d.dirty());
}

#[test]
fn region_copy_previews_only_selected_writes_and_undo_restores_original_bytes() {
    use suite_engine::operations::ImportMode;
    let mut d = sample();
    let mut donor = sample();
    donor.edit(Target::Cell(0, 2), "100.50").unwrap();
    donor.edit(Target::Cell(0, 3), "110.50").unwrap();
    donor.edit(Target::Cell(0, 4), "120.50").unwrap();
    let mut area = Selection::new(0, 2, 0, 4);
    area.cells = Some([2, 4].into_iter().collect());
    let plan = d
        .propose_region(&donor, 0, ImportMode::Exact, [None; 2], Some(&area))
        .unwrap();
    assert_eq!(plan.changes.len(), 2);
    assert_eq!(plan.changes[1].col, 4);
    d.import(&plan).unwrap();
    assert_eq!(d.read(Target::Cell(0, 3)).unwrap().raw, Some(2));
    assert_eq!(d.read(Target::Cell(0, 4)).unwrap().real, 120.5);
    d.undo().unwrap();
    assert_eq!(d.bytes(), workspace::image());
}

#[test]
fn donor_requires_matching_axes_and_groups_changes() {
    let mut d = sample();
    let mut donor = sample();
    donor.edit(Target::Cell(0, 3), "120.50").unwrap();
    let proposal = d.donor(&donor).unwrap();
    assert_eq!(proposal.changes.len(), 1);
    d.import(&proposal).unwrap();
    assert_eq!(d.bytes(), donor.bytes());
    assert!(d.import(&proposal).is_err());
    d.undo().unwrap();
    assert!(!d.dirty());
    donor.select(1).unwrap();
    assert!(d.donor(&donor).is_err());
}

#[path = "../../tests/parity/cal1.rs"]
mod cal1;

#[test]
fn increment_at_bounds_keeps_other_cells_and_undo_in_sync() {
    let mut table = cal1::ignition();
    table.values.step = -32.;
    table.values.bias = 1000.;
    let mut bytes = cal1::image(false);
    bytes[0x140..0x144].copy_from_slice(&[0, 10, 254, 255]);
    let mut doc = Document::new(bytes.clone(), table).unwrap();
    doc.transform(Selection::new(0, 0, 0, 0), Operation::Increment, 1., false)
        .unwrap();
    assert!(!doc.can_undo());
    // Same selections and raw results as the Python editor, including raw fine/coarse.
    for (amount, raw, expected) in [
        (1., false, [0, 9, 253, 254]),
        (-1., false, [1, 11, 255, 255]),
        (1., true, [1, 11, 255, 255]),
        (-2., true, [0, 8, 252, 253]),
    ] {
        doc.transform(
            Selection::new(0, 0, 1, 1),
            Operation::Increment,
            amount,
            raw,
        )
        .unwrap();
        assert_eq!(&doc.bytes()[0x140..0x144], &expected);
        doc.undo().unwrap();
        assert_eq!(doc.bytes(), bytes);
        assert!(!doc.can_undo());
    }
}

#[test]
fn increment_from_zero_keeps_one_raw_count_below_five_xml_decimals() {
    let mut table = cal1::ignition();
    table.values.step = 0.000001;
    table.values.bias = 0.;
    table.values.storage = suite_engine::Storage::XmlScaled {
        storage: Box::new(suite_engine::Storage::U8),
        inverse: false,
        negative_zero: false,
    };
    let mut bytes = cal1::image(false);
    bytes[0x140] = 0;
    let mut doc = Document::new(bytes, table).unwrap();
    doc.transform(
        Selection::new(0, 0, 0, 0),
        Operation::Increment,
        0.000001,
        false,
    )
    .unwrap();
    assert_eq!(doc.bytes()[0x140], 1);
    assert_eq!(doc.read(Target::Cell(0, 0)).unwrap().real, 0.000001);
}

#[test]
fn import_reviews_shared_bytes_rejects_locked_alias_and_different_destination() {
    let donor = cal1::open(cal1::image(true)).unwrap();
    let mut primary = cal1::open(cal1::image(false)).unwrap();
    let reviewed = primary.donor(&donor).unwrap();
    let mut alias = cal1::ignition();
    alias.values.name = "Shared".into();
    for locked in [true, false] {
        alias.locked = locked;
        let mut other =
            Document::with_tables(cal1::image(false), vec![cal1::ignition(), alias.clone()])
                .unwrap();
        assert!(other.import(&reviewed).is_err());
        if locked {
            assert!(other.donor(&donor).is_err());
        } else {
            let p = other.donor(&donor).unwrap();
            assert_eq!(p.shared, vec!["Shared"]);
            other.import(&p).unwrap();
            assert!(other.table_dirty(1));
        }
    }
    primary.import(&reviewed).unwrap();
}

#[test]
fn axes_padding_and_resampling_preserve_reviewed_semantics() {
    use suite_engine::operations::ImportMode;
    let mut table = cal1::ignition();
    table.cols = 3;
    let mut bytes = cal1::image(false);
    bytes[0x200..0x203].copy_from_slice(&[50, 55, 65]);
    let mut dest = Document::with_tables(bytes.clone(), vec![table]).unwrap();
    let donor = cal1::open(cal1::image(false)).unwrap();
    assert!(dest.donor(&donor).is_err());
    let pad = dest.propose(&donor, ImportMode::Axes).unwrap();
    assert_eq!(pad.padding, [0, 1]);
    assert!(pad.held.is_empty());
    assert_eq!(pad.changes.iter().filter(|c| c.role == "X").count(), 2);
    dest.import(&pad).unwrap();
    assert_eq!(&dest.bytes()[0x140..0x146], &[10, 20, 20, 30, 40, 40]);
    assert_eq!(&dest.bytes()[0x200..0x203], &[50, 60, 60]);
    dest.undo().unwrap();
    assert_eq!(dest.bytes(), bytes);
    let fit = dest.propose(&donor, ImportMode::Resample).unwrap();
    assert_eq!(fit.outside, 2);
    assert_eq!(fit.held, [[0, 2], [1, 2]]);
    dest.import(&fit).unwrap();
    assert_eq!(&dest.bytes()[0x140..0x146], &[10, 15, 20, 30, 35, 40]);
    assert_eq!(&dest.bytes()[0x200..0x203], &[50, 55, 65]);
    dest.undo().unwrap();
    assert_eq!(dest.bytes(), bytes);
}

#[test]
fn donor_resample_can_reduce_a_physical_grid_without_copying_axes() {
    use suite_engine::{Field, Storage, operations::ImportMode};
    let mut larger = cal1::ignition();
    larger.cols = 3;
    larger.rows = 3;
    let mut source = cal1::image(false);
    source[0x140..0x149].copy_from_slice(&[10, 20, 30, 40, 50, 60, 70, 80, 90]);
    source[0x200..0x203].copy_from_slice(&[40, 60, 80]);
    source[0x210..0x213].copy_from_slice(&[1, 3, 5]);
    let mut smaller = cal1::ignition();
    let mut dest = cal1::open(cal1::image(false)).unwrap();
    let donor = Document::new(source.clone(), larger.clone()).unwrap();
    smaller.check_donor(&larger, [None; 2]).unwrap();
    assert!(dest.propose(&donor, ImportMode::Exact).is_err());
    assert!(dest.propose(&donor, ImportMode::Axes).is_err());
    let plan = dest.propose(&donor, ImportMode::Resample).unwrap();
    assert!(plan.changes.iter().all(|c| c.role == "Cell"));
    dest.import(&plan).unwrap();
    assert_eq!(&dest.bytes()[0x140..0x144], &[15, 20, 30, 35]);
    assert_eq!(
        &dest.bytes()[0x200..0x212],
        &cal1::image(false)[0x200..0x212]
    );
    dest.undo().unwrap();
    assert_eq!(dest.bytes(), cal1::image(false));

    // Explicit numeric breakpoints can be read even when they cannot be written.
    larger.x.storage = Storage::Fixed(vec![1280., 1920., 2560.]);
    let fixed = Document::new(source.clone(), larger.clone()).unwrap();
    assert!(dest.propose(&fixed, ImportMode::Resample).is_ok());
    larger.x = Field::index("Index");
    smaller.x = Field::index("Index");
    let indexed = Document::new(source, larger).unwrap();
    let dest = Document::new(cal1::image(false), smaller).unwrap();
    assert!(dest.propose(&indexed, ImportMode::Resample).is_err());
}

#[test]
fn donor_units_match_compare_without_converting_scales_or_si_prefixes() {
    let mut table = cal1::ignition();
    table.values.unit = "kg/hr [Limit = 4096]".into();
    let mut other = table.clone();
    other.values.unit = " kg/h ".into();
    other.x.unit = "RPM".into();
    table.check_donor(&other, [None; 2]).unwrap();
    for (left, right) in [("kg/hr", "g/s"), ("mA", "MA"), ("Load [V]", "Load [kg/hr]")] {
        table.values.unit = left.into();
        other.values.unit = right.into();
        assert!(table.check_donor(&other, [None; 2]).is_err());
    }
    other.values.unit = table.values.unit.clone();
    other.x.unit = "Hz".into();
    assert!(table.check_donor(&other, [None; 2]).is_err());
}

#[test]
fn donor_limits_only_values_in_selected_cells_and_reviews_unchanged_limits() {
    use suite_engine::operations::ImportMode;
    let mut original = cal1::image(false);
    original[0x140] = 255;
    let mut dest = cal1::open(original.clone()).unwrap();
    let mut table = cal1::ignition();
    table.values.step = -1.5;
    table.values.bias = 300.;
    let mut bytes = cal1::image(false);
    bytes[0x140..0x144].copy_from_slice(&[0, 1, 200, 255]);
    let donor = Document::new(bytes.clone(), table.clone()).unwrap();
    for mode in [ImportMode::Exact, ImportMode::Axes, ImportMode::Resample] {
        let plan = dest.propose(&donor, mode).unwrap();
        let limited = plan
            .limited
            .iter()
            .map(|c| (c.index, c.requested, c.stored))
            .collect::<Vec<_>>();
        assert_eq!(
            limited,
            [(0, 300., 167.25), (1, 298.5, 167.25), (3, -82.5, -24.)]
        );
        assert_eq!(plan.rounded, 0);
        assert_eq!(plan.changes.len(), 3);
        assert_eq!(dest.bytes(), original);
        dest.import(&plan).unwrap();
        assert_eq!(&dest.bytes()[0x140..0x144], &[255, 255, 32, 0]);
        assert_eq!(dest.undo_depth(), 1);
        dest.undo().unwrap();
        assert_eq!(dest.bytes(), original);
    }
    let area = Selection::new(0, 0, 0, 0);
    let limited = dest
        .propose_region(&donor, 0, ImportMode::Exact, [None; 2], Some(&area))
        .unwrap();
    assert!(limited.changes.is_empty());
    assert_eq!(limited.limited.len(), 1);
    table.x.step = 256.;
    let bad_axis = Document::new(bytes, table).unwrap();
    assert!(dest.propose(&bad_axis, ImportMode::Axes).is_err());
    assert!(dest.propose(&bad_axis, ImportMode::Exact).is_err());
    assert!(!dest.dirty());
}

#[test]
fn donor_can_preview_an_inactive_named_map_without_selecting_it() {
    use suite_engine::{Field, operations::ImportMode};
    let mut dest = cal1::open(cal1::image(false)).unwrap();
    let mut alternate = cal1::ignition();
    alternate.values.name = "Cold ignition".into();
    alternate.x.name = format!(" {} ", alternate.x.name.to_uppercase());
    let source =
        Document::with_tables(cal1::image(true), vec![cal1::feature(), alternate.clone()]).unwrap();
    assert!(
        dest.propose_from(&source, 0, ImportMode::Axes, [None; 2])
            .is_err()
    );
    let plan = dest
        .propose_from(&source, 1, ImportMode::Axes, [None; 2])
        .unwrap();
    assert_eq!(source.active(), 0);
    assert!(!source.dirty() && !dest.dirty());
    assert_eq!(plan.changes.len(), 1);
    assert_eq!(plan.changes[0].real, 50.25);
    dest.import(&plan).unwrap();
    assert_eq!(dest.bytes(), source.bytes());
    dest.undo().unwrap();
    assert!(!dest.dirty());
    alternate.x.name = "Unrelated".into();
    assert!(dest.table().check_donor(&alternate, [None; 2]).is_err());
    dest.table()
        .check_donor(&alternate, [Some(("RPM", "rpm")), None])
        .unwrap();
    alternate.x = Field::index("");
    assert!(dest.table().check_donor(&alternate, [None; 2]).is_err());
    let mut indexed = cal1::ignition();
    indexed.x = Field::index("");
    assert!(indexed.check_donor(&alternate, [None; 2]).is_err());
    alternate.values.name = indexed.values.name.to_lowercase();
    indexed.check_donor(&alternate, [None; 2]).unwrap();
    alternate.values.unit = "Other unit".into();
    assert!(indexed.check_donor(&alternate, [None; 2]).is_err());
}

#[test]
fn sparse_selection_validates_all_positions_before_group_edit() {
    let mut doc = cal1::open(cal1::image(false)).unwrap();
    let mut area = Selection::new(0, 0, 1, 1);
    area.cells = Some([0, 4].into_iter().collect());
    assert!(
        doc.transform(area.clone(), Operation::Add, 1., true)
            .is_err()
    );
    area.cells = Some([0, 3].into_iter().collect());
    assert!(
        doc.transform(area.clone(), Operation::Interpolate, 0., false)
            .is_err()
    );
    assert!(!doc.dirty());
    doc.transform(area, Operation::Add, 1., true).unwrap();
    assert_eq!(&doc.bytes()[0x140..0x144], &[11, 20, 30, 41]);
    doc.undo().unwrap();
    assert_eq!(doc.bytes(), cal1::image(false));
}
