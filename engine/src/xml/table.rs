use super::{Definition, Metadata, Result, hex, tag, text};
use crate::{Field, Kind, Storage, Table, affine};
use roxmltree::Node;
use std::collections::HashMap;

fn attr<'a>(nodes: &[Node<'a, '_>], key: &str) -> Option<&'a str> {
    nodes
        .iter()
        .rev()
        .find_map(|n| n.attribute(key))
        .map(str::trim)
}

fn flag(nodes: &[Node<'_, '_>], key: &str) -> Result<bool> {
    match attr(nodes, key)
        .unwrap_or("false")
        .to_ascii_lowercase()
        .as_str()
    {
        "true" | "1" => Ok(true),
        "false" | "0" => Ok(false),
        _ => Err(format!("Invalid {key} flag.")),
    }
}

fn count(nodes: &[Node<'_, '_>], name: &str) -> Result<Option<usize>> {
    attr(nodes, name)
        .map(|s| {
            s.parse::<usize>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or_else(|| format!("Invalid {name}."))
        })
        .transpose()
}

fn storage(name: &str, endian: &str) -> Result<Storage> {
    let little = match endian {
        "little" => true,
        "big" => false,
        _ => return Err(format!("Unsupported byte order {endian}.")),
    };
    Ok(match name {
        "uint8" => Storage::U8,
        "int8" => Storage::I8,
        "uint16" => {
            if little {
                Storage::U16Le
            } else {
                Storage::U16Be
            }
        }
        "int16" => {
            if little {
                Storage::I16Le
            } else {
                Storage::I16Be
            }
        }
        "uint32" => {
            if little {
                Storage::U32Le
            } else {
                Storage::U32Be
            }
        }
        "int32" => {
            if little {
                Storage::I32Le
            } else {
                Storage::I32Be
            }
        }
        _ => return Err(format!("Unsupported storage {name}.")),
    })
}

struct Scale {
    unit: String,
    step: f64,
    bias: f64,
    increments: [f64; 2],
    format: String,
    inverse: bool,
    negative_zero: bool,
}

fn increment(value: Option<&str>, inherited: f64) -> Result<f64> {
    let Some(value) = value else {
        return Ok(inherited);
    };
    value
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
        .ok_or_else(|| format!("Invalid scaling increment {value}."))
}

fn scale(nodes: &[Node<'_, '_>]) -> Result<Scale> {
    const DEFAULTS: [f64; 2] = [1., 2.];
    let mut increments = DEFAULTS;
    let mut category = None;
    let mut unit = "";
    let mut expression = "x";
    let mut inverse = "";
    let mut format = "0.00";
    for sc in nodes
        .iter()
        .flat_map(|n| n.children())
        .filter(|n| tag(*n, "scaling"))
    {
        let key = sc
            .attribute("category")
            .unwrap_or("default")
            .to_ascii_lowercase();
        if !matches!(key.as_str(), "default" | "metric" | "imperial")
            || sc
                .attribute("base")
                .is_some_and(|s| !s.eq_ignore_ascii_case("none"))
        {
            return Err("Unsupported scale inheritance or category.".into());
        }
        if sc.attributes().any(|a| {
            !matches!(
                a.name(),
                "base"
                    | "category"
                    | "name"
                    | "units"
                    | "expression"
                    | "to_byte"
                    | "format"
                    | "increment"
                    | "fineincrement"
                    | "coarseincrement"
            )
        }) {
            return Err("Unsupported scaling attribute.".into());
        }
        if category.as_ref().is_some_and(|active| active != &key) {
            if key != "default" {
                continue;
            }
            unit = "";
            expression = "x";
            format = "0.00";
            increments = DEFAULTS;
        }
        category = Some(key);
        unit = sc.attribute("units").unwrap_or(unit);
        expression = sc.attribute("expression").unwrap_or(expression);
        format = sc.attribute("format").unwrap_or(format);
        inverse = sc.attribute("to_byte").unwrap_or("").trim();
        increments[0] = increment(sc.attribute("fineincrement"), increments[0])?;
        let coarse = sc
            .attribute("coarseincrement")
            .or_else(|| sc.attribute("increment"));
        increments[1] = increment(coarse, increments[1])?;
    }
    let (step, bias) = affine(expression)?;
    if !inverse.is_empty() {
        let (m, b) = affine(inverse)?;
        if (m * step - 1.).abs() > 1e-9 || (m * bias + b).abs() > 1e-8 {
            return Err("Scale and explicit inverse disagree.".into());
        }
    }
    if category.is_none() {
        unit = "raw value";
    }
    Ok(Scale {
        unit: unit.into(),
        step,
        bias,
        increments,
        format: format.into(),
        inverse: !inverse.is_empty(),
        negative_zero: crate::scale::negative_zero(expression, step, bias),
    })
}

fn field(
    nodes: &[Node<'_, '_>],
    endian: &str,
    size: usize,
    fallback: &str,
) -> Result<(Field, [f64; 2])> {
    let name = attr(nodes, "name").unwrap_or(fallback);
    let Scale {
        unit,
        step,
        bias,
        increments,
        format,
        inverse,
        negative_zero,
    } = scale(nodes)?;
    let address = attr(nodes, "storageaddress").map(hex).transpose()?;
    let labels = nodes.iter().rev().find_map(|n| {
        let values: Vec<_> = n
            .children()
            .filter(|c| tag(*c, "data"))
            .filter_map(|c| c.text())
            .map(|s| s.trim().to_string())
            .collect();
        (!values.is_empty()).then_some(values)
    });
    let storage = if let Some(mut labels) = labels {
        let numeric = labels
            .iter()
            .map(|text| text.parse::<f64>().map(|n| n * step + bias))
            .collect::<std::result::Result<Vec<_>, _>>();
        if let Ok(values) = numeric {
            Storage::Fixed(values)
        } else {
            // Prose-only documentation can be longer than the rendered axis.
            labels.truncate(size);
            Storage::Labels(labels)
        }
    } else if address.is_some() {
        let inner = storage(
            attr(nodes, "storagetype").unwrap_or("uint8"),
            attr(nodes, "endian").unwrap_or(endian),
        )?;
        let inner = if format.starts_with("0x") {
            Storage::Hex(Box::new(inner))
        } else {
            inner
        };
        if step == 1. && bias == 0. {
            inner
        } else {
            Storage::XmlScaled {
                storage: Box::new(inner),
                inverse,
                negative_zero,
            }
        }
    } else {
        return Ok((Field::index(name), increments));
    };
    let field = Field {
        name: name.into(),
        unit,
        step,
        bias,
        storage,
        address: address.unwrap_or(0),
        decimals: format.split_once('.').map_or(0, |(_, tail)| tail.len()),
    };
    Ok((field, increments))
}

fn switch_states(nodes: &[Node<'_, '_>]) -> Result<Vec<(String, Vec<u8>)>> {
    let mut states: Vec<(String, Vec<u8>)> = Vec::new();
    for n in nodes
        .iter()
        .flat_map(|n| n.children())
        .filter(|n| tag(*n, "state"))
    {
        let name = n
            .attribute("name")
            .ok_or("Switch preset has no name.")?
            .trim();
        let bytes = n
            .attribute("data")
            .ok_or("Switch preset has no data.")?
            .split_ascii_whitespace()
            .map(|part| {
                u8::from_str_radix(part.trim_start_matches("0x"), 16)
                    .map_err(|_| "Invalid switch byte.")
            })
            .collect::<std::result::Result<Vec<_>, _>>()?;
        if let Some(existing) = states
            .iter_mut()
            .find(|(label, _)| label.eq_ignore_ascii_case(name))
        {
            *existing = (name.into(), bytes);
        } else {
            states.push((name.into(), bytes));
        }
    }
    Ok(states)
}

fn orient(table: &mut Table, nodes: &[Node<'_, '_>]) -> Result<()> {
    let (swap, fx, fy) = (
        flag(nodes, "swapxy")?,
        flag(nodes, "flipx")?,
        flag(nodes, "flipy")?,
    );
    if !(swap || fx || fy) {
        return Ok(());
    }
    let (rows, cols) = if swap {
        (table.cols, table.rows)
    } else {
        (table.rows, table.cols)
    };
    let field = &mut table.values;
    let width = field.storage.width();
    let bytes = rows * cols * width; // checked by Table::validate
    if bytes > 16 * 1024 * 1024 {
        return Err("Table orientation map is too large.".into());
    }
    let mut offsets = vec![0; bytes];
    for i in 0..rows {
        for j in 0..cols {
            // The source dialect flips the physical row for flipx and column for flipy.
            let r = if fx { rows - 1 - i } else { i };
            let c = if fy { cols - 1 - j } else { j };
            let logical = if swap { c * rows + r } else { r * cols + c };
            let physical = i * cols + j;
            for b in 0..width {
                offsets[logical * width + b] = field.address + physical * width + b;
            }
        }
    }
    field.storage = Storage::Mapped {
        storage: Box::new(field.storage.clone()),
        offsets,
    };
    Ok(())
}

fn build(
    nodes: &[Node<'_, '_>],
    endian: &str,
    def: &mut Definition,
    expand_switches: bool,
) -> Result<()> {
    let name = attr(nodes, "name").ok_or("Missing table name.")?;
    let Some(ty) = attr(nodes, "type") else {
        def.warnings.push(format!("{name} has no table type."));
        return Ok(());
    };
    if attr(nodes, "storageaddress").is_none() {
        return Ok(());
    }
    let (sx, sy) = (count(nodes, "sizex")?, count(nodes, "sizey")?);
    let mut axes: [Vec<Node>; 2] = Default::default();
    let mut role = 0;
    for axis in nodes
        .iter()
        .flat_map(|n| n.children())
        .filter(|n| tag(*n, "table"))
    {
        let role_tag = axis.attribute("type").unwrap_or("").to_ascii_lowercase();
        role = if role_tag.contains("x axis") {
            0
        } else if role_tag.contains("y axis") {
            1
        } else {
            continue;
        };
        axes[if ty == "2D" { 0 } else { role }].push(axis);
    }
    if ty == "2D" && role == 1 {
        axes.swap(0, 1);
    }
    let (mut values, increments) = field(nodes, endian, 1, name)?;
    let (rows, cols, kind) = match ty {
        "3D" => (
            sy.ok_or("Missing sizey.")?,
            sx.ok_or("Missing sizex.")?,
            Kind::Map,
        ),
        "2D" => {
            let n = sx.unwrap_or(1).max(sy.unwrap_or(1));
            if role == 1 {
                (n, 1, Kind::Curve)
            } else {
                (1, n, Kind::Curve)
            }
        }
        "1D" if sx.unwrap_or(1) > 1 => (1, sx.unwrap(), Kind::Curve),
        "1D" => (1, 1, Kind::Scalar),
        "BitwiseSwitch" if !expand_switches => (1, 1, Kind::Scalar),
        "Switch" if !expand_switches => {
            // Python exports the declared shape, even for a longer preset.
            let cells = sx.unwrap_or(1).max(sy.unwrap_or(1));
            (
                1,
                cells,
                if cells == 1 {
                    Kind::Scalar
                } else {
                    Kind::Curve
                },
            )
        }
        "BitwiseSwitch" => (
            1,
            1,
            Kind::Switch(vec![(0, "Off".into()), (1, "On".into())]),
        ),
        "Switch" => {
            let presets = switch_states(nodes)?;
            let width = presets.first().ok_or("Missing switch presets.")?.1.len();
            if width == 0 || presets.iter().any(|(_, data)| data.len() != width) {
                return Err("Inconsistent switch preset lengths.".into());
            }
            let states = if matches!(width, 1 | 2 | 4) {
                if values.storage.width() != width {
                    values.storage = match width {
                        1 => Storage::U8,
                        2 => Storage::U16Le,
                        _ => Storage::U32Le,
                    };
                }
                presets
                    .into_iter()
                    .map(|(label, data)| (values.storage.decode(&data), label))
                    .collect()
            } else {
                let (states, patterns) = presets
                    .into_iter()
                    .enumerate()
                    .map(|(i, (name, bytes))| ((i as i64, name), bytes))
                    .unzip();
                values.storage = Storage::Patterns(patterns);
                states
            };
            (1, 1, Kind::Switch(states))
        }
        _ => {
            def.warnings
                .push(format!("Unsupported table type {ty} on {name}."));
            return Ok(());
        }
    };
    let mut table = Table {
        rows,
        cols,
        kind,
        values,
        locked: flag(nodes, "locked")?,
        x: field(&axes[0], endian, cols, "Column")?.0,
        y: field(&axes[1], endian, rows, "Row")?.0,
    };
    let metadata = Metadata {
        declared_type: match ty {
            "Switch" => "Switch",
            "BitwiseSwitch" => "BitwiseSwitch",
            "3D" => "3D",
            "2D" => "2D",
            _ => "1D",
        },
        flags: None,
        increments,
        category: attr(nodes, "category").map(String::from),
        description: nodes
            .iter()
            .rev()
            .find_map(|n| text(*n, "description").or_else(|| n.attribute("description")))
            .map(String::from),
        user_level: count(nodes, "userlevel")?.unwrap_or(1),
        logparam: attr(nodes, "logparam").map(String::from),
        x_logparam: attr(&axes[0], "logparam").map(String::from),
        y_logparam: attr(&axes[1], "logparam").map(String::from),
    };
    table.validate(def.size.unwrap_or(usize::MAX))?;
    if ty == "BitwiseSwitch" && expand_switches {
        let start = def.metadata.len();
        let mut flags = Vec::new();
        let width = table.values.storage.width();
        for bit in nodes
            .iter()
            .flat_map(|n| n.children())
            .filter(|n| tag(*n, "bit"))
        {
            let position: usize = bit
                .attribute("position")
                .ok_or("Missing bit position.")?
                .parse()
                .map_err(|_| "Invalid bit position.")?;
            if position >= width * 8 {
                return Err("Bit outside storage.".into());
            }
            let mut entry = table.clone();
            let byte = position / 8;
            let big = table.values.storage.endian() == "big";
            entry.values.address += if big { width - 1 - byte } else { byte };
            let label = bit.attribute("name").unwrap_or_default();
            entry.values.name = format!("{name} · {label}");
            flags.push((label.to_owned(), position));
            entry.values.storage = Storage::Bit((position % 8) as u8);
            def.tables.push(entry);
            def.metadata.push(metadata.clone());
        }
        if let Some(first) = def.metadata.get_mut(start) {
            def.bit_tables.insert(start, table.values);
            first.flags = Some((name.to_owned(), flags));
        }
    } else {
        if ty == "3D" {
            orient(&mut table, nodes)?;
        }
        def.tables.push(table);
        def.metadata.push(metadata);
    }
    Ok(())
}

pub(super) fn resolve(
    chain: &[Node<'_, '_>],
    endian: &str,
    def: &mut Definition,
    expand_switches: bool,
) -> Result<()> {
    let mut map = HashMap::new();
    let mut order = Vec::new();
    for n in chain
        .iter()
        .flat_map(|n| n.children())
        .filter(|n| tag(*n, "table"))
    {
        let Some(name) = n.attribute("name") else {
            continue;
        };
        let key = name.to_ascii_lowercase();
        if n.attribute("base")
            .is_some_and(|s| !s.eq_ignore_ascii_case("none"))
        {
            return Err("Unsupported table inheritance.".into());
        }
        if flag(&[n], "omit")? {
            map.remove(&key);
            order.retain(|k| k != &key);
        } else {
            map.entry(key.clone())
                .or_insert_with(|| {
                    order.push(key);
                    Vec::new()
                })
                .push(n);
        }
    }
    for key in order {
        build(&map[&key], endian, def, expand_switches).map_err(|e| format!("{key} · {e}"))?;
    }
    Ok(())
}
