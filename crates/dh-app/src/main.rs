//! deskhelper: the help button, the panel, and closing itself for a ready update.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod wiring;

fn main() {
    #[cfg(windows)]
    wiring::run();
    #[cfg(not(windows))]
    eprintln!("deskhelper runs only on Windows");
}
