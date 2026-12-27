use suite_engine::{
    Document, Field, Kind, Storage, Table, Target,
    analysis::{
        apply,
        corrections::{Request, calculate, preview},
    },
    logger::Sample,
};
#[test]
fn maf_does_not_add_a_trim_channel_to_itself() {
    let mut request = Request::default();
    request.channels.insert("correction".into(), "E19".into());
    let samples = [sample(0, 1.5)];
    assert!(
        calculate(&samples, &request)
            .unwrap_err()
            .contains("different channels")
    );
    request.channels.insert("learning".into(), "E13".into());
    assert!(calculate(&samples, &request).is_ok());
}

fn sample(i: usize, v: f64) -> Sample {
    let width = (i + 1) as f64;
    let load = (width * 0.5 - 0.25) * 732. * 14.7 * 2. / 1000.;
    Sample {
        timestamp_ms: i as f64 * 20_000.,
        values: [
            ("P18", v),
            ("P58", 14.7),
            ("P8", 3000.),
            ("P12", 40.),
            ("P11", 30.),
            ("P2", 85.),
            ("E218", 1.),
            ("E23", 20.),
            ("E19", 3.),
            ("E13", 2.),
            ("E2", load),
            ("P21", width),
        ]
        .into_iter()
        .map(|(k, v)| (k.into(), v))
        .collect(),
    }
}
fn request(kind: &str) -> Request {
    serde_json::from_value(serde_json::json!({"kind":kind,"order":3})).unwrap()
}
fn samples() -> Vec<Sample> {
    [1.3, 1.5, 1.7, 1.9, 2.1, 2.3, 2.5, 1.4]
        .into_iter()
        .enumerate()
        .map(|(i, v)| sample(i, v))
        .collect()
}

#[test]
fn filters_opt_out_independently_and_cannot_bypass_core_inputs() {
    let mut s = samples();
    for row in &mut s {
        row.values.remove("P11");
        row.values.remove("P8");
        row.values.remove("E23");
    }
    let analyze = |kind: &str, skip: &[&str]| {
        let req: Request =
            serde_json::from_value(serde_json::json!({"kind":kind,"order":3,"skip_filters":skip}))
                .unwrap();
        calculate(&s, &req).unwrap()
    };
    let skipped = ["iat", "rpm", "throttle"];
    for kind in ["maf", "injector"] {
        assert_eq!(analyze(kind, &[]).accepted, 0);
        assert_eq!(analyze(kind, &skipped[..2]).accepted, 0);
        let result = analyze(kind, &skipped);
        assert_eq!(result.accepted, s.len());
        assert!(result.missing.is_empty());
        if kind == "maf" {
            let p = preview(&doc("MAF"), &result).unwrap();
            assert!(
                p.warnings
                    .iter()
                    .any(|w| w.contains("RPM") && w.contains("Intake"))
            );
        }
    }
    for key in [
        "closed_loop",
        "learning",
        "correction",
        "load",
        "pulse_width",
        "maf_voltage",
    ] {
        assert!(
            serde_json::from_value::<Request>(serde_json::json!({"skip_filters":[key]})).is_err()
        );
    }
    for sample in &mut s {
        sample.values.remove("E218");
    }
    let req: Request = serde_json::from_value(serde_json::json!({"skip_filters":skipped})).unwrap();
    assert_eq!(calculate(&s, &req).unwrap().accepted, 0);
}

#[test]
fn custom_correction_role_is_explicit_and_checks_destination() {
    let fit = |kind: &str, destination: &str| {
        let req: Request = serde_json::from_value(
            serde_json::json!({"kind":kind,"order":3,"destination":destination}),
        )
        .unwrap();
        calculate(&samples(), &req).unwrap()
    };
    let m = fit("maf", "maf");
    let i = fit("injector", "latency");
    let f = fit("injector", "flow");
    let mut table = doc("My curve").table().clone();
    let document = |table: &Table| Document::new(vec![100; 4], table.clone()).unwrap();
    let p = preview(&document(&table), &m).unwrap();
    assert_eq!(p.values, [100., 105., 105., 100.]);
    assert!(p.warnings.iter().any(|w| w.contains("Custom")));
    assert!(preview(&document(&table), &i).is_err());
    table.x.name = "Voltage".into();
    table.x.unit = "mV".into();
    assert!(preview(&document(&table), &m).is_err());
    table.x = Field::index("X");
    assert!(preview(&document(&table), &m).is_err());
    table.values.unit = "ms".into();
    table.values.step = 0.1;
    assert!(preview(&document(&table), &i).is_ok());
    assert!(preview(&document(&table), &m).is_err());
    assert!(preview(&document(&table), &f).is_err());
    table.values.unit = "cc/min".into();
    assert!(preview(&document(&table), &f).is_err());
    table.cols = 1;
    table.kind = Kind::Scalar;
    table.values.storage = Storage::U16Le;
    table.values.step = 1.;
    assert_eq!(preview(&document(&table), &f).unwrap().values, [30000.]);
    table.locked = true;
    assert!(preview(&document(&table), &f).is_err());
}

#[test]
fn display_units_do_not_change_correction_filters() {
    use suite_engine::analysis::corrections::calculate_with_units;
    let mut rows = samples();
    rows[0].values.insert("P2".into(), 60.);
    let mut request = request("maf");
    let original = calculate(&rows, &request).unwrap();
    for row in &mut rows {
        for key in ["P2", "P11"] {
            let v = row.values.get_mut(key).unwrap();
            *v = *v * 1.8 + 32.;
        }
        *row.values.get_mut("P12").unwrap() *= 3.6;
        let v = row.values.remove("P2").unwrap();
        row.values.insert("COOL".into(), v);
    }
    request.channels.insert("ect".into(), "COOL".into());
    let report = calculate_with_units(
        &rows,
        &request,
        [("P11", "°F"), ("COOL", "°F"), ("P12", "kg/hr")],
    )
    .unwrap();
    assert_eq!(report.points, original.points);
    assert_eq!(report.rejected["Temperature"], 1);
    assert_eq!(report.total, rows.len());
}
fn doc(name: &str) -> Document {
    let x = Field {
        storage: Storage::Fixed(vec![1.1, 1.7, 2.1, 2.7]),
        unit: "V".into(),
        ..Field::index("V")
    };
    let t = Table {
        rows: 1,
        cols: 4,
        kind: Kind::Curve,
        locked: false,
        x,
        y: Field::index("Y"),
        values: Field {
            storage: Storage::U8,
            unit: "kg/hr".into(),
            ..Field::index(name)
        },
    };
    Document::new(vec![100; 4], t).unwrap()
}

#[test]
fn gates_reject_out_of_band_and_preserve_rate_baselines() {
    let r = request("maf");
    for (id, value) in [
        ("P58", 12.),
        ("P8", 4800.),
        ("P12", 110.),
        ("P18", 3.),
        ("P2", 60.),
        ("P11", 110.),
        ("E218", 0.),
    ] {
        let mut s = sample(0, 1.8);
        s.values.insert(id.into(), value);
        assert!(calculate([&s], &r).unwrap().points.is_empty(), "{id}");
    }
    let mut s = vec![sample(0, 1.8); 5];
    for (i, p) in s.iter_mut().enumerate() {
        p.timestamp_ms = i as f64 * 100.;
    }
    s[1].values.insert("P18".into(), 1.85);
    s[2].values.remove("E13");
    s[3].values.insert("E23".into(), 40.);
    s[4].values.insert("E23".into(), 40.);
    assert_eq!(calculate(&s, &r).unwrap().points, [(1.8, 5.), (1.8, 5.)]);
    // Missing roles skip the point without changing either rate baseline.
    let mut gap = vec![sample(0, 1.8); 3];
    gap[1].timestamp_ms = 100.;
    gap[2].timestamp_ms = 200.;
    gap[1].values.remove("E13");
    gap[1].values.insert("P18".into(), 2.2);
    assert_eq!(calculate(&gap, &r).unwrap().points.len(), 2);
    let mut r = r;
    r.channels.insert("afr".into(), "other".into());
    let report = calculate(&gap, &r).unwrap();
    assert!(!report.missing.is_empty() && report.fit.is_empty());
}

#[test]
fn maf_sample_fit_and_banded_preview_use_ordinary_document_history() {
    let mut r = request("maf");
    let s = samples();
    let fit = calculate(&s, &r).unwrap();
    assert_eq!(fit.points.len(), 8);
    assert!(fit.fit.iter().all(|&(_, y)| y == 5.));
    assert_eq!(fit.fit.len(), 32);
    let mut d = doc("MAF Sensor Scaling");
    let p = preview(&d, &fit).unwrap();
    assert_eq!(p.values, [100., 105., 105., 100.]);
    assert_eq!(d.bytes(), [100; 4]);
    apply(&mut d, &p).unwrap();
    assert_eq!(d.bytes(), [100, 105, 105, 100]);
    assert!(apply(&mut d, &p).is_err());
    d.undo().unwrap();
    assert_eq!(d.bytes(), [100; 4]);
    assert!(preview(&doc("Other"), &fit).is_err());
    r.order = 10;
    let failed = calculate(&s, &r).unwrap();
    assert!(failed.problem.is_some() && failed.fit.is_empty());
    assert!(preview(&d, &failed).is_err());
    r.order = 2;
    assert!(calculate(&s, &r).is_err());
}

#[test]
fn maf_mode_tracks_the_active_definition_section_and_rejects_duplicates() {
    let fit = calculate(&samples(), &request("maf")).unwrap();
    let table = doc("MAF (2048 kg/hr Mode) (EDIT) [Partial BIN (24 KB)]")
        .table()
        .clone();
    let switch = |section: &str, address| Table {
        cols: 1,
        x: Field::index("X"),
        values: Field {
            storage: Storage::U8,
            address,
            ..Field::index(&format!("MAF Mode - 2048 kg/hr [{section}]"))
        },
        kind: Kind::Switch(vec![(0, "Disabled".into()), (1, "Enabled".into())]),
        ..table.clone()
    };
    let mut tables = vec![
        table.clone(),
        switch("Full BIN (256 KB)", 4),
        switch("Partial BIN (24 KB)", 5),
    ];
    let bytes = vec![100, 100, 100, 100, 1, 0];
    let mut d = Document::with_tables(bytes.clone(), tables.clone()).unwrap();
    let mode = suite_engine::analysis::maf_mode(&d).unwrap();
    assert_eq!(mode.index, Some(2));
    assert!(preview(&d, &fit).unwrap_err().contains("MAF mode mismatch"));
    d.select(2).unwrap();
    d.edit(Target::Cell(0, 0), "Enabled").unwrap();
    d.select(0).unwrap();
    assert!(preview(&d, &fit).is_ok());
    tables.push(switch("Partial BIN (24 KB)", 4));
    let ambiguous = Document::with_tables(bytes, tables).unwrap();
    assert!(
        preview(&ambiguous, &fit)
            .unwrap_err()
            .contains("Multiple MAF")
    );
}

#[test]
fn tightly_clustered_distinct_voltages_cannot_support_high_order_correction() {
    let inputs: Vec<_> = (0..9).map(|i| sample(i, 1.8 + 0.005 * i as f64)).collect();
    let mut r = request("maf");
    r.order = 6;
    let report = calculate(&inputs, &r).unwrap();
    assert!(report.problem.is_some() && report.fit.is_empty());
    r.order = 3;
    assert_eq!(calculate(&inputs, &r).unwrap().fit.len(), 32);
}

#[test]
fn variable_trim_curve_and_singular_samples() {
    let r = request("maf");
    let mut s = samples();
    for sample in &mut s {
        let x = sample.values["P18"];
        sample.values.insert("E19".into(), x * x * x - 3. * x + 2.);
    }
    let result = calculate(&s, &r).unwrap();
    assert_eq!(result.fit.len(), 32);
    for (x, y) in result.fit {
        assert!((y - (x * x * x - 3. * x + 4.)).abs() < 1e-10);
    }
    for sample in &mut s {
        sample.values.insert("P18".into(), 2.);
    }
    assert!(calculate(&s, &r).unwrap().problem.is_some());
}

#[test]
fn injector_regression_uses_optional_voltage_and_requires_positive_flow() {
    let mut s = samples();
    for sample in &mut s {
        sample.values.remove("P18");
    }
    let r = request("injector");
    let result = calculate(&s, &r).unwrap();
    assert_eq!(result.fit.len(), 2);
    assert!((result.flow_ccmin.unwrap() - 30000.).abs() < 1e-7);
    assert!((result.latency_ms.unwrap() - 0.5).abs() < 1e-9);
    let mut table = doc("Fuel Injector - Dead Time / Latency").table().clone();
    table.values.unit = "ms".into();
    table.values.step = 0.1;
    let mut d = Document::new(vec![100; 4], table).unwrap();
    let previewed = preview(&d, &result).unwrap();
    apply(&mut d, &previewed).unwrap();
    assert_eq!(d.read(Target::Cell(0, 0)).unwrap().raw, Some(105));
    for sample in &mut s {
        sample.values.insert("P21".into(), 1.);
    }
    let invalid = calculate(&s, &r).unwrap();
    assert!(invalid.flow_ccmin.is_none());
    assert!(preview(&d, &invalid).is_err());
}

#[test]
fn folded_alias_breakpoints_show_limited_cells_even_if_unchanged() {
    let mut map = doc("MAF · Folded").table().clone();
    map.rows = 16;
    map.cols = 16;
    map.kind = Kind::Map;
    map.x = Field::index("X");
    map.values.unit = "kg/hr [Limit = 4096]".into();
    let alias = Table {
        rows: 1,
        cols: 256,
        kind: Kind::Curve,
        x: Field {
            unit: "raw value".into(),
            storage: Storage::Fixed((0..256).map(|i| i as f64 / 51.).collect()),
            ..Field::index("Volts")
        },
        ..map.clone()
    };
    let report = calculate(&samples(), &request("maf")).unwrap();
    let d = Document::with_tables(vec![100; 256], vec![map.clone(), alias.clone()]).unwrap();
    let p = preview(&d, &report).unwrap();
    assert_eq!(p.values[61], 100.);
    assert_eq!(p.values[62], 105.);
    assert_eq!(p.values[132], 105.);
    assert_eq!(p.values[133], 100.);
    let d = Document::with_tables(vec![255; 256], vec![map.clone(), alias]).unwrap();
    let p = preview(&d, &report).unwrap();
    assert_eq!(p.changed, 0);
    assert_eq!(p.limited.len(), 71);
    assert_eq!(p.limited[0].index, 62);
    assert!((p.limited[0].requested - 267.75).abs() < 1e-8);
    assert_eq!(p.limited[0].stored, 255.);
    assert_eq!(d.bytes(), [255; 256]);
    assert!(preview(&Document::new(vec![100; 256], map).unwrap(), &report).is_err());
}

#[test]
fn only_reviewed_injector_flow_can_target_a_scalar() {
    let r = calculate(&samples(), &request("injector")).unwrap();
    let mut table = Table {
        rows: 1,
        cols: 1,
        kind: Kind::Scalar,
        locked: false,
        values: Field {
            unit: "cc/min".into(),
            storage: Storage::U16Le,
            ..Field::index("Injector Flow Scaling")
        },
        x: Field::index("X"),
        y: Field::index("Y"),
    };
    let mut d = Document::new(vec![0; 2], table.clone()).unwrap();
    let ordinary = suite_engine::analysis::Request {
        operation: "edit".into(),
        source: vec![500.],
        ..Default::default()
    };
    assert!(suite_engine::analysis::preview(&d, &ordinary).is_err());
    let p = preview(&d, &r).unwrap();
    assert_eq!(p.values, [30000.]);
    assert_eq!(d.bytes(), [0, 0]);
    apply(&mut d, &p).unwrap();
    assert_eq!(d.bytes(), 30000_u16.to_le_bytes());
    d.undo().unwrap();
    assert_eq!(d.bytes(), [0, 0]);
    table.locked = true;
    assert!(preview(&Document::new(vec![0; 2], table.clone()).unwrap(), &r).is_err());
    table.locked = false;
    table.values.storage = Storage::U8;
    let p = preview(&Document::new(vec![0], table).unwrap(), &r).unwrap();
    assert_eq!(p.values, [255.]);
    assert_eq!(p.limited.len(), 1);
    assert!((p.limited[0].requested - 30000.).abs() < 1e-7);
    assert_eq!(p.limited[0].stored, 255.);
}
