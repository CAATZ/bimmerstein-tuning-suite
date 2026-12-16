//! Offline image checksum verification and candidate correction.
//!
//! Caller supplies the family from the matched definition (MS41) or a
//! unique image identity (MS42/MS43). No path opening or mutation of inputs.
mod ms41;
mod ms4x;

use std::borrow::Cow;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Family {
    Ms41,
    Ms42,
    Ms43,
}

#[derive(Debug, serde::Serialize)]
pub struct Region {
    pub name: &'static str,
    pub status: &'static str,
    pub detail: String,
}

#[derive(Debug)]
pub struct Report {
    pub regions: Vec<Region>,
    pub ms41_calibration_entries: usize,
}

/// A store actually changed during correction, in dependency order.
pub struct Correction {
    pub name: &'static str,
    pub address: usize,
    pub stored: u32,
    pub expected: u32,
}

impl Report {
    pub fn ok(&self) -> bool {
        !self.regions.is_empty()
            && !self
                .regions
                .iter()
                .any(|r| matches!(r.status, "mismatch" | "unavailable"))
    }
}

/// MS41 needs an explicit definition binding. File size alone is never enough.
pub fn detect(data: &[u8]) -> Option<Family> {
    let (ms42, ms43) = match data.len() {
        ms4x::FULL => (
            &data[0x50048..0x5004e] == b"111011",
            &data[0x6ffcc..0x6ffd2] == b"111430",
        ),
        0x8000 => (&data[0x20..0x26] == b"111011", false),
        0x10000 => (false, &data[0x20..0x26] == b"111430"),
        _ => return None,
    };
    match (ms42, ms43) {
        (true, false) => Some(Family::Ms42),
        (false, true) => Some(Family::Ms43),
        _ => None,
    }
}

/// A compatible ID and readable monitor descriptor are necessary. Only the
/// caller can establish that this is the actual program paired with the tune.
pub fn validate_reference(partial: &[u8], full: &[u8]) -> Result<(), String> {
    if partial.len() != 0x10000 || detect(partial) != Some(Family::Ms43) {
        return Err("A checksum reference applies only to a 64 KiB MS43 calibration.".into());
    }
    ms4x::monitor(partial, true, Some(full))?;
    Ok(())
}

pub fn report(family: Family, data: &[u8], reference: Option<&[u8]>) -> Report {
    inspect(family, data, reference, false, true).report
}

/// Correct only a private copy. Validate again because a CRC can cover the
/// just-written monitor and a corrupt descriptor may create a dependency cycle.
pub fn correct(family: Family, data: &[u8], reference: Option<&[u8]>) -> Result<Vec<u8>, String> {
    correct_with_changes(family, data, reference).map(|(bytes, _)| bytes)
}

pub fn correct_with_changes(
    family: Family,
    data: &[u8],
    reference: Option<&[u8]>,
) -> Result<(Vec<u8>, Vec<Correction>), String> {
    candidate(family, data, reference, true)
}

/// Explicit MS41 program opt-out for callers that leave the program untouched.
pub fn correct_ms41(data: &[u8], include_program: bool) -> Result<Vec<u8>, String> {
    candidate(Family::Ms41, data, None, include_program).map(|(bytes, _)| bytes)
}

pub fn report_ms41(data: &[u8], include_program: bool) -> Report {
    inspect(Family::Ms41, data, None, false, include_program).report
}

fn candidate(
    family: Family,
    data: &[u8],
    reference: Option<&[u8]>,
    program: bool,
) -> Result<(Vec<u8>, Vec<Correction>), String> {
    let scan = inspect(family, data, reference, true, program);
    if let Some(region) = scan
        .report
        .regions
        .iter()
        .find(|r| r.status == "unavailable")
    {
        return Err(format!(
            "{} checksum unavailable. {}",
            region.name, region.detail
        ));
    }
    // MS41 stores are independent. MS42/43 CRCs may cover the updated monitor.
    if family != Family::Ms41
        && !scan.report.ok()
        && !inspect(family, &scan.data, reference, false, program)
            .report
            .ok()
    {
        return Err("Checksum descriptors do not produce a consistent image.".into());
    }
    Ok((scan.data.into_owned(), scan.changes))
}

fn inspect<'a>(
    family: Family,
    bytes: &'a [u8],
    reference: Option<&[u8]>,
    repair: bool,
    program: bool,
) -> Scan<'a> {
    let mut scan = Scan {
        family,
        data: Cow::Borrowed(bytes),
        report: Report {
            regions: Vec::new(),
            ms41_calibration_entries: 0,
        },
        changes: Vec::new(),
        repair,
    };
    match family {
        Family::Ms41 if matches!(bytes.len(), 0x6000 | 0x40000) => ms41::scan(&mut scan, program),
        Family::Ms42 | Family::Ms43 if detect(bytes) == Some(family) => {
            ms4x::scan(&mut scan, family, reference)
        }
        _ => scan.record(
            "Image",
            "unavailable",
            "Image size or hardware ID does not match the requested family.",
        ),
    }
    scan
}

type Checked<T> = Result<T, &'static str>;

struct Slot {
    at: usize,
    expected: u32,
    width: usize,
}

impl Slot {
    fn crc(at: usize, expected: u16) -> Self {
        Self {
            at,
            expected: u32::from(expected),
            width: 2,
        }
    }
}

struct Scan<'a> {
    family: Family,
    data: Cow<'a, [u8]>,
    report: Report,
    changes: Vec<Correction>,
    repair: bool,
}

impl Scan<'_> {
    fn record(&mut self, name: &'static str, status: &'static str, detail: impl Into<String>) {
        self.report.regions.push(Region {
            name,
            status,
            detail: detail.into(),
        });
    }

    // Slot constructors have already checked the store bounds for this image.
    fn compare(&mut self, name: &'static str, slot: &Slot) -> (bool, u32) {
        let range = slot.at..slot.at + slot.width;
        let mut stored = [0; 4];
        stored[..slot.width].copy_from_slice(&self.data[range.clone()]);
        let stored = u32::from_le_bytes(stored);
        if self.repair && stored != slot.expected {
            self.changes.push(Correction {
                name,
                address: slot.at,
                stored,
                expected: slot.expected,
            });
            self.data.to_mut()[range].copy_from_slice(&slot.expected.to_le_bytes()[..slot.width]);
        }
        (stored == slot.expected, stored)
    }

    fn slot(&mut self, name: &'static str, result: Checked<Slot>) {
        match result {
            Err(e) => self.record(name, "unavailable", e),
            Ok(slot) => {
                let (ok, stored) = self.compare(name, &slot);
                let width = slot.width * 2;
                let expected = slot.expected;
                let detail = if self.family == Family::Ms41 {
                    format!("stored 0x{stored:04X} / calc 0x{expected:04X}")
                } else {
                    format!("stored {stored:0width$X} / calculated {expected:0width$X}")
                };
                self.record(name, if ok { "ok" } else { "mismatch" }, detail);
            }
        }
    }
}

fn read<const N: usize>(d: &[u8], at: usize) -> Checked<[u8; N]> {
    d.get(at..)
        .and_then(|s| s.first_chunk())
        .copied()
        .ok_or("Checksum descriptor is outside the image.")
}
fn word(d: &[u8], at: usize) -> Checked<u16> {
    Ok(u16::from_le_bytes(read(d, at)?))
}
fn pointer(d: &[u8], at: usize) -> Checked<usize> {
    Ok(u32::from_le_bytes(read(d, at)?) as usize)
}

// Reflected CRC-16, polynomial 0xA001. Each region supplies its own starting value.
fn crc16(seed: u16, data: &[u8]) -> u16 {
    // Slice by eight. Row k is the CRC contribution of a byte followed by
    // k zero bytes. This keeps the full-image check off the bytewise chain.
    const TABLE: [[u16; 256]; 8] = {
        let mut entries = [[0u16; 256]; 8];
        let mut i = 0;
        while i < 256 {
            let mut v = i as u16;
            let mut row = 0;
            while row < 8 {
                let mut bit = 0;
                while bit < 8 {
                    v = (v >> 1) ^ if v & 1 != 0 { 0xa001 } else { 0 };
                    bit += 1;
                }
                entries[row][i] = v;
                row += 1;
            }
            i += 1;
        }
        entries
    };
    let (blocks, tail) = data.as_chunks::<8>();
    let mut crc = seed;
    for block in blocks {
        let [lo, hi] = crc.to_le_bytes();
        crc = TABLE[7][usize::from(block[0] ^ lo)]
            ^ TABLE[6][usize::from(block[1] ^ hi)]
            ^ TABLE[5][usize::from(block[2])]
            ^ TABLE[4][usize::from(block[3])]
            ^ TABLE[3][usize::from(block[4])]
            ^ TABLE[2][usize::from(block[5])]
            ^ TABLE[1][usize::from(block[6])]
            ^ TABLE[0][usize::from(block[7])];
    }
    tail.iter().fold(crc, |n, byte| {
        (n >> 8) ^ TABLE[0][usize::from(*byte ^ n as u8)]
    })
}

#[test]
fn crc16_matches_bitwise_for_arbitrary_seeds_tails_and_split_regions() {
    let data: Vec<u8> = (0..=256).map(|i| (i * 73 + 29) as u8).collect();
    for seed in [0, 0xffff, 0x1234, 0xa501] {
        let mut expected = seed;
        for len in 0..=data.len() {
            let (first, second) = data[..len].split_at(len / 2);
            assert_eq!(crc16(seed, &data[..len]), expected);
            assert_eq!(crc16(crc16(seed, first), second), expected);
            if let Some(&byte) = data.get(len) {
                expected ^= u16::from(byte);
                for _ in 0..8 {
                    expected = (expected >> 1) ^ if expected & 1 != 0 { 0xa001 } else { 0 };
                }
            }
        }
    }
}
