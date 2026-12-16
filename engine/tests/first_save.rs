#[path = "../../tests/parity/cal1.rs"]
mod cal1;

use std::fs;
use suite_engine::{Document, Target};

#[test]
fn save_live_edit_paste_undo_and_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cal1.bin");
    fs::write(&path, cal1::image(false)).unwrap();
    let open = || cal1::open(fs::read(&path).unwrap()).unwrap();
    let mut rom = open();
    let cell = Target::Cell(1, 0);
    assert_eq!(rom.read(cell).unwrap().text, "-1.50");

    rom.save(Some((cell, "6.00")), |bytes| fs::write(&path, bytes))
        .unwrap();
    let mut expected = cal1::image(false);
    expected[0x142] = 40;
    assert!(fs::read(&path).unwrap() == expected);
    assert_eq!(rom.read(cell).unwrap().original, "6.00");
    assert!(!rom.dirty());

    rom.paste(cell, "[Selection3D]\n6.75").unwrap();
    assert_eq!(&rom.bytes()[0x140..0x144], &[10, 20, 41, 40]);
    assert!(rom.dirty());
    assert!(fs::read(&path).unwrap() == expected);
    rom.undo().unwrap();
    assert_eq!(rom.bytes(), expected);
    assert!(!rom.dirty());
    assert_eq!(open().bytes(), expected);
}

#[test]
fn invalid_and_failed_saves_leave_history_and_baseline_alone() {
    let mut rom = Document::new(cal1::image(false), cal1::ignition()).unwrap();
    let rpm = Target::X(0);
    for text in ["invalid", "NaN", "inf", ""] {
        assert!(
            rom.save(Some((rpm, text)), |_| panic!("unexpected write"))
                .is_err()
        );
    }
    assert!(!rom.dirty());
    rom.edit(Target::Y(1), "3").unwrap();
    let before = rom.bytes().to_vec();
    assert!(
        rom.save(Some((rpm, "2240")), |_| Err(
            std::io::ErrorKind::PermissionDenied.into()
        ))
        .is_err()
    );
    assert_eq!(rom.bytes(), before);
    assert_eq!(rom.read(rpm).unwrap().original, "1600");
    rom.undo().unwrap();
    assert!(!rom.dirty());

    let mut expected = cal1::image(false);
    expected[0x200] = 70;
    rom.save(Some((rpm, "2240")), |bytes| {
        assert_eq!(bytes, expected);
        Ok(())
    })
    .unwrap();
    assert_eq!(rom.read(rpm).unwrap().original, "2240");
    rom.undo().unwrap();
    assert!(rom.dirty());
    assert_eq!(rom.bytes(), cal1::image(false));
}

#[test]
fn paste_is_one_bounded_operation_in_display_units() {
    let mut rom = Document::new(cal1::image(true), cal1::ignition()).unwrap();
    let start = Target::Cell(0, 0);
    assert!(rom.paste(start, "6\tbroken").is_err());
    assert!(!rom.dirty());
    assert!(!rom.can_undo());
    rom.paste(start, "[Selection3D]\r\n6.375\tx\r\n\t7.125\t1000")
        .unwrap();
    // Inverse is 40.5 and 41.5. Round to even, as in the reference.
    assert_eq!(&rom.bytes()[0x140..0x144], &[40, 99, 30, 42]);
    rom.undo().unwrap();
    assert_eq!(rom.bytes(), cal1::image(true));
    assert!(!rom.can_undo());
}

#[test]
fn reject_bad_schema_and_indices_before_access() {
    assert!(Document::new(vec![0; 0x211], cal1::ignition()).is_err());
    let mut table = cal1::ignition();
    table.values.address = usize::MAX;
    assert!(Document::new(cal1::image(false), table).is_err());
    let mut rom = Document::new(cal1::image(false), cal1::ignition()).unwrap();
    for target in [Target::Cell(0, 2), Target::X(2), Target::Y(usize::MAX)] {
        assert!(rom.edit(target, "3").is_err());
    }
    assert!(!rom.dirty());
}

#[test]
fn switch_presets_and_table_history_share_one_saved_image() {
    let mut doc =
        Document::with_tables(cal1::image(false), vec![cal1::ignition(), cal1::feature()]).unwrap();
    let target = Target::Cell(0, 0);
    assert_eq!(doc.read_from(1, target).unwrap().text, "On");
    doc.edit(Target::X(0), "2240").unwrap();
    assert!(doc.table_dirty(0));
    assert!(!doc.table_dirty(1));
    doc.select(1).unwrap();
    assert!(doc.select(usize::MAX).is_err());
    assert_eq!(doc.active(), 1);
    assert!(!doc.can_undo());
    assert!(doc.edit(target, "3").is_err());
    assert!(doc.edit(target, "Missing").is_err());
    assert!(doc.edit_raw(target, 2).is_err());
    doc.edit(target, "Off").unwrap();
    assert_eq!(doc.read(target).unwrap().raw, Some(255));
    doc.undo().unwrap();
    assert_eq!(doc.bytes()[0x300], 2);
    assert!(doc.dirty());
    doc.redo().unwrap();
    let mut expected = cal1::image(false);
    expected[0x200] = 70;
    expected[0x300] = 0xff;
    doc.save(None, |candidate| {
        assert_eq!(candidate, expected);
        Ok(())
    })
    .unwrap();
    assert!(!doc.dirty());
    assert_eq!(doc.read(target).unwrap().original, "Off");
    doc.select(0).unwrap();
    doc.undo().unwrap();
    assert_eq!(doc.bytes()[0x200], 50);
    assert_eq!(doc.bytes()[0x300], 255);
    assert!(doc.can_redo());
    doc.edit(target, "18").unwrap();
    assert!(!doc.can_redo());
}
