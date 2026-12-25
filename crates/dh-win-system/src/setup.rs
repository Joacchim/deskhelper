use std::path::{Path, PathBuf};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, GetNamedSecurityInfoW, SetNamedSecurityInfoW,
    SDDL_REVISION_1, SE_FILE_OBJECT,
};
use windows::Win32::Security::{
    GetSecurityDescriptorDacl, IsWellKnownSid, WinBuiltinAdministratorsSid, WinLocalSystemSid, ACL,
    DACL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR,
    PSID, SECURITY_ATTRIBUTES,
};
use windows::Win32::Storage::FileSystem::CreateDirectoryW;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteKeyValueW, RegSetValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_SET_VALUE,
    REG_OPTION_NON_VOLATILE, REG_SZ,
};

use crate::wide::wide;
use crate::Error;

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE: &str = "deskhelper";

/// The machine-wide folder and everything SYSTEM writes in it: accounts only read. An account
/// able to add a file here could plant the temporary file of a SYSTEM write and own the result.
const ROOT_SDDL: &str = "D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;GRGX;;;BU)";
/// The downloaded installers: SYSTEM and administrators only (D41).
const UPDATES_SDDL: &str = "D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)";
/// `shared\`, holding `channel.json`: every account may change it (D43); SYSTEM only reads it.
const SHARED_SDDL: &str = "D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1301bf;;;BU)";

/// `%ProgramData%\deskhelper\`.
pub fn program_data() -> PathBuf {
    let base = std::env::var_os("ProgramData").map_or_else(|| PathBuf::from("C:\\ProgramData"), PathBuf::from);
    base.join("deskhelper")
}

/// A security descriptor, freed on drop.
struct Descriptor(PSECURITY_DESCRIPTOR);

impl Descriptor {
    #[allow(unsafe_code)]
    fn from_sddl(sddl: &str) -> Result<Self, Error> {
        let text = wide(sddl);
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: `text` is NUL-terminated; `descriptor` receives a block freed on drop.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(text.as_ptr()),
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )
        }
        .map_err(Error::win("ConvertStringSecurityDescriptorToSecurityDescriptorW"))?;
        Ok(Self(descriptor))
    }
}

impl Drop for Descriptor {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        // SAFETY: the block was allocated by Windows with LocalAlloc and is freed once.
        let _ = unsafe { LocalFree(Some(HLOCAL(self.0 .0))) };
    }
}

/// Whether SYSTEM or the administrators own `path`. Any other owner may change its permissions.
#[allow(unsafe_code)]
fn owned_by_admins(path: &Path) -> Result<bool, Error> {
    let target = wide(path);
    let mut owner = PSID::default();
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: `target` is NUL-terminated; `owner` points into `descriptor`, freed on drop.
    unsafe {
        GetNamedSecurityInfoW(
            PCWSTR(target.as_ptr()),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION,
            Some(&mut owner),
            None,
            None,
            None,
            &mut descriptor,
        )
    }
    .ok()
    .map_err(Error::win("GetNamedSecurityInfoW"))?;
    let descriptor = Descriptor(descriptor);
    // SAFETY: `owner` points into the live `descriptor`.
    let ours = unsafe {
        IsWellKnownSid(owner, WinBuiltinAdministratorsSid).as_bool()
            || IsWellKnownSid(owner, WinLocalSystemSid).as_bool()
    };
    drop(descriptor);
    Ok(ours)
}

/// Creates `path` with the permissions of `sddl` from its first instant.
#[allow(unsafe_code)]
fn create_dir_with(path: &Path, sddl: &str) -> Result<(), Error> {
    let descriptor = Descriptor::from_sddl(sddl)?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0 .0,
        bInheritHandle: false.into(),
    };
    let target = wide(path);
    // SAFETY: `target` and `attributes` outlive the call; `attributes` points into `descriptor`.
    unsafe { CreateDirectoryW(PCWSTR(target.as_ptr()), Some(&attributes)) }.map_err(Error::win("CreateDirectoryW"))
}

#[allow(unsafe_code)]
fn apply_sddl(path: &Path, sddl: &str) -> Result<(), Error> {
    let descriptor = Descriptor::from_sddl(sddl)?;
    let mut present = Default::default();
    let mut dacl: *mut ACL = std::ptr::null_mut();
    let mut defaulted = Default::default();
    // SAFETY: `descriptor` is live; `dacl` points into it.
    unsafe { GetSecurityDescriptorDacl(descriptor.0, &mut present, &mut dacl, &mut defaulted) }
        .map_err(Error::win("GetSecurityDescriptorDacl"))?;
    let target = wide(path);
    // SAFETY: `target` is NUL-terminated; `dacl` lives inside `descriptor`, dropped after.
    unsafe {
        SetNamedSecurityInfoW(
            PCWSTR(target.as_ptr()),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            None,
            None,
            Some(dacl),
            None,
        )
    }
    .ok()
    .map_err(Error::win("SetNamedSecurityInfoW"))
}

/// Creates the machine-wide folder, `updates\` and `shared\`, and sets their permissions,
/// replacing whatever an earlier install left. Every account may create folders in
/// `%ProgramData%`, so a root folder someone else owns is deleted first: its owner could
/// change its permissions back and plant a junction that SYSTEM follows.
pub fn secure_dirs(root: &Path, updates: &Path, shared: &Path) -> Result<(), Error> {
    fn io(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
        move |source| Error::Io { path: path.to_path_buf(), source }
    }
    if root.exists() && !owned_by_admins(root)? {
        std::fs::remove_dir_all(root).map_err(io(root))?;
    }
    if root.exists() {
        apply_sddl(root, ROOT_SDDL)?;
    } else {
        create_dir_with(root, ROOT_SDDL)?;
    }
    for (dir, sddl) in [(updates, UPDATES_SDDL), (shared, SHARED_SDDL)] {
        std::fs::create_dir_all(dir).map_err(io(dir))?;
        apply_sddl(dir, sddl)?;
    }
    Ok(())
}

/// Starts deskhelper at every sign-in, for every account.
#[allow(unsafe_code)]
pub fn set_run_entry(app: &Path) -> Result<(), Error> {
    let key_name = wide(RUN_KEY);
    let mut key = HKEY::default();
    // SAFETY: `key_name` is NUL-terminated; `key` receives a handle closed below.
    unsafe {
        RegCreateKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(key_name.as_ptr()),
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        )
    }
    .ok()
    .map_err(Error::win("RegCreateKeyExW(Run)"))?;
    let name = wide(RUN_VALUE);
    let value = wide(format!("\"{}\"", app.display()));
    let bytes: Vec<u8> = value.iter().flat_map(|u| u.to_le_bytes()).collect();
    // SAFETY: `key` is open; `bytes` is the NUL-terminated UTF-16 value REG_SZ expects.
    let set = unsafe { RegSetValueExW(key, PCWSTR(name.as_ptr()), None, REG_SZ, Some(&bytes)) }
        .ok()
        .map_err(Error::win("RegSetValueExW(Run)"));
    // SAFETY: closes the key opened above, once.
    let _ = unsafe { RegCloseKey(key) };
    set
}

/// Removes the sign-in entry; an absent one is no error.
#[allow(unsafe_code)]
pub fn remove_run_entry() -> Result<(), Error> {
    let (key, name) = (wide(RUN_KEY), wide(RUN_VALUE));
    // SAFETY: both strings are NUL-terminated.
    let _ = unsafe { RegDeleteKeyValueW(HKEY_LOCAL_MACHINE, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr())) };
    Ok(())
}
