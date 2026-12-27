use suite_engine::{
    Document, Field, Kind, Storage, Table, Target,
    analysis::{
        Grid, MafRequest, Request, ResultAction, adjust_source, apply, preview, scale_maf,
        source_operation, transform,
    },
    operations::Operation,
};

fn request(op: &str) -> Request {
    Request {
        operation: op.into(),
        ..Default::default()
    }
}
fn close(left: f64, right: f64) {
    assert!((left - right).abs() < 1e-9, "{left} vs {right}")
}

fn sample() -> Grid {
    Grid {
        x: vec![0., 1., 3., 6., 8.],
        y: vec![1., 2., 5., 9.],
        values: vec![
            7., 8., 3., 5., 9., 9., 8., 5., 6., 4., 9., 6., 50., 5., 2., 6., 5., 4., 5., 6.,
        ],
    }
}

// Irregular spacing and a central spike. Expected values from the frozen SciPy reference.
#[test]
fn weighted_plane_detection_and_sparse_repair() {
    let grid = sample();
    let detection = transform(&grid, &request("detect")).unwrap();
    assert_eq!(detection.marked, [7, 11, 12, 13]);
    assert_eq!(detection.values, grid.values);
    let smoothed = transform(&grid, &request("smooth")).unwrap();
    close(smoothed.values[1], 6.68561872909699);
    close(smoothed.values[12], 14.552717048800828);
    let mut r = request("repair");
    assert!(transform(&grid, &r).is_err());
    r.selected = vec![7, 8, 12, 13];
    let out = transform(&grid, &r).unwrap();
    for (&i, expected) in r.selected.iter().zip([
        4.501789161448279,
        4.509251848015443,
        4.80333349027732,
        3.6540797589340364,
    ]) {
        close(out.values[i], expected);
    }
    r.selected = (0..20).collect();
    assert!(transform(&grid, &r).is_err());
}

#[test]
fn shape_preserving_resample_and_boundary_policies() {
    let mut r = Request {
        method: "pchip".into(),
        x: vec![-1., 2., 4., 5., 9.],
        y: vec![0., 3., 6., 10.],
        ..request("resample")
    };
    for (boundary, corner) in [
        ("linear", 2.),
        ("hold", 7.),
        ("trend", 7.312916887996666),
        ("global_trend", 7.439937196688551),
    ] {
        r.boundary = boundary.into();
        let out = transform(&sample(), &r).unwrap();
        assert_eq!(out.marked.len(), 14);
        close(out.values[0], corner);
        close(out.values[7], 15.317034995363674);
        close(out.values[13], 17.152589627805142);
    }
    r.boundary = "disallow".into();
    assert!(transform(&sample(), &r).is_err());
}

#[test]
fn descending_padded_curve_repairs_all_repeated_points() {
    let mut g = Grid {
        x: vec![4., 3., 3., 2., 1.],
        y: vec![],
        values: vec![8., 40., 40., 4., 2.],
    };
    let r = Request {
        selected: vec![0, 2],
        ..request("repair")
    };
    assert_eq!(transform(&g, &r).unwrap().values, [8., 6., 6., 4., 2.]);
    g.values[1] = 5.;
    assert!(transform(&g, &r).is_err());
    g.x[1] = 2.;
    assert!(transform(&g, &r).is_err());
}

fn field(name: &str, storage: Storage) -> Field {
    Field {
        name: name.into(),
        address: 0,
        storage,
        unit: String::new(),
        step: 1.,
        bias: 0.,
        decimals: 0,
    }
}
fn curve() -> Table {
    Table {
        rows: 4,
        cols: 1,
        kind: Kind::Curve,
        values: field("data", Storage::U8),
        x: Field::index("X"),
        y: Field {
            address: 4,
            ..field("axis", Storage::U8)
        },
        locked: false,
    }
}

#[test]
fn studio_padding_edits_and_full_grid_expansion_stay_local_until_apply() {
    let mut table = curve();
    table.rows = 5;
    table.y.address = 5;
    let before = vec![10, 20, 30, 30, 30, 0, 10, 20, 20, 20];
    let mut doc = Document::new(before.clone(), table).unwrap();
    let area = preview(&doc, &request("padding")).unwrap();
    assert_eq!(area.marked, [0, 1, 2]);
    let mut edit = Request {
        source: vec![10., 20., 30., 30., 35.],
        selected: vec![4],
        ..request("edit")
    };
    assert_eq!(
        preview(&doc, &edit).unwrap().values,
        [10., 20., 35., 35., 35.]
    );
    edit.selected.push(3);
    assert!(preview(&doc, &edit).is_err());
    edit.selected = (0..5).collect();
    assert_eq!(preview(&doc, &edit).unwrap().values, area.source);
    let expand = Request {
        selected: area.marked,
        ..request("expand")
    };
    let mut review = preview(&doc, &expand).unwrap();
    assert_eq!(review.x, [0., 5., 10., 15., 20.]);
    assert_eq!(review.values, [10., 15., 20., 25., 30.]);
    assert!(review.marked.is_empty());
    assert_eq!(doc.bytes(), before);
    review
        .revise(
            &doc,
            ResultAction::Edit {
                changes: vec![(4, 55.)],
            },
        )
        .unwrap();
    assert_eq!(review.values, [10., 15., 20., 25., 55.]);
    review.revise(&doc, ResultAction::Undo).unwrap();
    apply(&mut doc, &review).unwrap();
    assert_eq!(doc.bytes(), [10, 15, 20, 25, 30, 0, 5, 10, 15, 20]);
    doc.undo().unwrap();
    assert_eq!(doc.bytes(), before);
}

#[test]
fn studio_adjust_sparse_values_rounds_and_steps_with_negative_scale() {
    use Operation::*;
    let mut table = curve();
    table.values.step = -2.;
    table.values.bias = 100.;
    let doc = Document::new(vec![0, 5, 8, 255, 0, 1, 2, 3], table).unwrap();
    let source = [100., 90., 84., -410.];
    let adjust =
        |selected, op, amount| adjust_source(&doc, &source, selected, op, amount).map(|r| r.values);
    assert!(
        !adjust_source(&doc, &source, &[0], Increment, 1.)
            .unwrap()
            .edited
    );
    assert!(!adjust_source(&doc, &source, &[1], Add, 0.).unwrap().edited);
    let tiny = adjust_source(&doc, &source, &[1], Add, 0.000001).unwrap();
    assert!(tiny.edited);
    assert_eq!(tiny.values, source);
    assert_eq!(
        adjust(&[3, 1, 0], Increment, 0.1).unwrap(),
        [100., 92., 84., -408.]
    );
    assert_eq!(
        adjust(&[0, 1, 3], Increment, -6.).unwrap(),
        [94., 84., 84., -410.]
    );
    assert_eq!(adjust(&[0], Increment, 1.).unwrap(), source);
    for (op, amount, expected) in [
        (Set, 89., 88.),
        (Add, 1., 92.),
        (Subtract, 3., 88.),
        (Multiply, 0.5, 44.),
        (Divide, 3., 30.),
        (Percent, -20., 72.),
    ] {
        assert_eq!(
            adjust(&[1], op, amount).unwrap(),
            [100., expected, 84., -410.]
        );
    }
    let limited = adjust_source(&doc, &source, &[1, 0], Add, 2.).unwrap();
    assert_eq!(limited.values, [100., 92., 84., -410.]);
    assert_eq!(limited.limited[0].requested, 102.);
    assert_eq!(limited.limited[0].stored, 100.);
    assert!(adjust(&[0], Divide, 0.).is_err());
    assert!(adjust(&[1], Set, f64::NAN).is_err());
    assert!(adjust(&[], Add, 1.).is_err());
    assert!(adjust(&[4], Add, 1.).is_err());
    assert!(!doc.dirty());
}

#[test]
fn studio_adjust_interpolates_contiguous_physical_points_and_mirrors_padding() {
    let table = Table {
        rows: 3,
        cols: 4,
        kind: Kind::Map,
        locked: false,
        values: field("data", Storage::U8),
        x: field("X", Storage::Fixed(vec![9., 7., 7., 1.])),
        y: field("Y", Storage::Fixed(vec![0., 1., 4.])),
    };
    let doc = Document::new(vec![0; 12], table).unwrap();
    let source = [10., 1., 1., 18., 55., 2., 2., 60., 30., 3., 3., 54.];
    let interpolate = |selected: &[usize]| {
        adjust_source(&doc, &source, selected, Operation::Interpolate, 0.).map(|r| r.values)
    };
    assert_eq!(
        interpolate(&(0..12).rev().collect::<Vec<_>>()).unwrap(),
        [10., 12., 12., 18., 15., 18., 18., 27., 30., 36., 36., 54.]
    );
    assert_eq!(
        &interpolate(&[0, 1, 2, 3]).unwrap()[..4],
        &[10., 12., 12., 18.]
    );
    assert_eq!(interpolate(&[0, 4, 8]).unwrap()[4], 15.);
    assert_eq!(
        adjust_source(&doc, &source, &[5], Operation::Add, 8.)
            .unwrap()
            .values[6],
        10.
    );
    for selected in [vec![1], vec![1, 2], vec![0, 1, 3], vec![0, 1, 4]] {
        assert!(interpolate(&selected).is_err());
    }
    assert!(!doc.dirty());
}

#[test]
fn studio_adjust_result_uses_current_endpoints_and_generated_axes() {
    let bytes = vec![10, 20, 30, 30, 0, 10, 20, 20];
    let mut doc = Document::new(bytes.clone(), curve()).unwrap();
    let mut p = preview(
        &doc,
        &Request {
            x: vec![0., 5., 15., 25.],
            quantize_axes: true,
            boundary: "linear".into(),
            ..request("resample")
        },
    )
    .unwrap();
    let adjust = |selected, operation, amount| ResultAction::Adjust {
        selected,
        operation,
        amount,
    };
    p.revise(&doc, adjust(vec![3], Operation::Set, 60.))
        .unwrap();
    p.revise(&doc, adjust(vec![0, 1, 2, 3], Operation::Interpolate, 0.))
        .unwrap();
    assert_eq!(p.values, [10., 20., 40., 60.]);
    assert_eq!(p.marked, [3]);
    p.revise(&doc, adjust(vec![1, 2], Operation::Multiply, 9.))
        .unwrap();
    assert_eq!(p.values, [10., 180., 255., 60.]);
    assert_eq!(p.limited[0].index, 2);
    p.revise(&doc, ResultAction::Undo).unwrap();
    assert!(p.limited.is_empty());
    p.revise(&doc, ResultAction::Undo).unwrap();
    assert_eq!(p.values, [10., 15., 25., 60.]);
    p.revise(&doc, adjust(vec![0], Operation::Add, 0.1))
        .unwrap();
    assert!(p.can_redo());
    p.revise(&doc, ResultAction::Redo).unwrap();
    assert_eq!(doc.bytes(), bytes);
    apply(&mut doc, &p).unwrap();
    assert_eq!(doc.bytes(), [10, 20, 40, 60, 0, 5, 15, 25]);
    doc.undo().unwrap();
    assert_eq!(doc.bytes(), bytes);
}

#[test]
fn studio_strength_blends_before_quantization_and_counts_representable_changes() {
    let bytes = vec![10, 90, 30, 40, 0, 1, 2, 3];
    let doc = Document::new(bytes.clone(), curve()).unwrap();
    let values = vec![10., 90., 30., 40.];
    let at = |strength| {
        suite_engine::analysis::source_review(&doc, values.clone(), "smooth", vec![], strength)
            .unwrap()
            .values
    };
    assert_eq!(at(0), values);
    let full = source_operation(&doc, values.clone(), "smooth", vec![]).unwrap();
    assert_eq!(at(100), full.values);
    let half = at(50);
    assert!(half[1] < 90. && half[1] > full.values[1]);
    let mut req = request("edit");
    req.source = vec![10.4, 90.0, 31.3, 40.];
    let p = preview(&doc, &req).unwrap();
    assert_eq!((p.changed, p.axes_changed, p.rounded), (1, 0, 2));
    assert_eq!(doc.bytes(), bytes);
}

#[test]
fn studio_source_operations_use_edited_values_and_the_stored_curve_axis() {
    let bytes = vec![8, 6, 6, 2, 9, 7, 7, 1];
    let source = vec![10., 40., 40., 3.];
    let mut horizontal = curve();
    horizontal.rows = 1;
    horizontal.cols = 4;
    std::mem::swap(&mut horizontal.x, &mut horizontal.y);
    for table in [curve(), horizontal] {
        let doc = Document::new(bytes.clone(), table).unwrap();
        let review = |op, selected| source_operation(&doc, source.clone(), op, selected);
        let found = review("detect", vec![]).unwrap();
        assert!(found.values.is_empty());
        assert_eq!(found.marked, [1, 2]);
        let fixed = review("repair", vec![2]).unwrap();
        // X=7 is 1/4 of the distance from 9 to 1. Both copies round 8.25 to 8.
        assert_eq!(fixed.values, [10., 8., 8., 3.]);
        assert_eq!(fixed.marked, [1, 2]);
        assert_eq!(doc.bytes(), bytes);
        assert!(!doc.can_undo());
    }
}

#[test]
fn studio_source_operations_detect_on_locked_tables_and_reject_invalid_proposals() {
    let bytes = vec![10, 90, 30, 40, 0, 1, 2, 3];
    let source = vec![10., 90., 30., 40.];
    let mut locked = curve();
    locked.locked = true;
    let doc = Document::new(bytes.clone(), locked.clone()).unwrap();
    let found = source_operation(&doc, source.clone(), "detect", vec![]).unwrap();
    assert_eq!(found.marked, [1, 2]);
    for op in ["repair", "smooth"] {
        assert!(source_operation(&doc, source.clone(), op, vec![1]).is_err());
    }
    let alias = Document::with_tables(bytes.clone(), vec![curve(), locked]).unwrap();
    assert!(source_operation(&alias, source.clone(), "repair", vec![1]).is_err());
    let doc = Document::new(bytes, curve()).unwrap();
    for invalid in [vec![], vec![0.; 3], vec![f64::NAN; 4]] {
        assert!(source_operation(&doc, invalid, "detect", vec![]).is_err());
    }
    // Extrapolating from 10 and 90 would produce -70 in unsigned storage.
    let steep = vec![0., 10., 90., 40.];
    let limited = source_operation(&doc, steep, "repair", vec![0]).unwrap();
    assert_eq!(limited.limited[0].requested, -70.);
    assert_eq!(limited.values[0], 0.);
    assert!(source_operation(&doc, source.clone(), "repair", vec![4]).is_err());
    assert!(source_operation(&doc, source, "edit", vec![1]).is_err());
    assert!(!doc.dirty());
}

#[test]
fn studio_result_operations_review_edited_values_without_replacing_history() {
    let grid = sample();
    let mut bytes: Vec<u8> = grid.values.iter().map(|&v| v as u8).collect();
    bytes[12] = 5;
    let table = Table {
        rows: 4,
        cols: 5,
        kind: Kind::Map,
        values: field("data", Storage::U8),
        x: field("X", Storage::Fixed(grid.x)),
        y: field("Y", Storage::Fixed(grid.y)),
        locked: false,
    };
    let doc = Document::new(bytes, table).unwrap();
    let mut p = preview(&doc, &request("edit")).unwrap();
    p.revise(
        &doc,
        ResultAction::Edit {
            changes: vec![(12, 50.)],
        },
    )
    .unwrap();

    let detection = p.result_operation(&doc, "detect", vec![]).unwrap();
    assert_eq!(detection.marked, [7, 11, 12, 13]);
    assert!(detection.values.is_empty());
    let proposed = p
        .result_operation(&doc, "repair", vec![7, 8, 12, 13])
        .unwrap();
    assert_eq!(proposed.marked, [7, 8, 12, 13]);
    // The same irregular map and frozen reference as weighted_plane_detection_and_sparse_repair.
    assert_eq!([7, 8, 12, 13].map(|i| proposed.values[i]), [5., 5., 5., 4.]);
    let smooth = p.result_operation(&doc, "smooth", vec![]).unwrap();
    assert_eq!([smooth.values[1], smooth.values[12]], [7., 15.]);
    assert!(smooth.marked.is_empty());
    let source = source_operation(&doc, grid.values.clone(), "smooth", vec![]).unwrap();
    assert_eq!(source.values, smooth.values);
    for selected in [vec![], vec![20], (0..20).collect()] {
        assert!(p.result_operation(&doc, "repair", selected).is_err());
    }
    assert!(p.result_operation(&doc, "edit", vec![]).is_err());
    // Viewed and cancelled proposals leave only the original local edit.
    assert_eq!(p.values, grid.values);
    assert_eq!(p.changed, 1);
    p.revise(&doc, ResultAction::Undo).unwrap();
    assert_eq!(p.values[12], 5.);
    assert!(!p.can_undo() && p.can_redo() && !doc.dirty());
}

#[test]
fn studio_result_uses_stored_result_axes_and_preserves_one_apply() {
    let before = vec![10, 20, 30, 30, 0, 10, 20, 20];
    let mut doc = Document::new(before.clone(), curve()).unwrap();
    let mut p = preview(
        &doc,
        &Request {
            x: vec![0., 5., 15., 21.],
            quantize_axes: true,
            boundary: "linear".into(),
            ..request("resample")
        },
    )
    .unwrap();
    assert_eq!(p.marked, [3]);
    let edit = ResultAction::Edit {
        changes: vec![(1, 20.), (3, 42.5)],
    };
    p.revise(&doc, edit).unwrap();
    assert_eq!(p.values, [10., 20., 25., 42.]);
    assert_eq!(p.changed, 5);
    assert_eq!(p.source, [10., 20., 30., 30.]);
    assert_eq!(p.x, [0., 5., 15., 21.]);
    assert_eq!(p.marked, [3]);
    assert_eq!(doc.bytes(), before);
    let repair = p.result_operation(&doc, "repair", vec![2]).unwrap();
    // At X=15 the edited points at 5 and 21 interpolate to 33.75.
    assert_eq!(repair.values, [10., 20., 34., 42.]);
    p.revise(
        &doc,
        ResultAction::Edit {
            changes: vec![(2, repair.values[2])],
        },
    )
    .unwrap();
    assert_eq!(p.marked, [3]);
    assert_eq!(p.values, repair.values);
    p.revise(&doc, ResultAction::Undo).unwrap();
    assert_eq!(p.values, [10., 20., 25., 42.]);
    p.revise(&doc, ResultAction::Undo).unwrap();
    assert_eq!(p.values, [10., 15., 25., 31.]);
    p.revise(&doc, ResultAction::Redo).unwrap();
    apply(&mut doc, &p).unwrap();
    assert_eq!(doc.bytes(), [10, 20, 25, 42, 0, 5, 15, 21]);
    assert!(p.result_operation(&doc, "detect", vec![]).is_err());
    assert!(p.revise(&doc, ResultAction::Undo).is_err());
    doc.undo().unwrap();
    assert_eq!(doc.bytes(), before);
}

#[test]
fn studio_result_quantizes_before_mirroring_and_keeps_valid_history() {
    let doc = Document::new(vec![10, 20, 30, 30, 0, 10, 20, 20], curve()).unwrap();
    let mut p = preview(&doc, &request("edit")).unwrap();
    let edit = |changes| ResultAction::Edit { changes };
    p.revise(&doc, edit(vec![(0, 1.), (1, 300.)])).unwrap();
    assert_eq!(p.values, [1., 255., 30., 30.]);
    assert_eq!(p.limited[0].requested, 300.);
    p.revise(&doc, ResultAction::Undo).unwrap();
    assert!(p.limited.is_empty());
    p.revise(&doc, ResultAction::Redo).unwrap();
    assert_eq!(p.limited[0].stored, 255.);
    p.revise(&doc, ResultAction::Undo).unwrap();
    p.revise(&doc, edit(vec![(2, 32.2), (3, 31.9)])).unwrap();
    assert_eq!(p.values, [10., 20., 32., 32.]);
    assert_eq!(p.changed, 2);
    p.revise(&doc, ResultAction::Undo).unwrap();
    for changes in [vec![(2, 32.), (3, 31.)], vec![(4, 2.)], vec![(0, f64::NAN)]] {
        assert!(p.revise(&doc, edit(changes)).is_err());
    }
    p.revise(&doc, edit(vec![(0, 10.5)])).unwrap();
    assert_eq!(p.changed, 0);
    assert!(!p.can_undo() && p.can_redo());
    p.revise(&doc, ResultAction::Redo).unwrap();
    p.revise(&doc, edit(vec![(2, 32.), (3, 34.)])).unwrap();
    assert_eq!(p.values, [10., 20., 34., 34.]);
    p.revise(&doc, ResultAction::Undo).unwrap();
    p.revise(&doc, edit(vec![(3, 36.), (2, 35.), (1, 20.), (0, 10.)]))
        .unwrap();
    assert_eq!(p.values, [10., 20., 35., 35.]);
    assert!(!p.can_redo());
    assert!(!doc.dirty());
}

#[test]
fn studio_result_history_holds_one_hundred_states() {
    let doc = Document::new(vec![0, 1, 2, 3, 0, 1, 2, 3], curve()).unwrap();
    let mut p = preview(&doc, &request("smooth")).unwrap();
    for i in 1..=102 {
        p.revise(
            &doc,
            ResultAction::Edit {
                changes: vec![(0, i as f64)],
            },
        )
        .unwrap();
    }
    for _ in 0..99 {
        p.revise(&doc, ResultAction::Undo).unwrap();
    }
    assert_eq!(p.values[0], 3.);
    assert!(!p.can_undo() && p.can_redo());
    assert!(p.revise(&doc, ResultAction::Undo).is_err());
    for op in ["detect", "padding", "snapshot"] {
        let mut p = preview(&doc, &request(op)).unwrap();
        assert!(p.result_operation(&doc, "smooth", vec![]).is_err());
        assert!(
            p.revise(
                &doc,
                ResultAction::Edit {
                    changes: vec![(0, 1.)]
                }
            )
            .is_err()
        );
    }
}

#[test]
fn studio_regions_resample_against_stored_breakpoints_and_reject_holes() {
    let table = Table {
        rows: 4,
        cols: 4,
        kind: Kind::Map,
        values: field("data", Storage::U8),
        x: Field {
            address: 16,
            step: 0.51,
            bias: 0.01984,
            ..field("x", Storage::U16Le)
        },
        y: Field {
            address: 24,
            ..field("y", Storage::U16Le)
        },
        locked: false,
    };
    let mut bytes = vec![
        10, 20, 20, 20, 30, 40, 40, 40, 30, 40, 40, 40, 30, 40, 40, 40,
    ];
    for raw in [49u16, 1362, 1362, 1362, 450, 6437, 6437, 6437] {
        bytes.extend(raw.to_le_bytes());
    }
    let doc = Document::new(bytes, table).unwrap();
    let area = preview(&doc, &request("padding")).unwrap();
    assert_eq!(area.marked, [0, 1, 4, 5]);
    let mut expand = Request {
        selected: area.marked,
        ..request("expand")
    };
    let p = preview(&doc, &expand).unwrap();
    assert_eq!(
        p.values,
        [
            10., 13., 17., 20., 17., 20., 23., 27., 23., 27., 30., 33., 30., 33., 37., 40.
        ]
    );
    assert_eq!(p.y, [450., 2446., 4441., 6437.]);
    assert!(p.marked.is_empty());
    for (actual, expected) in
        p.x.into_iter()
            .zip([25.00984, 248.38984, 471.25984, 694.63984])
    {
        close(actual, expected);
    }
    expand.selected.pop();
    assert!(preview(&doc, &expand).is_err());
    let doc = Document::new(vec![0, 100, 200, 250, 0, 10, 20, 30], curve()).unwrap();
    let mut req = Request {
        x: vec![0., 5.2, 15., 30.],
        ..request("resample")
    };
    assert_eq!(preview(&doc, &req).unwrap().values[1], 52.);
    req.quantize_axes = true;
    let p = preview(&doc, &req).unwrap();
    assert_eq!(p.x[1], 5.);
    assert_eq!(p.values[1], 50.);
    // A selection left over from another operation never shortens the destination.
    let raw = Request {
        selected: vec![1, 2],
        ..request("resample")
    };
    assert_eq!(preview(&doc, &raw).unwrap().values.len(), 4);
    let full = Request {
        selected: vec![1, 2],
        y: vec![1.],
        ..request("expand")
    };
    assert_eq!(preview(&doc, &full).unwrap().values.len(), 4);
}

#[test]
fn studio_save_accepts_checksum_bytes_outside_the_reviewed_table_only() {
    let image = vec![0, 10, 20, 30, 0, 10, 20, 30, 0];
    let doc = Document::new(image.clone(), curve()).unwrap();
    let mut result = preview(&doc, &request("edit")).unwrap();
    for index in [0, 4, 8] {
        let mut bytes = image.clone();
        bytes[index] = 1;
        let mut saved = Document::new(bytes, curve()).unwrap();
        assert_eq!(result.refresh_after_save(&saved), index == 8);
        assert_eq!(apply(&mut saved, &result).is_ok(), index == 8);
    }
    assert!(
        !preview(&doc, &request("detect"))
            .unwrap()
            .refresh_after_save(&doc)
    );
}

#[test]
fn unchanged_studio_apply_requires_a_current_editable_result() {
    let mut doc = Document::new(vec![0, 10, 20, 30, 0, 10, 20, 30], curve()).unwrap();
    let p = preview(&doc, &request("edit")).unwrap();
    assert_eq!(p.changed, 0);
    apply(&mut doc, &p).unwrap();
    for op in ["snapshot", "detect", "padding"] {
        let query = preview(&doc, &request(op)).unwrap();
        assert!(apply(&mut doc, &query).is_err());
    }
    assert!(!doc.dirty() && !doc.can_undo());
    doc.edit(Target::Cell(0, 0), "1").unwrap();
    assert!(apply(&mut doc, &p).is_err());
    assert_eq!(doc.bytes()[0], 1);
}

#[test]
fn proposal_limits_values_but_keeps_axes_strict_atomic_and_stale_safe() {
    let mut doc = Document::new(vec![0, 10, 20, 30, 0, 10, 20, 30], curve()).unwrap();
    let before = doc.bytes().to_vec();
    let mut r = Request {
        x: vec![0., 5., 15., 31.],
        boundary: "linear".into(),
        ..request("resample")
    };
    let p = preview(&doc, &r).unwrap();
    assert_eq!(p.values, [0., 5., 15., 31.]);
    let mut other = curve();
    other.values.step = 2.;
    let mut changed_scale = Document::new(before.clone(), other).unwrap();
    assert!(apply(&mut changed_scale, &p).is_err());
    assert_eq!(changed_scale.bytes(), before);
    assert_eq!(doc.bytes(), before);
    apply(&mut doc, &p).unwrap();
    assert_eq!(doc.bytes(), [0, 5, 15, 31, 0, 5, 15, 31]);
    assert!(apply(&mut doc, &p).is_err());
    doc.undo().unwrap();
    assert_eq!(doc.bytes(), before);
    r.x[1] = 0.4;
    assert!(preview(&doc, &r).is_err());
    r.x[1] = 5.;
    r.x[3] = 300.;
    assert!(preview(&doc, &r).is_err());
    assert_eq!(doc.bytes(), before);
    let r = Request {
        source: vec![1.5, 2.5, 255.49, 255.51],
        ..request("edit")
    };
    let limited = preview(&doc, &r).unwrap();
    assert_eq!(limited.values, [2., 2., 255., 255.]);
    assert_eq!(limited.rounded, 3);
    assert_eq!(limited.limited.len(), 1);
    assert_eq!(limited.limited[0].index, 3);
    let r = Request {
        source: vec![1.5, 2.5, 255.49, 255.0],
        ..request("edit")
    };
    assert_eq!(preview(&doc, &r).unwrap().values, [2., 2., 255., 255.]);
    doc.edit(Target::Y(2), "21").unwrap();
    assert!(apply(&mut doc, &p).is_err());
}

#[test]
fn xml_inverse_precision_is_applied_before_integer_ties_only_for_explicit_expressions() {
    let mut t = curve();
    t.values.step = 0.125;
    let r = Request {
        source: vec![
            1.50000001 / 8.,
            2.50000001 / 8.,
            3.49999999 / 8.,
            4.50001 / 8.,
        ],
        ..request("edit")
    };
    let image = vec![0, 1, 2, 3, 10, 20, 30, 40];
    let affine = Document::new(image.clone(), t.clone()).unwrap();
    assert_eq!(
        preview(&affine, &r).unwrap().values,
        [0.25, 0.375, 0.375, 0.625]
    );
    t.values.storage = Storage::XmlScaled {
        storage: Box::new(Storage::U8),
        inverse: true,
        negative_zero: false,
    };
    let xml = Document::new(image, t).unwrap();
    assert_eq!(preview(&xml, &r).unwrap().values, [0.25, 0.25, 0.5, 0.625]);
}

#[test]
fn scaled_curve_matches_polynomial_extension_and_electrical_model() {
    let mut r = MafRequest {
        source: (0..256).map(|i| f64::from(i * i) / 500.).collect(),
        source_diameter: 3.,
        target_diameter: 3.25,
        unit: "in".into(),
        pullup: 4700.,
        series: 400.,
        multiplier: 1.1,
        ..Default::default()
    };
    let v: Vec<_> = (0..256).map(|i| f64::from(i) / 51.).collect();
    let values = scale_maf(&r, &v).unwrap();
    close(values[5], 0.07357609075794064);
    close(values[80], 19.583590161280565);
    close(values[245], 183.9852870871237);
    close(values[255], 199.36528551957173);
    r.multiplier = -1.;
    assert!(scale_maf(&r, &v).unwrap_err().contains("multiplier"));
    r.multiplier = 0.;
    assert_eq!(scale_maf(&r, &v).unwrap(), vec![0.; 256]);
    r.multiplier = 1.1;
    r.series = 10000.;
    assert!(scale_maf(&r, &v).is_err());
    r.series = 0.;
    r.source_diameter = 0.;
    assert!(scale_maf(&r, &v).is_err());
}

#[test]
fn studio_expands_only_the_editable_axis() {
    for edit_x in [true, false] {
        let fixed = field("Fixed", Storage::Fixed(vec![1., 3., 7.]));
        let variable = Field {
            address: 9,
            ..field("Editable", Storage::U8)
        };
        let (x, y) = if edit_x {
            (variable, fixed)
        } else {
            (fixed, variable)
        };
        let table = Table {
            rows: 3,
            cols: 3,
            kind: Kind::Map,
            values: field("data", Storage::U8),
            x,
            y,
            locked: false,
        };
        let before = vec![10, 20, 30, 40, 50, 60, 70, 80, 90, 0, 5, 20];
        let mut doc = Document::new(before.clone(), table).unwrap();
        let p = preview(&doc, &request("expand")).unwrap();
        let (updated, unchanged) = if edit_x { (&p.x, &p.y) } else { (&p.y, &p.x) };
        assert_eq!(updated, &[0., 10., 20.]);
        assert_eq!(unchanged, &[1., 3., 7.]);
        assert_eq!(p.axes_changed, 1);
        apply(&mut doc, &p).unwrap();
        assert_eq!(&doc.bytes()[9..], &[0, 10, 20]);
        doc.undo().unwrap();
        assert_eq!(doc.bytes(), before);
    }
}

#[test]
fn maf_external_flow_uses_the_destination_unit_in_both_layouts() {
    for (rows, cols, kind) in [(16, 16, Kind::Map), (1, 256, Kind::Curve)] {
        for (unit, expected) in [("g/s", 10), ("kg/hr", 36), ("kg/h", 36), ("g/s [MAF]", 10)] {
            let table = Table {
                rows,
                cols,
                kind: kind.clone(),
                values: Field {
                    unit: unit.into(),
                    ..field("MAF", Storage::U8)
                },
                x: Field::index("X"),
                y: Field::index("Y"),
                locked: false,
            };
            let mut doc = Document::new(vec![4; 256], table).unwrap();
            let mut r = Request {
                maf: Some(MafRequest {
                    source_diameter: 3.,
                    target_diameter: 3.,
                    unit: "in".into(),
                    pullup: 4700.,
                    multiplier: 1.,
                    ..Default::default()
                }),
                ..request("maf")
            };
            assert_eq!(preview(&doc, &r).unwrap().values, vec![4.; 256]);
            r.maf.as_mut().unwrap().source = vec![36.; 256];
            r.maf.as_mut().unwrap().target_flow_unit = "kg/hr".into();
            let p = preview(&doc, &r).unwrap();
            assert_eq!(p.values[0], f64::from(expected));
            assert_eq!(p.source[0], f64::from(expected));
            apply(&mut doc, &p).unwrap();
            assert_eq!(doc.bytes(), vec![expected; 256]);
            doc.undo().unwrap();
            assert_eq!(doc.bytes(), vec![4; 256]);
        }
    }
}

#[test]
fn folded_alias_uses_voltage_grid_and_mode_switch() {
    let map = Table {
        rows: 16,
        cols: 16,
        kind: Kind::Map,
        values: field("MAF (2048 kg/hr Mode) (EDIT)", Storage::U8),
        x: Field::index("X"),
        y: Field::index("Y"),
        locked: false,
    };
    let alias = Table {
        rows: 1,
        cols: 256,
        x: field(
            "Volts",
            Storage::Fixed((0..256).map(|i| i as f64 / 51.).collect()),
        ),
        values: field("Alias", Storage::U8),
        ..curve()
    };
    let mode = Table {
        rows: 1,
        cols: 1,
        values: Field {
            address: 256,
            ..field("MAF Mode - 2048 kg/hr", Storage::U8)
        },
        kind: Kind::Switch(vec![(0, "Off".into()), (1, "On".into())]),
        ..curve()
    };
    let mut doc =
        Document::with_tables((0..=255).chain([0]).collect(), vec![map, alias, mode]).unwrap();
    let mut r = Request {
        maf: Some(MafRequest {
            source_diameter: 3.,
            target_diameter: 3.,
            unit: "in".into(),
            pullup: 4700.,
            multiplier: 1.,
            ..Default::default()
        }),
        ..request("maf")
    };
    let mode = suite_engine::analysis::maf_mode(&doc).unwrap();
    assert_eq!(mode.index, Some(2));
    assert!(mode.mismatch && mode.status.contains("Off"));
    let mut mismatch_request = r.clone();
    mismatch_request.maf.as_mut().unwrap().multiplier = 2.;
    let mismatch = preview(&doc, &mismatch_request).unwrap();
    assert!(mismatch.blocked.is_some());
    assert!(apply(&mut doc, &mismatch).is_err());
    assert!(!doc.dirty());
    doc.select(2).unwrap();
    doc.edit(Target::Cell(0, 0), "On").unwrap();
    doc.select(0).unwrap();
    let mode = suite_engine::analysis::maf_mode(&doc).unwrap();
    assert!(!mode.mismatch && mode.status.contains("On"));
    let mut p = preview(&doc, &r).unwrap();
    close(p.volts[255], 5.);
    assert_eq!(p.values, p.source);
    assert!(apply(&mut doc, &p).is_err());
    assert!(p.result_operation(&doc, "detect", vec![]).is_err());
    assert!(
        p.revise(
            &doc,
            ResultAction::Edit {
                changes: vec![(1, 5.)]
            }
        )
        .is_err()
    );
    r.maf.as_mut().unwrap().multiplier = 2.;
    let capped = preview(&doc, &r).unwrap();
    assert_eq!(capped.calculated[255], 510.);
    assert_eq!(capped.limited.len(), 128);
    assert_eq!(capped.limited[0].index, 128);
    assert_eq!(capped.limited.last().unwrap().requested, 510.);
    assert_eq!(capped.limited.last().unwrap().stored, 255.);
    apply(&mut doc, &capped).unwrap();
    assert_eq!(&doc.bytes()[126..130], &[252, 254, 255, 255]);
    doc.undo().unwrap();
    assert_eq!(&doc.bytes()[126..130], &[126, 127, 128, 129]);
    let input = r.maf.as_mut().unwrap();
    input.multiplier = 1.;
    input.source = vec![36.; 256];
    assert!(
        preview(&doc, &r)
            .unwrap_err()
            .contains("destination flow unit")
    );
    r.maf.as_mut().unwrap().target_flow_unit = "g/s".into();
    assert_eq!(preview(&doc, &r).unwrap().values, vec![10.; 256]);
}
