//! Generated images and independent known values for the offline checksum engines.
use suite_engine::checksum::{
    Family::*, correct, correct_ms41, detect, report, report_ms41, validate_reference,
};

fn put(data: &mut [u8], at: usize, words: &[u32]) {
    for (out, n) in data[at..].as_chunks_mut::<4>().0.iter_mut().zip(words) {
        out.copy_from_slice(&n.to_le_bytes());
    }
}

fn ms41_full() -> Vec<u8> {
    let mut bytes = vec![0xff; 0x40000];
    put(&mut bytes, 0x634e, &[0x2103, 0x4003, 0x20003]);
    bytes[0x6066..0x6068].copy_from_slice(b"10");
    for (pos, first) in [(0x6100, 0x12), (0, 0x34), (0x24000, 0x56)] {
        bytes[pos] = first;
        bytes[pos + 3] = 0;
    }
    bytes[0x14000..0x14004].copy_from_slice(&[0x4e, 0, 0xff, 0xff]);
    bytes
}

#[test]
fn ms41_program_endpoints_are_exclusive_and_banks_are_swapped() {
    for (index, expected) in [
        (None, 0xa6c3_u16),
        (Some(0x6102), 0x66d3),
        (Some(2), 0x5ac2),
        (Some(0x24002), 0x6602),
    ] {
        let mut bytes = ms41_full();
        if let Some(i) = index {
            bytes[i] = 0xfe;
        }
        assert_eq!(detect(&bytes), None);
        let out = correct(Ms41, &bytes, None).unwrap();
        assert_eq!(&out[0x6050..0x6052], expected.to_le_bytes());
        assert_eq!(out[0x605c], bytes[0x605c]);
        let result = report(Ms41, &out, None);
        assert!(result.ok());
        assert_eq!(result.regions[3].status, "off");
        assert!(correct(Ms41, &out, None).unwrap() == out);
    }
}

#[test]
fn ms41_explicit_program_opt_out_preserves_only_the_requested_region() {
    let mut bytes = ms41_full();
    bytes[0x605c] = 0x30;
    put(&mut bytes, 0x634e, &[0]);
    assert!(correct(Ms41, &bytes, None).is_err());
    let out = correct_ms41(&bytes, false).unwrap();
    let result = report_ms41(&out, false);
    assert!(result.ok());
    assert_eq!(result.regions[1].status, "n/a");
    assert_eq!(result.regions[3].status, "on");
    assert_eq!(&out[0x6050..0x6052], &bytes[0x6050..0x6052]);
    assert!(!report(Ms41, &out, None).ok());
}

#[test]
fn ms41_invalid_program_bounds_prevent_correction() {
    for (index, end) in [
        (0, 0x2100),
        (0, 0x4001),
        (1, 0x4000),
        (1, 0x8001),
        (2, 0x20000),
        (2, 0x40001),
    ] {
        let mut bytes = ms41_full();
        put(&mut bytes, 0x634e + index * 4, &[end]);
        assert_eq!(report(Ms41, &bytes, None).regions[1].status, "unavailable");
        assert!(correct(Ms41, &bytes, None).is_err());
    }
}

#[test]
fn ms41_missing_or_incomplete_calibration_table_is_reported_without_partial_writes() {
    let mut partial = vec![0; 0x6000];
    assert!(!report(Ms41, &partial, None).ok());
    assert!(correct(Ms41, &partial, None).unwrap() == partial);
    partial[0x5ffc..].copy_from_slice(&[0x4e, 0, 0xff, 0xff]);
    assert!(!report(Ms41, &partial, None).ok());
    assert!(correct(Ms41, &partial, None).unwrap() == partial);
    partial[..4].copy_from_slice(&[0x4e, 0, 0xff, 0xff]);
    for link in [0xfffe_u16, 0x4e, 0x50, 0x51, 0x5ffe] {
        partial[0x50..0x52].copy_from_slice(&link.to_le_bytes());
        assert!(!report(Ms41, &partial, None).ok());
        assert!(correct(Ms41, &partial, None).unwrap() == partial);
    }
    partial[0x50..0x52].copy_from_slice(&0xffff_u16.to_le_bytes());
    let fixed = correct(Ms41, &partial, None).unwrap();
    let regions = report(Ms41, &fixed, None).regions;
    assert_eq!(regions[0].status, "n/a");
    assert_eq!(regions[2].detail, "1/1");

    // Boot and program correction still run when the calibration table is absent.
    let mut full = ms41_full();
    full[0x14000..0x14004].fill(0xff);
    let fixed = correct(Ms41, &full, None).unwrap();
    let result = report(Ms41, &fixed, None);
    assert!(!result.ok());
    assert_eq!(result.regions[0].status, "ok");
    assert_eq!(result.regions[1].status, "ok");
    assert!(fixed[0x10000..0x18000] == full[0x10000..0x18000]);
}

fn partial(ms43: bool) -> Vec<u8> {
    let (size, store, base) = if ms43 {
        (0x10000, 0x3fe0, 0x70000)
    } else {
        (0x8000, 0x7ee0, 0x48000)
    };
    let mut bytes = vec![0; size];
    bytes[8..14].copy_from_slice(if ms43 { b"430055" } else { b"0110C6" });
    bytes[0x20..0x26].copy_from_slice(if ms43 { b"111430" } else { b"111011" });
    bytes[0x40..0x49].copy_from_slice(b"123456789");
    bytes[store + 2] = 1;
    put(&mut bytes, store + 4, &[base + 0x40, base + 0x48]);
    bytes
}

fn full(ms43: bool) -> Vec<u8> {
    let mut bytes = vec![0; 0x80000];
    let cal = partial(ms43);
    let base = if ms43 { 0x70000 } else { 0x48000 };
    bytes[base..base + cal.len()].copy_from_slice(&cal);
    bytes[0x11080..0x11088].copy_from_slice(b"12345678");
    bytes[0x3fe6..0x3fe8].copy_from_slice(&0x4711_u16.to_le_bytes());
    bytes[0x200..0x204].copy_from_slice(b"boot");
    put(&mut bytes, 0x3c28, &[0x200, 0x203]);
    if ms43 {
        bytes[0x6ffcc..0x6ffd2].copy_from_slice(b"111430");
        bytes[0x6ffba..0x6ffc0].copy_from_slice(b"430055");
        put(&mut bytes, 0x6fdb8, &[0xe000ffff]);
        put(&mut bytes, 0x6fdce, &[0x70040, 0x70044, 0x70044, 0x70048]);
        put(&mut bytes, 0x6ed42, &[0x91000]);
        put(&mut bytes, 0x6ed5a, &[0x7000c]);
        put(&mut bytes, 0x6fdbe, &[0x91080, 0x91084, 0x91084, 0x91088]);
        bytes[0x6fde2] = 2;
        put(&mut bytes, 0x6fde4, &[0x91080, 0x91087, 0xefdae, 0xefdb1]);
    } else {
        bytes[0x50048..0x5004e].copy_from_slice(b"111011");
        put(&mut bytes, 0x502ce, &[0x50306, 0x11000]);
        put(&mut bytes, 0x502f2, &[0x4fee0, 0x4800c]);
        bytes[0x50308] = 1;
        put(&mut bytes, 0x5030a, &[0x11080, 0x11087]);
    }
    bytes
}

// Compute bit by bit independently of the table-driven implementation.
fn crc(mut n: u16, bytes: &[u8]) -> [u8; 2] {
    for &b in bytes {
        n ^= b as u16;
        for _ in 0..8 {
            n = (n >> 1) ^ if n & 1 != 0 { 0xa001 } else { 0 };
        }
    }
    n.to_le_bytes()
}

#[test]
fn ms42_ms43_full_and_partial_byte_exact_monitor_before_crc() {
    for family in [Ms42, Ms43] {
        let is43 = family == Ms43;
        let base = if is43 { 0x70000 } else { 0x48000 };
        let full = full(is43);
        let part = partial(is43);
        let reference = is43.then_some(full.as_slice());
        assert_eq!(detect(&part), Some(family));
        assert_eq!(detect(&full), Some(family));
        let store = if is43 { 0x3fe0 } else { 0x7ee0 };
        let mut expected_cal = part.clone();
        let seed = u16::from_le_bytes([part[12], part[13]]);
        expected_cal[store..store + 2].copy_from_slice(&crc(seed, b"123456789"));
        let words = 0x3231_u32 + 0x3433 + 0x3635 + 0x3837;
        if is43 {
            expected_cal[0x2ffc..0x3000].copy_from_slice(&(0xe000ffff + words).to_le_bytes());
        }
        let actual = correct(family, &part, reference).unwrap();
        assert!(expected_cal == actual);
        assert!(report(family, &actual, reference).ok());
        let mut expected = full.clone();
        expected[base..base + part.len()].copy_from_slice(&expected_cal);
        expected[0x3c24..0x3c26].copy_from_slice(&crc(0x4711, b"boot"));
        let mut covered = b"12345678".to_vec();
        if is43 {
            expected[0x6fdae..0x6fdb2].copy_from_slice(&words.to_le_bytes());
            covered.extend_from_slice(&words.to_le_bytes());
        }
        let at = if is43 { 0x6fde0 } else { 0x50306 };
        expected[at..at + 2].copy_from_slice(&crc(0, &covered));
        let actual = correct(family, &full, None).unwrap();
        assert!(expected == actual);
        assert!(report(family, &actual, None).ok());
    }
}

#[test]
fn missing_or_wrong_ms43_reference_cannot_repair_partial() {
    let bytes = partial(true);
    let result = report(Ms43, &bytes, None);
    assert_eq!(result.regions[0].status, "unavailable");
    assert_eq!(result.regions[1].status, "mismatch");
    assert!(correct(Ms43, &bytes, None).is_err());
    assert!(validate_reference(&bytes, &full(true)).is_ok());
    for mut reference in [full(true), full(false), vec![0; 40]] {
        if detect(&reference) == Some(Ms43) {
            reference[0x6ffba] = b'9';
        }
        assert!(validate_reference(&bytes, &reference).is_err());
        assert!(correct(Ms43, &bytes, Some(&reference)).is_err());
    }
    let mut reference = full(true);
    put(&mut reference, 0x6fdce, &[0x70041]);
    assert!(validate_reference(&bytes, &reference).is_err());
    assert!(correct(Ms43, &bytes, Some(&reference)).is_err());
}

#[test]
fn ms43_same_id_different_monitor_changes_both_monitor_and_dependent_crc() {
    let mut bytes = partial(true);
    put(&mut bytes, 0x3fe4, &[0x70040, 0x72fff]);
    let mut reference = full(true);
    let out = correct(Ms43, &bytes, Some(&reference)).unwrap();
    put(&mut reference, 0x6fdb8, &[u32::MAX]);
    let other = correct(Ms43, &bytes, Some(&reference)).unwrap();
    assert_ne!(&out[0x2ffc..0x3000], &other[0x2ffc..0x3000]);
    assert_ne!(&out[0x3fe0..0x3fe2], &other[0x3fe0..0x3fe2]);
    assert_eq!(
        &other[0x2ffc..0x3000],
        &(0x3231_u32 + 0x3433 + 0x3635 + 0x3837 - 1).to_le_bytes()
    );
    assert_eq!(
        &other[0x3fe0..0x3fe2],
        &crc(
            u16::from_le_bytes([bytes[12], bytes[13]]),
            &other[0x40..0x3000]
        )
    );
    assert!(!report(Ms43, &out, Some(&reference)).ok());
}

#[test]
fn malformed_descriptors_and_ambiguous_identity_return_no_candidate() {
    let mut ambiguous = full(true);
    ambiguous[0x50048..0x5004e].copy_from_slice(b"111011");
    for data in [
        ambiguous,
        vec![0; 0x80000],
        vec![0; 0x8000],
        vec![0; 0x40000],
        vec![],
    ] {
        assert_eq!(detect(&data), None);
        for family in [Ms41, Ms42, Ms43] {
            assert!(correct(family, &data, None).is_err());
        }
    }
    for pair in [
        [0x6ffff, 0x70000],
        [0x74000, 0x73fff],
        [0x73fdf, 0x73fe0],
        [0, u32::MAX],
    ] {
        let mut data = partial(true);
        put(&mut data, 0x3fe4, &pair);
        assert!(correct(Ms43, &data, Some(&full(true))).is_err());
    }
    let mut data = partial(false);
    data[0x7ee2] = 32;
    for i in 0..32 {
        put(&mut data, 0x7ee4 + i * 8, &[0x48000, 0x4efff]);
    }
    assert!(correct(Ms42, &data, None).is_err());
    for (offset, value) in [
        (0x3c2c, u32::MAX),
        (0x502ce, 0x11),
        (0x502d2, u32::MAX),
        (0x502f2, 0x4ffff),
        (0x502f6, u32::MAX),
        (0x50308, 0),
    ] {
        let mut data = full(false);
        put(&mut data, offset, &[value]);
        assert!(correct(Ms42, &data, None).is_err());
    }
}
