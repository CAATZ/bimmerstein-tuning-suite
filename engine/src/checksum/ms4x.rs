//! MS42 and MS43 CRC ranges have inclusive ends. MS43 monitor ranges instead
//! contain little-endian words and use an exclusive stop.
use super::{Checked, Family, Family::*, Scan, Slot, crc16, detect, pointer, word};

pub(super) const FULL: usize = 0x80000;
const INVALID: &str = "Checksum descriptor points outside the image or has a reversed range.";

fn calibration(family: Family) -> std::ops::Range<usize> {
    match family {
        Ms42 => 0x48000..0x50000,
        Ms43 => 0x70000..0x80000,
        Ms41 => unreachable!("MS41 has its own calibration layout"),
    }
}

fn address(family: Family, offset: usize, partial: bool) -> Checked<usize> {
    let offset = if family == Ms43 && (0x90000..0xf0000).contains(&offset) {
        offset - 0x80000
    } else {
        offset
    };
    if partial {
        let cal = calibration(family);
        if !cal.contains(&offset) {
            return Err("Checksum range points outside the calibration.");
        }
        return Ok(offset - cal.start);
    }
    if offset >= FULL {
        return Err(INVALID);
    }
    Ok(offset)
}

fn covered(d: &[u8], start: usize, stop: usize, store: usize, width: usize) -> Checked<&[u8]> {
    if start < stop && start < store + width && stop > store {
        return Err("Checksum range includes its own stored value.");
    }
    d.get(start..stop).ok_or(INVALID)
}

fn boot(d: &[u8]) -> Checked<Slot> {
    let start = pointer(d, 0x3c28)?;
    let stop = pointer(d, 0x3c2c)?.checked_add(1).ok_or(INVALID)?;
    if stop <= start {
        return Err(INVALID);
    }
    let data = covered(d, start, stop, 0x3c24, 2)?;
    Ok(Slot::crc(0x3c24, crc16(word(d, 0x3fe6)?, data)))
}

fn descriptor(d: &[u8], family: Family, cal: bool) -> Checked<Slot> {
    let partial = d.len() != FULL;
    let (store, seed_at) = if partial {
        (if family == Ms43 { 0x3fe0 } else { 0x7ee0 }, 12)
    } else if family == Ms42 {
        let at = if cal { 0x502f2 } else { 0x502ce };
        (pointer(d, at)? & 0xffffff, pointer(d, at + 4)?)
    } else {
        let (store, at) = if cal {
            (0x73fe0, 0x6ed5a)
        } else {
            (0x6fde0, 0x6ed42)
        };
        (store, address(family, pointer(d, at)?, false)?)
    };
    if cal {
        let area = if partial {
            0..d.len()
        } else {
            calibration(family)
        };
        if store < area.start || store + 2 > area.end {
            return Err("Calibration checksum storage is outside the calibration.");
        }
    } else if family == Ms42
        && !(0x11000..=0x3fffe).contains(&store)
        && !(0x5002c..=0x7fffe).contains(&store)
    {
        return Err("Program checksum storage is outside the program.");
    }
    let count = usize::from(word(d, store + 2)?);
    if count == 0 {
        return Err("Checksum descriptor has no ranges.");
    }
    let ranges = d.get(store + 4..store + 4 + 8 * count).ok_or(INVALID)?;
    let mut crc = word(d, seed_at)?;
    let mut remaining = d.len();
    for r in ranges.as_chunks::<8>().0 {
        let start = address(family, pointer(r, 0)?, partial)?;
        let end = address(family, pointer(r, 4)?, partial)?;
        if end < start {
            return Err(INVALID);
        }
        let bytes = covered(d, start, end + 1, store, 2)?;
        remaining = remaining
            .checked_sub(bytes.len())
            .ok_or("Combined checksum ranges exceed the image size.")?;
        crc = crc16(crc, bytes);
    }
    Ok(Slot::crc(store, crc))
}

fn reference_for<'a>(part: &[u8], reference: Option<&'a [u8]>) -> Checked<&'a [u8]> {
    let full =
        reference.ok_or("Select a matching MS43 full BIN for the calibration monitor checksum.")?;
    if full.len() != FULL || detect(full) != Some(Ms43) {
        return Err("The calibration monitor requires a 512 KiB MS43 full BIN.");
    }
    let software = &part[8..14];
    if !software.iter().all(u8::is_ascii_graphic) || full[0x6ffba..0x6ffc0] != *software {
        return Err("The full BIN software ID does not match this calibration.");
    }
    Ok(full)
}

pub(super) fn monitor(d: &[u8], cal: bool, reference: Option<&[u8]>) -> Checked<Slot> {
    let partial = d.len() != FULL;
    let program = if partial {
        reference_for(d, reference)?
    } else {
        d
    };
    let (store, seed, ranges) = if cal {
        (if partial { 0x2ffc } else { 0x72ffc }, 0x6fdb8, 0x6fdce)
    } else {
        (0x6fdae, 0x6fdb2, 0x6fdbe)
    };
    let mut value = pointer(program, seed)? as u32;
    for at in [ranges, ranges + 8] {
        let start = pointer(program, at)?;
        let stop = pointer(program, at + 4)?;
        if (start | stop) & 1 != 0 || stop < start {
            return Err("Monitor checksum descriptor has an invalid word range.");
        }
        let first = address(Ms43, start, partial)?;
        let last = if start == stop {
            first
        } else {
            address(Ms43, stop - 1, partial)? + 1
        };
        for &word in covered(d, first, last, store, 4)?.as_chunks::<2>().0 {
            value = value.wrapping_add(u32::from(u16::from_le_bytes(word)));
        }
    }
    Ok(Slot {
        at: store,
        expected: value,
        width: 4,
    })
}

pub(super) fn scan(s: &mut Scan, family: Family, reference: Option<&[u8]>) {
    if s.data.len() == FULL {
        s.slot("Boot", boot(&s.data));
        if family == Ms43 {
            s.slot("Program monitor", monitor(&s.data, false, None));
        }
        s.slot("Program", descriptor(&s.data, family, false));
    }
    if family == Ms43 {
        s.slot("Calibration monitor", monitor(&s.data, true, reference));
    }
    s.slot("Calibration", descriptor(&s.data, family, true));
}
