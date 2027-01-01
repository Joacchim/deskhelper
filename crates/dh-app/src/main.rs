//! deskhelper: the help button, the panel, and closing itself for a ready update.

#![cfg_attr(windows, windows_subsystem = "windows")]

// Used only by the Windows wiring; tested everywhere.
#[cfg_attr(not(windows), allow(dead_code))]
mod keeper;
#[cfg(windows)]
mod wiring;

fn main() {
    #[cfg(windows)]
    wiring::run();
    #[cfg(not(windows))]
    eprintln!("deskhelper runs only on Windows");
}
