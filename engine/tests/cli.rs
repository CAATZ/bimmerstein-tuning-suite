//! All command invocations run against disposable generated files.
use std::{fs, path::Path, process::Command};
use tempfile::tempdir;

const EOL: &str = if cfg!(windows) { "\r\n" } else { "\n" };

fn cli(dir: &Path, args: &[&str], code: i32) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_suite"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    let out = String::from_utf8(output.stdout).unwrap();
    let err = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(code), "{args:?}\n{out}\n{err}");
    out + &err
}

fn cal1(dir: &Path) -> Vec<u8> {
    let source = r#"<roms>
      <rom><romid><xmlid>BASE</xmlid><submodel>MS41.1</submodel></romid>
        <table name="Ignition" type="3D" sizex="2" sizey="2" storageaddress="100">
          <scaling expression="x*.75-24" format="0.00"/>
          <table type="X Axis" name="RPM" storageaddress="200"><scaling expression="x*32" format="0"/></table>
          <table type="Y Axis" name="Load" storageaddress="210"><scaling expression="x" format="0"/></table>
        </table>
      </rom>
      <rom base="BASE"><romid><xmlid>CAL1</xmlid><internalidaddress>10</internalidaddress><internalidstring>0x4B41</internalidstring><filesize>24kb</filesize></romid>
        <table name="Ignition" storageaddress="140"/>
      </rom></roms>"#;
    let mut image = vec![0; 0x6000];
    image[0x10..0x12].copy_from_slice(b"KA");
    image[0x140..0x144].copy_from_slice(&[10, 20, 30, 40]);
    image[0x200..0x202].copy_from_slice(&[50, 60]);
    image[0x210..0x212].copy_from_slice(&[1, 2]);
    fs::write(dir.join("cal.xml"), source).unwrap();
    fs::write(dir.join("in.bin"), &image).unwrap();
    image
}

#[test]
fn roms_tables_read_and_error_codes() {
    let d = tempdir().unwrap();
    let dir = d.path();
    let image = cal1(dir);
    let run = |args: &[&str], code| cli(dir, args, code);
    let roms = run(&["roms", "--def", "cal.xml"], 0);
    assert!(roms.contains("BASE\tmanual") && roms.contains("CAL1\t0x4B41\tfilesize=24576"));
    assert_eq!(
        run(&["tables", "--def", "cal.xml", "--bin", "in.bin"], 0),
        format!("Ignition\t3D\t0x140{EOL}")
    );
    assert_eq!(
        run(
            &["read", "Ignition", "--def", "cal.xml", "--bin", "in.bin"],
            0
        ),
        "[Table3D]\n\t1600\t1920\n1\t-16.50\t-9.00\n2\t-1.50\t6.00\n".replace('\n', EOL)
    );
    assert!(
        run(
            &["read", "Unknown", "--def", "cal.xml", "--bin", "in.bin"],
            2
        )
        .contains("no table named")
    );
    assert_eq!(
        run(&["roms", "--def", "missing.xml"], 1),
        format!("error: definition file not found: missing.xml{EOL}")
    );
    assert!(
        run(
            &[
                "read",
                "Ignition",
                "--def",
                "cal.xml",
                "--bin",
                "absent.bin"
            ],
            1
        )
        .contains("absent.bin")
    );
    assert_eq!(
        run(&["read", "--def", "cal.xml", "--bin", "in.bin"], 2),
        format!(
            "usage: ecueditor-cli read [-h] --def DEFFILE --bin BINFILE name{EOL}ecueditor-cli read: error: the following arguments are required: name{EOL}"
        )
    );
    run(
        &["tables", "--def", "cal.xml", "--bin", "in.bin", "--correct"],
        2,
    );
    assert_eq!(fs::read(dir.join("in.bin")).unwrap(), image);
}

#[test]
fn cli_exports_whole_switch_words_instead_of_the_editors_bit_rows_or_presets() {
    let d = tempdir().unwrap();
    let dir = d.path();
    let mut image = cal1(dir);
    image[0x300] = 2;
    image[0x310..0x312].copy_from_slice(&[5, 1]);
    fs::write(dir.join("in.bin"), image).unwrap();
    let path = dir.join("cal.xml");
    let xml = fs::read_to_string(&path).unwrap().replace(
        "</rom></roms>",
        r#"
      <table type="Switch" name="Feature" storageaddress="300">
        <state name="On" data="02 00 00"/><state name="Off" data="FF 00 00"/>
      </table>
      <table type="BitwiseSwitch" name="Flags" storageaddress="310" storagetype="uint16">
        <bit name="High" position="8"/><bit name="Low" position="0"/>
      </table></rom></roms>"#,
    );
    fs::write(path, xml).unwrap();
    let run = |args: &[&str]| {
        cli(
            dir,
            &[args, &["--def", "cal.xml", "--bin", "in.bin"]].concat(),
            0,
        )
    };
    assert_eq!(
        run(&["tables"]),
        format!(
            "Feature\tSwitch\t0x300{EOL}Flags\tBitwiseSwitch\t0x310{EOL}Ignition\t3D\t0x140{EOL}"
        )
    );
    assert_eq!(
        run(&["read", "Feature"]),
        format!("[Table1D]{EOL}2.00{EOL}")
    );
    assert_eq!(
        run(&["read", "Flags"]),
        format!("[Table1D]{EOL}261.00{EOL}")
    );
}

#[test]
fn xdf_cli_uses_filename_and_identity_and_leaves_item_warnings_to_the_editor() {
    let d = tempdir().unwrap();
    let dir = d.path();
    let mut image = vec![0; 0x10000];
    image[8..14].copy_from_slice(b"430069");
    image[0x20..0x26].copy_from_slice(b"111430");
    image[0x60..0x62].copy_from_slice(&[1, 5]);
    fs::write(dir.join("in.bin"), image).unwrap();
    fs::write(dir.join("test.xdf"),r#"<XDFFORMAT>
      <XDFHEADER><deftitle>MS430069</deftitle><REGION type="0xFFFFFFFF" size="65536"/></XDFHEADER>
      <XDFFLAG><title>Flags</title><EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="16"/><mask>1</mask></XDFFLAG>
      <XDFCONSTANT><title>Text</title><EMBEDDEDDATA mmedaddress="42"/><outputtype>4</outputtype></XDFCONSTANT>
    </XDFFORMAT>"#).unwrap();
    assert_eq!(
        cli(dir, &["roms", "--def", "test.xdf"], 0),
        format!("test.xdf\t430069\tfilesize=65536{EOL}")
    );
    let run = |args: &[&str]| {
        cli(
            dir,
            &[args, &["--def", "test.xdf", "--bin", "in.bin"]].concat(),
            0,
        )
    };
    assert_eq!(run(&["tables"]), format!("Flags\tBitwiseSwitch\t0x60{EOL}"));
    assert_eq!(
        run(&["read", "Flags"]),
        format!("[Table1D]{EOL}261.00{EOL}")
    );
}

#[test]
fn read_uses_display_precision_while_clipboard_preserves_scaled_axes_and_values() {
    let dir = tempdir().unwrap();
    let image = vec![1, 64, 114, 128];
    let xdf = r#"<XDFFORMAT><XDFHEADER/><XDFTABLE><title>Flow</title>
      <XDFAXIS id="x"><embedinfo type="1"/><EMBEDDEDDATA mmedaddress="0" mmedcolcount="2"/>
        <decimalpl>2</decimalpl><MATH equation="X/64"/></XDFAXIS>
      <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="2" mmedcolcount="2"/>
        <decimalpl>2</decimalpl><MATH equation="X/64"/></XDFAXIS>
    </XDFTABLE></XDFFORMAT>"#;
    fs::write(dir.path().join("flow.xdf"), xdf).unwrap();
    fs::write(dir.path().join("in.bin"), &image).unwrap();

    let def = suite_engine::xdf::parse(xdf).unwrap();
    let doc = suite_engine::Document::with_tables(image, def.tables).unwrap();
    assert_eq!(
        doc.table_text().unwrap(),
        "[Table2D]\n0.015625\t1.00\n1.78125\t2.00"
    );
    assert_eq!(
        cli(
            dir.path(),
            &["read", "Flow", "--def", "flow.xdf", "--bin", "in.bin"],
            0
        ),
        format!("[Table2D]{EOL}0.02\t1.00{EOL}1.78\t2.00{EOL}")
    );
}

#[test]
fn checksum_correct_updates_the_input_or_replaces_an_explicit_output() {
    let d = tempdir().unwrap();
    let dir = d.path();
    let mut image = cal1(dir);
    let check = |opts: &[&str], code| {
        cli(
            dir,
            &[
                &["checksum", "--def", "cal.xml", "--bin", "in.bin"][..],
                opts,
            ]
            .concat(),
            code,
        )
    };
    assert_eq!(
        check(&[], 1),
        format!("24 KB partial: no calibration checksum table could be read.{EOL}")
    );
    assert!(check(&["--correct"], 1).contains("calibration checksum table"));
    assert_eq!(fs::read(dir.join("in.bin")).unwrap(), image);
    assert!(check(&["--out", "out.bin"], 2).contains("--correct"));
    let write = ["--correct", "--out", "out.bin"];
    assert!(check(&write, 1).contains("calibration checksum table"));
    assert_eq!(fs::read(dir.join("out.bin")).unwrap(), image);
    image[0..4].copy_from_slice(&[0x4e, 0, 0xff, 0xff]);
    image[0x50..0x52].fill(0xff);
    fs::write(dir.join("in.bin"), &image).unwrap();
    check(&write, 0);
    let result = fs::read(dir.join("out.bin")).unwrap();
    assert_ne!(&result[0x4e..0x50], &image[0x4e..0x50]);
    cli(
        dir,
        &["checksum", "--def", "cal.xml", "--bin", "out.bin"],
        0,
    );
    fs::write(dir.join("out.bin"), b"existing").unwrap();
    check(&write, 0);
    assert_eq!(fs::read(dir.join("out.bin")).unwrap(), result);
    assert_eq!(fs::read(dir.join("in.bin")).unwrap(), image);
    let corrected = check(&["--correct"], 0);
    assert!(corrected.starts_with("Cal checksum @0x0004E corrected"));
    assert!(corrected.contains(&format!(
        "1 checksum(s) corrected.{EOL}24 KB partial — calibration checksum table: 1/1 OK.{EOL}"
    )));
    assert_eq!(fs::read(dir.join("in.bin")).unwrap(), result);
    check(&["--correct", "--out", "in.bin"], 0);
    assert_eq!(fs::read(dir.join("in.bin")).unwrap(), result);
}

#[test]
fn an_unknown_family_or_bad_id_cannot_enable_correction() {
    let d = tempdir().unwrap();
    let dir = d.path();
    let image = cal1(dir);
    let path = dir.join("cal.xml");
    let xml = fs::read_to_string(&path)
        .unwrap()
        .replace("MS41.1", "Other");
    fs::write(&path, &xml).unwrap();
    let args = [
        "checksum",
        "--def",
        "cal.xml",
        "--bin",
        "in.bin",
        "--correct",
        "--out",
        "out.bin",
    ];
    assert!(cli(dir, &args, 1).contains("No checksum method"));
    fs::write(&path, xml.replace("4B41", "FFFF")).unwrap();
    assert_eq!(
        cli(dir, &args, 1),
        format!("error: no definition matches in.bin{EOL}")
    );
    assert!(!dir.join("out.bin").exists());
    assert_eq!(fs::read(dir.join("in.bin")).unwrap(), image);
}

#[test]
fn logsim_replays_only_the_supplied_script() {
    let d = tempdir().unwrap();
    let dir = d.path();
    fs::write(dir.join("log.xml"),r#"<logger><protocol id="DS2"><ecuparam id="E1" name="Speed"><ecu id="DEMO001"><address>0xF000</address></ecu><conversions><conversion units="rpm" expr="x*10"/></conversions></ecuparam></protocol></logger>"#).unwrap();
    let args = [
        "logsim",
        "--logger-def",
        "log.xml",
        "--script",
        "demo.json",
        "--channels",
        "E1",
        "--polls",
        "2",
    ];
    assert_eq!(
        cli(dir, &args, 1),
        format!(
            "error: Cannot read replay script demo.json: [Errno 2] No such file or directory: 'demo.json'{EOL}"
        )
    );
    fs::write(dir.join("demo.json"), "{}{}").unwrap();
    assert_eq!(
        cli(dir, &args, 1),
        format!(
            "error: Cannot read replay script demo.json: Extra data: line 1 column 3 (char 2){EOL}"
        )
    );
    fs::write(
        dir.join("demo.json"),
        r#"{"12040016":"120ba044454d4f3030318b","12070601f000e2":"1205a050e7"}"#,
    )
    .unwrap();
    let out = cli(dir, &args, 0);
    assert!(out.contains("ECU-ID DEMO001: polled 2 sample(s)"));
    assert_eq!(out.matches("E1=800.0").count(), 2);
    let mut negative = args;
    negative[8] = "-1";
    assert_eq!(
        cli(dir, &negative, 0),
        format!("ECU-ID DEMO001: polled 0 sample(s){EOL}")
    );
    let mut unresolved = args;
    unresolved[6] = "Missing,E1,E1";
    assert_eq!(cli(dir, &unresolved, 0), out);
}

#[test]
fn duplicate_xml_ids_require_the_declared_frame() {
    let d = tempdir().unwrap();
    let dir = d.path();
    let cal = cal1(dir);
    let mut full = vec![0; 0x40000];
    full[0x14000..0x1a000].copy_from_slice(&cal);
    let path = dir.join("cal.xml");
    let source=fs::read_to_string(&path).unwrap().replace("</roms>",r#"
      <rom base="BASE"><romid><xmlid>CAL1</xmlid><internalidaddress>14010</internalidaddress><internalidstring>0x4B41</internalidstring><filesize>256kb</filesize></romid>
        <table name="Ignition" storageaddress="14140"/>
      </rom></roms>"#);
    fs::write(&path, source).unwrap();
    fs::write(dir.join("in.bin"), full).unwrap();
    let run = |opts: &[&str], code| {
        cli(
            dir,
            &[
                &[
                    "tables", "--def", "cal.xml", "--bin", "in.bin", "--xmlid", "CAL1",
                ][..],
                opts,
            ]
            .concat(),
            code,
        )
    };
    let problem = run(&[], 1);
    assert!(problem.contains("CAL1") && problem.contains("24576") && problem.contains("262144"));
    assert!(run(&["--frame", "24576"], 0).ends_with(&format!("0x140{EOL}")));
    assert!(run(&["--frame", "262144"], 0).ends_with(&format!("0x14140{EOL}")));
    run(&["--frame", "invalid"], 2);
}

#[test]
fn checksum_updates_its_own_store_even_if_the_table_is_read_only() {
    let d = tempdir().unwrap();
    let dir = d.path();
    let mut image = cal1(dir);
    image[..4].copy_from_slice(&[0x4e, 0, 0xff, 0xff]);
    image[0x50..0x52].fill(0xff);
    fs::write(dir.join("in.bin"), &image).unwrap();
    let path = dir.join("cal.xml");
    let source=fs::read_to_string(&path).unwrap().replace("</rom></roms>",
        r#"<table type="1D" name="Protected word" storageaddress="4e" storagetype="uint16" locked="true"/></rom></roms>"#);
    fs::write(&path, source).unwrap();
    cli(
        dir,
        &[
            "checksum",
            "--def",
            "cal.xml",
            "--bin",
            "in.bin",
            "--correct",
            "--out",
            "out.bin",
        ],
        0,
    );
    let output = fs::read(dir.join("out.bin")).unwrap();
    assert_ne!(&output[0x4e..0x50], &image[0x4e..0x50]);
    assert_eq!(fs::read(dir.join("in.bin")).unwrap(), image);
}
