use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::Mutex;

use dh_ports::{Clock, SystemClock};
use dh_store::{prune_dated, RETENTION_DAYS};
use dh_types::Version;
use dh_update::{apply_sync, remove_all_ours, trust_sync, GithubFeed, Ports, TrustList, UpdateDirs};
use dh_win_system::{
    program_data, register_tasks, remove_run_entry, secure_dirs, set_run_entry, unregister_tasks, WinFiles,
    WinPrograms, WinRoots, APP_EXE,
};

const API: &str = "https://api.github.com";
const REPO: &str = "Joacchim/deskhelper";
const TRUST: &[u8] = include_bytes!("../../../release/trust.json");
/// The copy `apply` runs from, so the installer can replace this program (D42).
const APPLY_COPY: &str = "dh-update-task-apply.exe";
const DETACHED_PROCESS: u32 = 0x0000_0008;
const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;

#[derive(Debug, thiserror::Error)]
enum Error {
    #[error(transparent)]
    Update(#[from] dh_update::Error),
    #[error(transparent)]
    System(#[from] dh_win_system::Error),
    #[error(transparent)]
    Port(#[from] dh_ports::PortError),
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
    #[error("the program's own path is unknown: {0}")]
    OwnPath(std::io::Error),
}

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |source| Error::Io { path: path.to_path_buf(), source }
}

const USAGE: &str = "usage: dh-update-task check | apply | register | unregister";

pub fn main(args: &[String]) -> ExitCode {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let dirs = UpdateDirs::new(program_data());
    let result = match args.as_slice() {
        ["check"] => logged(&dirs, "check", || check(&dirs)),
        ["apply"] => logged(&dirs, "apply", || start_copy(&dirs)),
        ["apply-from-copy", install] => logged(&dirs, "apply", || apply(&dirs, Path::new(install))),
        // The folder is secured before anything is written in it.
        ["register"] => register(&dirs).and_then(|()| logged(&dirs, "register", || Ok(()))),
        ["unregister"] => unregister(&dirs),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("dh-update-task: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Writes a panic to the diagnostics, which a program without a console otherwise loses.
fn log_panics() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!(panic = %info, "panicked");
        default(info);
    }));
}

/// Runs `run` with diagnostics going to `diag\YYYY-MM-DD.log`, and logs its failure.
fn logged(dirs: &UpdateDirs, what: &str, run: impl FnOnce() -> Result<(), Error>) -> Result<(), Error> {
    let diag = dirs.diag();
    let today = SystemClock.today();
    if fs::create_dir_all(&diag).is_ok() {
        let _ = prune_dated(&diag, today, RETENTION_DAYS);
        let path = diag.join(format!("{today}.log"));
        if let Ok(file) = fs::OpenOptions::new().create(true).append(true).open(&path) {
            let _ = tracing_subscriber::fmt().with_ansi(false).with_writer(Mutex::new(file)).try_init();
        }
    }
    log_panics();
    tracing::info!(version = env!("CARGO_PKG_VERSION"), what, "start");
    let result = run();
    match &result {
        Ok(()) => tracing::info!(what, "done"),
        Err(e) => tracing::error!(what, error = %e, "failed"),
    }
    result
}

fn installed() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or_else(|_| Version::new(0, 0, 0))
}

fn trust() -> Result<TrustList, Error> {
    Ok(TrustList::parse(TRUST)?)
}

fn own_exe() -> Result<PathBuf, Error> {
    std::env::current_exe().map_err(Error::OwnPath)
}

fn install_dir() -> Result<PathBuf, Error> {
    let exe = own_exe()?;
    Ok(exe.parent().map(Path::to_path_buf).unwrap_or(exe))
}

fn feed() -> GithubFeed {
    #[cfg(feature = "test-feed")]
    if let Ok(api) = std::env::var("DH_TEST_FEED") {
        return GithubFeed::new(&api, REPO);
    }
    GithubFeed::new(API, REPO)
}

fn check(dirs: &UpdateDirs) -> Result<(), Error> {
    let (feed, files, mut programs) = (feed(), WinFiles, WinPrograms::new(&install_dir()?));
    let mut ports = Ports { feed: &feed, files: &files, programs: &mut programs, clock: &SystemClock };
    let outcome = dh_update::check(&mut ports, dirs, &installed(), &trust()?)?;
    tracing::info!(?outcome, "check finished");
    Ok(())
}

/// Copies this program out of the install folder and starts the copy, then exits.
fn start_copy(dirs: &UpdateDirs) -> Result<(), Error> {
    let (exe, install) = (own_exe()?, install_dir()?);
    let copy = dirs.root().join(APPLY_COPY);
    fs::copy(&exe, &copy).map_err(io(&copy))?;
    let spawn = |flags: u32| Command::new(&copy).arg("apply-from-copy").arg(&install).creation_flags(flags).spawn();
    // Leaving the task's job keeps the copy alive once this process ends; a job that forbids
    // leaving it refuses the flag.
    let child = spawn(DETACHED_PROCESS | CREATE_BREAKAWAY_FROM_JOB).or_else(|e| {
        tracing::warn!(error = %e, "could not leave the task's job, starting the copy inside it");
        spawn(DETACHED_PROCESS)
    });
    let child = child.map_err(io(&copy))?;
    tracing::info!(pid = child.id(), "apply continues in the copy");
    Ok(())
}

fn apply(dirs: &UpdateDirs, install: &Path) -> Result<(), Error> {
    let (feed, files, mut programs) = (feed(), WinFiles, WinPrograms::new(install));
    let mut ports = Ports { feed: &feed, files: &files, programs: &mut programs, clock: &SystemClock };
    let outcome = dh_update::apply(&mut ports, dirs, &installed(), &trust()?)?;
    tracing::info!(?outcome, "apply finished");
    Ok(())
}

/// The installer's hook after installing: folders, trusted roots, tasks, start at sign-in.
fn register(dirs: &UpdateDirs) -> Result<(), Error> {
    let (exe, install) = (own_exe()?, install_dir()?);
    secure_dirs(dirs.root(), &dirs.updates(), &dirs.shared())?;
    let mut roots = WinRoots;
    let plan = trust_sync(&trust()?, &roots)?;
    apply_sync(&plan, &mut roots)?;
    register_tasks(&exe)?;
    set_run_entry(&install.join(APP_EXE))?;
    Ok(())
}

/// The installer's hook before uninstalling: removes everything `register` and the runs made.
fn unregister(dirs: &UpdateDirs) -> Result<(), Error> {
    unregister_tasks()?;
    remove_run_entry()?;
    remove_all_ours(&mut WinRoots)?;
    match fs::remove_dir_all(dirs.root()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(io(dirs.root())(e)),
        _ => Ok(()),
    }
}
