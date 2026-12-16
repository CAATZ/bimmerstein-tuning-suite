use suite_engine::{analysis::afr::compare, logger::Sample};

#[test]
fn afr_distribution_keeps_decimal_edges_in_the_upper_bin() {
    for (actual, target, bin) in [
        (14.7, 14.5, 3), // binary subtraction is just below +0.2
        (14.6, 14.8, 2), // and just below -0.2
        (14.0, 14.5, 1),
        (15.0, 14.5, 4),
        (14.6999999999, 14.5, 2),
        (14.5999999999, 14.8, 1),
        (13.9999999999, 14.5, 0),
        (14.9999999999, 14.5, 3),
    ] {
        let sample = Sample {
            timestamp_ms: 0.,
            values: [("A".into(), actual), ("T".into(), target)].into(),
        };
        let r = compare([&sample], "A", "T").unwrap();
        assert_eq!(r.distribution[bin], 1, "{actual} minus {target}");
        assert_eq!(r.mean_afr_error, Some(actual - target));
    }
}

#[test]
fn afr_pairs_preserve_sample_order_and_ignore_missing_values() {
    let samples = [
        Sample {
            timestamp_ms: 0.,
            values: [("P58".into(), 13.4), ("P60".into(), 13.)].into(),
        },
        Sample {
            timestamp_ms: 10.,
            values: [("P58".into(), 12.4)].into(),
        },
        Sample {
            timestamp_ms: 20.,
            values: [("P58".into(), 14.1), ("P60".into(), 14.2)].into(),
        },
    ];
    let r = compare(&samples, "P58", "P60").unwrap();
    assert_eq!((r.total, r.paired), (3, 2));
    assert!((r.mean_absolute_error.unwrap() - 0.25).abs() < 1e-12);
    assert!((r.mean_actual.unwrap() - 13.75).abs() < 1e-12);
    assert!((r.mean_target.unwrap() - 13.6).abs() < 1e-12);
    assert_eq!(r.distribution, [0, 0, 1, 1, 0]);
    assert_eq!(r.points, [(13., 13.4), (14.2, 14.1)]);
    assert!((r.mean_afr_error.unwrap() - 0.15).abs() < 1e-12);
    assert_eq!(
        compare(&samples, "Missing", "P60").unwrap().mean_afr_error,
        None
    );
    assert!(compare(&samples, "P60", "P60").is_err());
}
