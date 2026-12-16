//! One read-only DS2 polling plan for logsim, simulation and live adapters.
use super::{Channel, Sample};
use crate::transport::{Device, SerialParams, Transport};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::io::{self, Read};

fn hex(text: &str) -> Result<Vec<u8>, String> {
    let s = text.replace(char::is_whitespace, "");
    if !s.is_ascii() || !s.len().is_multiple_of(2) {
        return Err("Invalid replay hex".into());
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(|_| "Invalid replay hex".into()))
        .collect()
}

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum Replies {
    One(String),
    Many(Vec<String>),
}

#[derive(Default)]
pub(super) struct Responses {
    replies: HashMap<Vec<u8>, VecDeque<Vec<u8>>>,
    pending: VecDeque<u8>,
}

impl Responses {
    pub(super) fn parse(text: &str) -> Result<Self, String> {
        let text = text.trim_start_matches('\u{feff}');
        let mut json = serde_json::Deserializer::from_str(text);
        let raw: HashMap<String, Replies> =
            serde::Deserialize::deserialize(&mut json).map_err(|e| e.to_string())?;
        if let Err(extra) = json.end() {
            // Python's replay reader reports a character offset, including newlines.
            let line = extra.line();
            let start = text
                .split_inclusive('\n')
                .take(line - 1)
                .map(str::len)
                .sum::<usize>();
            let before = &text[..start + extra.column() - 1];
            let column = before.rsplit('\n').next().unwrap().chars().count() + 1;
            return Err(format!(
                "Extra data: line {line} column {column} (char {})",
                before.chars().count()
            ));
        }
        let mut script = Self::default();
        for (key, value) in raw {
            let queue = match value {
                Replies::One(s) => vec![s],
                Replies::Many(list) => list,
            };
            script.replies.insert(
                hex(&key)?,
                queue.iter().map(|s| hex(s)).collect::<Result<_, _>>()?,
            );
        }
        Ok(script)
    }

    fn next(&mut self, request: &[u8]) -> Option<Vec<u8>> {
        let queue = self.replies.get_mut(request)?;
        if queue.len() > 1 {
            queue.pop_front()
        } else {
            queue.front().cloned()
        }
    }
}

// The simulated adapter goes through the same reads and retries as a real one.
impl Device for Responses {
    fn configure(&mut self, _: SerialParams) -> io::Result<()> {
        Ok(())
    }
    fn write(&mut self, request: &[u8]) -> io::Result<usize> {
        self.pending = self.next(request).unwrap_or_default().into();
        Ok(request.len())
    }
    fn read(&mut self, buf: &mut [u8], _: u32) -> io::Result<usize> {
        self.pending.read(buf)
    }
    fn flush_input(&mut self) -> io::Result<()> {
        self.pending.clear();
        Ok(())
    }
}

pub(super) trait Exchange {
    fn receive(&mut self, request: &[u8]) -> io::Result<Vec<u8>>;

    fn exchange(&mut self, request: &[u8]) -> Result<Vec<u8>, String> {
        // Both logsim and the live worker follow ConnectionManager's two
        // retries. A valid negative reply is final except during identification.
        let init = request[2] == 0;
        for _ in 0..2 {
            match self.receive(request) {
                Ok(frame) if !valid(&frame, request[0]) => continue,
                Ok(frame)
                    if init
                        && (frame[2] != 0xa0
                            || frame.len() < 11
                            || frame[3..10]
                                .iter()
                                .all(|b| *b == 0 || b.is_ascii_whitespace())) =>
                {
                    continue;
                }
                Ok(frame) => return Ok(frame),
                Err(e) if e.kind() == io::ErrorKind::TimedOut => continue,
                Err(e) => return Err(e.to_string()),
            }
        }
        self.receive(request).map_err(|e| e.to_string())
    }
}

impl Exchange for Responses {
    fn receive(&mut self, request: &[u8]) -> io::Result<Vec<u8>> {
        self.next(request).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::TimedOut,
                "replay short read: wanted 2, had fewer",
            )
        })
    }
}

fn valid(frame: &[u8], address: u8) -> bool {
    frame.len() >= 4
        && frame[0] == address
        && usize::from(frame[1]) == frame.len()
        && frame.iter().fold(0, |a, b| a ^ b) == 0
}

impl Exchange for Transport {
    fn receive(&mut self, request: &[u8]) -> io::Result<Vec<u8>> {
        let p = SerialParams::DS2;
        let init = request[2] == 0;
        let first = if init {
            p.connect_timeout_ms
        } else {
            p.response_timeout_ms
        };
        let mut receive = || -> io::Result<_> {
            self.flush_input()?;
            self.write(request)?;
            let mut frame = self.read(2, first)?;
            let rest = usize::from(frame[1]).saturating_sub(2);
            frame.extend(self.read(rest, p.inter_byte_timeout_ms)?);
            Ok(frame)
        };
        receive().map_err(|e| match e.kind() {
            io::ErrorKind::TimedOut => io::Error::new(e.kind(), format!("DS2 timeout. {e}")),
            _ => e,
        })
    }
}

pub(super) struct Poller<T> {
    link: T,
    pub address: u8,
    setup: Vec<u8>,
    pub fallback: Option<String>,
    pub overlay: BTreeMap<String, f64>,
}
pub(super) type Script = Poller<Responses>;

impl Script {
    pub fn parse(text: &str) -> Result<(Self, String), String> {
        Self::start(Responses::parse(text)?)
    }
}

impl<T: Exchange> Poller<T> {
    pub(super) fn start(link: T) -> Result<(Self, String), String> {
        let mut script = Self {
            link,
            address: 0x12,
            setup: Vec::new(),
            fallback: None,
            overlay: BTreeMap::new(),
        };
        let init = script.reply(&[0], 7)?;
        let ecu = init[..7]
            .iter()
            .map(|&b| char::from(b))
            .collect::<String>()
            .trim_end_matches('\0')
            .trim()
            .to_owned();
        if ecu.is_empty() {
            return Err("No ECU ID in DS2 response".into());
        }
        Ok((script, ecu))
    }
    fn reply(&mut self, payload: &[u8], required: usize) -> Result<Vec<u8>, String> {
        let mut key = vec![self.address, (payload.len() + 3) as u8];
        key.extend(payload);
        key.push(key.iter().fold(0, |a, b| a ^ b));
        let frame = self.link.exchange(&key)?;
        if !valid(&frame, self.address) {
            return Err("Invalid DS2 reply length, address or checksum".into());
        }
        if frame[2] != 0xa0 {
            return Err(format!("DS2 status {:#04x}", frame[2]));
        }
        if frame.len() - 4 < required {
            return Err("Short DS2 reply".into());
        }
        Ok(frame[3..frame.len() - 1].to_vec())
    }
    pub fn reset(&mut self) {
        self.setup.clear();
        self.overlay.clear();
        self.fallback = None;
    }
    fn decode(
        &mut self,
        c: &Channel,
        data: &[u8],
        values: &mut BTreeMap<String, f64>,
    ) -> Result<(), String> {
        let chunk = data.get(..c.width()).ok_or("Short channel reply")?;
        let displayed = c.conversion().decode(chunk)?;
        values.insert(c.id.clone(), displayed);
        // Editor overlays always use the default definition units, even when
        // the user selects another scale for recording or display.
        if c.choice == 0 {
            self.overlay.insert(c.id.clone(), displayed);
        } else if let Ok(original) = c.conversions[0].decode(chunk) {
            self.overlay.insert(c.id.clone(), original);
        }
        Ok(())
    }
    fn batch(
        &mut self,
        selection: &[&Channel],
        values: &mut BTreeMap<String, f64>,
    ) -> Result<(), String> {
        let batch: Vec<_> = selection.iter().copied().filter(|c| c.batch).collect();
        for chunk in batch.chunks(49) {
            let mut request = vec![11, 1, chunk.len() as u8];
            let mut width = 0;
            for c in chunk {
                let address = c.address.ok_or("Unresolved batch channel")?;
                request.push(if address < 28 {
                    2
                } else {
                    (c.width() - 1) as u8
                });
                request.extend(address.to_be_bytes());
                width += c.width();
            }
            if self.setup != request {
                self.reply(&request, 0)?;
                self.setup = request;
            }
            let payload = self.reply(&[11, 0], width)?;
            let mut offset = 0;
            for c in chunk {
                self.decode(c, &payload[offset..], values)?;
                offset += c.width();
            }
        }
        Ok(())
    }
    pub fn poll(
        &mut self,
        selection: &[&Channel],
        memory: bool,
        timestamp_ms: f64,
    ) -> Result<Sample, String> {
        let mut values = BTreeMap::new();
        self.overlay.clear();
        if !memory
            && self.fallback.is_none()
            && let Err(error) = self.batch(selection, &mut values)
        {
            values.clear(); // Earlier chunks no longer belong to this poll.
            self.overlay.clear();
            self.fallback = Some(error);
        }
        let compatible = memory || self.fallback.is_some();
        let mut reads: Vec<_> = selection
            .iter()
            .copied()
            .filter(|c| (compatible || !c.batch) && c.problem(true).is_none())
            .collect();
        reads.sort_by_key(|c| c.address);
        let mut remaining = reads.as_slice();
        while let Some(first) = remaining.first() {
            let start = first.address.ok_or("Unresolved memory channel")?;
            let mut length = first.width();
            let mut count = 1;
            // Coalesce only within the telemetry mirror or working RAM.
            let class = |addr| match addr {
                0xda2a..=0xdaa5 => 1,
                0xe000..=0xfdff => 2,
                _ => 0,
            };
            for next in &remaining[1..] {
                let address = next.address.ok_or("Unresolved memory channel")?;
                let extent = (address - start) as usize + next.width();
                if class(start) == 0 || class(start) != class(address) || extent.max(length) > 120 {
                    break;
                }
                length = length.max(extent);
                count += 1;
            }
            let payload =
                self.reply(&[6, length as u8, (start >> 8) as u8, start as u8], length)?;
            for c in &remaining[..count] {
                let offset = (c.address.unwrap_or(start) - start) as usize;
                self.decode(c, &payload[offset..], &mut values)?;
            }
            remaining = &remaining[count..];
        }
        Ok(Sample {
            timestamp_ms,
            values,
        })
    }
}
