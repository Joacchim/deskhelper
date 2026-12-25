use std::ffi::c_void;
use std::path::{Path, PathBuf};

use dh_ports::{PortError, PortResult, ProgramControl, SessionId};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Security::{
    DuplicateTokenEx, SecurityIdentification, SetTokenInformation, TokenPrimary, TokenUIAccess, TOKEN_ACCESS_MASK,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};
use windows::Win32::System::RemoteDesktop::{ProcessIdToSessionId, WTSQueryUserToken};
use windows::Win32::System::Threading::{
    CreateProcessAsUserW, CreateProcessW, GetExitCodeProcess, WaitForSingleObject, CREATE_NO_WINDOW,
    CREATE_UNICODE_ENVIRONMENT, INFINITE, PROCESS_INFORMATION, STARTUPINFOW,
};

use crate::error::port;
use crate::wide::{from_wide, wide};

const PORT: &str = "ProgramControl";
/// deskhelper's own program, in the install folder.
pub const APP_EXE: &str = "deskhelper.exe";
const MAXIMUM_ALLOWED: u32 = 0x0200_0000;

/// Starting and watching deskhelper, from the Updater running as SYSTEM (D41, D42).
#[derive(Debug)]
pub struct WinPrograms {
    app: PathBuf,
}

impl WinPrograms {
    /// `install_dir` holds `deskhelper.exe`.
    pub fn new(install_dir: &Path) -> Self {
        Self { app: install_dir.join(APP_EXE) }
    }
}

/// A handle closed on drop.
struct Owned(HANDLE);

impl Drop for Owned {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: the handle is owned here and closed once.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}

fn quoted(path: &Path, args: &str) -> Vec<u16> {
    let line =
        if args.is_empty() { format!("\"{}\"", path.display()) } else { format!("\"{}\" {args}", path.display()) };
    wide(line)
}

impl ProgramControl for WinPrograms {
    #[allow(unsafe_code)]
    fn running_sessions(&self) -> PortResult<Vec<SessionId>> {
        // SAFETY: a process snapshot takes no pointer.
        let snap = Owned(
            unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }
                .map_err(|e| port(PORT, "CreateToolhelp32Snapshot", e))?,
        );
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut sessions = Vec::new();
        // SAFETY: `entry` is sized as the calls require.
        let mut more = unsafe { Process32FirstW(snap.0, &mut entry) }.is_ok();
        while more {
            if from_wide(&entry.szExeFile).eq_ignore_ascii_case(APP_EXE) {
                let mut session = 0u32;
                // SAFETY: `session` receives the id.
                if unsafe { ProcessIdToSessionId(entry.th32ProcessID, &mut session) }.is_ok() {
                    sessions.push(SessionId(session));
                }
            }
            // SAFETY: as above.
            more = unsafe { Process32NextW(snap.0, &mut entry) }.is_ok();
        }
        sessions.sort();
        sessions.dedup();
        Ok(sessions)
    }

    #[allow(unsafe_code)]
    fn run_installer(&mut self, path: &Path) -> PortResult<i32> {
        let mut line = quoted(path, "/S");
        let exe = wide(path);
        let startup = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
        let mut info = PROCESS_INFORMATION::default();
        // SAFETY: `exe`, `line`, `startup` and `info` outlive the call; `line` is writable as
        // CreateProcessW requires.
        unsafe {
            CreateProcessW(
                PCWSTR(exe.as_ptr()),
                Some(PWSTR(line.as_mut_ptr())),
                None,
                None,
                false,
                CREATE_NO_WINDOW,
                None,
                PCWSTR::null(),
                &startup,
                &mut info,
            )
        }
        .map_err(|e| port(PORT, "CreateProcessW(installer)", e))?;
        let (process, _thread) = (Owned(info.hProcess), Owned(info.hThread));
        // SAFETY: `process` is the live handle just returned.
        if unsafe { WaitForSingleObject(process.0, INFINITE) } != WAIT_OBJECT_0 {
            return Err(PortError::new(PORT, true, "waiting for the installer failed"));
        }
        let mut code = 0u32;
        // SAFETY: as above.
        unsafe { GetExitCodeProcess(process.0, &mut code) }.map_err(|e| port(PORT, "GetExitCodeProcess", e))?;
        Ok(code as i32)
    }

    #[allow(unsafe_code)]
    fn open_in(&mut self, session: SessionId) -> PortResult<()> {
        let mut user = HANDLE::default();
        // SAFETY: SYSTEM may query the token of a signed-in session; `user` receives it.
        unsafe { WTSQueryUserToken(session.0, &mut user) }.map_err(|e| port(PORT, "WTSQueryUserToken", e))?;
        let user = Owned(user);
        let mut primary = HANDLE::default();
        // SAFETY: `user` is a live token; `primary` receives the copy.
        unsafe {
            DuplicateTokenEx(
                user.0,
                TOKEN_ACCESS_MASK(MAXIMUM_ALLOWED),
                None,
                SecurityIdentification,
                TokenPrimary,
                &mut primary,
            )
        }
        .map_err(|e| port(PORT, "DuplicateTokenEx", e))?;
        let primary = Owned(primary);
        // A `uiAccess` program started from a service fails with ERROR_ELEVATION_REQUIRED
        // unless its token carries UIAccess, which only SYSTEM may set (D22).
        let ui_access: u32 = 1;
        // SAFETY: the value is a u32 read for its size.
        unsafe {
            SetTokenInformation(primary.0, TokenUIAccess, (&raw const ui_access).cast(), size_of::<u32>() as u32)
        }
        .map_err(|e| port(PORT, "SetTokenInformation(TokenUIAccess)", e))?;
        let mut env: *mut c_void = std::ptr::null_mut();
        // SAFETY: `env` receives a block freed below.
        unsafe { CreateEnvironmentBlock(&mut env, Some(primary.0), false) }
            .map_err(|e| port(PORT, "CreateEnvironmentBlock", e))?;
        let exe = wide(&self.app);
        let mut line = quoted(&self.app, "");
        let mut desktop = wide("winsta0\\default");
        let startup = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            lpDesktop: PWSTR(desktop.as_mut_ptr()),
            ..Default::default()
        };
        let dir = self.app.parent().map(wide);
        let mut info = PROCESS_INFORMATION::default();
        // SAFETY: every buffer outlives the call; `env` is the block just created.
        let started = unsafe {
            CreateProcessAsUserW(
                Some(primary.0),
                PCWSTR(exe.as_ptr()),
                Some(PWSTR(line.as_mut_ptr())),
                None,
                None,
                false,
                CREATE_UNICODE_ENVIRONMENT,
                Some(env),
                dir.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
                &startup,
                &mut info,
            )
        };
        // SAFETY: `env` came from CreateEnvironmentBlock and is freed once.
        let _ = unsafe { DestroyEnvironmentBlock(env) };
        started.map_err(|e| port(PORT, "CreateProcessAsUserW", e))?;
        drop((Owned(info.hProcess), Owned(info.hThread)));
        Ok(())
    }
}
