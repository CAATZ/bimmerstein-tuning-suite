use suite_engine::dyno::{Action, Profile, Reply, Run, Settings, Units, calculate, elapsed};
use suite_engine::logger::{Action as Log, Replay};

#[test]
fn capture_keeps_the_first_pull_beyond_display_history_and_leaves_csv_running() {
    let dir = tempfile::tempdir().unwrap();
    let mut logger = Replay::demo(dir.path().into()).unwrap();
    let start = || Log::StartDyno {
        profile: profile(),
        settings: Settings::default(),
    };
    assert!(logger.update(start()).is_err(), "Demo lacks P8/P13");
    let mut csv = String::from("Time (ms),RPM (rpm) [P8],Throttle (%) [P13]\n0,900,0\n");
    for n in 1..=230 {
        csv.push_str(&format!("{},{},90\n", n * 10, 2100 + n * 15));
    }
    csv.push_str("2310,,0\n2320,5600,10\n2330,5700,100\n2340,5800,100\n");
    logger.update(Log::LoadCsv { csv: csv.clone() }).unwrap();
    logger
        .update(Log::Record {
            name: "continuous".into(),
            absolute: false,
            trigger: None,
            threshold: 0.,
            below: false,
        })
        .unwrap();
    logger.update(start()).unwrap();
    assert!(logger.update(Log::TakeCapture).is_err());
    for _ in 0..233 {
        logger.update(Log::Step).unwrap();
    }
    let view = logger.update(Log::Step).unwrap();
    assert!(view.recording);
    assert_eq!(view.retained, 200);
    let status = view.capture.unwrap();
    assert_eq!(status.readings, 230);
    assert_eq!(status.finished, Some("Throttle lift"));
    assert!(view.capture_csv.is_none(), "Refresh only sends progress");
    let input = logger
        .update(Log::TakeCapture)
        .unwrap()
        .capture_csv
        .unwrap();
    assert!(logger.update(Log::TakeCapture).is_err());
    let fit = |data| {
        calculate(data, &profile(), &Settings::default())
            .unwrap()
            .points
    };
    assert_eq!(fit(&input), fit(&csv));
    let end = logger.update(Log::Step).unwrap();
    assert_eq!(end.recorded, 235);
    assert!(!end.recording);
}

#[test]
fn timer_capture_uses_declared_units_and_stays_separate_from_replay_and_csv_controls() {
    let dir = tempfile::tempdir().unwrap();
    let mut logger = Replay::demo(dir.path().into()).unwrap();
    let mut csv = String::from("Time (ms),Speed (km/h) [P9]\n0,0\n100,\n");
    for n in 1..=15 {
        csv.push_str(&format!("{},241.4016\n", n * 500));
    }
    logger.update(Log::LoadCsv { csv }).unwrap();
    let start = || Log::StartEt { kmh: false };
    logger.update(start()).unwrap();
    assert!(logger.update(Log::Select { entries: vec![] }).is_err());
    assert!(logger.update(Log::Demo).is_err());
    logger.update(Log::Step).unwrap();
    logger.update(Log::Stop).unwrap();
    assert!(
        logger
            .update(Log::Pause)
            .unwrap()
            .capture
            .unwrap()
            .finished
            .is_none()
    );
    for _ in 0..13 {
        logger.update(Log::Step).unwrap();
    }
    assert!(
        logger
            .update(Log::Status)
            .unwrap()
            .capture
            .unwrap()
            .finished
            .is_none()
    );
    let done = logger.update(Log::Step).unwrap().capture.unwrap();
    assert_eq!(done.finished, Some("Distance reached"));
    let input = logger
        .update(Log::TakeCapture)
        .unwrap()
        .capture_csv
        .unwrap();
    let result = elapsed(&input, false).unwrap();
    assert_eq!(result.missing, 1);
    assert_eq!(result.input_unit, "km/h");
    assert_eq!(result.splits[&1320].0, 6.);
    logger.update(start()).unwrap();
    logger.update(Log::Step).unwrap();
    let stop = logger.update(Log::StopCapture).unwrap().capture.unwrap();
    assert_eq!(stop.readings, 1);
    assert!(stop.finished.is_some());
    logger.update(Log::TakeCapture).unwrap();
    logger.update(start()).unwrap();
    assert!(logger.update(Log::CancelCapture).unwrap().capture.is_none());
    logger.update(start()).unwrap();
    assert!(
        logger
            .update(Log::Step)
            .unwrap()
            .capture
            .unwrap()
            .finished
            .is_some()
    );
    logger.update(Log::TakeCapture).unwrap();
    logger.update(Log::Connect).unwrap();
    logger.update(start()).unwrap();
    logger.update(Log::Step).unwrap();
    let disconnected = logger.update(Log::Disconnect).unwrap();
    assert!(disconnected.capture.unwrap().finished.is_some());
    assert!(!disconnected.connected);
}
fn profile() -> Profile {
    let xml = r#"<!DOCTYPE cars SYSTEM "cars_def.dtd"><cars><car><type>Demo</type>
    <carmass>3200</carmass><finalratio>3.4</finalratio><rollcoeff>0.012</rollcoeff>
    <dragcoeff>0.31</dragcoeff><frontalarea>22</frontalarea><transmission>MT</transmission>
    <gearratio1>3.1</gearratio1><gearratio3>1.4</gearratio3>
    <tirewidth>225</tirewidth><tireaspect>45</tireaspect><wheelsize>17</wheelsize></car></cars>"#;
    Profile::parse(xml).unwrap().remove(0)
}
fn csv() -> String {
    let mut text = "RPM,Time (s),Throttle (%) [P13]\n1000,0,5\n".to_owned();
    for i in 1..=31 {
        text.push_str(&format!("{},{},100\n", 2000 + i * 100, i as f64 / 10.));
    }
    text.push_str("5000,3.2,0\n6000,3.3,100\n");
    text
}

#[test]
fn ignore_unused_columns_and_report_malformed_readings_in_relevant_columns() {
    let et = elapsed("Time (s),P9,P8,P13\n0,0,N/A,err\n1,60,NaN,inf\n", false).unwrap();
    assert_eq!(et.zero_to_sixty_s, Some(1.));
    assert!(et.csv_warning.is_none());
    let et = elapsed("Time (s),P9\n0,0\n1,N/A\n2,60\n", false).unwrap();
    assert_eq!((et.missing, et.zero_to_sixty_s), (1, Some(2.)));
    assert!(et.csv_warning.unwrap().contains("1 invalid"));
    let input = csv().replace('\n', ",N/A\n").replacen(",N/A", ",P9", 1);
    let power = |csv: &str| calculate(csv, &profile(), &Settings::default()).unwrap();
    let run = power(&input);
    assert!(run.csv_warning.is_none());
    assert_eq!(run.points, power(&csv()).points);
    assert!(
        power(&input.replace("2300,", "bad,"))
            .csv_warning
            .unwrap()
            .contains("1 invalid")
    );
    assert!(elapsed("Time,P9\ninvalid,0\n1,60", false).is_err());
}

#[test]
fn first_pull_fits_over_elapsed_time_preserves_units_and_run_files() {
    let car = profile();
    assert_eq!(car.gear_ratios, [3.1, 1.4]);
    let run = calculate(
        &csv(),
        &car,
        &Settings {
            gear_ratio: 1.4,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(run.points.len(), 301);
    assert!((run.points[0][0] - 2100.).abs() < 1e-7);
    assert!((run.max_power.1 - 5100.).abs() < 1e-7);
    let kw = run.clone().converted(Units::Metric);
    assert!((kw.max_power.0 - run.max_power.0 * 0.7457).abs() < 1e-8);
    let dir = tempfile::tempdir().unwrap();
    let Reply::File(path) = (Action::Save { run: kw.clone() }).run(dir.path()).unwrap() else {
        panic!()
    };
    let text = std::fs::read_to_string(dir.path().join(path)).unwrap();
    let read = Run::parse(&text).unwrap();
    assert_eq!(kw.points, read.points);
    assert_eq!(kw.units, read.units);
    assert_eq!(kw.max_torque, read.max_torque);
}

#[test]
fn logger_session_retains_saved_dyno_runs_across_disconnect() {
    use suite_engine::logger::{Action as LoggerAction, Replay};
    let dir = tempfile::tempdir().unwrap();
    let mut replay = Replay::demo(dir.path().to_owned()).unwrap();
    let run = calculate(&csv(), &profile(), &Settings::default()).unwrap();
    let name = replay.save_dyno_run(&run).unwrap();
    replay.disconnect().unwrap();
    let view = replay.update(LoggerAction::Status).unwrap();
    assert_eq!(view.outputs, [name.clone()]);
    assert!(replay.completed_output(&name));
    let copy = std::fs::read_to_string(dir.path().join(name)).unwrap();
    assert_eq!(Run::parse(&copy).unwrap().points, run.points);
}

#[test]
fn elapsed_uses_the_same_clock_for_direct_and_logger_csv() {
    use suite_engine::logger::Recording;
    for (heading, time) in [
        ("Time", "5000"),
        ("Time (ms)", "5000"),
        ("Time (msec)", "5000"),
        ("Time (milliseconds)", "5000"),
        ("Time/s", "5"),
        (" Seconds ", "5"),
        ("Time (s)", "5"),
        ("Time (sec)", "5"),
        ("Time (seconds)", "5"),
    ] {
        let input = format!(
            "Index,{heading},Speed [P9] (mph),Signal [P4] (V)\n0,0,0,0.00001\n1,{time},60,0.00001\n"
        );
        let data = Recording::from_csv(&input).unwrap();
        assert_eq!(data.samples()[1].timestamp_ms, 5000.);
        assert_eq!(data.samples()[1].values["Index"], 1.);
        assert_eq!(data.samples()[0].values["P4"], 0.00001);
        let Reply::Et(timer) = (Action::Et {
            csv: String::new(),
            kmh: false,
        })
        .run_interval(&data)
        .unwrap() else {
            panic!()
        };
        assert_eq!(timer.zero_to_sixty_s, Some(5.));
        assert_eq!(
            timer.zero_to_sixty_s,
            elapsed(&input, false).unwrap().zero_to_sixty_s
        );
    }
    for input in [
        "Index,P9\n0,0\n1,60",
        "Time (ticks),P9\n0,0\n1,60",
        "Time,Time (s),P9\n0,0,0\n1,5,60",
    ] {
        assert!(Recording::from_csv(input).is_err());
        assert!(elapsed(input, false).is_err());
    }
}

#[test]
fn elapsed_preserves_speed_units_and_rejects_an_unknown_explicit_unit() {
    let csv = "Time,Speed [P9] (m/s)\n0,0\n1000,27";
    let timer = elapsed(csv, false).unwrap();
    assert_eq!(timer.zero_to_sixty_s, Some(1.));
    assert_eq!(serde_json::to_value(&timer).unwrap()["input_unit"], "m/s");
    let unknown = csv.replace("m/s", "knots");
    assert!(elapsed(&unknown, true).is_err());
    let recording = suite_engine::logger::Recording::from_csv(&unknown).unwrap();
    assert!(
        Action::Et {
            csv: String::new(),
            kmh: false
        }
        .run_interval(&recording)
        .is_err()
    );
}

#[test]
fn power_units_match_across_capture_csv_interval_and_recent_samples() {
    let dir = tempfile::tempdir().unwrap();
    let mut logger = Replay::demo(dir.path().into()).unwrap();
    let car = profile();
    let settings = Settings::default();
    for (columns, valid) in [
        ("P8,P13", true),
        ("RPM (R/min) [P8],Throttle [P13] (%)", true),
        ("RPM [P8] (Hz),Throttle (%) [P13]", false),
        ("RPM (rpm) [P8],Throttle [P13] (deg)", false),
    ] {
        let mut csv = format!("Time (ms),{columns},Speed [P9] (mph)\n");
        for i in 0..15 {
            csv.push_str(&format!("{},{},100,{}\n", i * 100, 2100 + i * 100, i * 5));
        }
        logger.update(Log::LoadCsv { csv: csv.clone() }).unwrap();
        let capture = logger
            .update(Log::StartDyno {
                profile: car.clone(),
                settings: settings.clone(),
            })
            .err();
        assert_eq!(capture.is_none(), valid, "{columns}");
        if valid {
            logger.update(Log::CancelCapture).unwrap();
        }
        for _ in 0..15 {
            logger.update(Log::Step).unwrap();
        }
        let (recent, _) = logger.dyno_input().unwrap();
        let data = suite_engine::logger::Recording::from_csv(&csv).unwrap();
        let interval = Action::Calculate {
            csv: String::new(),
            profile: car.clone(),
            settings: settings.clone(),
        }
        .run_interval(&data);
        for (source, error) in [
            ("CSV", calculate(&csv, &car, &settings).err()),
            ("interval", interval.err()),
            ("recent", calculate(&recent, &car, &settings).err()),
        ] {
            assert_eq!(error, capture, "{source} · {columns}");
        }
        assert_eq!(elapsed(&csv, false).unwrap().zero_to_sixty_s, Some(1.2));
        Action::Et {
            csv: String::new(),
            kmh: false,
        }
        .run_interval(&data)
        .unwrap();
    }
}

#[test]
fn dyno_accepts_equal_throttle_at_the_minimum() {
    let settings = Settings {
        tps_min: 100.,
        ..Default::default()
    };
    assert!(calculate(&csv(), &profile(), &settings).is_ok());
    assert!(calculate(&csv().replace(",100\n", ",99\n"), &profile(), &settings).is_err());
}

#[test]
fn timer_uses_first_sample_time_and_actual_crossing_speed() {
    let csv = "Time (msec),Speed [P9]\n500,0\n1500,96.56064\n16500,96.56064\n";
    let et = elapsed(csv, true).unwrap();
    assert_eq!(et.zero_to_sixty_s, Some(1.));
    assert_eq!(et.splits[&60], (1., 60.));
    assert_eq!(et.splits[&1320], (16., 60.));
}

#[test]
fn smoothing_selector_orders_fit_the_same_linear_pull_without_changing_the_default() {
    let settings = Settings {
        gear_ratio: 1.4,
        ..Default::default()
    };
    assert_eq!(settings.order, 9);
    let csv = csv();
    let car = profile();
    let baseline = calculate(&csv, &car, &settings).unwrap();
    for order in 1..=19 {
        let fitted = calculate(
            &csv,
            &car,
            &Settings {
                order,
                ..settings.clone()
            },
        )
        .unwrap();
        assert_eq!(fitted.order, order);
        assert_eq!(fitted.points.len(), baseline.points.len());
        for (point, expected) in fitted.points.iter().zip(&baseline.points) {
            for (actual, reference) in point.iter().zip(expected) {
                assert!((actual - reference).abs() < 1e-6, "order {order}");
            }
        }
    }
}

#[test]
fn high_orders_match_python_on_the_same_pull_at_three_sample_rates() {
    // Frozen Python DynoCapture, imperial units. Its polyfit drops one mode
    // for the first two cases and two for the third. The cut depends on both
    // the sampling rate and the order, even with the same six-second pull.
    for (step_ms, order, hp, torque) in [
        (50, 19, 535.10348, 664.41614),
        (10, 18, 871.37119, 759.37377),
        (5, 19, 782.88028, 682.44554),
    ] {
        let mut input = String::from("Time (msec),RPM,Throttle\n");
        for ms in (0..=6000).step_by(step_ms) {
            let x = f64::from(ms) / 50.;
            let rpm = 2100. + 33. * x + 94. * (x / 21.).sin() + 9. * (x / 3.).sin();
            input.push_str(&format!("{},{rpm},100\n", 123456700 + ms));
        }
        let settings = Settings {
            gear_ratio: 1.4,
            order,
            ..Default::default()
        };
        let run = calculate(&input, &profile(), &settings).unwrap();
        assert_eq!(run.points.len(), 601);
        assert_eq!(run.order, order);
        assert!((run.max_power.0 - hp).abs() < 0.05, "{:?}", run.max_power);
        assert!(
            (run.max_torque.0 - torque).abs() < 0.05,
            "{:?}",
            run.max_torque
        );
    }
}

#[test]
fn malformed_samples_and_impossible_ranges_are_rejected() {
    assert!(
        calculate(
            &csv(),
            &profile(),
            &Settings {
                order: 20,
                ..Default::default()
            }
        )
        .is_err()
    );
    for text in [
        "Time,Seconds,RPM\n1,2,3\n",
        "Time,RPM,Throttle\n1,inf,100\n",
        "Time,RPM,Throttle\n0,6000,100\n",
        "Time,RPM,Throttle\n1,3000,99\n0,2000,100\n",
    ] {
        assert!(calculate(text, &profile(), &Settings::default()).is_err());
    }
    assert!(
        calculate(
            &csv(),
            &profile(),
            &Settings {
                rpm_min: 9000.,
                ..Default::default()
            }
        )
        .is_err()
    );
    assert!(
        calculate(
            &csv(),
            &profile(),
            &Settings {
                gear_ratio: 0.,
                ..Default::default()
            }
        )
        .is_err()
    );
    assert!(Run::parse("Unknown\t9\t10\t1000\t200\t1000\n1000,10,200\n").is_err());
}

#[test]
fn analysis_uses_original_timestamps_and_declared_units_without_csv_resampling() {
    let mut input =
        String::from("Time (ms),Engine [P8] (rpm),Throttle [P13] (%),Speed [P9] (km/h)\n");
    for i in 0..30 {
        let speed = if i == 4 {
            String::new()
        } else {
            (i * 5).to_string()
        };
        input.push_str(&format!(
            "{},{},100,{}\n",
            32500 + i * 100,
            2100 + i * 100,
            speed
        ));
    }
    let data = suite_engine::logger::Recording::from_csv(&input).unwrap();
    let t = Action::Et {
        csv: String::new(),
        kmh: false,
    }
    .run_interval(&data)
    .unwrap();
    let Reply::Et(timer) = t else { panic!() };
    assert_eq!(
        (timer.start_ms, timer.zero_to_sixty_s, timer.missing),
        (32500., Some(2.), 1)
    );
    let expected = calculate(&input, &profile(), &Settings::default()).unwrap();
    let actual = Action::Calculate {
        csv: String::new(),
        profile: profile(),
        settings: Settings::default(),
    }
    .run_interval(&data)
    .unwrap();
    let Reply::Run(run) = actual else { panic!() };
    assert_eq!(run.points, expected.points);
}

#[test]
fn elapsed_prefers_explicit_speed_units_and_requires_a_launch() {
    let csv = "time (s),Speed [P9] (km/h)\n1,0\n2,75\n3,102\n";
    assert_eq!(elapsed(csv, false).unwrap().zero_to_sixty_s, Some(2.));
    assert_eq!(
        elapsed("Time,P9\n1,69\n2,75\n", false)
            .unwrap()
            .zero_to_sixty_s,
        None
    );
    assert_eq!(
        elapsed("Time,Speed (mph) [P9]\n0,0\n1000,61\n", true)
            .unwrap()
            .zero_to_sixty_s,
        Some(1.)
    );
}
