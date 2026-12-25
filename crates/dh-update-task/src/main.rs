//! The Updater, run by the SYSTEM scheduled tasks and by the installer (D41, D42):
//! `check`, `apply`, `register` and `unregister`.

#[cfg(windows)]
mod win;

fn main() -> std::process::ExitCode {
    #[cfg(windows)]
    {
        let args: Vec<String> = std::env::args().skip(1).collect();
        win::main(&args)
    }
    #[cfg(not(windows))]
    {
        eprintln!("dh-update-task runs only on Windows");
        std::process::ExitCode::FAILURE
    }
}
