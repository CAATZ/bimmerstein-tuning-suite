//! XML XDF definitions, framed in file offsets. No expression execution.
//! Parse reports skipped items individually. Validate identity against every new image.
use crate::{Field, Kind, Storage, Table};
use roxmltree::Node;
use std::collections::{HashMap, HashSet};

type Result<T> = std::result::Result<T, String>;

#[derive(Debug)]
pub struct Metadata {
    pub flag_position: Option<usize>,
    pub category: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug)]
pub struct Definition {
    pub title: String,
    pub size: Option<usize>,
    pub tables: Vec<Table>,
    /// Parallel to `tables`, in definition order.
    pub metadata: Vec<Metadata>,
    pub warnings: Vec<String>,
    identity: Option<Identity>,
    flag_words: HashMap<usize, Field>,
    required_size: usize,
}

#[derive(Debug)]
struct Identity {
    version: String,
    calibration: usize,
    program: usize,
    hardware: usize,
    marker: &'static [u8; 6],
}

fn identity(title: &str, size: Option<usize>) -> Option<Identity> {
    let title = title.to_ascii_uppercase().replace("01100C6", "0110C6");
    let full = size == Some(0x80000);
    let (prefix, partial, calibration, program, hardware, marker) =
        match (title.contains("MS42"), title.contains("MS43")) {
            (true, false) => ("011", 0x8000, 0x48000, 0x50036, 0x50048, b"111011"),
            (false, true) => ("43", 0x10000, 0x70000, 0x6ffba, 0x6ffcc, b"111430"),
            _ => return None,
        };
    if !full && size != Some(partial) {
        return None;
    }
    let versions: HashSet<_> = title
        .split(|c: char| !c.is_ascii_alphanumeric())
        .map(|word| word.strip_prefix("MS").unwrap_or(word))
        .filter(|word| {
            word.len() == 6
                && word.starts_with(prefix)
                && word.bytes().all(|c| c.is_ascii_hexdigit())
        })
        .collect();
    if versions.len() != 1 {
        return None;
    }
    Some(Identity {
        version: versions.into_iter().next()?.to_owned(),
        calibration: if full { calibration } else { 0 },
        program,
        hardware: if full { hardware } else { 0x20 },
        marker,
    })
}

impl Definition {
    pub fn flag_word(&self, index: usize) -> Option<Field> {
        self.flag_words.get(&index).cloned()
    }
    pub fn flag_value(&self, index: usize, image: &[u8]) -> Option<f64> {
        self.flag_words.get(&index)?.word_value(image)
    }

    pub fn internal_id(&self) -> Option<&str> {
        self.identity.as_ref().map(|id| id.version.as_str())
    }

    /// A generic declaration must be selected explicitly. A recognized Siemens
    /// definition always requires its family and both available software IDs.
    pub fn validate_image(&self, bytes: &[u8], explicit: bool) -> Result<()> {
        if self.size.is_some_and(|size| size != bytes.len()) {
            return Err("Image size differs from the XDF binary region.".into());
        }
        if bytes.len() < self.required_size {
            return Err("XDF storage extends outside the selected image.".into());
        }
        if let Some(id) = &self.identity {
            let full = bytes.len() == 0x80000;
            let matches = |at| {
                bytes
                    .get(at..at + 6)
                    .is_some_and(|sw| sw.eq_ignore_ascii_case(id.version.as_bytes()))
            };
            if bytes.get(id.hardware..id.hardware + 6) != Some(id.marker)
                || (full
                    && &bytes[0x50048..0x5004e] == b"111011"
                    && &bytes[0x6ffcc..0x6ffd2] == b"111430")
                || !matches(id.calibration + 8)
                || (full && !matches(id.program))
            {
                return Err(format!(
                    "Image hardware or software does not match {}.",
                    self.title
                ));
            }
        } else if !explicit {
            return Err("Select this generic XDF explicitly.".into());
        }
        for table in &self.tables {
            table.validate(bytes.len())?;
        }
        Ok(())
    }
}

/// Return a unique matching index. A stock and a modified definition can share identity.
pub fn select(definitions: &[Definition], bytes: &[u8], choice: Option<usize>) -> Result<usize> {
    if let Some(i) = choice {
        definitions
            .get(i)
            .ok_or("Unknown XDF selection.")?
            .validate_image(bytes, true)?;
        return Ok(i);
    }
    let mut candidates = definitions
        .iter()
        .enumerate()
        .filter(|(_, def)| def.validate_image(bytes, false).is_ok());
    let (i, _) = candidates.next().ok_or("No automatic XDF match.")?;
    if candidates.next().is_some() {
        return Err("Multiple definitions match. Choose the intended XDF.".into());
    }
    Ok(i)
}

fn child<'a, 'i>(node: Node<'a, 'i>, tag: &str) -> Option<Node<'a, 'i>> {
    node.children().find(|n| n.has_tag_name(tag))
}

fn text<'a>(node: Node<'a, '_>, tag: &str) -> Option<&'a str> {
    child(node, tag)?.text().map(str::trim)
}

fn number(s: &str) -> Result<usize> {
    let value = s.trim();
    let value = value.strip_prefix('+').unwrap_or(value);
    if let Some(hex) = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
    {
        usize::from_str_radix(hex, 16)
    } else {
        value.parse()
    }
    .map_err(|_| format!("invalid integer {s:?}"))
}

fn attribute(node: Node<'_, '_>, key: &str, default: usize) -> Result<usize> {
    node.attribute(key).map_or(Ok(default), number)
}

fn header_layout(header: Node<'_, '_>) -> Result<(Option<usize>, isize)> {
    let mut size = None;
    let mut bias = None;
    for n in header.children().filter(Node::is_element) {
        match n.tag_name().name() {
            "REGION" if attribute(n, "type", 0)? == 0xffffffff => {
                if size.is_some() {
                    return Err("Multiple XDF binary regions.".into());
                }
                if attribute(n, "startaddress", 0)? != 0 {
                    return Err("Unsupported XDF binary region start.".into());
                }
                size = Some(attribute(n, "size", 0)?);
            }
            "BASEOFFSET" | "baseoffset" => {
                if bias.is_some() {
                    return Err("Multiple XDF base offsets.".into());
                }
                let legacy = n.has_tag_name("baseoffset");
                let value = n.text().unwrap_or("").trim();
                let (offset, negative) = if legacy {
                    if n.attributes().len() != 0 {
                        return Err("Unexpected legacy base offset attributes.".into());
                    }
                    (
                        number(value.strip_prefix('-').unwrap_or(value))?,
                        value.starts_with('-'),
                    )
                } else {
                    let direction = attribute(n, "subtract", 0)?;
                    if !value.is_empty() || direction > 1 {
                        return Err("Invalid XDF base offset.".into());
                    }
                    (
                        number(n.attribute("offset").ok_or("Missing base offset.")?)?,
                        direction == 1,
                    )
                };
                let offset = isize::try_from(offset).map_err(|_| "XDF offset too large.")?;
                bias = Some(if negative { -offset } else { offset });
            }
            _ => {}
        }
    }
    if size.is_none() {
        size = text(header, "binsize").map(number).transpose()?;
    }
    if size == Some(0) {
        return Err("Empty XDF binary region.".into());
    }
    Ok((size, bias.unwrap_or(0)))
}

fn embedded<'a, 'i>(owner: Node<'a, 'i>) -> Result<Node<'a, 'i>> {
    let mut fields = owner.children().filter(|n| n.has_tag_name("EMBEDDEDDATA"));
    let field = fields.next().ok_or("missing embedded data")?;
    if fields.next().is_some() {
        return Err("multiple embedded data declarations".into());
    }
    Ok(field)
}

fn axis_kind(axis: Node<'_, '_>) -> Result<usize> {
    let Some(info) = child(axis, "embedinfo") else {
        return Ok(0);
    };
    let kind = attribute(info, "type", 0)?;
    if kind != 3 && info.has_attribute("linkobjid") {
        return Err("unexpected axis link".into());
    }
    Ok(kind)
}

fn dimension(axis: Option<Node<'_, '_>>, z: Node<'_, '_>, count: &str) -> Result<usize> {
    let axis_count = axis
        .and_then(|a| text(a, "indexcount"))
        .map(number)
        .transpose()?;
    let data_count = z.attribute(count).map(number).transpose()?;
    if let Some(n) = axis_count.or(data_count) {
        if n == 0 || data_count.is_some_and(|v| v != n) {
            return Err(format!("inconsistent {count}"));
        }
        return Ok(n);
    }
    let Some(axis) = axis else { return Ok(1) };
    match axis_kind(axis)? {
        0 => Ok(axis
            .children()
            .filter(|n| n.has_tag_name("LABEL"))
            .count()
            .max(1)),
        1 => {
            let data = embedded(axis)?;
            let rows = attribute(data, "mmedrowcount", 1)?;
            let cols = attribute(data, "mmedcolcount", 1)?;
            if rows.min(cols) != 1 {
                return Err("expected a one-dimensional axis".into());
            }
            Ok(rows.max(cols))
        }
        _ => Err("missing axis dimensions".into()),
    }
}

struct Grid<'a, 'i> {
    rows: usize,
    cols: usize,
    x: Option<Node<'a, 'i>>,
    y: Option<Node<'a, 'i>>,
    z: Node<'a, 'i>,
}

fn grid<'a, 'i>(item: Node<'a, 'i>) -> Result<Grid<'a, 'i>> {
    let (mut x, mut y, mut z) = (None, None, None);
    for axis in item.children().filter(|n| n.has_tag_name("XDFAXIS")) {
        let slot = match axis.attribute("id") {
            Some("x" | "X") => &mut x,
            Some("y" | "Y") => &mut y,
            Some("z" | "Z") => &mut z,
            _ => return Err("unknown XDF axis".into()),
        };
        if slot.replace(axis).is_some() {
            return Err("duplicate XDF axis".into());
        }
    }
    let z = z.ok_or("missing Z axis")?;
    let data = embedded(z)?;
    let rows = dimension(y, data, "mmedrowcount")?;
    let cols = dimension(x, data, "mmedcolcount")?;
    rows.checked_mul(cols).ok_or("table too large")?;
    Ok(Grid {
        rows,
        cols,
        x,
        y,
        z,
    })
}

fn equation(source: Node<'_, '_>) -> Result<(f64, f64)> {
    let mut maths = source.children().filter(|n| n.has_tag_name("MATH"));
    let Some(math) = maths.next() else {
        return Ok((1., 0.));
    };
    if maths.next().is_some() || math.attributes().len() != 1 {
        return Err("per-cell or multiple XDF equations are unsupported".into());
    }
    let expression = math.attribute("equation").ok_or("missing XDF equation")?;
    let mut variables = math.children().filter(Node::is_element);
    let Some(var) = variables.next() else {
        return crate::affine(expression);
    };
    let id = var.attribute("id").ok_or("missing VAR id")?;
    if !var.has_tag_name("VAR")
        || var.attributes().len() != 1
        || var.children().any(|c| c.is_element())
        || variables.next().is_some()
        || id.is_empty()
        || !id
            .bytes()
            .enumerate()
            .all(|(i, c)| c.is_ascii_alphabetic() || c == b'_' || (i > 0 && c.is_ascii_digit()))
    {
        return Err("unsupported XDF equation variable".into());
    }
    if id.eq_ignore_ascii_case("x") {
        return crate::affine(expression);
    }
    // Replace only a complete variable token. Never interpret a reference to another symbol.
    let mut normalized = String::new();
    let mut rest = expression;
    while let Some(start) = rest.find(|c: char| c == '_' || c.is_ascii_alphabetic()) {
        normalized.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest
            .find(|c: char| c != '_' && !c.is_ascii_alphanumeric())
            .unwrap_or(rest.len());
        let word = &rest[..end];
        if word.eq_ignore_ascii_case("x") {
            return Err("undeclared variable X".into());
        }
        normalized.push_str(if word.eq_ignore_ascii_case(id) {
            "x"
        } else {
            word
        });
        rest = &rest[end..];
    }
    normalized.push_str(rest);
    crate::affine(&normalized)
}

fn decimals(owner: Node<'_, '_>) -> Result<usize> {
    let n = number(text(owner, "decimalpl").unwrap_or("2"))?;
    if n > 15 {
        return Err("unsupported display precision".into());
    }
    Ok(n)
}

fn unit<'a>(owner: Node<'a, '_>) -> &'a str {
    text(owner, "units")
        .filter(|x| !x.is_empty())
        .unwrap_or("raw value")
}

struct Layout<'a, 'i> {
    bias: isize,
    size: Option<usize>,
    links: HashMap<usize, Option<Node<'a, 'i>>>,
    remaining_offsets: usize,
}

struct Embedded {
    address: usize,
    bits: usize,
    flags: usize,
}

impl Layout<'_, '_> {
    fn storage(
        &self,
        owner: Node<'_, '_>,
        rows: usize,
        cols: usize,
        axis: bool,
    ) -> Result<Embedded> {
        let data = embedded(owner)?;
        for attr in data.attributes() {
            if !matches!(
                attr.name(),
                "mmedaddress"
                    | "mmedelementsizebits"
                    | "mmedtypeflags"
                    | "mmedrowcount"
                    | "mmedcolcount"
                    | "mmedmajorstridebits"
                    | "mmedminorstridebits"
            ) {
                return Err(format!("unsupported embedded attribute {}", attr.name()));
            }
        }
        let address = number(
            data.attribute("mmedaddress")
                .ok_or("missing embedded address")?,
        )?
        .checked_add_signed(self.bias)
        .ok_or("XDF offset outside address space")?;
        let bits = attribute(data, "mmedelementsizebits", 8)?;
        let flags = attribute(data, "mmedtypeflags", 0)?;
        if !matches!(bits, 8 | 16 | 32) || flags > 7 {
            return Err(format!(
                "unsupported {bits}-bit layout with flags {flags:#x}"
            ));
        }
        let count = rows.checked_mul(cols).ok_or("table too large")?;
        let (major, minor) = if axis {
            (count, 1)
        } else if flags & 4 != 0 {
            (rows, cols)
        } else {
            (cols, rows)
        };
        for (key, n) in [
            ("mmedmajorstridebits", major),
            ("mmedminorstridebits", minor),
        ] {
            let stride = attribute(data, key, 0)?;
            if n > 1 && stride != 0 && stride != bits {
                return Err(format!("unsupported {key} {stride}"));
            }
        }
        let matches =
            |r, c| -> Result<bool> {
                Ok(attribute(data, "mmedrowcount", r)? == r
                    && attribute(data, "mmedcolcount", c)? == c)
            };
        if !(matches(rows, cols)? || axis && matches(cols, rows)?) {
            return Err("inconsistent embedded dimensions".into());
        }
        let end = count
            .checked_mul(bits / 8)
            .and_then(|n| address.checked_add(n))
            .ok_or("storage overflow")?;
        if self.size.is_some_and(|len| end > len) {
            return Err("storage outside the declared image".into());
        }
        Ok(Embedded {
            address,
            bits,
            flags,
        })
    }

    fn field(
        &self,
        source: Node<'_, '_>,
        name: &str,
        rows: usize,
        cols: usize,
        axis: bool,
    ) -> Result<Field> {
        let Embedded {
            address,
            bits,
            flags,
        } = self.storage(source, rows, cols, axis)?;
        let mut storage = match (bits, flags & 3) {
            (8, 0 | 2) => Storage::U8,
            (8, 1 | 3) => Storage::I8,
            (16, 0) => Storage::U16Be,
            (16, 1) => Storage::I16Be,
            (16, 2) => Storage::U16Le,
            (16, 3) => Storage::I16Le,
            (32, 0) => Storage::U32Be,
            (32, 1) => Storage::I32Be,
            (32, 2) => Storage::U32Le,
            (32, 3) => Storage::I32Le,
            _ => return Err(format!("unsupported {bits}-bit field")),
        };
        let (step, bias) = equation(source)?;
        let mut precision = decimals(source)?;
        match number(text(source, "outputtype").unwrap_or("1"))? {
            0..=2 => {}
            3 if step.fract() == 0. && bias.fract() == 0. => {
                storage = Storage::Hex(Box::new(storage));
                precision = 0;
            }
            3 => return Err("fractional hexadecimal conversion is unsupported".into()),
            other => return Err(format!("unsupported XDF output type {other}")),
        }
        Ok(Field {
            name: name.into(),
            unit: unit(source).into(),
            address,
            step,
            bias,
            decimals: precision,
            storage,
        })
    }

    fn axis(&self, name: &str, node: Option<Node<'_, '_>>, size: usize) -> Result<Field> {
        let Some(axis) = node.filter(|_| size > 1) else {
            return Ok(Field::index(name));
        };
        match axis_kind(axis)? {
            0 => {
                // Manual labels are already display values, even if inactive storage remains.
                let mut labels = Vec::new();
                for label in axis.children().filter(|n| n.has_tag_name("LABEL")) {
                    labels.push((
                        number(label.attribute("index").ok_or("missing label index")?)?,
                        label.attribute("value").ok_or("missing label value")?,
                    ));
                }
                let mut field = Field::index(name);
                if labels.is_empty() {
                    return Ok(field);
                }
                labels.sort_unstable_by_key(|(i, _)| *i);
                if labels.len() != size || !labels.iter().enumerate().all(|(i, (j, _))| i == *j) {
                    return Err("incomplete or duplicate labels".into());
                }
                field.unit = unit(axis).into();
                field.decimals = decimals(axis)?;
                let numbers: Option<Vec<_>> = labels
                    .iter()
                    .map(|(_, s)| s.trim().parse::<f64>().ok().filter(|v| v.is_finite()))
                    .collect();
                field.storage = if let Some(values) = numbers
                    && number(text(axis, "outputtype").unwrap_or("1"))? != 4
                {
                    Storage::Fixed(values)
                } else {
                    Storage::Labels(labels.into_iter().map(|(_, s)| s.into()).collect())
                };
                Ok(field)
            }
            1 => self.field(axis, name, 1, size, true),
            3 => {
                let id = number(
                    child(axis, "embedinfo")
                        .and_then(|n| n.attribute("linkobjid"))
                        .ok_or("invalid axis link ''")?,
                )?;
                let target = self
                    .links
                    .get(&id)
                    .copied()
                    .flatten()
                    .ok_or_else(|| format!("unresolved axis link {id:#x}"))?;
                let linked = grid(target)?;
                if linked.rows.min(linked.cols) != 1 || linked.rows.max(linked.cols) != size {
                    return Err(format!("incompatible linked axis {id:#x}"));
                }
                let mut field = self.field(
                    linked.z,
                    text(target, "title").unwrap_or(name),
                    linked.rows,
                    linked.cols,
                    false,
                )?;
                if text(linked.z, "units").is_none() {
                    field.unit = unit(axis).into();
                }
                Ok(field)
            }
            kind => Err(format!("unsupported axis source {kind}")),
        }
    }

    fn item(&mut self, node: Node<'_, '_>) -> Result<(Table, usize)> {
        let name = text(node, "title")
            .filter(|s| !s.is_empty())
            .ok_or("missing item title")?;
        let mut table = Table {
            rows: 1,
            cols: 1,
            values: Field::index(name),
            x: Field::index("X"),
            y: Field::index("Y"),
            kind: Kind::Scalar,
            locked: false,
        };
        let mut flag_end = 0;
        match node.tag_name().name() {
            "XDFTABLE" => {
                let Grid {
                    rows,
                    cols,
                    x,
                    y,
                    z,
                } = grid(node)?;
                table.rows = rows;
                table.cols = cols;
                table.values = self.field(z, name, rows, cols, false)?;
                table.x = self.axis("X", x, cols)?;
                table.y = self.axis("Y", y, rows)?;
                table.kind = match (rows, cols) {
                    (1, 1) => Kind::Scalar,
                    (1, _) | (_, 1) => Kind::Curve,
                    _ => Kind::Map,
                };
                if rows > 1 && cols > 1 && attribute(embedded(z)?, "mmedtypeflags", 0)? & 4 != 0 {
                    // Packed column-major bytes. Keep the UI and logical edits row-major.
                    let width = table.values.storage.width();
                    let len = rows * cols * width; // products checked in storage()
                    self.remaining_offsets = self
                        .remaining_offsets
                        .checked_sub(len)
                        .ok_or("column-major offset list exceeds the definition memory limit")?;
                    let mut offsets = Vec::with_capacity(len);
                    for row in 0..rows {
                        for col in 0..cols {
                            let start = table.values.address + (col * rows + row) * width;
                            offsets.extend(start..start + width);
                        }
                    }
                    table.values.storage = Storage::Mapped {
                        storage: Box::new(table.values.storage),
                        offsets,
                    };
                }
            }
            "XDFCONSTANT" => table.values = self.field(node, name, 1, 1, false)?,
            "XDFFLAG" => {
                let Embedded {
                    address,
                    bits,
                    flags,
                } = self.storage(node, 1, 1, false)?;
                let mask = number(text(node, "mask").ok_or("missing flag mask")?)?;
                let bit = mask.trailing_zeros() as usize;
                if !mask.is_power_of_two() || bit >= bits {
                    return Err("expected a single flag bit within storage".into());
                }
                table.values.address = address;
                table.values.decimals = 2;
                table.values.storage = match (bits, flags & 2 != 0) {
                    (8, _) => Storage::U8,
                    (16, true) => Storage::U16Le,
                    (16, false) => Storage::U16Be,
                    (_, true) => Storage::U32Le,
                    (_, false) => Storage::U32Be,
                };
                flag_end = address + bits / 8;
            }
            tag => return Err(format!("unsupported XDF item {tag}")),
        }
        table.validate(self.size.unwrap_or(usize::MAX))?;
        Ok((table, flag_end))
    }
}

pub fn parse(xml: &str) -> Result<Definition> {
    let mut def = parse_for_export(xml)?;
    for (i, (table, metadata)) in def.tables.iter_mut().zip(&def.metadata).enumerate() {
        if let Some(bit) = metadata.flag_position {
            let word = &mut table.values;
            def.flag_words.insert(i, word.clone());
            // Edit only the bit's byte. Comparison uses the original word.
            let byte = if word.storage.endian() == "big" {
                word.storage.width() - 1 - bit / 8
            } else {
                bit / 8
            };
            word.address += byte;
            word.storage = Storage::Bit((bit % 8) as u8);
            word.decimals = 0;
            table.kind = Kind::Switch(vec![(0, "Off".into()), (1, "On".into())]);
        }
    }
    Ok(def)
}

/// Export the unsigned storage word of a flag as declared, before masking.
pub fn parse_for_export(xml: &str) -> Result<Definition> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| format!("Invalid XML XDF. {e}"))?;
    let root = doc.root_element();
    let header = child(root, "XDFHEADER").ok_or("Missing XDF header.")?;
    if !root.has_tag_name("XDFFORMAT")
        || root
            .children()
            .filter(|n| n.has_tag_name("XDFHEADER"))
            .count()
            != 1
    {
        return Err("Expected XDFFORMAT with one XDFHEADER.".into());
    }
    let title = text(header, "deftitle").unwrap_or_default().to_owned();
    let (size, bias) = header_layout(header)?;
    let mut categories = HashMap::new();
    for c in header.children().filter(|n| n.has_tag_name("CATEGORY")) {
        let index = number(c.attribute("index").ok_or("missing category index")?)?;
        if let Some(name) = c.attribute("name") {
            categories.insert(index.checked_add(1).ok_or("category index overflow")?, name);
        }
    }
    let mut layout = Layout {
        bias,
        size,
        links: HashMap::new(),
        // Dimensions in an untrusted file must not trigger an unbounded allocation.
        remaining_offsets: 4 * 1024 * 1024,
    };
    for item in root.children().filter(|n| n.has_tag_name("XDFTABLE")) {
        if let Some(id) = item.attribute("uniqueid").and_then(|s| number(s).ok()) {
            // Duplicated IDs must never resolve to either table.
            layout
                .links
                .entry(id)
                .and_modify(|target| *target = None)
                .or_insert(Some(item));
        }
    }
    let mut def = Definition {
        identity: identity(&title, size),
        flag_words: HashMap::new(),
        title,
        size,
        tables: Vec::new(),
        metadata: Vec::new(),
        warnings: Vec::new(),
        required_size: 0,
    };
    let mut names = HashSet::new();
    for node in root.children().filter(|n| n.is_element() && *n != header) {
        let item = layout.item(node).and_then(|(table, flag_end)| {
            let mut category = None;
            for c in node.children().filter(|n| n.has_tag_name("CATEGORYMEM")) {
                if let Some(name) = categories.get(&attribute(c, "category", 0)?) {
                    category = Some((*name).to_owned());
                    break;
                }
            }
            let description = text(node, "description")
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            Ok((
                table,
                flag_end,
                Metadata {
                    flag_position: text(node, "mask")
                        .and_then(|s| number(s).ok())
                        .filter(|_| node.has_tag_name("XDFFLAG"))
                        .map(|mask| mask.trailing_zeros() as usize),
                    category,
                    description,
                },
            ))
        });
        match item {
            Ok((mut table, flag_end, meta)) => {
                let name = &mut table.values.name;
                if !names.insert(name.clone()) {
                    let base = format!("{name} [{:#x}]", table.values.address);
                    *name = base.clone();
                    let mut n = 2;
                    while !names.insert(name.clone()) {
                        *name = format!("{base} ({n})");
                        n += 1;
                    }
                }
                def.tables.push(table);
                def.metadata.push(meta);
                def.required_size = def.required_size.max(flag_end);
            }
            Err(reason) => {
                let name = text(node, "title").unwrap_or(node.tag_name().name());
                def.warnings.push(format!("{name}: {reason}"));
            }
        }
    }
    if def.tables.is_empty() {
        let detail = def
            .warnings
            .first()
            .map_or("No calibration items defined.", String::as_str);
        return Err(format!("No supported XDF items. {detail}"));
    }
    Ok(def)
}
