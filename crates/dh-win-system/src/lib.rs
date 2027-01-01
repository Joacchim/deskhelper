//! Windows system adapters: file signatures, the machine Root store, starting deskhelper in
//! sign-in sessions, and the installer's setup hooks. Screen, overlay and speech live elsewhere.
//! Every item is Windows-only; on other systems the crate is empty.

#[cfg(windows)]
mod error;
#[cfg(windows)]
mod files;
#[cfg(windows)]
mod programs;
#[cfg(windows)]
mod roots;
#[cfg(windows)]
mod setup;
#[cfg(windows)]
mod tasks;
#[cfg(windows)]
mod wide;
#[cfg(windows)]
mod window;

#[cfg(windows)]
pub use error::Error;
#[cfg(windows)]
pub use files::WinFiles;
#[cfg(windows)]
pub use programs::{WinPrograms, APP_EXE};
#[cfg(windows)]
pub use roots::WinRoots;
#[cfg(windows)]
pub use setup::{program_data, remove_run_entry, secure_dirs, set_run_entry};
#[cfg(windows)]
pub use tasks::{register_tasks, start_apply_task, unregister_tasks, APPLY_TASK, CHECK_TASK};
#[cfg(windows)]
pub use window::{clip_to_circle, screen_pixel, watch_screen};
