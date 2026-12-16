//! A generated multi-table file. No addresses or calibration data from a vehicle.
use suite_engine::{Field, Kind, Storage, Table};

pub const NAME: &str = "Airflow transfer and correction - synthetic test - revision A.bin";

pub fn image() -> Vec<u8> {
    let mut bytes = vec![0; 0x800];
    bytes[..4].copy_from_slice(b"TEST");
    bytes[0x80..0x82].copy_from_slice(&(-1734_i16).to_le_bytes());
    for i in 0..256 {
        let raw = (i * i / 4) as u16;
        let at = 0x400 + 2 * i;
        bytes[at..at + 2].copy_from_slice(&raw.to_le_bytes());
    }
    for i in 0..64 {
        bytes[0x100 + i] = (i / 8 * 6 + i % 8 * 3) as u8;
    }
    bytes
}

fn axis(name: &str, unit: &str, points: Vec<f64>, decimals: usize) -> Field {
    Field {
        unit: unit.into(),
        storage: Storage::Fixed(points),
        decimals,
        ..Field::index(name)
    }
}

pub fn tables() -> Vec<Table> {
    let maf = Field {
        name: "MAF · Folded".into(),
        unit: "kg/h".into(),
        address: 0x400,
        step: 0.0625,
        bias: 0.,
        decimals: 2,
        storage: Storage::U16Le,
    };
    let folded = Table {
        kind: Kind::Map,
        locked: false,
        rows: 16,
        cols: 16,
        values: maf.clone(),
        x: Field::index("Column"),
        y: Field {
            step: 16.,
            ..Field::index("Row offset")
        },
    };
    let curve = Table {
        kind: Kind::Curve,
        locked: false,
        rows: 1,
        cols: 256,
        values: Field {
            name: "MAF · Curve".into(),
            ..maf
        },
        x: axis(
            "Voltage",
            "V",
            (0..256).map(|i| f64::from(i) / 51.).collect(),
            3,
        ),
        y: Field::index("Index"),
    };
    let scalar = Table {
        kind: Kind::Scalar,
        locked: false,
        rows: 1,
        cols: 1,
        values: Field {
            name: "Correction".into(),
            unit: "%".into(),
            address: 0x80,
            step: 0.001,
            bias: 0.,
            decimals: 2,
            storage: Storage::I16Le,
        },
        x: Field::index(""),
        y: Field::index(""),
    };
    let map = Table {
        kind: Kind::Map,
        locked: false,
        rows: 8,
        cols: 8,
        values: Field {
            name: "Load compensation".into(),
            unit: "%".into(),
            address: 0x100,
            step: 0.5,
            bias: -12.,
            decimals: 1,
            storage: Storage::U8,
        },
        x: axis(
            "RPM",
            "rpm",
            vec![500., 800., 1300., 1800., 2500., 4200., 6000., 6000.],
            0,
        ),
        y: axis("Load", "%", vec![0., 5., 10., 25., 40., 60., 75., 100.], 0),
    };
    vec![folded, curve, scalar, map]
}
