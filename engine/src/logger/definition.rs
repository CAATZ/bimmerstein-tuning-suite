//! Resolve only the requested ECU id. These are RAM addresses, independent of ROM offsets.
use roxmltree::Node;
use serde::Serialize;

#[derive(Clone, Debug, PartialEq)]
pub enum Formula {
    Linear(f64, f64),
    Bit(u8),
    Mask(u32, bool),
    Unsupported,
}

fn formula(expr: &str) -> Formula {
    if let Ok((a, b)) = crate::affine(expr) {
        return Formula::Linear(a, b);
    }
    if let Ok(v) = expr.parse::<f64>()
        && v.is_finite()
    {
        return Formula::Linear(0., v);
    }
    let compact = expr.to_ascii_lowercase().replace(char::is_whitespace, "");
    let invert = compact.starts_with('!');
    let s = compact.strip_prefix('!').unwrap_or(&compact);
    if let Some(args) = s.strip_prefix("bitwise(").and_then(|s| s.strip_suffix(')')) {
        let fields = args.split(',').collect::<Vec<_>>();
        if let [mask, "x", shift] = fields.as_slice()
            && shift.parse::<u32>().is_ok()
            && let Ok(mask) = mask.parse::<u32>()
        {
            return Formula::Mask(mask, invert);
        }
    }
    Formula::Unsupported
}

#[derive(Debug, Clone, Serialize)]
pub struct Conversion {
    pub units: String,
    pub decimals: usize,
    pub min: Option<f64>,
    pub max: Option<f64>,
    #[serde(skip)]
    pub width: usize,
    #[serde(skip)]
    pub little: bool,
    #[serde(skip)]
    pub signed: bool,
    #[serde(skip)]
    pub formula: Formula,
}

impl Conversion {
    // Both readings and dashboard warnings follow the same underlying raw value.
    pub(super) fn transform_to(&self, next: &Self) -> Option<(f64, f64)> {
        if (self.width, self.little, self.signed) != (next.width, next.little, next.signed)
            || self.formula == Formula::Unsupported
        {
            return None;
        }
        if self.formula == next.formula {
            return Some((1., 0.));
        }
        let (Formula::Linear(a, b), Formula::Linear(d, e)) = (&self.formula, &next.formula) else {
            return None;
        };
        let factor = match (*a, *d) {
            (0., 0.) if *b != 0. && *e != 0. => e / b,
            (0., 0.) => 1.,
            (0., _) | (_, 0.) => return None,
            _ => d / a,
        };
        let offset = e - b * factor;
        (factor.is_finite() && factor != 0. && offset.is_finite()).then_some((factor, offset))
    }

    pub fn identity(units: String) -> Self {
        Self {
            units,
            decimals: 3,
            min: None,
            max: None,
            width: 1,
            little: false,
            signed: false,
            formula: Formula::Linear(1., 0.),
        }
    }
    pub fn decode(&self, data: &[u8]) -> Result<f64, String> {
        let bytes = data.get(..self.width).ok_or("Short reply")?;
        let raw = if self.little {
            bytes.iter().rev().fold(0u32, |a, b| a << 8 | u32::from(*b))
        } else {
            bytes.iter().fold(0u32, |a, b| a << 8 | u32::from(*b))
        };
        let x = if self.signed && raw & (1 << (self.width * 8 - 1)) != 0 {
            f64::from(raw) - 2f64.powi((self.width * 8) as i32)
        } else {
            f64::from(raw)
        };
        let value = match self.formula {
            // Python rounds evaluated expressions to five decimal places. Decimal
            // formatting avoids a second binary rounding at half-way cases.
            Formula::Linear(1., 0.) => x,
            Formula::Linear(a, b) => format!("{:.5}", x * a + b)
                .parse::<f64>()
                .map_err(|_| "Invalid logger value")?,
            Formula::Bit(bit) => f64::from((raw >> bit) & 1),
            Formula::Mask(mask, true) => f64::from(u8::from(raw & mask == 0)),
            Formula::Mask(mask, false) => f64::from(raw & mask),
            Formula::Unsupported => return Err("Unsupported logger conversion".into()),
        };
        value
            .is_finite()
            .then_some(value)
            .ok_or_else(|| "Non-finite logger value".into())
    }
}

#[derive(Clone, Debug)]
pub struct Channel {
    pub id: String,
    pub name: String,
    pub address: Option<u32>,
    pub batch: bool,
    pub count: usize,
    pub conversions: Vec<Conversion>,
    pub choice: usize,
}

impl Channel {
    pub fn discrete(&self) -> bool {
        let conversion = self.conversion();
        if matches!(conversion.formula, Formula::Bit(_) | Formula::Mask(_, true)) {
            return true;
        }
        let units = conversion.units.trim();
        if units.is_empty() {
            return self
                .id
                .strip_prefix('S')
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        }
        ["on/off", "onoff", "bool", "boolean", "switch"]
            .iter()
            .any(|s| units.eq_ignore_ascii_case(s))
    }

    pub fn conversion(&self) -> &Conversion {
        &self.conversions[self.choice]
    }
    pub fn width(&self) -> usize {
        self.count.max(self.conversion().width)
    }
    pub fn problem(&self, memory: bool) -> Option<&'static str> {
        match self.address {
            None => Some("No address for this ECU"),
            Some(0..=31) if memory || !self.batch => Some("ADC requires batch polling"),
            Some(a) if (memory || !self.batch) && a > u16::MAX.into() => {
                Some("Outside compatible address range")
            }
            _ if self.conversion().formula == Formula::Unsupported => {
                Some("Unsupported conversion")
            }
            _ if self.width() > 251 => Some("Invalid read size"),
            _ => None,
        }
    }
}

fn hex(value: Option<&str>) -> Option<u32> {
    let v = value?.trim();
    u32::from_str_radix(
        v.strip_prefix("0x")
            .or_else(|| v.strip_prefix("0X"))
            .unwrap_or(v),
        16,
    )
    .ok()
}

fn conversion(node: Node<'_, '_>, bit: Option<u8>) -> Conversion {
    let attr = |key| node.attribute(key).unwrap_or_default();
    let storage = attr("storagetype");
    let width = match storage {
        "" | "uint8" | "int8" => 1,
        "uint16" | "int16" => 2,
        "uint32" | "int32" | "float" => 4,
        _ => 0,
    };
    let expr = attr("expr").trim();
    let formula = if width == 0 || !matches!(attr("endian"), "" | "big" | "little") {
        Formula::Unsupported
    } else if let Some(bit) = bit {
        if usize::from(bit) < width * 8 {
            Formula::Bit(bit)
        } else {
            Formula::Unsupported
        }
    } else {
        formula(if expr.is_empty() { "x" } else { expr })
    };
    let gauge = |key| attr(key).parse::<f64>().ok().filter(|v| v.is_finite());
    // Missing formats follow the step and offset, up to decode's five places.
    // A declared integer format is different from an omitted format.
    let decimals = match (attr("format").trim(), &formula) {
        ("", Formula::Linear(step, offset)) => {
            let places = |n: &f64| n.to_string().split_once('.').map_or(0, |(_, s)| s.len());
            places(step).max(places(offset)).min(5)
        }
        (format, _) => format.split_once('.').map_or(0, |(_, s)| s.len().min(9)),
    };
    Conversion {
        units: attr("units").into(),
        decimals,
        min: gauge("gauge_min"),
        max: gauge("gauge_max"),
        width,
        little: attr("endian") == "little",
        signed: storage.starts_with("int"),
        formula,
    }
}

pub fn resolve(text: &str, ecu_id: &str) -> Result<Vec<Channel>, String> {
    with_ds2(text, |protocol| {
        resolve_module(protocol, ecu_id).map(|(_, channels)| channels)
    })
}

pub(super) fn with_ds2<T>(
    text: &str,
    use_protocol: impl FnOnce(Node<'_, '_>) -> Result<T, String>,
) -> Result<T, String> {
    // Some logger definitions include an inline DTD. Never load external entities.
    let mut xml = text.to_owned();
    if let Some(start) = xml.find("<!DOCTYPE")
        && let Some(end) = xml[start..].find("]>")
    {
        xml.replace_range(start..start + end + 2, "");
    }
    let doc = roxmltree::Document::parse(&xml).map_err(|e| e.to_string())?;
    let protocol = doc
        .descendants()
        .find(|n| n.has_tag_name("protocol") && n.attribute("id") == Some("DS2"))
        .ok_or("Choose a DS2 logger definition.")?;
    use_protocol(protocol)
}

pub(super) fn resolve_module(
    protocol: Node<'_, '_>,
    ecu_id: &str,
) -> Result<(u8, Vec<Channel>), String> {
    let mut modules = protocol.descendants().filter(|n| n.has_tag_name("module"));
    let address = modules
        .clone()
        .find(|n| {
            n.attribute("id")
                .is_some_and(|id| id.eq_ignore_ascii_case("ecu"))
        })
        .or_else(|| modules.next())
        .and_then(|n| hex(n.attribute("address")))
        .filter(|a| *a != 0)
        .unwrap_or(0x12) as u8;
    let mut channels = Vec::new();
    let mut ids = std::collections::HashSet::new();
    for ep in protocol
        .descendants()
        .filter(|n| n.has_tag_name("ecuparam"))
    {
        let id = ep.attribute("id").unwrap_or_default();
        if id.trim().is_empty() || !ids.insert(id) {
            return Err(format!("Missing or duplicate logger channel ID {id}"));
        }
        let batch =
            hex(ep.attribute("group")) == Some(11) && hex(ep.attribute("subgroup")) == Some(1);
        let ecu = ep.children().find(|n| {
            n.has_tag_name("ecu")
                && n.attribute("id")
                    .unwrap_or_default()
                    .split(',')
                    .any(|s| s.trim() == ecu_id)
        });
        let addrs: Vec<_> = ecu
            .iter()
            .flat_map(|e| e.children())
            .filter(|n| n.has_tag_name("address"))
            .collect();
        let address = addrs.first().and_then(|a| hex(a.text()));
        let bit = addrs
            .first()
            .and_then(|n| n.attribute("bit"))
            .map(str::parse::<u8>)
            .transpose()
            .map_err(|_| format!("Invalid bit for {id}"))?;
        let mut conversions: Vec<_> = ep
            .descendants()
            .filter(|n| n.has_tag_name("conversion"))
            .map(|n| conversion(n, bit))
            .collect();
        if conversions.is_empty() {
            conversions.push(conversion(ep, bit));
        }
        let count = if !batch && let Some(n) = ep.attribute("groupsize") {
            n.parse()
                .map_err(|_| format!("Invalid group size for {id}"))?
        } else {
            addrs.len()
        };
        channels.push(Channel {
            id: id.into(),
            name: ep.attribute("name").unwrap_or(id).into(),
            address,
            batch,
            count,
            conversions,
            choice: 0,
        });
    }
    if channels.is_empty() {
        return Err("No DS2 channels in this definition.".into());
    }
    Ok((address, channels))
}

#[cfg(test)]
mod tests {
    use super::resolve;

    #[test]
    fn display_precision_follows_the_conversion_only_without_a_format() {
        let xml = r#"<protocol id="DS2"><ecuparam id="P18">
            <conversion expr="x*0.008+1.3"/>
            <conversion expr="x*0.008+1.3" format="0"/>
            <conversion expr="x*0.008+1.3" format="0.00"/>
            <conversion expr="x*100"/>
            <conversion expr="x+0.25"/>
            <conversion expr="x/3"/>
        </ecuparam></protocol>"#;
        let channels = resolve(xml, "DEMO001").unwrap();
        let units = &channels[0].conversions;
        let places: Vec<_> = units.iter().map(|u| u.decimals).collect();
        assert_eq!(places, [3, 0, 2, 0, 2, 5]);
        for conversion in &units[..3] {
            assert_eq!(conversion.decode(&[0]).unwrap(), 1.3);
            assert_eq!(conversion.decode(&[1]).unwrap(), 1.308);
            assert_eq!(conversion.decode(&[26]).unwrap(), 1.508);
        }
    }
}
