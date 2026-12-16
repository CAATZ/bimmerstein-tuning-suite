//! Half-duplex transport primitives. Open only after explicit adapter selection.
//! Echo behavior adapted from the Python reference and MS41 Flasher, copyright (c)
//! 2026 CAATZ. See docs/notices/MIT-CAATZ.txt.
#[cfg(windows)]
mod windows;
use std::{
    collections::VecDeque,
    io::{self, Error, ErrorKind, Result},
    str::FromStr,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Port {
    Com(u16),
    Ftdi(i32),
}

/// Discovery is requested by the logger dialog, never during application startup.
pub fn ports(adapter: &str) -> Result<Vec<String>> {
    match adapter {
        "simulation" => Ok(vec!["SIM".into()]),
        #[cfg(windows)]
        "com" => windows::com_ports(),
        #[cfg(windows)]
        "ftdi" => windows::D2xx::ports(),
        _ => Err(Error::new(ErrorKind::Unsupported, "Adapter unavailable.")),
    }
}
impl FromStr for Port {
    type Err = &'static str;
    fn from_str(name: &str) -> std::result::Result<Self, Self::Err> {
        let upper = name.to_ascii_uppercase();
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        if let Some(n) = upper.strip_prefix("COM").filter(|v| digits(v))
            && let Ok(port @ 1..) = n.parse()
        {
            return Ok(Self::Com(port));
        }
        if let Some(n) = upper.strip_prefix("FTDI:").filter(|v| digits(v))
            && let Ok(index) = n.parse()
        {
            return Ok(Self::Ftdi(index));
        }
        Err("Specify COM followed by a positive number or FTDI: followed by an index.")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Parity {
    None = 0,
    Odd = 1,
    Even = 2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SerialParams {
    pub baud: u32,
    pub data_bits: u8,
    pub stop_bits: u8,
    pub parity: Parity,
    pub connect_timeout_ms: u32,
    pub response_timeout_ms: u32,
    pub inter_byte_timeout_ms: u32,
    pub write_timeout_ms: u32,
}
impl SerialParams {
    /// The frozen editor DS2 logger's transmit profile, distinct from other tools.
    pub const DS2: Self = Self {
        baud: 9600,
        data_bits: 8,
        stop_bits: 2,
        parity: Parity::Even,
        connect_timeout_ms: 2000,
        response_timeout_ms: 1500,
        inter_byte_timeout_ms: 600,
        write_timeout_ms: 3000,
    };
    fn validate(self) -> Result<()> {
        if self.baud == 0
            || !matches!(self.data_bits, 7 | 8)
            || !matches!(self.stop_bits, 1 | 2)
            || [
                self.connect_timeout_ms,
                self.response_timeout_ms,
                self.inter_byte_timeout_ms,
                self.write_timeout_ms,
            ]
            .contains(&0)
        {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "Invalid framing or timeout.",
            ));
        }
        Ok(())
    }
}

/// Own the device and release it on Drop, even after partial configuration.
pub trait Device {
    fn configure(&mut self, params: SerialParams) -> Result<()>;
    fn write(&mut self, bytes: &[u8]) -> Result<usize>;
    fn read(&mut self, buf: &mut [u8], timeout_ms: u32) -> Result<usize>;
    fn flush_input(&mut self) -> Result<()>;
    fn wait(&mut self, time: Duration) {
        std::thread::sleep(time);
    }
}

/// Cooperative cancellation. Synchronous driver calls may run to their configured timeout.
#[derive(Default, Clone)]
pub struct Cancellation(Arc<AtomicBool>);
impl Cancellation {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
    pub(crate) fn check(&self) -> Result<()> {
        if self.0.load(Ordering::Relaxed) {
            Err(Error::new(ErrorKind::Interrupted, "Transport cancelled."))
        } else {
            Ok(())
        }
    }
}

pub struct Transport {
    device: Option<Box<dyn Device>>,
    params: SerialParams,
    strip_echo: bool,
    pending: VecDeque<u8>,
    cancel: Cancellation,
}
impl Transport {
    /// Explicit backend selection only. No automatic probes or enumeration.
    #[cfg(windows)]
    pub fn open(name: &str, params: SerialParams, strip_echo: bool) -> Result<Self> {
        params.validate()?;
        match name
            .parse::<Port>()
            .map_err(|e| Error::new(ErrorKind::InvalidInput, e))?
        {
            Port::Com(n) => Self::from_device(windows::Serial::open(n)?, params, strip_echo),
            Port::Ftdi(i) => Self::from_device(windows::D2xx::open(i)?, params, strip_echo),
        }
    }
    pub fn from_device(
        mut device: impl Device + 'static,
        params: SerialParams,
        strip_echo: bool,
    ) -> Result<Self> {
        params.validate()?;
        device.configure(params)?;
        Ok(Self {
            device: Some(Box::new(device)),
            params,
            strip_echo,
            pending: VecDeque::new(),
            cancel: Cancellation::default(),
        })
    }
    pub fn is_open(&self) -> bool {
        self.device.is_some()
    }
    pub fn cancellation(&self) -> Cancellation {
        self.cancel.clone()
    }
    pub(crate) fn set_cancellation(&mut self, token: Cancellation) {
        self.cancel = token;
    }
    fn device(&mut self) -> Result<&mut (dyn Device + 'static)> {
        self.cancel.check()?;
        self.device
            .as_deref_mut()
            .ok_or_else(|| Error::new(ErrorKind::NotConnected, "Transport closed."))
    }
    fn read_up_to(&mut self, buf: &mut [u8], timeout_ms: u32) -> Result<usize> {
        let mut offset = 0;
        while offset < buf.len() {
            let n = self.device()?.read(&mut buf[offset..], timeout_ms)?;
            self.cancel.check()?;
            if n == 0 {
                break;
            }
            if n > buf.len() - offset {
                return Err(Error::new(
                    ErrorKind::InvalidData,
                    "Invalid driver byte count.",
                ));
            }
            offset += n;
        }
        Ok(offset)
    }
    pub fn write(&mut self, data: &[u8]) -> Result<()> {
        if data.len() > u16::MAX as usize {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "Transport packet is too large.",
            ));
        }
        let dev = self.device()?;
        if data.is_empty() {
            return Ok(());
        }
        if dev.write(data)? != data.len() {
            return Err(Error::new(
                ErrorKind::WriteZero,
                "Incomplete transport write.",
            ));
        }
        self.cancel.check()?;
        if self.strip_echo {
            let p = self.params;
            let bits = 1 + p.data_bits + u8::from(p.parity != Parity::None) + p.stop_bits;
            let delay = Duration::from_secs_f64(data.len() as f64 * bits as f64 / p.baud as f64);
            self.device()?.wait(delay);
            let mut probe = vec![0; data.len()];
            let count = self.read_up_to(&mut probe, 5)?;
            // A fast response on a no-echo interface can arrive during this probe.
            if &probe[..count] != data {
                self.pending.extend(&probe[..count]);
            }
        }
        Ok(())
    }
    pub fn read(&mut self, n: usize, timeout_ms: u32) -> Result<Vec<u8>> {
        if timeout_ms == 0 || n > u16::MAX as usize {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "Invalid read size or timeout.",
            ));
        }
        self.device()?;
        let buffered = self.pending.len().min(n);
        let mut buf = Vec::with_capacity(n);
        buf.extend(self.pending.drain(..buffered));
        buf.resize(n, 0);
        let got = buffered + self.read_up_to(&mut buf[buffered..], timeout_ms)?;
        if got != n {
            return Err(io::Error::new(
                ErrorKind::TimedOut,
                format!("Half-duplex read {got}/{n} bytes."),
            ));
        }
        Ok(buf)
    }
    pub fn flush_input(&mut self) -> Result<()> {
        self.pending.clear();
        self.device()?.flush_input()
    }
    pub fn close(&mut self) {
        self.device.take();
        self.pending.clear();
    }
}
