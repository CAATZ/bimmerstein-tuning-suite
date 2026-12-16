//! Offline CLI for local images and replay data.
use std::{
    collections::{BTreeMap, HashMap},
    env, fs,
    path::Path,
    process::ExitCode,
};
use suite_engine::{
    Document, Kind, Table,
    checksum::{self, Family},
    logger, xdf, xml,
};

// Preserve the Python CLI's native line endings in redirected output.
const EOL: &str = if cfg!(windows) { "\r\n" } else { "\n" };
const HELP: &str = "Usage:
  suite roms --def FILE
  suite tables --def FILE --bin BIN [--xmlid ID] [--frame BYTES]
  suite read NAME --def FILE --bin BIN [--xmlid ID] [--frame BYTES]
  suite checksum --def FILE --bin BIN [--xmlid ID] [--frame BYTES] [--reference FULL_BIN] [--correct [--out BIN]]
  suite logsim --logger-def FILE --script JSON --channels IDS [--polls N] [--csv DIR]

--correct updates the input BIN in place. Use --out to save to another path.
Log simulation uses recorded replies only. Give channel IDs separated by commas.";

type Options = HashMap<String, String>;

fn parse(cmd: &str, args: impl Iterator<Item = String>) -> Result<Options, String> {
    let (required, optional): (&[&str], &[&str]) = match cmd {
        "roms" => (&["--def"], &[]),
        "tables" => (&["--def", "--bin"], &["--xmlid", "--frame"]),
        "read" => (&["name", "--def", "--bin"], &["--xmlid", "--frame"]),
        "checksum" => (
            &["--def", "--bin"],
            &["--xmlid", "--frame", "--reference", "--correct", "--out"],
        ),
        "logsim" => (
            &["--logger-def", "--script", "--channels"],
            &["--polls", "--csv"],
        ),
        "" => return Err("the following arguments are required: cmd".into()),
        _ => {
            return Err(format!(
                "argument cmd: invalid choice: '{cmd}' (choose from 'roms', 'tables', 'read', 'checksum', 'logsim')"
            ));
        }
    };
    let mut opts = Options::new();
    let mut args = args.peekable();
    while let Some(arg) = args.next() {
        let (key, value) = if cmd == "read" && !arg.starts_with('-') {
            ("name".into(), arg)
        } else {
            let (arg, inline) = match arg.split_once('=') {
                Some((key, value)) => (key.to_owned(), Some(value.to_owned())),
                None => (arg, None),
            };
            if !required.contains(&arg.as_str()) && !optional.contains(&arg.as_str())
                || arg == "name"
            {
                return Err(format!("unrecognized arguments: {arg}"));
            }
            let value = if arg == "--correct" {
                if inline.is_some() {
                    return Err(format!("{arg} takes no value."));
                }
                String::new()
            } else {
                inline
                    .or_else(|| args.next_if(|s| !s.starts_with("--")))
                    .ok_or_else(|| format!("argument {arg}: expected one argument"))?
            };
            (arg, value)
        };
        if key == "name" && opts.contains_key(&key) {
            return Err("Repeated table name.".into());
        }
        opts.insert(key, value);
    }
    let missing: Vec<_> = required
        .iter()
        .copied()
        .filter(|k| !opts.contains_key(*k))
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "the following arguments are required: {}",
            missing.join(", ")
        ));
    }
    if opts.contains_key("--out") && !opts.contains_key("--correct") {
        return Err("--out requires --correct.".into());
    }
    if opts
        .get("--frame")
        .is_some_and(|n| n.parse::<usize>().is_err())
    {
        return Err("--frame needs a nonnegative integer.".into());
    }
    Ok(opts)
}

fn usage(cmd: &str, problem: &str) {
    let cmd = if problem.starts_with("unrecognized arguments:") {
        ""
    } else {
        cmd
    };
    let args = match cmd {
        "roms" => "--def DEFFILE",
        "tables" => "--def DEFFILE --bin BINFILE",
        "read" => "--def DEFFILE --bin BINFILE name",
        "checksum" => {
            "[--correct] [--reference FULL_BIN]\n                              --def DEFFILE --bin BINFILE"
        }
        "logsim" => {
            "--logger-def LOGGER_DEF --script SCRIPT\n                            --channels CHANNELS [--polls POLLS] [--csv CSV]"
        }
        _ => {
            return eprint!(
                "usage: ecueditor-cli [-h] {{roms,tables,read,checksum,logsim}} ...{EOL}ecueditor-cli: error: {problem}{EOL}"
            );
        }
    };
    eprint!(
        "usage: ecueditor-cli {cmd} [-h] {}{EOL}ecueditor-cli {cmd}: error: {problem}{EOL}",
        args.replace('\n', EOL)
    );
}

fn main() -> ExitCode {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.iter().any(|s| matches!(s.as_str(), "-h" | "--help")) {
        print!("{}{EOL}", HELP.replace('\n', EOL));
        return ExitCode::SUCCESS;
    }
    let mut args = args.into_iter();
    let cmd = args.next().unwrap_or_default();
    let opts = match parse(&cmd, args) {
        Ok(opts) => opts,
        Err(problem) => {
            usage(&cmd, &problem);
            return ExitCode::from(2);
        }
    };
    match run(&cmd, &opts) {
        Ok(code) => ExitCode::from(code),
        Err(problem) => {
            print!("error: {problem}{EOL}");
            ExitCode::FAILURE
        }
    }
}

fn bytes(path: &str) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|error| file_error("ROM", path, error))
}

fn file_error(kind: &str, path: &str, error: std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::NotFound {
        format!("{kind} file not found: {path}")
    } else {
        format!("{path} — {error}")
    }
}

fn show_id(name: &str, id: Option<&str>, size: Option<usize>) {
    let size = size.map_or_else(|| "None".to_owned(), |n| n.to_string());
    print!("{name}\t{}\tfilesize={size}{EOL}", id.unwrap_or("manual"));
}

fn run(cmd: &str, opts: &Options) -> Result<u8, String> {
    if cmd == "logsim" {
        return logsim(opts);
    }
    let path = &opts["--def"];
    let source = fs::read_to_string(path).map_err(|error| file_error("definition", path, error))?;
    let choice = opts.get("--xmlid").map(String::as_str);
    let frame = opts.get("--frame").and_then(|s| s.parse().ok());
    if Path::new(path)
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("xdf"))
    {
        if choice.is_some() || frame.is_some() {
            return Err("--xmlid and --frame apply only to ROM XML.".into());
        }
        let def = xdf::parse_for_export(&source)?;
        if cmd == "roms" {
            let name = Path::new(path)
                .file_name()
                .and_then(|v| v.to_str())
                .unwrap_or(path);
            show_id(name, def.internal_id(), def.size);
            return Ok(0);
        }
        let image = bytes(&opts["--bin"])?;
        def.validate_image(&image, true)?;
        return match cmd {
            "tables" => list(def.tables.iter().zip(&def.metadata).map(|(table, meta)| {
                let ty = match table.kind {
                    Kind::Map => "3D",
                    Kind::Curve => "2D",
                    _ if meta.flag_position.is_some() => "BitwiseSwitch",
                    _ => "1D",
                };
                (table, ty)
            })),
            "read" => read_table(image, def.tables, &opts["name"], false),
            _ => check(opts, checksum::detect(&image), image),
        };
    }
    let mut defs = xml::parse_for_export(&source)?;
    if cmd == "roms" {
        for def in defs {
            show_id(&def.id, def.internal_id.as_deref(), def.size);
        }
        return Ok(0);
    }
    let image = bytes(&opts["--bin"])?;
    let sections = if choice.is_some() || frame.is_some() {
        let i = xml::select(&defs, &image, choice, frame)?;
        vec![defs.remove(i)]
    } else {
        xml::take_catalog_match(&mut defs, &image)
            .ok_or_else(|| format!("no definition matches {}", opts["--bin"]))?
    };
    match cmd {
        "tables" => list(sections.iter().flat_map(|def| {
            def.tables
                .iter()
                .zip(&def.metadata)
                .map(|(table, meta)| (table, meta.declared_type))
        })),
        "read" => {
            let name = &opts["name"];
            for def in sections {
                if let Some(i) = def.tables.iter().position(|t| t.values.name == *name) {
                    let single = matches!(def.metadata[i].declared_type, "1D" | "Switch");
                    let resolved = def.tables_for_image(&image)?;
                    return read_table(image, resolved, name, single);
                }
            }
            missing_table(name)
        }
        _ => check(opts, sections[0].checksum_family(&image)?, image),
    }
}

fn list<'a>(tables: impl Iterator<Item = (&'a Table, &'static str)>) -> Result<u8, String> {
    let mut names = BTreeMap::new();
    for (table, ty) in tables {
        names
            .entry(&table.values.name)
            .or_insert((ty, table.values.address));
    }
    for (name, (ty, address)) in names {
        print!("{name}\t{ty}\t0x{address:X}{EOL}");
    }
    Ok(0)
}

fn missing_table(name: &str) -> Result<u8, String> {
    print!("error: no table named '{name}'{EOL}");
    Ok(2)
}

fn read_table(image: Vec<u8>, tables: Vec<Table>, name: &str, single: bool) -> Result<u8, String> {
    let Some(table) = tables.into_iter().find(|t| t.values.name == name) else {
        return missing_table(name);
    };
    let doc = Document::new(image, table)?;
    let mut text = doc.displayed_table_text()?;
    if single && text.starts_with("[Table2D]") {
        text.replace_range(.."[Table2D]".len(), "[Table1D]");
    }
    print!("{}{EOL}", text.replace('\n', EOL));
    Ok(0)
}

fn check(opts: &Options, family: Option<Family>, mut image: Vec<u8>) -> Result<u8, String> {
    let Some(family) = family else {
        print!("No checksum method is available for this definition.{EOL}");
        return Ok(1);
    };
    let reference = opts.get("--reference").map(|s| bytes(s)).transpose()?;
    let reference = reference.as_deref();
    if let Some(full) = reference {
        checksum::validate_reference(&image, full)?;
    } else if family == Family::Ms43 && image.len() == 0x10000 {
        print!("Supply the matching MS43 full BIN with --reference FULL_BIN.{EOL}");
        if opts.contains_key("--correct") {
            return Ok(1);
        }
    }
    let mut changes = Vec::new();
    let correct = opts.contains_key("--correct");
    if correct {
        let path = opts.get("--out").unwrap_or(&opts["--bin"]);
        if opts
            .get("--reference")
            .is_some_and(|full| suite_engine::same_path(Path::new(path), Path::new(full)))
        {
            return Err(
                "Choose a different output file to preserve the full checksum reference.".into(),
            );
        }
        (image, changes) = checksum::correct_with_changes(family, &image, reference)?;
        suite_engine::write_file(Path::new(path), &image)
            .map_err(|e| format!("Cannot save {path} — {e}"))?;
    }
    let report = checksum::report(family, &image, reference);
    if family == Family::Ms41 {
        ms41_report(&report, &image, correct.then_some(changes));
    } else {
        if correct && changes.is_empty() {
            print!("Checksums are valid.{EOL}");
        }
        for change in changes {
            print!("{} checksum corrected.{EOL}", change.name);
        }
        for region in &report.regions {
            print!(
                "{}: {} ({}){EOL}",
                region.name, region.status, region.detail
            );
        }
    }
    Ok(u8::from(!report.ok()))
}

fn ms41_report(
    report: &checksum::Report,
    image: &[u8],
    changes: Option<Vec<checksum::Correction>>,
) {
    let [boot, program, cal, switch] = report.regions.as_slice() else {
        for region in &report.regions {
            print!("{}{EOL}", region.detail);
        }
        return;
    };
    let missing = report.ms41_calibration_entries == 0;
    if let Some(mut changes) = changes {
        // MS41 reports the calibration stores before the program checksum.
        changes.sort_by_key(|c| c.name == "Program");
        for change in &changes {
            let (old, new) = (change.stored, change.expected);
            match change.name {
                "Boot" => print!("Boot-sector corrected: 0x{old:04X} → 0x{new:04X}{EOL}"),
                "Program" => print!("Program corrected: 0x{old:04X} → 0x{new:04X}{EOL}"),
                _ => print!(
                    "Cal checksum @0x{:05X} corrected → 0x{new:04X}{EOL}",
                    change.address
                ),
            }
        }
        if missing {
            print!("{}{EOL}", cal.detail);
        }
        if !changes.is_empty() {
            print!("{} checksum(s) corrected.{EOL}", changes.len());
        } else if !missing {
            print!("No checksum corrections needed.{EOL}");
        }
    }
    if image.len() == 0x6000 {
        if missing {
            print!("24 KB partial: no calibration checksum table could be read.{EOL}");
        } else {
            print!(
                "24 KB partial — calibration checksum table: {} OK.{EOL}",
                cal.detail
            );
            print!(
                "Boot/program checksums are outside the partial and unaffected by calibration edits, so the cal table is what a partial write must fix.{EOL}"
            );
        }
    } else {
        print!(
            "Boot-sector  : {}  {}{EOL}",
            boot.detail,
            boot.status.to_ascii_uppercase()
        );
        print!(
            "Program      : {}  {}{EOL}",
            program.detail,
            program.status.to_ascii_uppercase()
        );
        print!(
            "Calibration  : {} checksums OK{EOL}",
            if missing { "0/0" } else { &cal.detail }
        );
        let state = match switch.status {
            "on" => "ENABLED",
            "off" => "DISABLED",
            _ => "UNKNOWN",
        };
        print!(
            "Verify switch: {state} [0x0605C=0x{:02X}]{EOL}",
            image[0x605c]
        );
    }
}

fn logsim(opts: &Options) -> Result<u8, String> {
    let channels = opts["--channels"]
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let polls = match opts.get("--polls") {
        None => 1,
        Some(s) => match s.parse::<isize>() {
            Ok(n) => n.max(0) as usize,
            Err(_) => {
                usage(
                    "logsim",
                    &format!("argument --polls: invalid int value: '{s}'"),
                );
                return Ok(2);
            }
        },
    };
    let result = logger::run_replay_session(
        Path::new(&opts["--logger-def"]),
        Path::new(&opts["--script"]),
        &channels,
        polls,
        opts.get("--csv").map(Path::new),
    )?;
    print!(
        "ECU-ID {}: polled {} sample(s){EOL}",
        result.ecu_id,
        result.samples.len()
    );
    for mut sample in result.samples {
        let values = channels
            .iter()
            .filter_map(|k| sample.values.remove(k).map(|v| format!("{k}={v:?}")))
            .collect::<Vec<_>>();
        print!(
            "  t={:>7.1}ms  {}{EOL}",
            sample.timestamp_ms,
            values.join("  ")
        );
    }
    Ok(0)
}
