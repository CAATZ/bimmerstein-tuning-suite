use std::{
    thread,
    time::{Duration, Instant},
};
use suite_engine::logger::{Action, Replay, View};

const XML: &str = r#"<logger><protocol id="DS2">
<ecuparam id="P9" name="Vehicle Speed"><ecu id="DEMO001"><address>F000</address></ecu>
<conversions><conversion units="mph"/><conversion units="test" expr="x*2"/></conversions></ecuparam>
<ecuparam id="OLD"><ecu id="OTHER"><address>F004</address></ecu></ecuparam>
</protocol></logger>"#;

fn frame(data: &[u8]) -> String {
    module_frame(0x12, data)
}

fn module_frame(module: u8, data: &[u8]) -> String {
    let mut bytes = vec![module, data.len() as u8 + 3];
    bytes.extend(data);
    bytes.push(bytes.iter().fold(0, |a, b| a ^ b));
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn live_selects_exact_ecu_module_after_standard_identification() {
    let dir = tempfile::tempdir().unwrap();
    let mut logger = Replay::demo(dir.path().into()).unwrap();
    let xml = XML
        .replace(
            "<ecuparam id=\"P9\"",
            r#"<module id="other" address="56"/><module id="ECU" address="34"/><ecuparam id="P9""#,
        )
        .replace(
            "<ecu id=\"DEMO001\">",
            r#"<ecu id="DEMO0010"><address>F055</address></ecu><ecu id="TEST, DEMO001">"#,
        );
    let script = serde_json::json!({
        (frame(&[0])): frame(b"\xa0DEMO001other-ident-fields"),
        (module_frame(0x34,&[6,1,240,0])): module_frame(0x34,&[160,61])
    });
    logger
        .update(Action::OpenLive {
            port: "SIM".into(),
            xml,
            simulation: Some(script.to_string()),
        })
        .unwrap();
    let view = wait(&mut logger, |v| v.count >= 2);
    assert_eq!(view.ecu, "DEMO001");
    assert_eq!(view.samples[0].values["P9"], 61.);
    assert_eq!(view.samples[1].timestamp_ms, 100.);
    assert!(view.rate_hz.is_some_and(|rate| rate > 0.));
    assert!(!view.stale);
    let (csv, count) = logger.dyno_input().unwrap();
    assert!(count >= 2);
    assert_eq!(
        suite_engine::dyno::elapsed(&csv, false)
            .unwrap()
            .zero_to_sixty_s,
        None // This capture begins at 61 mph. It has no standing start.
    );
}

fn open(responses: Vec<String>) -> Action {
    let json = serde_json::json!({
        (frame(&[0])): ["", "1204a000", frame(b"\xa0DEMO001")],
        (frame(&[6,1,240,0])): responses
    })
    .to_string();
    Action::OpenLive {
        port: "SIM".into(),
        xml: XML.into(),
        simulation: Some(json),
    }
}

fn wait(logger: &mut Replay, until: impl Fn(&View) -> bool) -> View {
    let start = Instant::now();
    loop {
        let view = logger.update(Action::Status).unwrap();
        if until(&view) {
            return view;
        }
        assert!(start.elapsed() < Duration::from_secs(3), "{}", view.error);
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn et_capture_uses_original_speed_while_live_display_uses_other_units() {
    let dir = tempfile::tempdir().unwrap();
    let mut logger = Replay::demo(dir.path().into()).unwrap();
    logger.update(open(vec![frame(&[160, 35]); 50])).unwrap();
    let mut entries = wait(&mut logger, |v| v.count > 0).entries;
    entries[0].units = "test".into(); // Display conversion doubles the reading.
    logger.update(Action::Select { entries }).unwrap();
    logger.update(Action::StartEt { kmh: true }).unwrap();
    assert!(logger.recording().unwrap());
    let view = wait(&mut logger, |v| v.capture.as_ref().unwrap().readings >= 3);
    assert_eq!(view.samples.back().unwrap().values["P9"], 70.);
    logger.update(Action::StopCapture).unwrap();
    let done = logger.update(Action::TakeCapture).unwrap();
    assert!(done.playing);
    assert!(!logger.recording().unwrap());
    let timer = suite_engine::dyno::elapsed(&done.capture_csv.unwrap(), true).unwrap();
    assert_eq!(timer.input_unit, "mph");
    assert_eq!(timer.start_mph, 35.);
}

#[test]
fn live_sample_identity_conversion_disconnect_reconnect_and_ordered_recording() {
    let dir = tempfile::tempdir().unwrap();
    let mut logger = Replay::demo(dir.path().into()).unwrap();
    let starting = logger
        .update(open((0..=100).map(|n| frame(&[160, n])).collect()))
        .unwrap();
    assert!(starting.connecting && !starting.connected);
    let v = wait(&mut logger, |v| v.count >= 1);
    assert_eq!(v.ecu, "DEMO001");
    assert_eq!(v.samples[0].values["P9"], 0.);
    assert!(v.rows[1].problem.is_some());
    assert_eq!(v.rows[0].units, "mph");
    let mut entries = v.entries;
    entries[0].units = "test".into();
    logger.update(Action::Select { entries }).unwrap();
    let v = wait(&mut logger, |v| v.overlay.contains_key("P9"));
    assert_eq!(
        v.samples.back().unwrap().values["P9"],
        v.overlay["P9"]["mph"] * 2.
    );
    assert_eq!(
        v.samples.back().unwrap().values["P9"],
        v.overlay["P9"]["test"]
    );
    let start = logger
        .update(Action::Record {
            name: "live".into(),
            absolute: false,
            trigger: None,
            below: false,
            threshold: 0.,
        })
        .unwrap();
    assert!(logger.update(Action::CloseSource).is_err());
    thread::sleep(Duration::from_millis(450)); // no refresh; worker keeps recording
    let v = logger.update(Action::Disconnect).unwrap();
    assert!(!v.connected && !v.playing && !v.recording && v.overlay.is_empty());
    assert!(v.outputs[0].starts_with("ecueditorlog_simulation_live_"));
    assert!(v.recorded >= 2);
    assert_eq!(v.count - start.count, v.recorded);
    let mut csv = csv::Reader::from_path(v.path.unwrap()).unwrap();
    let saved: Vec<_> = csv
        .records()
        .map(|row| row.unwrap()[1].parse::<f64>().unwrap())
        .collect();
    let values: Vec<_> = v
        .samples
        .iter()
        .skip(start.count)
        .map(|s| s.values["P9"])
        .collect();
    assert_eq!(saved, values);
    assert!(values.windows(2).all(|w| w[1] == w[0] + 2.));
    assert!(logger.update(Action::Connect).unwrap().connecting);
    let first = wait(&mut logger, |v| v.count > 0);
    assert_eq!(first.samples[0].values["P9"], 0.);
    assert_eq!(first.samples[0].timestamp_ms, 0.);
    assert_eq!(first.rows[0].units, "test");
    logger.update(Action::Pause).unwrap();
    logger.update(Action::Demo).unwrap();
    assert_eq!(logger.update(Action::Status).unwrap().count, 0);
}

#[test]
fn live_timeout_corruption_and_short_read_leave_only_the_prior_valid_sample() {
    for bad in [
        String::new(),
        "1205a00100".into(),
        frame(&[160]),
        frame(&[0x90, 9]),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut logger = Replay::demo(dir.path().into()).unwrap();
        logger.update(open(vec![frame(&[160, 99]), bad])).unwrap();
        let v = wait(&mut logger, |v| !v.connecting && !v.connected);
        assert_eq!(v.count, 1, "{}", v.error);
        assert_eq!(v.samples[0].values["P9"], 99.);
        assert!(!v.error.is_empty() && v.overlay.is_empty());
    }
}
