use std::{fs, path::Path};
use suite_engine::logger::run_replay_session;
const XML: &str = r#"<!DOCTYPE logger [<!ELEMENT logger ANY>]>
<logger><protocol id="SSM"/><protocol id="DS2">
<ecuparam id="E" name="Load, test" group="0x0B" subgroup="0x01">
<ecu id="OLD"><address>0xF002</address></ecu>
<ecu id="TEST, DEMO001"><address>0xF000</address></ecu>
<conversions><conversion units="%" expr="x*0.1" storagetype="uint16"/></conversions>
</ecuparam>
<ecuparam id="S" name="Switch"><ecu id="DEMO001"><address>0xF002</address></ecu>
<conversions><conversion expr="!BitWise(1,x,1)"/></conversions></ecuparam>
<ecuparam id="U"><ecu id="OLD"><address>0xFA04</address></ecu></ecuparam>
</protocol></logger>"#;
fn frame(payload: &[u8]) -> String {
    let mut body = vec![0x12, payload.len() as u8 + 3];
    body.extend(payload);
    body.push(body.iter().fold(0, |a, b| a ^ b));
    body.iter().map(|v| format!("{v:02x}")).collect()
}
fn script(dir: &Path, responses: &[&[u8]]) {
    fs::write(dir.join("defs.xml"), XML).unwrap();
    let data = serde_json::json!({
        (frame(&[0])): frame(b"\xa0DEMO001"),
        (frame(&[6,3,240,0])): responses.iter().map(|v|frame(v)).collect::<Vec<_>>()
    });
    fs::write(dir.join("script.json"), data.to_string()).unwrap();
}
#[test]
fn replay_resolves_exact_id_falls_back_coalesces_and_records_selection_order() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    script(p, &[&[160, 1, 4, 2], &[160, 0, 0, 1]]);
    let result = run_replay_session(
        &p.join("defs.xml"),
        &p.join("script.json"),
        &["S", "E", "U", "E"].map(String::from),
        3,
        Some(p),
    )
    .unwrap();
    assert_eq!(result.ecu_id, "DEMO001");
    assert_eq!(result.samples[0].values["E"], 26.0);
    assert_eq!(result.samples[0].values["S"], 1.0);
    assert_eq!(result.samples[2].values["S"], 0.0);
    assert_eq!(result.samples[2].timestamp_ms, 200.0);
    assert!(result.warnings.iter().any(|w| w.contains("U")));
    let file = fs::read_dir(p)
        .unwrap()
        .flatten()
        .find(|e| e.path().extension().unwrap() == "csv")
        .unwrap();
    assert_eq!(
        fs::read_to_string(file.path()).unwrap(),
        "Time (msec),Switch () [S],\"Load, test (%) [E]\"\r\n0.0,1.0,26.0\r\n100.0,0.0,0.0\r\n200.0,0.0,0.0\r\n"
    );
}
#[test]
fn timeout_and_short_reply_are_errors_not_measurements() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    for responses in [vec![], vec![&[160, 0][..]]] {
        script(p, &responses);
        assert!(
            run_replay_session(
                &p.join("defs.xml"),
                &p.join("script.json"),
                &["E", "S"].map(String::from),
                1,
                None
            )
            .is_err()
        );
    }
}

#[test]
fn logsim_retries_initialization_and_bad_checksums_like_live_polling() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    fs::write(p.join("defs.xml"), XML).unwrap();
    let data = serde_json::json!({
        (frame(&[0])): ["",frame(&[0x90]),frame(b"\xa0DEMO001")],
        (frame(&[6,3,240,0])): ["1207a001020300",frame(&[160,1,4,2])]
    });
    fs::write(p.join("script.json"), data.to_string()).unwrap();
    let result = run_replay_session(
        &p.join("defs.xml"),
        &p.join("script.json"),
        &["E", "S"].map(String::from),
        1,
        None,
    )
    .unwrap();
    assert_eq!(result.samples[0].values["E"], 26.);
}

#[test]
fn batch_reply_uses_reference_decimal_rounding_and_declared_endian() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    let xml = XML
        .replace("x*0.1", "x*0.021195")
        .replace("uint16\"", "int16\" endian=\"little\"");
    fs::write(p.join("defs.xml"), xml).unwrap();
    let data = serde_json::json!({
        (frame(&[0])): frame(b"\xa0DEMO001"),
        (frame(&[11,1,1,1,0,0,240,0])): frame(&[160]),
        (frame(&[11,0])): [frame(&[160,0x35,1]),frame(&[160,0xcb,0xfe])]
    });
    fs::write(p.join("script.json"), data.to_string()).unwrap();
    let result = run_replay_session(
        &p.join("defs.xml"),
        &p.join("script.json"),
        &["E".to_string()],
        2,
        None,
    )
    .unwrap();
    assert_eq!(result.samples[0].values["E"], 6.54925);
    assert_eq!(result.samples[1].values["E"], -6.54925);
}
