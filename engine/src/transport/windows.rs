//! Windows handles are private to this module. No port is opened during initialization.
mod d2xx;
use super::{Device, Parity, Port, SerialParams};
pub(super) use d2xx::D2xx;
use std::{
    fs::{File, OpenOptions},
    io::{Error, ErrorKind, Read, Result, Write},
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    ptr,
    time::{Duration, Instant},
};
use windows_sys::Win32::Devices::Communication::*;

fn serial_port_number(data: &[u16]) -> Option<u16> {
    let name = String::from_utf16(data.strip_suffix(&[0]).unwrap_or(data)).ok()?;
    match name.parse().ok()? {
        Port::Com(n) => Some(n),
        Port::Ftdi(_) => None,
    }
}

#[test]
fn serialcomm_accepts_only_valid_com_names_with_or_without_a_terminator() {
    let parse = |s: &str| serial_port_number(&s.encode_utf16().collect::<Vec<_>>());
    assert_eq!(parse("COM12\0"), Some(12));
    assert_eq!(parse("com2"), Some(2));
    for invalid in ["", "COM0", "COM65536", "COM4\0bad", "FTDI:0", "LPT1"] {
        assert_eq!(parse(invalid), None);
    }
    assert_eq!(serial_port_number(&[0xd800]), None);
}

pub(super) fn com_ports() -> Result<Vec<String>> {
    use windows_sys::Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS},
        System::Registry::{
            HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, REG_SZ, RegCloseKey, RegEnumValueW, RegOpenKeyExW,
        },
    };
    // Read the same map as GetCommPorts without importing a Windows 10-only function.
    let mut key = ptr::null_mut();
    // SAFETY: static NUL-terminated path, read-only access and a valid handle output.
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            windows_sys::core::w!(r"HARDWARE\DEVICEMAP\SERIALCOMM"),
            0,
            KEY_QUERY_VALUE,
            &mut key,
        )
    };
    match status {
        ERROR_FILE_NOT_FOUND => return Ok(Vec::new()),
        ERROR_SUCCESS => {}
        _ => return Err(Error::from_raw_os_error(status as i32)),
    }

    let mut numbers = Vec::new();
    let mut name = vec![0u16; 16_384]; // Registry value name limit plus terminator.
    let mut index = 0;
    let result = loop {
        let mut name_len = name.len() as u32;
        let mut kind = 0;
        let mut data = [0u16; 16]; // A supported COM number needs at most five digits.
        let mut bytes = size_of_val(&data) as u32;
        // SAFETY: key is open. Name capacity is in UTF-16 units, data capacity in bytes.
        let status = unsafe {
            RegEnumValueW(
                key,
                index,
                name.as_mut_ptr(),
                &mut name_len,
                ptr::null(),
                &mut kind,
                data.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        match status {
            ERROR_NO_MORE_ITEMS => break Ok(()),
            ERROR_MORE_DATA => {} // Oversized data cannot be a canonical COM name.
            ERROR_SUCCESS => {
                if kind == REG_SZ
                    && bytes.is_multiple_of(2)
                    && let Some(n) = serial_port_number(&data[..bytes as usize / 2])
                {
                    numbers.push(n);
                }
            }
            _ => break Err(Error::from_raw_os_error(status as i32)),
        }
        index += 1;
    };
    // SAFETY: this function owns exactly one successful RegOpenKeyExW handle.
    unsafe { RegCloseKey(key) };
    result?;
    numbers.sort_unstable();
    numbers.dedup();
    Ok(numbers.into_iter().map(|n| format!("COM{n}")).collect())
}

fn check(ok: i32) -> Result<()> {
    if ok == 0 {
        Err(Error::last_os_error())
    } else {
        Ok(())
    }
}
pub(super) struct Serial {
    file: File,
    write_ms: u32,
}

fn configure_line(dcb: &mut DCB, p: SerialParams) {
    dcb.BaudRate = p.baud;
    dcb.ByteSize = p.data_bits;
    dcb.StopBits = if p.stop_bits == 2 {
        TWOSTOPBITS
    } else {
        ONESTOPBIT
    };
    dcb.Parity = p.parity as u8;
    // fBinary, optional fParity. No hardware or software flow control, DTR and RTS off.
    dcb._bitfield = 1 | (u32::from(p.parity != Parity::None) << 1);
}

#[test]
fn com_framing_clears_previous_flow_control_and_handshake_bits() {
    let mut line = DCB {
        _bitfield: u32::MAX,
        ..Default::default()
    };
    configure_line(&mut line, SerialParams::DS2);
    assert_eq!(
        (
            line.BaudRate,
            line.ByteSize,
            line.Parity,
            line.StopBits,
            line._bitfield
        ),
        (9600, 8, EVENPARITY, TWOSTOPBITS, 3)
    );
    configure_line(
        &mut line,
        SerialParams {
            stop_bits: 1,
            parity: Parity::None,
            ..SerialParams::DS2
        },
    );
    assert_eq!(
        (line.Parity, line.StopBits, line._bitfield),
        (NOPARITY, ONESTOPBIT, 1)
    );
}
impl Serial {
    pub(super) fn open(number: u16) -> Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(format!(r"\\.\COM{number}"))?;
        Ok(Self { file, write_ms: 0 })
    }
    fn timeout(&self, ms: u32) -> Result<()> {
        let timeouts = COMMTIMEOUTS {
            ReadTotalTimeoutConstant: ms,
            WriteTotalTimeoutConstant: self.write_ms,
            ..Default::default()
        };
        // SAFETY: open synchronous handle, initialized structure borrowed for the call.
        check(unsafe { SetCommTimeouts(self.file.as_raw_handle(), &timeouts) })
    }
}
impl Device for Serial {
    fn configure(&mut self, p: SerialParams) -> Result<()> {
        let h = self.file.as_raw_handle();
        let mut dcb = DCB {
            DCBlength: size_of::<DCB>() as u32,
            ..Default::default()
        };
        // SAFETY: the file owns the serial handle and dcb has the ABI's exact size.
        check(unsafe { GetCommState(h, &mut dcb) })?;
        configure_line(&mut dcb, p);
        // SAFETY: handle and dcb are valid for the synchronous call.
        check(unsafe { SetCommState(h, &dcb) })?;
        self.write_ms = p.write_timeout_ms;
        self.timeout(p.response_timeout_ms)
    }
    fn write(&mut self, data: &[u8]) -> Result<usize> {
        let n = self.file.write(data)?;
        // FlushFileBuffers can wait indefinitely. Poll the transmit queue with a deadline.
        let started = Instant::now();
        loop {
            let mut status = COMSTAT::default();
            let mut errors = 0;
            // SAFETY: both output pointers are valid, non-aliased locals.
            check(unsafe { ClearCommError(self.file.as_raw_handle(), &mut errors, &mut status) })?;
            if errors != 0 {
                return Err(Error::other(format!("Serial line error {errors:#x}.")));
            }
            if status.cbOutQue == 0 {
                return Ok(n);
            }
            if started.elapsed() >= Duration::from_millis(self.write_ms.into()) {
                return Err(Error::new(
                    ErrorKind::TimedOut,
                    "Serial transmit queue did not drain.",
                ));
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    fn read(&mut self, buf: &mut [u8], ms: u32) -> Result<usize> {
        self.timeout(ms)?;
        self.file.read(buf)
    }
    fn flush_input(&mut self) -> Result<()> {
        // SAFETY: RX-only flags applied to the exclusively owned handle.
        check(unsafe { PurgeComm(self.file.as_raw_handle(), PURGE_RXABORT | PURGE_RXCLEAR) })
    }
}
