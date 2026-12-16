use suite_engine::logger::{Action, Interval, Recording, Replay};

#[test]
fn recorded_intervals_are_exact_outside_the_live_window() {
    let dir = tempfile::tempdir().unwrap();
    let mut replay = Replay::demo(dir.path().to_owned()).unwrap();
    let mut csv = String::from("Time (s),Speed [P9] (mph),State [S1] (On/Off)\n");
    for i in 0..10_000 {
        let speed = if i == 61 { 777. } else { i as f64 / 100. };
        csv.push_str(&format!(
            "{},{},{}\n",
            35. + i as f64 * 0.25,
            speed,
            if i == 60 { "" } else { "1" }
        ));
    }
    let opened = replay.update(Action::LoadCsv { csv }).unwrap();
    let mut interval = Interval {
        session: opened.session,
        first: 0,
        last: 9_999,
        units: vec![("P9".into(), "mph".into()), ("S1".into(), "On/Off".into())],
    };
    let rec = replay.interval(&interval).unwrap();
    let envelope = rec.overview();
    assert!(envelope.samples.len() < 4000);
    assert_eq!(envelope.samples.first().unwrap().sequence, 0);
    assert_eq!(envelope.samples.last().unwrap().sequence, 9999);
    assert!(envelope.samples.iter().any(|s| s.sequence == 61));
    assert_eq!(envelope.samples[0].timestamp_ms, 35000.);
    assert_eq!(rec.samples().len(), 10000);
    assert_eq!(rec.statistics()[1].count, 9999);
    assert_eq!(rec.statistics()[0].max, Some(777.));
    assert_eq!(rec.graph_csv().unwrap().lines().count(), 10001);
    for _ in 0..300 {
        replay.update(Action::Step).unwrap();
    }
    interval.first = 51;
    interval.last = 70;
    let early = replay.interval(&interval).unwrap();
    assert_eq!(early.samples().len(), 20);
    assert_eq!(early.samples()[0].timestamp_ms, 47750.);
    assert_eq!(early.samples()[10].values["P9"], 777.);
    assert_eq!(early.statistics()[1].count, 19);
    assert_eq!(replay.update(Action::Status).unwrap().samples.len(), 200);
    let cmp = Recording::from_csv(&early.graph_csv().unwrap()).unwrap();
    assert_eq!(cmp.samples().len(), 20);
    assert_eq!(cmp.samples()[0].timestamp_ms, 47750.);
    assert_eq!(cmp.samples().last().unwrap().timestamp_ms, 52500.);
    replay.save_graph_csv(&interval).unwrap();
    let view = replay.update(Action::Status).unwrap();
    let disk = std::fs::read_to_string(view.path.unwrap()).unwrap();
    assert_eq!(disk, early.graph_csv().unwrap());
    assert_eq!(cmp.samples()[10].values["P9"], 777.);
    assert!(!cmp.samples()[9].values.contains_key("S1"));
    assert_eq!(cmp.units[0], ("P9".into(), "mph".into()));
    interval.last = 10000;
    assert!(replay.interval(&interval).is_err());
    interval.last = 70;
    interval.units[0].1 = "km/h".into();
    assert!(replay.interval(&interval).is_err());
    interval.units[0].1 = "mph".into();
    replay.update(Action::Demo).unwrap();
    assert!(replay.interval(&interval).is_err());
}

#[test]
fn live_intervals_validate_retention_and_units() {
    let dir = tempfile::tempdir().unwrap();
    let mut replay = Replay::demo(dir.path().to_owned()).unwrap();
    for _ in 0..203 {
        replay.update(Action::Step).unwrap();
    }
    let view = replay.update(Action::Status).unwrap();
    let mut range = Interval {
        session: view.session,
        first: 3,
        last: 202,
        units: vec![("RPM".into(), "rpm".into())],
    };
    assert_eq!(replay.interval(&range).unwrap().samples().len(), 200);
    range.first = 2;
    assert!(replay.interval(&range).is_err());
}
