//! Synchronous WinHTTP runs only in an update worker. Windows owns TLS and
//! certificate validation. Redirects are followed here, never by WinHTTP.
use super::*;
use std::{
    ffi::{OsStr, c_void},
    os::windows::{
        ffi::OsStrExt,
        io::{FromRawHandle, OwnedHandle},
    },
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Networking::WinHttp::*,
        Security::Cryptography::*,
        System::Threading::{CreateMutexW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE},
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWDEFAULT},
    },
    core::w,
};
use winreg::{RegKey, enums::*};

fn wide(input: &OsStr) -> Vec<u16> {
    input.encode_wide().chain([0]).collect()
}

pub(super) const PLATFORM: &str = match (cfg!(target_vendor = "win7"), cfg!(target_arch = "x86")) {
    (false, false) => "windows-x64",
    (false, true) => "windows-x86",
    (true, false) => "win7-x64-experimental",
    (true, true) => "win7-x86-experimental",
};

// Keep the product IDs in sync with packaging/preview.iss. An extracted
// portable in a different folder must remain portable on an installed PC.
const ID: &str = match (cfg!(target_vendor = "win7"), cfg!(target_arch = "x86")) {
    (false, false) => "0187D88B-F6D0-4C34-AE08-C8B691459996",
    (false, true) => "29EE89B4-7570-4303-B7C2-7BEC14E20646",
    (true, false) => "7C1628A4-63C1-498F-97D9-DA35E1921E94",
    (true, true) => "E9CAF4C4-C17C-4F14-8809-51BF002E17B0",
};

pub(super) fn installed() -> Option<PathBuf> {
    let running = std::env::current_exe().ok()?;
    if running.file_name()? != "BimmerStein-Tuning-Suite.exe" {
        return None;
    }
    let path = format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{{{ID}}}_is1");
    let view = if cfg!(target_arch = "x86") {
        KEY_WOW64_32KEY
    } else {
        KEY_WOW64_64KEY
    };
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(path, KEY_READ | view)
        .ok()?;
    let root: String = key.get_value("InstallLocation").ok()?;
    let parent = running.parent()?;
    if root.is_empty() || !suite_engine::same_path(Path::new(&root), parent) {
        return None;
    }
    Some(parent.to_owned())
}

pub(super) fn running_guard() -> io::Result<OwnedHandle> {
    let name = wide(OsStr::new(&format!(r"Local\BimmerSteinSuiteRunning-{ID}")));
    // SAFETY: name is NUL terminated. The handle is closed once by OwnedHandle.
    unsafe {
        let handle = CreateMutexW(null(), 0, name.as_ptr());
        if handle.is_null() {
            Err(io::Error::last_os_error())
        } else {
            Ok(OwnedHandle::from_raw_handle(handle))
        }
    }
}

pub(super) fn check_setup() -> io::Result<()> {
    let name = wide(OsStr::new(&format!(
        r"Local\BimmerSteinSuiteInstalling-{ID}"
    )));
    // SAFETY: NUL terminated name. Opening succeeds only during replacement.
    unsafe {
        let handle = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, name.as_ptr());
        if handle.is_null() {
            let error = io::Error::last_os_error();
            return if error.kind() == io::ErrorKind::NotFound {
                Ok(())
            } else {
                Err(error)
            };
        }
        drop(OwnedHandle::from_raw_handle(handle));
    }
    Err(io::Error::other(
        "Setup is updating this editor. Try again after it finishes.",
    ))
}

pub(super) fn open(path: &OsStr) -> Result<(), String> {
    let name = wide(path);
    // SAFETY: callers supply only the release URL or a verified cache directory.
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            w!("open"),
            name.as_ptr(),
            null(),
            null(),
            SW_SHOWDEFAULT,
        )
    };
    if result as isize <= 32 {
        return Err("Windows could not open this location.".into());
    }
    Ok(())
}

// Use Windows CNG for RSA PKCS#1 v1.5 / SHA-256. The public modulus is
// compiled into the application. No certificate is trusted from the feed.
pub(super) fn verify(modulus: &[u8], digest: &[u8], signature: &[u8]) -> bool {
    if !matches!(modulus.len(), 384 | 512) || signature.len() != modulus.len() || digest.len() != 32
    {
        return false;
    }
    let size = modulus.len() as u32;
    let mut blob = Vec::with_capacity(27 + modulus.len());
    for n in [BCRYPT_RSAPUBLIC_MAGIC, size * 8, 3, size, 0, 0] {
        blob.extend(n.to_le_bytes());
    }
    blob.extend([1, 0, 1]); // exponent 65537
    blob.extend(modulus);
    let padding = BCRYPT_PKCS1_PADDING_INFO {
        pszAlgId: BCRYPT_SHA256_ALGORITHM,
    };
    let (mut provider, mut key) = (null_mut(), null_mut());
    // SAFETY: the header and byte lengths above match the referenced buffers.
    // Provider and key are released in reverse order on every success path.
    unsafe {
        if BCryptOpenAlgorithmProvider(&mut provider, BCRYPT_RSA_ALGORITHM, null(), 0) < 0 {
            return false;
        }
        let imported = BCryptImportKeyPair(
            provider,
            null_mut(),
            BCRYPT_RSAPUBLIC_BLOB,
            &mut key,
            blob.as_ptr(),
            blob.len() as u32,
            0,
        ) >= 0;
        let valid = imported
            && BCryptVerifySignature(
                key,
                (&raw const padding).cast(),
                digest.as_ptr(),
                32,
                signature.as_ptr(),
                size,
                BCRYPT_PAD_PKCS1,
            ) == 0;
        if imported {
            BCryptDestroyKey(key);
        }
        BCryptCloseAlgorithmProvider(provider, 0);
        valid
    }
}

struct Http(*mut c_void);
impl Http {
    fn new(handle: *mut c_void) -> io::Result<Self> {
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(handle))
    }
    fn set(&self, option: u32, value: u32) -> io::Result<()> {
        // SAFETY: the options below take exactly one DWORD by address.
        ok(unsafe { WinHttpSetOption(self.0, option, (&raw const value).cast(), 4) })
    }
}
impl Drop for Http {
    fn drop(&mut self) {
        // SAFETY: this wrapper exclusively owns a non-null WinHTTP handle.
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
fn ok(result: i32) -> io::Result<()> {
    if result == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

// Drop children before their parents.
struct Response {
    request: Http,
    _connection: Http,
    _session: Http,
}
impl Read for Response {
    fn read(&mut self, dest: &mut [u8]) -> io::Result<usize> {
        let mut count = 0;
        // SAFETY: synchronous operation, length bounded to the provided buffer.
        ok(unsafe {
            WinHttpReadData(
                self.request.0,
                dest.as_mut_ptr().cast(),
                dest.len().min(u32::MAX as usize) as u32,
                &mut count,
            )
        })?;
        Ok(count as usize)
    }
}

pub(super) fn get(input: &str, cancel: &AtomicBool) -> Result<Box<dyn Read>, String> {
    let mut url = github_url(input)?;
    // SAFETY: WinHTTP calls are synchronous, all strings are NUL terminated,
    // all handles live through receive and read, all buffers have byte counts.
    unsafe {
        let session = Http::new(WinHttpOpen(
            w!("BimmerStein-Tuning-Suite"),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            null(),
            null(),
            0,
        ))
        .map_err(network)?;
        ok(WinHttpSetTimeouts(session.0, 8000, 10000, 10000, 15000)).map_err(network)?;
        if cfg!(target_vendor = "win7") {
            session
                .set(
                    WINHTTP_OPTION_SECURE_PROTOCOLS,
                    WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2,
                )
                .map_err(network)?;
        }
        for _ in 0..5 {
            checkpoint(cancel)?;
            let host = wide(OsStr::new(url.host_str().ok_or("Missing update host.")?));
            let path = match url.query() {
                Some(q) => format!("{}?{q}", url.path()),
                None => url.path().to_owned(),
            };
            let path = wide(OsStr::new(&path));
            let connection =
                Http::new(WinHttpConnect(session.0, host.as_ptr(), 443, 0)).map_err(network)?;
            let request = Http::new(WinHttpOpenRequest(
                connection.0,
                w!("GET"),
                path.as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE | WINHTTP_FLAG_REFRESH,
            ))
            .map_err(network)?;
            request
                .set(
                    WINHTTP_OPTION_DISABLE_FEATURE,
                    WINHTTP_DISABLE_REDIRECTS
                        | WINHTTP_DISABLE_AUTHENTICATION
                        | WINHTTP_DISABLE_COOKIES,
                )
                .map_err(network)?;
            ok(WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0)).map_err(network)?;
            ok(WinHttpReceiveResponse(request.0, null_mut())).map_err(network)?;
            let mut status: u32 = 0;
            let mut length = 4;
            ok(WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&raw mut status).cast(),
                &mut length,
                null_mut(),
            ))
            .map_err(network)?;
            if status == 200 {
                return Ok(Box::new(Response {
                    request,
                    _connection: connection,
                    _session: session,
                }));
            }
            if !matches!(status, 301 | 302 | 303 | 307 | 308) {
                return Err(format!(
                    "The update service returned HTTP {status}. Try again later."
                ));
            }
            let mut location = vec![0u16; 8192];
            length = (location.len() * 2) as u32;
            ok(WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_LOCATION,
                null(),
                location.as_mut_ptr().cast(),
                &mut length,
                null_mut(),
            ))
            .map_err(network)?;
            let redirect = String::from_utf16(&location[..length as usize / 2])
                .map_err(|_| "Invalid update redirect.")?;
            url = github_url(&redirect)?;
        }
    }
    Err("Too many update redirects.".into())
}

fn network(e: io::Error) -> String {
    format!("Could not reach the update service. {e}")
}
