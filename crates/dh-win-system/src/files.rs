use std::ffi::c_void;
use std::io::Read;
use std::path::Path;

use dh_ports::{FileTrust, PortError, PortResult, Signer};
use dh_types::Version;
use sha2::{Digest, Sha256};
use windows::core::{GUID, PCWSTR};
use windows::Win32::Foundation::{HANDLE, HWND, INVALID_HANDLE_VALUE};
use windows::Win32::Security::WinTrust::{
    WTHelperGetProvSignerFromChain, WTHelperProvDataFromStateData, WinVerifyTrust, WINTRUST_ACTION_GENERIC_VERIFY_V2,
    WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO, WTD_CHOICE_FILE, WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE,
    WTD_STATEACTION_VERIFY, WTD_UI_NONE,
};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};

use crate::roots::identity;
use crate::wide::wide;

const PORT: &str = "FileTrust";

/// `FileTrust` on WinVerifyTrust and the file's version resource.
#[derive(Debug, Default)]
pub struct WinFiles;

impl FileTrust for WinFiles {
    #[allow(unsafe_code)]
    fn signer(&self, path: &Path) -> PortResult<Option<Signer>> {
        let file = wide(path);
        let mut info = WINTRUST_FILE_INFO {
            cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
            pcwszFilePath: PCWSTR(file.as_ptr()),
            hFile: HANDLE::default(),
            pgKnownSubject: std::ptr::null_mut(),
        };
        let mut data = WINTRUST_DATA {
            cbStruct: size_of::<WINTRUST_DATA>() as u32,
            dwUIChoice: WTD_UI_NONE,
            // Our self-signed certificate publishes no revocation list (D11).
            fdwRevocationChecks: WTD_REVOKE_NONE,
            dwUnionChoice: WTD_CHOICE_FILE,
            Anonymous: WINTRUST_DATA_0 { pFile: &mut info },
            dwStateAction: WTD_STATEACTION_VERIFY,
            ..Default::default()
        };
        let mut action: GUID = WINTRUST_ACTION_GENERIC_VERIFY_V2;
        let no_window = HWND(INVALID_HANDLE_VALUE.0);
        // SAFETY: `info`, `data` and `file` outlive both calls; the second call releases the
        // state the first one opened.
        let status = unsafe { WinVerifyTrust(no_window, &mut action, (&raw mut data).cast::<c_void>()) };
        let signer = if status == 0 {
            // SAFETY: the verification succeeded, so its state data holds a signer chain.
            unsafe { leaf_signer(data.hWVTStateData) }
        } else {
            None
        };
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        // SAFETY: as above.
        unsafe { WinVerifyTrust(no_window, &mut action, (&raw mut data).cast::<c_void>()) };
        Ok(signer)
    }

    fn sha256(&self, path: &Path) -> PortResult<String> {
        let fail = |e: std::io::Error| PortError::new(PORT, true, format!("{}: {e}", path.display()));
        let mut file = std::fs::File::open(path).map_err(fail)?;
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = file.read(&mut buf).map_err(fail)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        Ok(hex::encode(hasher.finalize()))
    }

    #[allow(unsafe_code)]
    fn product_version(&self, path: &Path) -> PortResult<Option<Version>> {
        let file = wide(path);
        // SAFETY: `file` is a NUL-terminated path.
        let size = unsafe { GetFileVersionInfoSizeW(PCWSTR(file.as_ptr()), None) };
        if size == 0 {
            return Ok(None);
        }
        let mut block = vec![0u8; size as usize];
        // SAFETY: `block` holds `size` bytes, as the call requires.
        unsafe { GetFileVersionInfoW(PCWSTR(file.as_ptr()), None, size, block.as_mut_ptr().cast()) }
            .map_err(|e| crate::error::port(PORT, "GetFileVersionInfoW", e))?;
        // SAFETY: `block` is the version resource just read.
        let Some(translation) = (unsafe { query(&block, "\\VarFileInfo\\Translation", false) }) else {
            return Ok(None);
        };
        let [lang_lo, lang_hi, page_lo, page_hi, ..] = translation[..] else { return Ok(None) };
        let lang = u16::from_le_bytes([lang_lo, lang_hi]);
        let page = u16::from_le_bytes([page_lo, page_hi]);
        let key = format!("\\StringFileInfo\\{lang:04x}{page:04x}\\ProductVersion");
        // SAFETY: as above.
        let Some(value) = (unsafe { query(&block, &key, true) }) else { return Ok(None) };
        let units: Vec<u16> = value.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        let text = crate::wide::from_wide(&units);
        Ok(Version::parse(text.trim()).ok())
    }
}

/// The bytes of one value of a version resource; a `string` value's length counts UTF-16 units.
///
/// # Safety
/// `block` must be a version resource read by `GetFileVersionInfoW`.
#[allow(unsafe_code)]
unsafe fn query(block: &[u8], key: &str, string: bool) -> Option<Vec<u8>> {
    let key = wide(key);
    let mut ptr: *mut c_void = std::ptr::null_mut();
    let mut len = 0u32;
    // SAFETY: the caller passes a version resource; `ptr` and `len` receive a view into it.
    let found = unsafe { VerQueryValueW(block.as_ptr().cast(), PCWSTR(key.as_ptr()), &mut ptr, &mut len) };
    if !found.as_bool() || ptr.is_null() {
        return None;
    }
    let bytes = if string { len as usize * 2 } else { len as usize };
    // SAFETY: `ptr` points at `bytes` bytes inside `block`, which outlives this copy.
    Some(unsafe { std::slice::from_raw_parts(ptr.cast::<u8>(), bytes) }.to_vec())
}

/// The certificate that signed the verified file.
///
/// # Safety
/// `state` must come from a successful `WTD_STATEACTION_VERIFY` not yet closed.
#[allow(unsafe_code)]
unsafe fn leaf_signer(state: HANDLE) -> Option<Signer> {
    // SAFETY: the caller passes the open state of a successful verification.
    unsafe {
        let provider = WTHelperProvDataFromStateData(state);
        if provider.is_null() {
            return None;
        }
        let signer = WTHelperGetProvSignerFromChain(provider, 0, false, 0);
        if signer.is_null() || (*signer).csCertChain == 0 || (*signer).pasCertChain.is_null() {
            return None;
        }
        let leaf = (*(*signer).pasCertChain).pCert;
        identity(leaf).map(|(thumbprint, subject)| Signer { thumbprint, subject })
    }
}
