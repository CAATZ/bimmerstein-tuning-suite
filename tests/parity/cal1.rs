//! Synthetic CAL1 only. Resolved mini_defs.xml and tests/ui/conftest.py from the frozen reference.
use suite_engine::{Field, Kind, Storage, Table};

pub fn open(bytes: Vec<u8>) -> Result<suite_engine::Document, String> {
    if bytes.len() != 0x6000 || &bytes[0x10..0x12] != b"KA" {
        return Err("Expected a CAL1 test image.".into());
    }
    suite_engine::Document::with_tables(bytes, vec![ignition(), feature()])
}

pub fn ignition() -> Table {
    Table {
        cols: 2,
        rows: 2,
        kind: Kind::Map,
        locked: false,
        values: Field {
            name: "Ignition".into(),
            unit: "deg".into(),
            storage: Storage::U8,
            address: 0x140,
            step: 0.75,
            bias: -24.,
            decimals: 2,
        },
        x: Field {
            name: "RPM".into(),
            unit: "rpm".into(),
            storage: Storage::U8,
            address: 0x200,
            step: 32.,
            bias: 0.,
            decimals: 0,
        },
        y: Field {
            name: "Load".into(),
            unit: "%".into(),
            storage: Storage::U8,
            address: 0x210,
            step: 1.,
            bias: 0.,
            decimals: 0,
        },
    }
}

pub fn feature() -> Table {
    Table {
        cols: 1,
        rows: 1,
        kind: Kind::Switch(vec![(2, "On".into()), (255, "Off".into())]),
        locked: false,
        values: Field {
            name: "Feature".into(),
            unit: String::new(),
            storage: Storage::U8,
            address: 0x300,
            step: 1.,
            bias: 0.,
            decimals: 0,
        },
        x: Field::index("Column"),
        y: Field::index("Row"),
    }
}

pub fn image(second: bool) -> Vec<u8> {
    let mut bytes = vec![0; 0x6000];
    bytes[0x10..0x12].copy_from_slice(b"KA");
    bytes[0x140..0x144].copy_from_slice(&[10, if second { 99 } else { 20 }, 30, 40]);
    bytes[0x200..0x202].copy_from_slice(&[50, 60]);
    bytes[0x210..0x212].copy_from_slice(&[1, 2]);
    bytes[0x300] = 2;
    bytes
}
