//! XML definitions. A parsed table still uses its definition's own frame.
//! Call tables_for_image to resolve the actual file offsets after identity matching.
mod framing;
mod table;

use crate::{
    Field, Storage, Table,
    checksum::{self, Family},
};
use roxmltree::Node;
use std::collections::{HashMap, HashSet};

type Result<T> = std::result::Result<T, String>;

#[derive(Debug, Clone)]
enum Probe {
    Unspecified,
    Force,
    Bytes {
        address: usize,
        expected: Vec<u8>,
        hex: bool,
    },
}

#[derive(Debug, Clone)]
pub struct Metadata {
    pub declared_type: &'static str,
    /// First field of a BitwiseSwitch. Storage remains one masked field per bit.
    pub flags: Option<(String, Vec<(String, usize)>)>,
    pub category: Option<String>,
    pub description: Option<String>,
    pub user_level: usize,
    /// Fine and coarse editing amounts in displayed units, independent of the slope.
    pub increments: [f64; 2],
    pub logparam: Option<String>,
    pub x_logparam: Option<String>,
    pub y_logparam: Option<String>,
}

#[derive(Debug)]
pub struct Definition {
    pub id: String,
    pub internal_id: Option<String>,
    pub size: Option<usize>,
    pub submodel: Option<String>,
    pub checksum: Option<String>,
    pub tables: Vec<Table>,
    pub metadata: Vec<Metadata>,
    pub warnings: Vec<String>,
    probe: Probe,
    memory_model: Option<String>,
    // The editor expands each switch into several rows. Frame inference counts it once.
    bit_tables: HashMap<usize, Field>,
    embedded: Option<framing::Embedded>,
}

fn tag(n: Node<'_, '_>, name: &str) -> bool {
    n.is_element() && n.tag_name().name().eq_ignore_ascii_case(name)
}

fn child<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|c| tag(*c, name))
}

fn text<'a>(n: Node<'a, '_>, name: &str) -> Option<&'a str> {
    child(n, name)?
        .text()
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn hex(s: &str) -> Result<usize> {
    usize::from_str_radix(
        s.strip_prefix("0x")
            .or_else(|| s.strip_prefix("0X"))
            .unwrap_or(s),
        16,
    )
    .map_err(|_| format!("Invalid hexadecimal offset {s}."))
}

fn file_size(s: &str) -> Result<usize> {
    let lower = s.to_ascii_lowercase();
    let (n, multiplier) = if let Some(n) = lower.strip_suffix("kb") {
        (n, 1024)
    } else if let Some(n) = lower.strip_suffix("mb") {
        (n, 1024 * 1024)
    } else {
        (lower.strip_suffix('b').unwrap_or(&lower), 1)
    };
    n.trim()
        .parse::<usize>()
        .ok()
        .and_then(|n| n.checked_mul(multiplier))
        .filter(|n| *n > 0)
        .ok_or_else(|| format!("Invalid declared image size {s}."))
}

fn probe(romid: Node<'_, '_>) -> Result<Probe> {
    let Some(id) = text(romid, "internalidstring") else {
        return Ok(Probe::Unspecified);
    };
    let at = text(romid, "internalidaddress").unwrap_or("0");
    if at == "-1" && id.eq_ignore_ascii_case("force") {
        return Ok(Probe::Force);
    }
    let address = hex(at)?;
    let bytes = id.strip_prefix("0x");
    let expected = if let Some(bytes) = bytes {
        let cleaned: String = bytes.split_ascii_whitespace().collect();
        if cleaned.is_empty() || !cleaned.len().is_multiple_of(2) || !cleaned.is_ascii() {
            return Err("Invalid hexadecimal image identifier.".into());
        }
        (0..cleaned.len())
            .step_by(2)
            .map(|i| {
                u8::from_str_radix(&cleaned[i..i + 2], 16)
                    .map_err(|_| "Invalid hexadecimal image identifier.")
            })
            .collect::<std::result::Result<Vec<_>, _>>()?
    } else {
        id.chars()
            .map(|c| u8::try_from(c as u32).map_err(|_| "Expected a Latin-1 image identifier."))
            .collect::<std::result::Result<Vec<_>, _>>()?
    };
    Ok(Probe::Bytes {
        address,
        expected,
        hex: bytes.is_some(),
    })
}

// CAL-relative MS41 offsets are not linear across the 0x4000 boundary.
fn ms41_offset(address: usize) -> usize {
    (0x10000 + address) ^ 0x4000
}

fn map_ms41_field(field: &mut Field, count: usize) {
    let width = field.storage.width();
    if width == 0 {
        return;
    }
    if let Storage::Mapped { offsets, .. } = &mut field.storage {
        for offset in offsets {
            *offset = ms41_offset(*offset);
        }
    } else {
        let end = field.address + count * width;
        if field.address < 0x4000 && end > 0x4000 {
            let offsets = (field.address..end).map(ms41_offset).collect();
            field.storage = Storage::Mapped {
                storage: Box::new(field.storage.clone()),
                offsets,
            };
        }
    }
    field.address = ms41_offset(field.address);
}

/// Absence of a declared method is distinct from a declared method we cannot
/// verify. The latter is suitable only for inspecting a matched image.
#[derive(Debug, PartialEq, Eq)]
pub enum ChecksumSupport {
    Method(Option<Family>),
    Inspection(String),
}

impl Definition {
    /// Identity and frame must agree before enabling any correction.
    pub fn checksum_family(&self, image: &[u8]) -> Result<Option<Family>> {
        match self.checksum_support(image)? {
            ChecksumSupport::Method(family) => Ok(family),
            ChecksumSupport::Inspection(method) => Err(format!(
                "Unsupported checksum method {method} for this image."
            )),
        }
    }

    pub fn checksum_support(&self, image: &[u8]) -> Result<ChecksumSupport> {
        if !self.compatible(image, true) {
            return Err("Incompatible image identifier or size.".into());
        }
        let family = if self.is_ms41() && matches!(self.size, Some(0x6000 | 0x40000)) {
            Some(Family::Ms41)
        } else {
            checksum::detect(image)
        };
        let Some(method) = self.checksum.as_deref() else {
            return Ok(ChecksumSupport::Method(family));
        };
        let declared = match method.trim().to_ascii_lowercase().as_str() {
            "ms41" if matches!(image.len(), 0x6000 | 0x40000) => Family::Ms41,
            "ms41" => return Err("Declared MS41 checksum conflicts with the image size.".into()),
            "ms42" => Family::Ms42,
            "ms43" => Family::Ms43,
            _ if self.matches(image) => return Ok(ChecksumSupport::Inspection(method.to_owned())),
            _ => return Err("An unsupported checksum requires a matching image identifier for read-only inspection.".into()),
        };
        if declared != Family::Ms41 && family != Some(declared) {
            return Err("Declared checksum family conflicts with the image.".into());
        }
        Ok(ChecksumSupport::Method(Some(declared)))
    }

    pub fn is_ms41(&self) -> bool {
        self.submodel.as_deref().is_some_and(|model| {
            model
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .any(|part| part.eq_ignore_ascii_case("ms41"))
        })
    }

    fn mapped(&self, len: usize) -> bool {
        self.embedded.is_none() && self.size == Some(0x6000) && len == 0x40000 && self.is_ms41()
    }

    fn compatible(&self, image: &[u8], explicit: bool) -> bool {
        let mapped = self.mapped(image.len());
        let size = self.embedded.map(|frame| frame.image_size).or(self.size);
        if image.is_empty() || (size.is_some_and(|size| size != image.len()) && !mapped) {
            return false;
        }
        match &self.probe {
            Probe::Unspecified => false,
            Probe::Force => explicit,
            Probe::Bytes {
                address,
                expected,
                hex,
            } => {
                let Some(end) = address.checked_add(expected.len()) else {
                    return false;
                };
                if end > size.unwrap_or(image.len()) {
                    return false;
                }
                expected.iter().zip(*address..end).all(|(want, offset)| {
                    let byte = image[if mapped { ms41_offset(offset) } else { offset }];
                    if *hex {
                        byte == *want
                    } else {
                        byte.eq_ignore_ascii_case(want)
                    }
                })
            }
        }
    }

    pub fn matches(&self, image: &[u8]) -> bool {
        self.compatible(image, false)
    }

    /// Compare the original word, including bits without checkboxes.
    pub fn flag_value(&self, index: usize, image: &[u8]) -> Option<f64> {
        self.flag_word(index, image.len())?.word_value(image)
    }

    pub fn flag_word_address(&self, index: usize) -> Option<usize> {
        self.bit_tables.get(&index).map(|field| field.address)
    }

    pub fn flag_word(&self, index: usize, image_size: usize) -> Option<Field> {
        let mut field = self.bit_tables.get(&index)?.clone();
        if let Some(frame) = self.embedded {
            frame.translate(&mut field);
        } else if self.mapped(image_size) {
            map_ms41_field(&mut field, 1);
        }
        Some(field)
    }

    /// Apply a user-selected XML definition when no identifier matched. Only the
    /// probe changes. Address translation and image bounds still use its own frame.
    pub fn force_load(mut self) -> Self {
        self.probe = Probe::Force;
        self
    }

    /// Use after explicitly choosing this definition or resolving a unique match.
    pub fn tables_for_image(&self, image: &[u8]) -> Result<Vec<Table>> {
        if !self.compatible(image, true) {
            return Err("Incompatible image identifier or size.".into());
        }
        let mut tables = self.tables.clone();
        for table in &mut tables {
            table.validate(self.size.unwrap_or(image.len()))?;
            if let Some(frame) = self.embedded {
                for field in [&mut table.values, &mut table.x, &mut table.y] {
                    frame.translate(field);
                }
                table.validate(image.len())?;
            } else if self.mapped(image.len()) {
                map_ms41_field(&mut table.values, table.rows * table.cols);
                map_ms41_field(&mut table.x, table.cols);
                map_ms41_field(&mut table.y, table.rows);
                table.validate(image.len())?;
            }
        }
        Ok(tables)
    }
}

/// Resolve one XML in isolation.
pub fn take_catalog_match(defs: &mut Vec<Definition>, image: &[u8]) -> Option<Vec<Definition>> {
    take_library_match(defs, image, std::iter::empty())
}

/// XML order determines priority. Only MS41 matches can draw the other
/// frame from a later file. All inheritance and inferred offsets stay local.
pub fn take_library_match(
    defs: &mut Vec<Definition>,
    image: &[u8],
    later: impl Iterator<Item = Definition>,
) -> Option<Vec<Definition>> {
    let index = defs.iter().position(|def| def.compatible(image, true))?;
    if !defs[index].is_ms41() {
        return Some(framing::take_sections(defs, index));
    }
    let primary = defs.remove(index);
    let other_size = match primary.size {
        Some(0x6000) => 0x40000,
        Some(0x40000) => 0x6000,
        _ => return Some(vec![primary]),
    };
    if image.len() == 0x40000
        && let Some(other) = defs
            .drain(..)
            .chain(later)
            .find(|d| d.size == Some(other_size) && d.is_ms41() && d.compatible(image, true))
    {
        return Some(if other_size == 0x6000 {
            vec![other, primary]
        } else {
            vec![primary, other]
        });
    }
    Some(vec![primary])
}

/// Mark secondary entries that occupy exactly the same primary data bytes
/// as a preferred table. Shared axes alone do not make two entries aliases.
pub fn repeated_data(
    primary: (&Definition, &[Table]),
    secondary: (&Definition, &[Table]),
    image_size: usize,
) -> Vec<bool> {
    let footprint = |def: &Definition, (i, t): (usize, &Table)| {
        // Only the first checkbox represents a table. Its storage footprint
        // includes the other bytes of the word, even without named bits.
        let mut bytes: Vec<_> = if matches!(t.values.storage.base(), Storage::Bit(_)) {
            def.flag_word(i, image_size)
                .and_then(|word| word.word_offsets())
                .unwrap_or_default()
        } else {
            (0..t.rows * t.cols)
                .flat_map(|i| t.values.offsets(i).into_iter().flatten())
                .collect()
        };
        bytes.sort_unstable();
        bytes
    };
    let seen: HashSet<_> = primary
        .1
        .iter()
        .enumerate()
        .map(|item| footprint(primary.0, item))
        .filter(|bytes| !bytes.is_empty())
        .collect();
    secondary
        .1
        .iter()
        .enumerate()
        .map(|item| seen.contains(&footprint(secondary.0, item)))
        .collect()
}

/// Unidentified forced definitions are never chosen automatically.
pub fn resolve<'a>(
    defs: &'a [Definition],
    image: &[u8],
    explicit: Option<&str>,
) -> Result<&'a Definition> {
    Ok(&defs[select(defs, image, explicit, None)?])
}

/// The same XML ID can describe both CAL-relative and full-file addresses.
/// A frame is the definition's own declared size, in bytes.
pub fn select(
    defs: &[Definition],
    image: &[u8],
    explicit: Option<&str>,
    frame: Option<usize>,
) -> Result<usize> {
    let matches: Vec<_> = defs
        .iter()
        .enumerate()
        .filter(|(_, d)| {
            explicit.is_none_or(|id| id.eq_ignore_ascii_case(&d.id))
                && frame.is_none_or(|n| d.size == Some(n))
                && d.compatible(image, explicit.is_some())
        })
        .collect();
    match matches.as_slice() {
        [] => Err("No definition matches this image.".into()),
        [(index, _)] => Ok(*index),
        many => {
            let choices = many
                .iter()
                .map(|(_, d)| match d.size {
                    Some(n) => format!("{} ({n} bytes)", d.id),
                    None => d.id.clone(),
                })
                .collect::<Vec<_>>()
                .join(", ");
            Err(format!(
                "Multiple definitions match. Choose an XML ID and frame from {choices}."
            ))
        }
    }
}

pub fn parse(source: &str) -> Result<Vec<Definition>> {
    parse_definitions(source, true)
}

/// Table exports use the declared switch word. The editor uses named presets
/// and one masked field per bit, including when several bits share a byte.
pub fn parse_for_export(source: &str) -> Result<Vec<Definition>> {
    parse_definitions(source, false)
}

fn parse_definitions(source: &str, expand_switches: bool) -> Result<Vec<Definition>> {
    let doc = roxmltree::Document::parse_with_options(
        source,
        roxmltree::ParsingOptions {
            allow_dtd: true,
            entity_resolver: None,
            nodes_limit: 1_000_000,
        },
    )
    .map_err(|e| format!("Invalid ROM XML. {e}"))?;
    if doc.descendants().any(|n| tag(n, "scalingbase")) {
        return Err("Unsupported scalingbase inheritance.".into());
    }
    let mut roms = Vec::new();
    let mut bases = HashMap::new();
    for rom in doc.descendants().filter(|n| tag(*n, "rom")) {
        let romid = child(rom, "romid").ok_or("Missing romid.")?;
        let Some(id) = text(romid, "xmlid") else {
            continue;
        }; // Logger-only records have no table identity.
        let count = rom.children().filter(|n| tag(*n, "table")).count();
        let key = id.to_ascii_lowercase();
        if bases
            .get(&key)
            .is_none_or(|(previous, _)| *previous < count)
        {
            bases.insert(key, (count, rom));
        }
        roms.push((id, romid, rom));
    }
    if roms.is_empty() {
        return Err("No ROM definitions found.".into());
    }
    let mut definitions = Vec::new();
    for (id, romid, rom) in roms {
        let mut seen = HashSet::from([id.to_ascii_lowercase()]);
        let mut chain = vec![rom];
        while let Some(base) = chain
            .last()
            .and_then(|layer| layer.attribute("base"))
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("none"))
        {
            let key = base.to_ascii_lowercase();
            if !seen.insert(key.clone()) {
                return Err(format!("Inheritance cycle at {base}."));
            }
            let (_, parent) = bases
                .get(&key)
                .ok_or_else(|| format!("Missing base ROM {base}."))?;
            chain.push(*parent);
        }
        let mut definition = Definition {
            id: id.into(),
            internal_id: text(romid, "internalidstring").map(String::from),
            size: text(romid, "filesize").map(file_size).transpose()?,
            submodel: chain
                .iter()
                .find_map(|n| text(child(*n, "romid")?, "submodel"))
                .map(String::from),
            checksum: chain
                .iter()
                .find_map(|n| child(*n, "checksum")?.attribute("type"))
                .map(String::from),
            probe: probe(romid)?,
            memory_model: text(romid, "memmodel").map(String::from),
            bit_tables: HashMap::new(),
            embedded: None,
            tables: Vec::new(),
            metadata: Vec::new(),
            warnings: Vec::new(),
        };
        let endian = child(romid, "memmodel")
            .and_then(|n| n.attribute("endian"))
            .unwrap_or("little");
        chain.reverse();
        table::resolve(&chain, endian, &mut definition, expand_switches)
            .map_err(|e| format!("{id} · {e}"))?;
        definitions.push(definition);
    }
    Ok(definitions)
}
