use std::fs;
use suite_engine::logger::{Action, Replay};

#[test]
fn idle_logger_can_end_a_running_demo_and_keep_the_saved_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut replay = Replay::idle(dir.path().into());
    let initial = replay.update(Action::Status).unwrap();
    assert_eq!(initial.source, "No source");
    assert!(!initial.connected && !initial.playing && !initial.ended);
    assert!(initial.rows.is_empty() && initial.entries.is_empty());
    assert!(replay.update(Action::Connect).is_err());
    assert!(replay.update(Action::Play { speed: 1. }).is_err());
    assert!(replay.update(Action::Step).is_err());

    let logs = dir.path().join("logs");
    replay.set_log_directory(Some(logs.clone())).unwrap();
    let demo = replay.update(Action::Demo).unwrap();
    assert!(demo.connected && !demo.playing && demo.rows.len() == 6);
    let start = replay
        .update(Action::Record {
            name: "pull".into(),
            absolute: false,
            trigger: None,
            below: false,
            threshold: 0.,
        })
        .unwrap();
    let file = start.recording_path.unwrap();
    let name = file.file_name().unwrap().to_str().unwrap();
    assert!(name.starts_with("ecueditorlog_demo_pull_"));
    replay.update(Action::Step).unwrap();
    replay.update(Action::Play { speed: 1. }).unwrap();
    let close = serde_json::from_str(r#"{"type":"closeSource"}"#).unwrap();
    let idle = replay.update(close).unwrap();
    assert_eq!(idle.source, "No source");
    assert!(!idle.connected && !idle.playing && !idle.armed && !idle.recording);
    assert!(idle.samples.is_empty() && idle.rows.is_empty() && idle.overlay.is_empty());
    assert!(idle.session > demo.session);
    assert_eq!(idle.log_dir, Some(logs));
    assert_eq!(idle.outputs, [file.to_str().unwrap()]);
    assert!(fs::read_to_string(file).unwrap().lines().count() >= 2);
}

#[test]
fn closing_the_logger_window_ends_demo_in_the_running_editor() {
    let dir = tempfile::tempdir().unwrap();
    let mut replay = Replay::demo(dir.path().into()).unwrap();
    replay.update(Action::Step).unwrap();
    replay.disconnect().unwrap();
    let reopened = replay.update(Action::Status).unwrap();
    assert_eq!(reopened.source, "No source");
    assert!(reopened.rows.is_empty() && reopened.samples.is_empty());
}

#[test]
fn idle_logger_cannot_close_a_source_during_capture() {
    let dir = tempfile::tempdir().unwrap();
    let mut replay = Replay::idle(dir.path().into());
    replay
        .update(Action::LoadCsv {
            csv: "Time (msec),Speed (mph) [P9]\n0,0\n100,20\n".into(),
        })
        .unwrap();
    replay.update(Action::StartEt { kmh: false }).unwrap();
    assert!(replay.update(Action::CloseSource).is_err());
    let capture = replay.update(Action::Step).unwrap().capture.unwrap();
    assert_eq!(capture.readings, 1);
    replay.update(Action::CancelCapture).unwrap();
    let idle = replay.update(Action::CloseSource).unwrap();
    assert_eq!(idle.source, "No source");
}

#[test]
fn graph_export_reopens_with_millisecond_time_ids_units_and_gaps() {
    let dir = tempfile::tempdir().unwrap();
    let mut r = Replay::demo(dir.path().into()).unwrap();
    let v = r
        .update(Action::LoadCsv {
            csv: "time (s),\"Speed [P9] (km/h)\",\"Load [LOAD] (%)\"\r\n0,0,\r\n10,90,40\r\n"
                .into(),
        })
        .unwrap();
    assert_eq!(v.rows[0].id, "P9");
    assert_eq!(v.rows[0].name, "Speed");
    assert_eq!(v.rows[0].units, "km/h");
    r.update(Action::Step).unwrap();
    let v = r.update(Action::Step).unwrap();
    assert_eq!(v.samples[1].timestamp_ms, 10000.);
    assert!(!v.samples[0].values.contains_key("LOAD"));
}

#[test]
fn rearming_a_trigger_starts_with_empty_recording_totals() {
    let dir = tempfile::tempdir().unwrap();
    let mut r = Replay::demo(dir.path().into()).unwrap();
    let record = |trigger| Action::Record {
        name: "test".into(),
        absolute: false,
        trigger,
        threshold: 99999.,
        below: false,
    };
    r.update(record(None)).unwrap();
    r.update(Action::Step).unwrap();
    r.update(Action::Step).unwrap();
    let stopped = r.update(Action::Stop).unwrap();
    assert_eq!(stopped.recorded, 2);
    assert!(stopped.elapsed_ms > 0.);
    let armed = r.update(record(Some("RPM".into()))).unwrap();
    assert!(armed.armed && !armed.recording);
    assert_eq!((armed.recorded, armed.elapsed_ms), (0, 0.));
}

#[test]
fn below_trigger_and_elapsed_use_sample_time_even_for_absolute_recordings() {
    let dir = tempfile::tempdir().unwrap();
    let mut r = Replay::demo(dir.path().into()).unwrap();
    r.update(Action::LoadCsv {
        csv: "Time (msec),Engine (rpm) [RPM]\n35000,900\n36500,800\n37125,750\n40000,1200\n".into(),
    })
    .unwrap();
    let action=serde_json::from_str(r#"{"type":"record","name":"slow","absolute":true,"trigger":"RPM","threshold":800,"below":true}"#).unwrap();
    r.update(action).unwrap();
    assert!(!r.update(Action::Step).unwrap().recording);
    assert_eq!(r.update(Action::Step).unwrap().recorded, 1);
    let view = r.update(Action::Step).unwrap();
    assert_eq!((view.recorded, view.elapsed_ms), (2, 625.));
    let done = r.update(Action::Step).unwrap();
    assert!(!done.recording);
    assert_eq!(done.elapsed_ms, 625.);
}

#[test]
fn armed_trigger_keeps_its_physical_threshold_before_first_sample() {
    let dir = tempfile::tempdir().unwrap();
    let mut r = Replay::demo(dir.path().into()).unwrap();
    let mut entries = r.update(Action::Status).unwrap().entries;
    r.update(Action::Record {
        name: "physical".into(),
        absolute: false,
        trigger: Some("ECT".into()),
        below: false,
        threshold: 83.,
    })
    .unwrap();
    entries.iter_mut().find(|e| e.id == "ECT").unwrap().units = "°F".into();
    r.update(Action::Select { entries }).unwrap();
    for _ in 0..3 {
        assert!(!r.update(Action::Step).unwrap().recording);
    }
    assert!(r.update(Action::Step).unwrap().recording);
    r.update(Action::Stop).unwrap();
}

#[test]
fn gauge_warnings_follow_the_raw_channel_and_reverse_with_negative_scales() {
    use suite_engine::logger::Warning;
    let dir = tempfile::tempdir().unwrap();
    let mut replay = Replay::demo(dir.path().into()).unwrap();
    let xml = r#"<logger><protocol id="DS2"><ecuparam id="E1" name="Test">
        <ecu id="DEMO001"><address>F000</address></ecu>
        <conversions><conversion units="source" expr="x*0.747-48"/>
        <conversion units="reverse" expr="100-x*0.747"/></conversions>
        </ecuparam></protocol></logger>"#;
    let json = r#"{"12040016":"120ba044454d4f3030318b","12070601f000e2":"1205a050e7"}"#;
    let mut entries = replay
        .update(Action::LoadScript {
            xml: xml.into(),
            json: json.into(),
        })
        .unwrap()
        .entries;
    replay
        .update(Action::Record {
            name: "negative".into(),
            absolute: false,
            trigger: Some("E1".into()),
            below: false,
            threshold: 10.,
        })
        .unwrap();
    entries[0].units = "reverse".into();
    replay
        .update(Action::Select {
            entries: entries.clone(),
        })
        .unwrap();
    let trigger = replay.update(Action::Status).unwrap().trigger.unwrap().1;
    assert!(trigger.below && (trigger.value - 42.).abs() < 1e-10);
    assert!(replay.update(Action::Step).unwrap().recording);
    replay.update(Action::Stop).unwrap();
    let limit = Warning {
        below: true,
        value: 25.3,
        units: "reverse".into(),
    };
    let saved = replay.stored_warning("E1", limit).unwrap();
    assert!(!saved.below);
    assert!((saved.value - 26.7).abs() < 1e-10);
    assert_eq!(saved.units, "source");
    let warnings = [("E1".to_string(), saved)].into();
    let visible = replay.display_warnings(&warnings).unwrap();
    assert!(visible["E1"].below);
    assert!((visible["E1"].value - 25.3).abs() < 1e-10);
    entries[0].units = "source".into();
    replay.update(Action::Select { entries }).unwrap();
    assert_eq!(replay.display_warnings(&warnings).unwrap(), warnings);
    // A different replay may reuse the channel ID for an unrelated quantity.
    replay
        .update(Action::LoadCsv {
            csv: "Time,Speed (rpm) [E1]\n0,800\n".into(),
        })
        .unwrap();
    assert!(replay.display_warnings(&warnings).unwrap().is_empty());
}

#[test]
fn invalid_replay_response_stops_recording_and_reconnect_restarts_trace() {
    let dir = tempfile::tempdir().unwrap();
    let mut replay = Replay::demo(dir.path().into()).unwrap();
    let xml = r#"<logger><protocol id="DS2"><ecuparam id="E1" name="Speed"><ecu id="DEMO001"><address>0xF000</address></ecu></ecuparam></protocol></logger>"#;
    let json =
        r#"{"12040016":"120ba044454d4f3030318b","12070601f000e2":["1205a050e7","1205a05000"]}"#;
    replay
        .update(Action::LoadScript {
            xml: xml.into(),
            json: json.into(),
        })
        .unwrap();
    replay
        .update(Action::Record {
            name: String::new(),
            absolute: false,
            trigger: None,
            below: false,
            threshold: 0.5,
        })
        .unwrap();
    assert_eq!(
        replay.update(Action::Step).unwrap().samples[0].values["E1"],
        80.
    );
    let failed = replay.update(Action::Step).unwrap();
    assert!(!failed.connected && !failed.recording && !failed.playing);
    assert!(failed.error.contains("checksum"));
    assert!(failed.overlay.is_empty());
    assert!(failed.outputs[0].starts_with("ecueditorlog_replay_"));
    assert_eq!(
        fs::read_to_string(failed.path.unwrap())
            .unwrap()
            .lines()
            .count(),
        2
    );
    assert!(replay.update(Action::Connect).unwrap().samples.is_empty());
    let resumed = replay.update(Action::Step).unwrap();
    assert_eq!(resumed.samples[0].values["E1"], 80.);
    assert!(resumed.connected && resumed.error.is_empty());
}

#[test]
fn deselecting_last_channel_pauses_without_invalidating_connection() {
    let dir = tempfile::tempdir().unwrap();
    let mut replay = Replay::demo(dir.path().into()).unwrap();
    replay.update(Action::Play { speed: 1. }).unwrap();
    let empty = replay.update(Action::Select { entries: vec![] }).unwrap();
    assert!(!empty.playing && empty.connected && empty.error.is_empty());
    assert!(replay.update(Action::Step).is_err());
    assert!(replay.update(Action::Status).unwrap().connected);
}

#[test]
fn overlay_keeps_named_units_only_while_valid_ds2_replay_is_running() {
    use std::{
        thread,
        time::{Duration, Instant},
    };
    let dir = tempfile::tempdir().unwrap();
    let mut replay = Replay::demo(dir.path().into()).unwrap();
    assert!(replay.update(Action::Step).unwrap().overlay.is_empty());
    let xml = r#"<logger><protocol id="DS2"><ecuparam id="E1" name="Speed"><ecu id="DEMO001"><address>0xF000</address></ecu><conversions><conversion units="rpm" expr="x*10"/><conversion units="raw" expr="x"/></conversions></ecuparam></protocol></logger>"#;
    let json = r#"{"12040016":"120ba044454d4f3030318b","12070601f000e2":"1205a050e7"}"#;
    let mut entries = replay
        .update(Action::LoadScript {
            xml: xml.into(),
            json: json.into(),
        })
        .unwrap()
        .entries;
    entries[0].units = "raw".into();
    replay.update(Action::Select { entries }).unwrap();
    replay.update(Action::Play { speed: 1. }).unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        thread::sleep(Duration::from_millis(15));
        let view = replay.update(Action::Status).unwrap();
        if view.count > 0 {
            assert_eq!(view.overlay["E1"]["rpm"], 800.);
            assert_eq!(view.overlay["E1"]["raw"], 80.);
            assert_eq!(view.samples[0].values["E1"], 80.);
            break;
        }
        assert!(Instant::now() < deadline);
    }
    assert!(replay.update(Action::Pause).unwrap().overlay.is_empty());
    assert!(
        replay
            .update(Action::Disconnect)
            .unwrap()
            .overlay
            .is_empty()
    );
}

#[test]
fn short_switch_recordings_survive_view_refresh_and_source_changes() {
    let dir = tempfile::tempdir().unwrap();
    let mut replay = Replay::demo(dir.path().into()).unwrap();
    replay
        .update(Action::LoadCsv {
            csv: "Time,Switch [S1]\n0,1\n1,0\n2,1\n3,0\n".into(),
        })
        .unwrap();
    replay
        .update(Action::Record {
            name: String::new(),
            absolute: true,
            trigger: Some("S1".into()),
            below: false,
            threshold: 0.5,
        })
        .unwrap();
    assert!(replay.update(Action::Step).unwrap().outputs.is_empty());
    for _ in 1..4 {
        replay.update(Action::Step).unwrap();
    }
    let outputs = replay.update(Action::Demo).unwrap().outputs;
    assert_eq!(outputs.len(), 2);
    assert_ne!(outputs[0], outputs[1]);
    for path in outputs {
        assert!(dir.path().join(path).exists());
    }
}

#[test]
fn graph_export_keeps_recording_and_rejects_active_svg() {
    let dir = tempfile::tempdir().unwrap();
    let mut replay = Replay::demo(dir.path().into()).unwrap();
    replay
        .update(Action::Record {
            name: String::new(),
            absolute: false,
            trigger: None,
            below: false,
            threshold: 0.5,
        })
        .unwrap();
    replay.update(Action::Step).unwrap();
    let xml = r#"<svg xmlns="http://www.w3.org/2000/svg"><text>Speed</text><path d="M 0 0 L 1 2"/></svg>"#;
    let view = replay.update(Action::SavePlot { svg: xml.into() }).unwrap();
    assert!(view.recording);
    assert_eq!(fs::read_to_string(view.path.unwrap()).unwrap(), xml);
    let csv = b"time (s),Speed\r\n0,100\r\n";
    let graph = replay
        .update(Action::SavePlotData { data: csv.to_vec() })
        .unwrap();
    assert!(graph.recording);
    assert_eq!(fs::read(graph.path.unwrap()).unwrap(), csv);
    for svg in [
        "<svg><script/></svg>",
        "<svg><text onload='foo'>bad</text></svg>",
        "<svg><path fill='url(foo)'/></svg>",
    ] {
        assert!(replay.update(Action::SavePlot { svg: svg.into() }).is_err());
    }
    let view = replay.update(Action::Stop).unwrap();
    assert!(view.path.unwrap().extension().unwrap() == "csv");
}

#[test]
fn background_playback_finishes_without_ui_polls_and_large_gaps_cancel() {
    use std::{
        thread,
        time::{Duration, Instant},
    };
    let dir = tempfile::tempdir().unwrap();
    let mut replay = Replay::demo(dir.path().into()).unwrap();
    replay.update(csv()).unwrap();
    replay
        .update(Action::Record {
            name: String::new(),
            absolute: true,
            trigger: None,
            below: false,
            threshold: 0.5,
        })
        .unwrap();
    replay.update(Action::Play { speed: 16. }).unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        thread::sleep(Duration::from_millis(40));
        let view = replay.update(Action::Status).unwrap();
        if view.ended {
            assert_eq!(view.recorded, 4);
            assert!(!view.playing);
            break;
        }
        assert!(Instant::now() < deadline);
    }
    replay
        .update(Action::LoadCsv {
            csv: "Time,A\n0,0\n3600000,1\n".into(),
        })
        .unwrap();
    replay.update(Action::Play { speed: 1. }).unwrap();
    thread::sleep(Duration::from_millis(10));
    replay.disconnect().unwrap();
    assert!(!replay.update(Action::Status).unwrap().playing);
}

fn csv() -> Action {
    Action::LoadCsv {csv:"Time (msec),\"Intake, temperature (°C) [A]\",Ready () [S1]\n0.0,0,0\n100.0,10,1\n200.0,,1\n300.0,11,0\n".into()}
}

#[test]
fn recording_profile_override_and_close_preserve_absolute_rows() {
    let dir = tempfile::tempdir().unwrap();
    let logs = dir.path().join("Logs & captures");
    let mut replay = Replay::demo(dir.path().join("temporary")).unwrap();
    replay.set_log_directory(Some(logs.clone())).unwrap();
    replay
        .update(Action::LoadCsv {
            csv: "Time,Speed (rpm) [E1],Load (%) [E2]\n305.5,,\n410,0,-0.0\n550,1,2\n".into(),
        })
        .unwrap();
    let saved = replay.update(Action::SaveProfile).unwrap().path.unwrap();
    let xml = fs::read_to_string(saved).unwrap();
    assert!(xml.contains("Logs &amp; captures"));
    replay.set_log_directory(None).unwrap();
    assert_eq!(
        replay.update(Action::OpenProfile { xml }).unwrap().log_dir,
        Some(logs.clone())
    );
    replay
        .update(Action::Record {
            name: "abs".into(),
            absolute: true,
            trigger: None,
            below: false,
            threshold: 0.5,
        })
        .unwrap();
    assert!(replay.update(Action::Step).unwrap().waiting);
    let view = replay.update(Action::Step).unwrap();
    assert!(!view.waiting);
    let path = view.recording_path.unwrap();
    assert!(path.starts_with(logs));
    assert!(!replay.completed_output(path.to_str().unwrap()));
    drop(replay);
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        "Time,Speed (rpm) [E1],Load (%) [E2]\r\n305.5,,\r\n410.0,0.0,-0.0\r\n"
    );
}

#[test]
fn trigger_can_be_unchecked_while_armed_and_missing_edges_keep_the_session() {
    let dir = tempfile::tempdir().unwrap();
    let mut replay = Replay::demo(dir.path().into()).unwrap();
    let mut entries = replay.update(Action::LoadCsv {
        csv: "Time,Ready [S1],Speed (rpm) [E1],Load (%) [E2]\n100,0,850,0\n110,0.5,855,1e-5\n120,,860,\n130,0,,10\n140,1,910,1e16\n".into(),
    }).unwrap().entries;
    replay
        .update(Action::Record {
            name: "r.2 #1".into(),
            absolute: false,
            trigger: Some("S1".into()),
            below: false,
            threshold: 0.5,
        })
        .unwrap();
    entries.remove(0);
    entries.reverse();
    replay.update(Action::Select { entries }).unwrap();
    for _ in 0..4 {
        let view = replay.update(Action::Step).unwrap();
        assert!(!view.samples.back().unwrap().values.contains_key("S1"));
    }
    let view = replay.update(Action::Step).unwrap();
    assert_eq!(view.outputs.len(), 2);
    let header = "Time (msec),Speed (rpm) [E1],Load (%) [E2]\r\n";
    for (name, rows) in view
        .outputs
        .iter()
        .zip(["0.0,855.0,1e-05\r\n10.0,860.0,\r\n", "0.0,910.0,1e+16\r\n"])
    {
        assert!(name.starts_with("ecueditorlog_r.2 #1_"));
        assert_eq!(
            fs::read_to_string(dir.path().join(name)).unwrap(),
            format!("{header}{rows}")
        );
    }
}

#[test]
fn trigger_alone_polls_without_writing_until_a_column_is_selected() {
    let dir = tempfile::tempdir().unwrap();
    let mut replay = Replay::demo(dir.path().into()).unwrap();
    let entries = replay.update(csv()).unwrap().entries;
    replay.update(Action::Select { entries: vec![] }).unwrap();
    replay
        .update(Action::Record {
            name: String::new(),
            absolute: false,
            trigger: Some("S1".into()),
            below: false,
            threshold: 0.5,
        })
        .unwrap();
    replay.update(Action::Step).unwrap();
    let no_columns = replay.update(Action::Step).unwrap();
    assert!(no_columns.armed && !no_columns.recording && no_columns.samples[1].values.is_empty());
    replay
        .update(Action::Select {
            entries: vec![entries[0].clone()],
        })
        .unwrap();
    assert!(replay.update(Action::Step).unwrap().recording);
    let stopped = replay.update(Action::Step).unwrap();
    assert_eq!(stopped.recorded, 1);
}

#[test]
fn channel_kind_is_shared_with_saved_profiles() {
    let dir = tempfile::tempdir().unwrap();
    let mut replay = Replay::demo(dir.path().into()).unwrap();
    let view = replay
        .update(Action::LoadCsv {
            csv: "Time,Count [SEQ] (index),Enabled [E218] (bool),Flag [S1]\n0,15,1,1\n".into(),
        })
        .unwrap();
    let rows = serde_json::to_value(&view.rows).unwrap();
    assert_eq!(rows[0]["discrete"], false);
    assert_eq!(rows[1]["discrete"], true);
    assert_eq!(rows[2]["discrete"], true);
    let saved = replay.update(Action::SaveProfile).unwrap();
    let xml = fs::read_to_string(saved.path.unwrap()).unwrap();
    assert!(xml.contains("<parameter id=\"SEQ\""));
    assert!(xml.contains("<switch id=\"E218\""));
    assert!(xml.contains("<switch id=\"S1\""));
    let reopened = replay.update(Action::OpenProfile { xml }).unwrap();
    assert_eq!(serde_json::to_value(&reopened.rows).unwrap(), rows);
}

#[test]
fn trigger_failure_disarms_but_acquisition_and_recovery_continue() {
    let dir = tempfile::tempdir().unwrap();
    let blocked = dir.path().join("blocked");
    fs::write(&blocked, "preserve").unwrap();
    let mut replay = Replay::demo(blocked.clone()).unwrap();
    replay.update(csv()).unwrap();
    replay
        .update(Action::Record {
            name: String::new(),
            absolute: false,
            trigger: Some("S1".into()),
            below: false,
            threshold: 0.5,
        })
        .unwrap();
    replay.update(Action::Step).unwrap();
    let view = replay.update(Action::Step).unwrap();
    assert!(view.connected && !view.armed && !view.recording);
    assert_eq!(view.count, 2);
    let after = replay
        .update(Action::Select {
            entries: view.entries,
        })
        .unwrap();
    assert!(
        serde_json::to_value(after).unwrap()["recording_error"]
            .as_str()
            .unwrap()
            .contains("blocked")
    );
    assert_eq!(replay.update(Action::Step).unwrap().count, 3);
    assert_eq!(fs::read_to_string(blocked).unwrap(), "preserve");
    replay
        .set_log_directory(Some(dir.path().to_owned()))
        .unwrap();
    let retry = replay
        .update(Action::Record {
            name: String::new(),
            absolute: false,
            trigger: None,
            below: false,
            threshold: 0.,
        })
        .unwrap();
    assert!(retry.recording);
    assert!(serde_json::to_value(retry).unwrap()["recording_error"].is_null());
}

#[test]
fn trigger_includes_start_skips_stop_preserves_blanks_and_stops_on_disconnect() {
    let dir = tempfile::tempdir().unwrap();
    let mut replay = Replay::demo(dir.path().into()).unwrap();
    let view = replay.update(csv()).unwrap();
    assert_eq!(view.rows[0].id, "A");
    assert_eq!(view.rows[0].units, "°C");
    let arm = Action::Record {
        name: "test".into(),
        absolute: false,
        trigger: Some("S1".into()),
        below: false,
        threshold: 0.5,
    };
    assert!(replay.update(arm).unwrap().armed);
    let view = replay.update(Action::Step).unwrap();
    assert!(!view.recording);
    assert_eq!(view.samples[0].values["A"], 0.);
    let view = replay.update(Action::Step).unwrap();
    assert!(view.recording);
    assert!(replay.update(Action::Select { entries: vec![] }).is_err());
    assert!(replay.update(Action::Step).unwrap().recording);
    let view = replay.update(Action::Step).unwrap();
    assert!(!view.recording);
    assert!(view.ended);
    let recorded = fs::read_to_string(view.path.unwrap()).unwrap();
    assert_eq!(
        recorded,
        "Time (msec),\"Intake, temperature (°C) [A]\",Ready () [S1]\r\n0.0,10.0,1.0\r\n100.0,,1.0\r\n"
    );
    assert!(!replay.update(Action::Disconnect).unwrap().connected);
    let ready = replay.update(Action::Connect).unwrap();
    assert!(ready.samples.is_empty());
}

#[test]
fn sparse_plots_keep_readings_by_channel_and_drop_only_the_removed_trace() {
    let dir = tempfile::tempdir().unwrap();
    let mut replay = Replay::demo(dir.path().into()).unwrap();
    let mut csv = String::from("Time,Engine Speed (rpm) [RPM],Coolant Temp (°C) [ECT]\n");
    for i in 0..649 {
        let value = if i % 3 == 0 {
            (i / 3).to_string()
        } else {
            String::new()
        };
        csv.push_str(&format!("{},{},{value}\n", 10000 + i * 10, 800 + i));
    }
    replay.update(Action::LoadCsv { csv }).unwrap();
    for _ in 0..604 {
        replay.update(Action::Step).unwrap();
    }
    let view = replay.update(Action::Refresh { since: 603 }).unwrap();
    assert_eq!(view.samples.len(), 1);
    assert_eq!(view.retained, 200);
    assert_eq!(view.graph_origin, Some(10000.));
    assert!(
        view.rows[0].trace.is_none(),
        "Dense data already travels with the samples"
    );
    let trace = view.rows[1].trace.as_ref().unwrap();
    assert_eq!(trace.len(), 200);
    assert_eq!(trace[0], (6, 10060., 2.));
    assert_eq!(trace[199], (603, 16030., 201.));
    let mut entries = view.entries;
    entries[1].graph = false;
    replay
        .update(Action::Select {
            entries: entries.clone(),
        })
        .unwrap();
    for _ in 0..4 {
        replay.update(Action::Step).unwrap();
    }
    entries[1].graph = true;
    let restored = replay.update(Action::Select { entries }).unwrap();
    assert!(restored.rows[1].trace.as_ref().unwrap().is_empty());
    assert_eq!(restored.rows[1].gauge_range, Some([0., 202.]));
    assert_eq!(restored.rows[1].data_range, Some([0., 202.]));
    replay.update(Action::Step).unwrap();
    let fresh = replay.update(Action::Step).unwrap();
    assert_eq!(
        fresh.rows[1].trace.as_deref(),
        Some([(609, 16090., 203.)].as_slice())
    );
    let profile =
        r#"<profile><parameters><parameter id="ECT" graph="selected"/></parameters></profile>"#;
    let switched = replay
        .update(Action::OpenProfile {
            xml: profile.into(),
        })
        .unwrap();
    assert_eq!(switched.rows[1].trace, fresh.rows[1].trace);
    let restarted = replay.update(Action::Connect).unwrap();
    assert_eq!(restarted.graph_origin, None);
    assert!(restarted.samples.is_empty());
}

#[test]
fn running_min_max_survive_plot_eviction_and_reset_per_view() {
    let dir = tempfile::tempdir().unwrap();
    let mut replay = Replay::demo(dir.path().into()).unwrap();
    let mut csv = String::from("Time,Speed [A],Ready [S1]\n0,0,1\n1,9000,1\n");
    for i in 2..202 {
        csv.push_str(&format!("{i},2000,1\n"));
    }
    csv.push_str("202,,1\n203,990,0\n");
    replay.update(Action::LoadCsv { csv }).unwrap();
    for _ in 0..202 {
        replay.update(Action::Step).unwrap();
    }
    let view = replay.update(Action::Status).unwrap();
    assert_eq!(view.samples.len(), 200);
    // Ordinary reads include the full plot. Refresh sends only missed samples.
    let tail = replay.update(Action::Refresh { since: 200 }).unwrap();
    assert_eq!(
        (tail.count, tail.retained, tail.samples.len()),
        (202, 200, 2)
    );
    assert_eq!(tail.samples[0].timestamp_ms, view.samples[198].timestamp_ms);
    assert_eq!(tail.samples[1].timestamp_ms, view.samples[199].timestamp_ms);
    let unchanged = replay.update(Action::Refresh { since: 202 }).unwrap();
    assert!(unchanged.samples.is_empty());
    let late = replay.update(Action::Refresh { since: 1 }).unwrap();
    assert_eq!(late.samples.len(), 200);
    assert!(view.samples.iter().all(|s| s.values["A"] == 2000.));
    assert_eq!(view.rows[0].data_range, Some([0., 9000.]));
    assert_eq!(view.rows[0].gauge_range, Some([0., 9000.]));

    let reset = replay.update(Action::ResetMinMax { gauge: None }).unwrap();
    assert_eq!(reset.rows[0].data_range, None);
    assert_eq!(reset.rows[1].data_range, None);
    assert_eq!(reset.samples.back().unwrap().values["A"], 2000.);
    let blank = replay.update(Action::Step).unwrap();
    assert_eq!(blank.rows[0].data_range, None);
    assert_eq!(blank.rows[0].gauge_range, Some([0., 9000.]));
    let last = replay.update(Action::Step).unwrap();
    assert_eq!(last.rows[0].data_range, Some([990., 990.]));
    let reset = replay
        .update(Action::ResetMinMax {
            gauge: Some("A".into()),
        })
        .unwrap();
    assert_eq!(reset.rows[0].gauge_range, None);
    assert_eq!(reset.rows[0].data_range, Some([990., 990.]));
    assert_eq!(reset.rows[1].gauge_range, Some([0., 1.]));
    let restart = replay.update(Action::Connect).unwrap();
    assert!(
        restart
            .rows
            .iter()
            .all(|r| r.data_range.is_none() && r.gauge_range.is_none())
    );
}

#[test]
fn profile_restores_views_without_replacing_units_missing_from_the_current_definition() {
    let dir = tempfile::tempdir().unwrap();
    let mut replay = Replay::demo(dir.path().into()).unwrap();
    replay.update(Action::Step).unwrap();
    for unit in [r#"units="°F""#, "", r#"units="obsolete""#] {
        let xml = format!(
            r#"<profile><parameters><parameter id="ECT" {unit} graph="selected"/></parameters></profile>"#
        );
        let view = replay.update(Action::OpenProfile { xml }).unwrap();
        let ect = &view.entries[0];
        assert_eq!(ect.units, "°F");
        assert!(ect.graph && !ect.livedata && !ect.dash);
        assert!((view.samples[0].values["ECT"] - 179.6).abs() < 1e-6);
    }
}

#[test]
fn profile_and_view_changes_keep_active_recording_columns_units_and_trigger() {
    let dir = tempfile::tempdir().unwrap();
    let mut replay = Replay::demo(dir.path().into()).unwrap();
    replay.update(csv()).unwrap();
    replay
        .update(Action::Record {
            name: String::new(),
            absolute: false,
            trigger: Some("S1".into()),
            below: false,
            threshold: 0.5,
        })
        .unwrap();
    replay.update(Action::Step).unwrap();
    let mut entries = replay.update(Action::Step).unwrap().entries;
    entries[0].livedata = false;
    entries[0].dash = false;
    entries[1].graph = false;
    let selected = replay.update(Action::Select { entries }).unwrap();
    assert!(selected.recording && selected.armed);
    let profile = replay.update(Action::SaveProfile).unwrap();
    assert!(profile.recording && profile.armed);
    let xml = fs::read_to_string(profile.path.unwrap()).unwrap();
    assert!(
        replay
            .update(Action::OpenProfile { xml: xml.clone() })
            .is_err()
    );
    let mut entries = selected.entries;
    entries[0].units = "°F".into();
    assert!(replay.update(Action::Select { entries }).is_err());
    assert!(replay.update(Action::Step).unwrap().recording);
    let recorded = replay.update(Action::Step).unwrap();
    assert!(!recorded.recording);
    assert_eq!(
        fs::read_to_string(recorded.path.unwrap()).unwrap(),
        "Time (msec),\"Intake, temperature (°C) [A]\",Ready () [S1]\r\n0.0,10.0,1.0\r\n100.0,,1.0\r\n"
    );
    let restored = replay.update(Action::OpenProfile { xml }).unwrap().entries;
    assert!(restored[0].graph && !restored[0].livedata && !restored[0].dash);
    assert!(!restored[1].graph && restored[1].livedata && restored[1].dash);
}

#[test]
fn profile_roundtrip_keeps_ids_units_and_views_without_using_legacy_paths() {
    let dir = tempfile::tempdir().unwrap();
    let mut replay = Replay::demo(dir.path().into()).unwrap();
    replay.update(Action::Step).unwrap();
    let xml = r#"<profile protocol="DS2"><serial port="ignored"/><logfilelocation dir="ignored"/><parameters>
      <parameter id="ECT" units="°F" dash="selected"/>
      <parameter id="NOPE"/>
      </parameters></profile>"#;
    let view = replay
        .update(Action::OpenProfile { xml: xml.into() })
        .unwrap();
    assert_eq!(view.entries.len(), 1);
    assert!(view.entries[0].dash && !view.entries[0].graph);
    assert_eq!(view.entries[0].units, "°F");
    assert!(view.samples[0].values["ECT"] > 150.);
    let channel = view.rows.iter().find(|r| r.id == "ECT").unwrap();
    let value = view.samples[0].values["ECT"];
    assert_eq!(channel.gauge_range, Some([value, value]));
    assert_eq!(channel.data_range, None);
    assert!(view.notice.contains("NOPE"));
    let path = replay.update(Action::SaveProfile).unwrap().path.unwrap();
    assert!(path.starts_with(dir.path()));
    let xml = fs::read_to_string(path).unwrap();
    assert!(!xml.contains("ignored"));
    let view = replay.update(Action::OpenProfile { xml }).unwrap();
    assert_eq!(view.entries[0].id, "ECT");
}

#[test]
fn recorder_failure_cannot_leave_session_recording() {
    let dir = tempfile::tempdir().unwrap();
    let blocked = dir.path().join("occupied");
    fs::write(&blocked, "preserve").unwrap();
    let mut replay = Replay::demo(blocked.clone()).unwrap();
    let start = Action::Record {
        name: String::new(),
        absolute: false,
        trigger: None,
        below: false,
        threshold: 0.5,
    };
    assert!(replay.update(start).is_err());
    assert!(!replay.update(Action::Status).unwrap().recording);
    assert_eq!(fs::read_to_string(blocked).unwrap(), "preserve");
}

#[test]
fn long_replay_records_every_row_while_display_is_bounded() {
    let dir = tempfile::tempdir().unwrap();
    let mut replay = Replay::demo(dir.path().into()).unwrap();
    replay
        .update(Action::Record {
            name: String::new(),
            absolute: false,
            trigger: None,
            below: false,
            threshold: 0.5,
        })
        .unwrap();
    for _ in 0..1000 {
        replay.update(Action::Step).unwrap();
    }
    let view = replay.update(Action::Disconnect).unwrap();
    assert!(view.samples.len() <= 240);
    assert!(!view.recording);
    let text = fs::read_to_string(view.path.unwrap()).unwrap();
    assert_eq!(text.lines().count(), 1001);
    assert!(text.lines().last().unwrap().starts_with("99900.0,"));
}
