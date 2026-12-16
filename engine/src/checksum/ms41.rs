//! MS41 exclusive program endpoints refer to logical addresses. The checksum
//! table links themselves are relative to its file location.
use super::{Checked, Scan, Slot, crc16, pointer, word};

fn program(d: &[u8]) -> Checked<Slot> {
    let a = pointer(d, 0x634e)?;
    let b = pointer(d, 0x6352)?;
    let c = pointer(d, 0x6356)?;
    if !(0x2101..=0x4000).contains(&a)
        || !(0x4001..=0x8000).contains(&b)
        || !(0x20001..=0x40000).contains(&c)
    {
        return Err("Invalid MS41 program checksum bounds.");
    }
    let mut crc = crc16(word(d, 0x6066)?.swap_bytes(), &d[0x6100..0x4000 + a]);
    crc = crc16(crc, &d[..b - 0x4000]);
    for bank in (0x20000..c).step_by(0x4000) {
        let offset = bank ^ 0x4000;
        let length = 0x4000.min(c - bank);
        crc = crc16(crc, &d[offset..offset + length]);
    }
    Ok(Slot::crc(0x6050, crc))
}

// Reject the entire chain on a broken link. No partial list of slots is usable.
fn calibration(d: &[u8]) -> Checked<Vec<Slot>> {
    const INVALID: &str = "No calibration checksum table could be read.";
    let window = if d.len() == 0x40000 {
        0x10000..0x18000
    } else {
        0..d.len()
    };
    let base = window.start
        + d[window.clone()]
            .windows(4)
            .position(|b| b == [0x4e, 0, 0xff, 0xff])
            .ok_or(INVALID)?;
    let seed = word(&d[..window.end], base + 14)
        .map_err(|_| INVALID)?
        .swap_bytes();
    let mut at = base;
    let mut entries = Vec::new();
    while at + 2 <= window.end {
        let link = word(d, at)?;
        if link == u16::MAX {
            return Ok(entries);
        }
        let store = base + usize::from(link);
        if entries.len() == 20 || store < at + 2 || store + 2 > window.end {
            break;
        }
        entries.push(Slot::crc(store, crc16(seed, &d[at..store])));
        at = store + 2;
    }
    Err(INVALID)
}

pub(super) fn scan(s: &mut Scan, include_program: bool) {
    let full = s.data.len() == 0x40000;
    let absent = "Not present in a 24 KiB read.";
    if full {
        s.slot(
            "Boot",
            Ok(Slot::crc(0x5c80, crc16(0x4711, &s.data[0x4000..0x5c14]))),
        );
        if include_program {
            s.slot("Program", program(&s.data));
        } else {
            s.record("Program", "n/a", "Program correction disabled.");
        }
    } else {
        s.record("Boot", "n/a", absent);
        s.record("Program", "n/a", absent);
    }
    match calibration(&s.data) {
        Ok(entries) => {
            s.report.ms41_calibration_entries = entries.len();
            let mut valid = 0;
            for slot in &entries {
                if s.compare("Calibration", slot).0 {
                    valid += 1;
                }
            }
            let status = if valid == entries.len() {
                "ok"
            } else {
                "mismatch"
            };
            s.record("Calibration", status, format!("{valid}/{}", entries.len()));
        }
        // As in the Python manager, leave an incomplete table untouched and
        // report failed verification while allowing the remaining image to save.
        Err(err) => s.record("Calibration", "mismatch", err),
    }
    if full {
        let state = match s.data[0x605c] {
            0x30 => "on",
            0xff => "off",
            _ => "unknown",
        };
        s.record("Verify switch", state, "");
    } else {
        s.record("Verify switch", "n/a", absent);
    }
}
