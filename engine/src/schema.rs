//! Resolved table layouts. Addresses here are byte offsets in the current image.

#[derive(Clone, Debug, PartialEq)]
pub enum Storage {
    U8,
    I8,
    U16Le,
    U16Be,
    I16Le,
    I16Be,
    I32Le,
    I32Be,
    U32Le,
    U32Be,
    Bit(u8),
    Hex(Box<Storage>),
    /// Round each explicit XML conversion to five decimal places.
    XmlScaled {
        storage: Box<Storage>,
        inverse: bool,
        negative_zero: bool,
    },
    /// One named switch value backed by a byte sequence, never by an integer.
    Patterns(Vec<Vec<u8>>),
    /// Physical byte offsets in logical row-major order, including each byte of a word.
    Mapped {
        storage: Box<Storage>,
        offsets: Vec<usize>,
    },
    /// Zero-based section numbers passed through the field's scale.
    Index,
    /// Explicit real breakpoints with no writable image range.
    Fixed(Vec<f64>),
    Labels(Vec<String>),
}

impl Storage {
    pub fn endian(&self) -> &'static str {
        match self.base() {
            Self::U16Le | Self::I16Le | Self::U32Le | Self::I32Le => "little",
            Self::U16Be | Self::I16Be | Self::U32Be | Self::I32Be => "big",
            Self::Hex(inner) => inner.endian(),
            _ => "",
        }
    }

    pub fn base(&self) -> &Self {
        match self {
            Self::Mapped { storage, .. } | Self::XmlScaled { storage, .. } => storage.base(),
            _ => self,
        }
    }

    pub fn width(&self) -> usize {
        match self {
            Self::U8 | Self::I8 | Self::Bit(_) => 1,
            Self::Hex(storage) | Self::Mapped { storage, .. } | Self::XmlScaled { storage, .. } => {
                storage.width()
            }
            Self::Patterns(patterns) => patterns.first().map_or(0, Vec::len),
            Self::U16Le | Self::U16Be | Self::I16Le | Self::I16Be => 2,
            Self::I32Le | Self::I32Be | Self::U32Le | Self::U32Be => 4,
            Self::Index | Self::Fixed(_) | Self::Labels(_) => 0,
        }
    }

    pub fn bounds(&self) -> Option<(i64, i64)> {
        match self {
            Self::U8 => Some((0, 255)),
            Self::I8 => Some((-128, 127)),
            Self::U16Le | Self::U16Be => Some((0, 65535)),
            Self::I16Le | Self::I16Be => Some((-32768, 32767)),
            Self::I32Le | Self::I32Be => Some((i32::MIN.into(), i32::MAX.into())),
            Self::U32Le | Self::U32Be => Some((0, u32::MAX.into())),
            Self::Bit(_) => Some((0, 1)),
            Self::Hex(storage) | Self::Mapped { storage, .. } | Self::XmlScaled { storage, .. } => {
                storage.bounds()
            }
            Self::Patterns(patterns) => Some((0, patterns.len() as i64 - 1)),
            Self::Index | Self::Fixed(_) | Self::Labels(_) => None,
        }
    }

    pub(crate) fn mask(&self) -> u8 {
        if let Self::Bit(bit) = self.base() {
            1 << bit
        } else {
            u8::MAX
        }
    }

    pub(crate) fn decode(&self, bytes: &[u8]) -> i64 {
        match self {
            Self::U8 => bytes[0] as i64,
            Self::I8 => bytes[0] as i8 as i64,
            Self::U16Le => u16::from_le_bytes([bytes[0], bytes[1]]) as i64,
            Self::U16Be => u16::from_be_bytes([bytes[0], bytes[1]]) as i64,
            Self::I16Le => i16::from_le_bytes([bytes[0], bytes[1]]) as i64,
            Self::I16Be => i16::from_be_bytes([bytes[0], bytes[1]]) as i64,
            Self::I32Le => i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as i64,
            Self::I32Be => i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as i64,
            Self::U32Le => u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as i64,
            Self::U32Be => u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as i64,
            Self::Hex(storage) | Self::Mapped { storage, .. } | Self::XmlScaled { storage, .. } => {
                storage.decode(bytes)
            }
            Self::Patterns(_) => {
                unreachable!("Switch patterns are compared as complete byte sequences")
            }
            Self::Bit(bit) => i64::from((bytes[0] >> bit) & 1),
            Self::Index | Self::Fixed(_) | Self::Labels(_) => {
                unreachable!("fixed labels have no bytes")
            }
        }
    }

    pub(crate) fn encode(&self, raw: i64) -> [u8; 4] {
        match self {
            Self::U8 | Self::I8 => [raw as u8, 0, 0, 0],
            Self::U16Le | Self::I16Le | Self::U32Le | Self::I32Le => (raw as u32).to_le_bytes(),
            Self::U16Be | Self::I16Be => ((raw as u32) << 16).to_be_bytes(),
            Self::U32Be | Self::I32Be => (raw as u32).to_be_bytes(),
            Self::Hex(storage) | Self::Mapped { storage, .. } | Self::XmlScaled { storage, .. } => {
                storage.encode(raw)
            }
            Self::Patterns(_) => {
                unreachable!("Switch patterns are written as complete byte sequences")
            }
            Self::Bit(bit) => [(raw as u8) << bit, 0, 0, 0],
            Self::Index | Self::Fixed(_) | Self::Labels(_) => {
                unreachable!("fixed labels have no bytes")
            }
        }
    }
}

#[derive(Clone)]
pub(crate) struct Offsets<'a> {
    range: std::ops::Range<usize>,
    mapped: Option<&'a [usize]>,
}

impl Iterator for Offsets<'_> {
    type Item = usize;

    fn next(&mut self) -> Option<usize> {
        self.range
            .next()
            .map(|i| self.mapped.map_or(i, |offsets| offsets[i]))
    }
}

impl PartialEq for Offsets<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.clone().eq(other.clone())
    }
}

fn round_five(value: f64) -> f64 {
    let scaled = value * 100_000.;
    if scaled.abs() < (1u64 << 52) as f64 && scaled.fract().abs() != 0.5 {
        return scaled.round() / 100_000.;
    }
    // At a half step binary multiplication can itself introduce a tie.
    // Decimal formatting rounds the original value directly.
    format!("{value:.5}").parse().unwrap_or(value)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub name: String,
    pub unit: String,
    pub address: usize,
    pub step: f64,
    pub bias: f64,
    pub decimals: usize,
    pub storage: Storage,
}

impl Field {
    /// File offsets in storage order, including words that cross mapped segments.
    pub fn word_offsets(&self) -> Option<Vec<usize>> {
        self.offsets(0).map(Iterator::collect)
    }

    pub(crate) fn word_value(&self, image: &[u8]) -> Option<f64> {
        let offsets = self.offsets(0)?;
        if offsets.clone().any(|i| i >= image.len()) {
            return None;
        }
        Some(self.real(self.read_storage(offsets, image)))
    }

    pub fn index(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            unit: String::new(),
            address: 0,
            step: 1.,
            bias: 0.,
            decimals: 0,
            storage: Storage::Index,
        }
    }

    pub fn real(&self, raw: i64) -> f64 {
        let value = raw as f64 * self.step + self.bias;
        match self.unmapped() {
            Storage::XmlScaled {
                negative_zero: true,
                ..
            } if value == 0. => -0.,
            // Keep XML's five-place convention unless it erases storage levels.
            Storage::XmlScaled { .. } if self.step.abs() >= 0.00001 => round_five(value),
            _ => value,
        }
    }

    fn unmapped(&self) -> &Storage {
        match &self.storage {
            Storage::Mapped { storage, .. } => storage.as_ref(),
            other => other,
        }
    }

    pub fn format(&self, value: f64) -> String {
        if let Storage::Hex(storage) = self.storage.base() {
            let width = 2 * storage.width();
            let n = value.round_ties_even() as i64;
            return if n < 0 {
                format!("0x-{:0width$X}", n.unsigned_abs(), width = width - 1)
            } else {
                format!("0x{n:0width$X}")
            };
        }
        format!("{:.*}", self.decimals, value)
    }

    pub(crate) fn validate(&self, count: usize, len: usize) -> Result<(), String> {
        if count == 0 || self.decimals > 15 {
            return Err(format!(
                "Invalid size or display precision for {}.",
                self.name
            ));
        }
        if let Storage::Fixed(values) = &self.storage {
            if values.len() != count || values.iter().any(|v| !v.is_finite()) {
                return Err(format!("Invalid fixed axis for {}.", self.name));
            }
            return Ok(());
        }
        if let Storage::Labels(values) = &self.storage {
            if values.len() != count {
                return Err("Wrong number of labels.".into());
            }
            return Ok(());
        }
        if let Storage::Patterns(patterns) = self.storage.base() {
            let width = self.storage.width();
            if count != 1
                || width == 0
                || patterns
                    .iter()
                    .enumerate()
                    .any(|(i, p)| p.len() != width || patterns[..i].contains(p))
            {
                return Err("Invalid or duplicate switch byte pattern.".into());
            }
        }
        if let Storage::XmlScaled { storage, .. } = self.unmapped()
            && (storage.width() == 0
                || matches!(
                    storage.as_ref(),
                    Storage::Mapped { .. } | Storage::XmlScaled { .. } | Storage::Patterns(_)
                ))
        {
            return Err("Invalid XML conversion storage.".into());
        }
        if let Storage::Hex(inner) = self.storage.base()
            && !matches!(
                inner.as_ref(),
                Storage::U8
                    | Storage::I8
                    | Storage::U16Le
                    | Storage::U16Be
                    | Storage::I16Le
                    | Storage::I16Be
                    | Storage::I32Le
                    | Storage::I32Be
                    | Storage::U32Le
                    | Storage::U32Be
            )
        {
            return Err("Hex display requires integer storage.".into());
        }
        if matches!(self.storage.base(),Storage::Bit(bit) if *bit >=8) {
            return Err("Bit must be within one byte.".into());
        }
        if self.step == 0. || !self.step.is_finite() || !self.bias.is_finite() {
            return Err(format!("Invalid scale for {}.", self.name));
        }
        if let Storage::Mapped { storage, offsets } = &self.storage {
            if matches!(storage.as_ref(), Storage::Mapped { .. })
                || storage.width() == 0
                || count.checked_mul(storage.width()) != Some(offsets.len())
                || offsets.iter().any(|&i| i >= len)
            {
                return Err("Invalid physical byte layout.".into());
            }
            let mut sorted = offsets.clone();
            sorted.sort_unstable();
            if sorted.windows(2).any(|p| p[0] == p[1]) {
                return Err("Repeated physical byte offset.".into());
            }
        }
        if let Some((lo, hi)) = self.storage.bounds() {
            if !self.real(lo).is_finite() || !self.real(hi).is_finite() {
                return Err(format!("Scale exceeds numeric range for {}.", self.name));
            }
            if matches!(self.storage, Storage::Mapped { .. }) {
                return Ok(());
            }
            let end = count
                .checked_mul(self.storage.width())
                .and_then(|n| self.address.checked_add(n));
            if end.is_none_or(|end| end > len) {
                return Err(format!("{} is outside the image.", self.name));
            }
        } else if !(self.step * (count - 1) as f64 + self.bias).is_finite() {
            return Err(format!("Index exceeds numeric range for {}.", self.name));
        }
        Ok(())
    }

    /// Logical cells touched by the sorted physical offsets from Document::last_edit_bytes.
    pub fn affected_cells(&self, count: usize, bytes: &[usize]) -> Vec<usize> {
        let width = self.storage.width();
        if width == 0 {
            return Vec::new();
        }
        if let Storage::Mapped { offsets, .. } = &self.storage {
            // Even bytes of a single word can live in disjoint segments.
            return offsets
                .chunks_exact(width)
                .take(count)
                .enumerate()
                .filter_map(|(i, word)| {
                    word.iter()
                        .any(|p| bytes.binary_search(p).is_ok())
                        .then_some(i)
                })
                .collect();
        }
        let start = bytes.partition_point(|&p| p < self.address);
        let mut cells: Vec<_> = bytes[start..]
            .iter()
            .map(|&p| (p - self.address) / width)
            .take_while(|&i| i < count)
            .collect();
        cells.dedup();
        cells
    }

    pub(crate) fn offsets(&self, index: usize) -> Option<Offsets<'_>> {
        let width = self.storage.width();
        if width == 0 {
            return None;
        }
        let (start, mapped) = match &self.storage {
            Storage::Mapped { offsets, .. } => (index * width, Some(offsets.as_slice())),
            _ => (self.address + index * width, None),
        };
        Some(Offsets {
            range: start..start + width,
            mapped,
        })
    }

    pub(crate) fn read_storage(&self, offsets: Offsets<'_>, image: &[u8]) -> i64 {
        let bytes = offsets.map(|i| image[i]);
        if let Storage::Patterns(patterns) = self.storage.base() {
            return patterns
                .iter()
                .position(|pattern| bytes.clone().eq(pattern.iter().copied()))
                .map_or(-1, |i| i as i64);
        }
        let mut raw = [0; 4];
        for (out, byte) in raw.iter_mut().zip(bytes) {
            *out = byte;
        }
        self.storage.decode(&raw)
    }

    pub(crate) fn quantize(&self, value: f64) -> Result<i64, String> {
        self.quantized(value, true)
    }

    /// Import and analysis must report clipping instead of silently losing data.
    pub fn quantize_strict(&self, value: f64) -> Result<i64, String> {
        self.quantized(value, false)
    }

    fn quantized(&self, value: f64, clamp: bool) -> Result<i64, String> {
        if matches!(self.storage.base(), Storage::Patterns(_)) {
            return Err("Choose a named preset.".into());
        }
        let (min, max) = self.storage.bounds().ok_or("This axis is fixed.")?;
        let mut raw = (value - self.bias) / self.step;
        if matches!(self.unmapped(), Storage::XmlScaled { inverse: true, .. }) {
            raw = round_five(raw);
        }
        if !raw.is_finite() {
            return Err(format!(
                "Enter a valid number for {} ({}).",
                self.name, self.unit
            ));
        }
        let rounded = raw.round_ties_even();
        if !clamp && !(min as f64..=max as f64).contains(&rounded) {
            return Err(format!("{} exceeds the representable range.", self.name));
        }
        Ok(rounded.clamp(min as f64, max as f64) as i64)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Map,
    Curve,
    Scalar,
    Switch(Vec<(i64, String)>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub rows: usize,
    pub cols: usize,
    pub values: Field,
    pub x: Field,
    pub y: Field,
    pub kind: Kind,
    pub locked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Cell(usize, usize), // row, column
    X(usize),
    Y(usize),
}

#[derive(Debug)]
pub struct Reading {
    pub address: Option<usize>,
    pub raw: Option<i64>,
    pub original_raw: Option<i64>,
    pub real: f64,
    pub original_real: f64,
    pub text: String,
    pub original: String,
    pub editable: bool,
    pub changed: bool,
}

impl Table {
    /// First byte in this table's coordinate system, including oriented layouts.
    pub fn storage_address(&self, target: Target) -> Option<usize> {
        let (field, index) = self.locate(target).ok()?;
        field.offsets(index)?.next()
    }

    /// Declared bytes in storage order. A bit switch contributes only its mask.
    pub fn switch_choices(&self) -> impl Iterator<Item = (&str, Vec<u8>)> {
        let storage = &self.values.storage;
        self.presets(Target::Cell(0, 0))
            .unwrap_or_default()
            .iter()
            .map(move |(code, label)| {
                let bytes = match storage.base() {
                    Storage::Patterns(patterns) => patterns[*code as usize].clone(),
                    _ => storage.encode(*code)[..storage.width()].to_vec(),
                };
                (label.as_str(), bytes)
            })
    }

    pub(crate) fn validate(&self, len: usize) -> Result<(), String> {
        let count = self.rows.checked_mul(self.cols).ok_or("Table too large.")?;
        self.values.validate(count, len)?;
        self.x.validate(self.cols, len)?;
        self.y.validate(self.rows, len)?;
        if matches!(self.x.storage.base(), Storage::Patterns(_))
            || matches!(self.y.storage.base(), Storage::Patterns(_))
        {
            return Err("A byte pattern cannot be used as an axis.".into());
        }
        if let Storage::Patterns(patterns) = self.values.storage.base()
            && !matches!(&self.kind,Kind::Switch(presets) if patterns.len()==presets.len())
        {
            return Err("A byte pattern needs a matching named switch.".into());
        }
        let (lo, hi) = self
            .values
            .storage
            .bounds()
            .ok_or("Table values require storage.")?;
        match &self.kind {
            Kind::Scalar | Kind::Switch(_) if count != 1 => {
                return Err("Expected a single value.".into());
            }
            Kind::Curve if self.rows != 1 && self.cols != 1 => {
                return Err("Expected a single row or column.".into());
            }
            Kind::Switch(presets) => {
                if presets.is_empty() {
                    return Err("A switch needs named presets.".into());
                }
                for (i, (raw, label)) in presets.iter().enumerate() {
                    if !(lo..=hi).contains(raw)
                        || label.trim().is_empty()
                        || label.trim() != label
                        || presets[..i].iter().any(|(v, n)| v == raw || n == label)
                    {
                        return Err("Invalid or duplicate switch preset.".into());
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub(crate) fn stored_fields(&self) -> impl Iterator<Item = (&Field, usize)> {
        [
            (&self.values, self.cols * self.rows),
            (&self.x, self.cols),
            (&self.y, self.rows),
        ]
        .into_iter()
        .filter(|(field, _)| field.storage.width() > 0)
    }

    pub(crate) fn stored_bytes(&self) -> impl Iterator<Item = (usize, u8)> {
        self.stored_fields().flat_map(|(field, count)| {
            (0..count)
                .flat_map(move |i| field.offsets(i).into_iter().flatten())
                .map(move |address| (address, field.storage.mask()))
        })
    }

    pub(crate) fn dirty(&self, bytes: &[u8], saved: &[u8]) -> bool {
        self.stored_fields().any(|(f, n)| {
            let width = f.storage.width();
            let mask = f.storage.mask();
            let changed = |i: usize| (bytes[i] ^ saved[i]) & mask != 0;
            if let Storage::Mapped { offsets, .. } = &f.storage {
                return offsets.iter().copied().any(changed);
            }
            let range = f.address..f.address + n * width;
            if mask == u8::MAX {
                bytes[range.clone()] != saved[range]
            } else {
                range.into_iter().any(changed)
            }
        })
    }

    pub(crate) fn locate(&self, target: Target) -> Result<(&Field, usize), String> {
        match target {
            Target::Cell(r, c) if r < self.rows && c < self.cols => {
                Ok((&self.values, r * self.cols + c))
            }
            Target::X(c) if c < self.cols => Ok((&self.x, c)),
            Target::Y(r) if r < self.rows => Ok((&self.y, r)),
            _ => Err("Selection is outside the table.".into()),
        }
    }

    pub(crate) fn presets(&self, target: Target) -> Option<&[(i64, String)]> {
        match (&self.kind, target) {
            (Kind::Switch(presets), Target::Cell(..)) => Some(presets),
            _ => None,
        }
    }

    // A compact checkpoint follows stored_fields order even for mapped axes.
    pub(crate) fn checkpoint_start(&self, target: Target, index: usize, width: usize) -> usize {
        let cells = self.rows * self.cols * self.values.storage.width();
        let start = match target {
            Target::Cell(..) => 0,
            Target::X(_) => cells,
            Target::Y(_) => cells + self.cols * self.x.storage.width(),
        };
        start + index * width
    }

    pub(crate) fn read(
        &self,
        target: Target,
        bytes: &[u8],
        saved: &[u8],
        revert: Option<&[u8]>,
    ) -> Result<Reading, String> {
        let (field, i) = self.locate(target)?;
        let Some(offsets) = field.offsets(i) else {
            let real = match &field.storage {
                Storage::Fixed(values) => values[i],
                _ => i as f64 * field.step + field.bias,
            };
            let text = if let Storage::Labels(labels) = &field.storage {
                labels[i].clone()
            } else {
                field.format(real)
            };
            return Ok(Reading {
                address: None,
                raw: None,
                original_raw: None,
                real,
                original_real: real,
                original: text.clone(),
                text,
                editable: false,
                changed: false,
            });
        };
        let raw = field.read_storage(offsets.clone(), bytes);
        let (baseline, original_offsets) = match revert {
            None => (saved, offsets.clone()),
            Some(point) => {
                let width = field.storage.width();
                let first = self.checkpoint_start(target, i, width);
                (
                    point,
                    Offsets {
                        range: first..first + width,
                        mapped: None,
                    },
                )
            }
        };
        let original = field.read_storage(original_offsets.clone(), baseline);
        let pattern = matches!(field.storage.base(), Storage::Patterns(_));
        let changed = raw != original
            || (pattern
                && offsets
                    .clone()
                    .zip(original_offsets)
                    .any(|(i, j)| bytes[i] != baseline[j]));
        let display = |value| match self.presets(target) {
            Some(presets) => presets
                .iter()
                .find(|(v, _)| *v == value)
                .map_or_else(|| "Unknown".into(), |(_, label)| label.clone()),
            None => field.format(field.real(value)),
        };
        Ok(Reading {
            address: offsets.into_iter().next(),
            raw: (!pattern).then_some(raw),
            original_raw: (!pattern).then_some(original),
            real: field.real(raw),
            original_real: field.real(original),
            text: display(raw),
            original: display(original),
            editable: !self.locked,
            changed,
        })
    }
}
