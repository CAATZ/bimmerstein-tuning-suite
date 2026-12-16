//! Optional FTDI D2XX ABI. Resolve only the required entry points from System32.
use super::{Device, SerialParams};
use std::{
    ffi::c_void,
    io::{Error, ErrorKind, Result},
    ptr,
};
use windows_sys::{
    Win32::{
        Foundation::{FreeLibrary, HMODULE},
        System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
    },
    core::w,
};

type Handle = *mut c_void;
type Open = unsafe extern "system" fn(i32, *mut Handle) -> u32;
type Close = unsafe extern "system" fn(Handle) -> u32;
type Set = unsafe extern "system" fn(Handle, u32) -> u32;
type Data = unsafe extern "system" fn(Handle, u8, u8, u8) -> u32;
type Timeouts = unsafe extern "system" fn(Handle, u32, u32) -> u32;
type Latency = unsafe extern "system" fn(Handle, u8) -> u32;
type Transfer = unsafe extern "system" fn(Handle, *mut c_void, u32, *mut u32) -> u32;

struct Library(HMODULE);
impl Drop for Library {
    fn drop(&mut self) {
        // SAFETY: this wrapper owns exactly one successful LoadLibraryExW reference.
        unsafe {
            FreeLibrary(self.0);
        }
    }
}

fn check(status: u32, op: &str) -> Result<()> {
    if status == 0 {
        Ok(())
    } else {
        Err(Error::other(format!("D2XX {op} failed (status {status}).")))
    }
}

pub(in crate::transport) struct D2xx {
    handle: Handle,
    close: Close,
    baud: Set,
    chars: Data,
    timeouts: Timeouts,
    latency: Option<Latency>,
    read: Transfer,
    write: Transfer,
    purge: Set,
    write_ms: u32,
    _library: Option<Library>,
}

impl Library {
    fn load() -> Result<Self> {
        // SAFETY: static NUL-terminated wide filename. No working-directory DLL lookup.
        let module = unsafe {
            LoadLibraryExW(
                w!("ftd2xx.dll"),
                ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        if module.is_null() {
            return Err(Error::new(
                ErrorKind::NotFound,
                format!("D2XX driver unavailable. {}", Error::last_os_error()),
            ));
        }
        Ok(Self(module))
    }
}
impl D2xx {
    pub(in crate::transport) fn ports() -> Result<Vec<String>> {
        let library = Library::load()?;
        type List = unsafe extern "system" fn(*mut u32) -> u32;
        // SAFETY: FT_CreateDeviceInfoList receives one DWORD output. The loaded
        // library remains alive throughout the call; no device handle is opened.
        let mut count = 0;
        unsafe {
            let list = GetProcAddress(library.0, c"FT_CreateDeviceInfoList".as_ptr().cast())
                .ok_or_else(|| {
                    Error::new(ErrorKind::Unsupported, "D2XX device listing unavailable.")
                })?;
            check(
                std::mem::transmute::<unsafe extern "system" fn() -> isize, List>(list)(&mut count),
                "list",
            )?;
        }
        Ok((0..count).map(|n| format!("FTDI:{n}")).collect())
    }

    pub(in crate::transport) fn open(index: i32) -> Result<Self> {
        let library = Library::load()?;
        let module = library.0;
        macro_rules! symbol {
            ($name:literal,$abi:ty) => {
                // SAFETY: every name below is paired with its exported Windows ABI.
                // The Library outlives all calls and is released after FT_Close.
                unsafe {
                    GetProcAddress(module, $name.as_ptr().cast()).map(|f| {
                        std::mem::transmute::<unsafe extern "system" fn() -> isize, $abi>(f)
                    })
                }
            };
        }
        macro_rules! required {
            ($name:literal,$abi:ty) => {
                symbol!($name, $abi).ok_or_else(|| {
                    Error::new(ErrorKind::Unsupported, format!("D2XX missing {:?}.", $name))
                })?
            };
        }
        let open = required!(c"FT_Open", Open);
        let mut driver = Self {
            handle: ptr::null_mut(),
            close: required!(c"FT_Close", Close),
            baud: required!(c"FT_SetBaudRate", Set),
            chars: required!(c"FT_SetDataCharacteristics", Data),
            timeouts: required!(c"FT_SetTimeouts", Timeouts),
            latency: symbol!(c"FT_SetLatencyTimer", Latency),
            read: required!(c"FT_Read", Transfer),
            write: required!(c"FT_Write", Transfer),
            purge: required!(c"FT_Purge", Set),
            write_ms: 0,
            _library: Some(library),
        };
        let mut handle = ptr::null_mut();
        // SAFETY: output handle is initialized and owned only after FT_Open succeeds.
        check(unsafe { open(index, &mut handle) }, "open")?;
        if handle.is_null() {
            return Err(Error::other("D2XX returned a null device."));
        }
        driver.handle = handle;
        Ok(driver)
    }
    fn timeout(&self, ms: u32) -> Result<()> {
        // SAFETY: a configured object retains its open handle and the loaded DLL.
        check(
            unsafe { (self.timeouts)(self.handle, ms, self.write_ms) },
            "timeouts",
        )
    }
    fn transfer(&self, send: bool, buf: &mut [u8]) -> Result<usize> {
        let len = u32::try_from(buf.len())
            .map_err(|_| Error::new(ErrorKind::InvalidInput, "Buffer too long."))?;
        let mut done = 0;
        let call = if send { self.write } else { self.read };
        // SAFETY: an exclusive byte slice spans exactly len bytes for these synchronous calls.
        check(
            unsafe { call(self.handle, buf.as_mut_ptr().cast(), len, &mut done) },
            if send { "write" } else { "read" },
        )?;
        if done > len {
            return Err(Error::new(
                ErrorKind::InvalidData,
                "Invalid D2XX transfer count.",
            ));
        }
        Ok(done as usize)
    }
}
impl Device for D2xx {
    fn configure(&mut self, p: SerialParams) -> Result<()> {
        self.write_ms = p.write_timeout_ms;
        // SAFETY: configuration uses the open device and the documented byte-sized flags.
        unsafe {
            check((self.baud)(self.handle, p.baud), "baud rate")?;
            check(
                (self.chars)(
                    self.handle,
                    p.data_bits,
                    if p.stop_bits == 2 { 2 } else { 0 },
                    p.parity as u8,
                ),
                "framing",
            )?;
            self.timeout(p.response_timeout_ms)?;
            if let Some(latency) = self.latency {
                let _ = latency(self.handle, 2);
            }
        }
        Ok(())
    }
    fn read(&mut self, buf: &mut [u8], ms: u32) -> Result<usize> {
        self.timeout(ms)?;
        self.transfer(false, buf)
    }
    fn write(&mut self, data: &[u8]) -> Result<usize> {
        self.transfer(true, &mut data.to_vec())
    }
    fn flush_input(&mut self) -> Result<()> {
        // SAFETY: FT_PURGE_RX (1) only clears the owned handle's receive queue.
        check(unsafe { (self.purge)(self.handle, 1) }, "input purge")
    }
}
impl Drop for D2xx {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            // SAFETY: handle is exclusively owned and the DLL remains loaded through Drop.
            unsafe {
                (self.close)(self.handle);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    // Use in-process callbacks in place of all driver exports. No DLL or port access.
    static CLOSED: AtomicUsize = AtomicUsize::new(0);
    static LATENCY: AtomicUsize = AtomicUsize::new(0);
    extern "system" fn close(_: Handle) -> u32 {
        CLOSED.fetch_add(1, Ordering::Relaxed);
        0
    }
    extern "system" fn set(_: Handle, value: u32) -> u32 {
        u32::from(!matches!(value, 1 | 9600))
    }
    extern "system" fn data(_: Handle, bits: u8, stop: u8, parity: u8) -> u32 {
        u32::from((bits, stop, parity) != (8, 2, 2))
    }
    extern "system" fn timeout(_: Handle, ms: u32, write: u32) -> u32 {
        u32::from(write != 3000 || !matches!(ms, 1500 | 777))
    }
    extern "system" fn latency(_: Handle, value: u8) -> u32 {
        LATENCY.store(value.into(), Ordering::Relaxed);
        1
    }
    extern "system" fn transfer(_: Handle, _: *mut c_void, _: u32, _: *mut u32) -> u32 {
        0
    }

    #[test]
    fn driver_framing_latency_timeout_and_cleanup() {
        let mut driver = D2xx {
            handle: ptr::dangling_mut::<u8>().cast(),
            _library: None,
            close,
            baud: set,
            chars: data,
            timeouts: timeout,
            latency: Some(latency),
            read: transfer,
            write: transfer,
            purge: set,
            write_ms: 0,
        };
        driver.configure(SerialParams::DS2).unwrap();
        assert_eq!(LATENCY.load(Ordering::Relaxed), 2);
        driver.latency = None;
        driver.configure(SerialParams::DS2).unwrap();
        assert_eq!(driver.read(&mut [0], 777).unwrap(), 0);
        driver.flush_input().unwrap();
        assert!(
            driver
                .configure(SerialParams {
                    stop_bits: 1,
                    ..SerialParams::DS2
                })
                .is_err()
        );
        drop(driver);
        assert_eq!(CLOSED.load(Ordering::Relaxed), 1);
    }
}
