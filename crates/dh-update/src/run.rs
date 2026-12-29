use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use dh_ports::{Clock, FileTrust, ProgramControl, SessionId, UpdateFeed};
use dh_store::{read_versioned, write_versioned};
use dh_types::{parse_tag, Channel, ChannelFile, ReleaseManifest, UpdateReady, Version};

use crate::{choose, verdict, Candidate, Error, Expected, Refusal, TrustList, UpdateDirs, Verdict};

const MANIFEST_ASSET: &str = "release.json";
const LOCK_WAIT: Duration = Duration::from_secs(5 * 60);
const LOCK_POLL: Duration = Duration::from_secs(5);
const EXIT_WAIT: Duration = Duration::from_secs(60);
const EXIT_POLL: Duration = Duration::from_secs(2);

/// Everything a run needs from outside.
pub struct Ports<'a> {
    pub feed: &'a dyn UpdateFeed,
    pub files: &'a dyn FileTrust,
    pub programs: &'a mut dyn ProgramControl,
    pub clock: &'a dyn Clock,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckOutcome {
    UpToDate,
    Ready(Version),
    Refused { version: Version, reason: Refusal },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplyOutcome {
    NothingReady,
    /// deskhelper still ran in a session after 60 s; the next check tries again.
    StillRunning(Vec<SessionId>),
    Refused(Refusal),
    InstallerFailed {
        code: i32,
        reopened: Vec<SessionId>,
    },
    Installed {
        version: Version,
        reopened: Vec<SessionId>,
    },
}

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |source| Error::Io { path: path.to_path_buf(), source }
}

/// Holds the lock file shared by `check` and `apply` until dropped.
struct RunLock(#[allow(dead_code)] fs::File);

fn lock(dirs: &UpdateDirs, clock: &dyn Clock) -> Result<RunLock, Error> {
    fs::create_dir_all(dirs.root()).map_err(io(dirs.root()))?;
    let path = dirs.lock();
    let file = fs::OpenOptions::new().create(true).truncate(false).write(true).open(&path).map_err(io(&path))?;
    let mut waited = Duration::ZERO;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(RunLock(file)),
            Err(fs::TryLockError::WouldBlock) if waited < LOCK_WAIT => {
                clock.sleep(LOCK_POLL);
                waited += LOCK_POLL;
            }
            Err(fs::TryLockError::WouldBlock) => return Err(Error::Busy),
            Err(fs::TryLockError::Error(e)) => return Err(io(&path)(e)),
        }
    }
}

fn read_channel(dirs: &UpdateDirs) -> Result<Channel, Error> {
    let file: Option<ChannelFile> = read_versioned(&dirs.channel())?;
    Ok(file.map_or(Channel::Group, |f| f.channel))
}

fn remove_if_present(path: &Path) -> Result<(), Error> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(io(path)(e)),
        _ => Ok(()),
    }
}

/// Empties the `updates` folder except `keep`, and removes `update-ready.json` unless kept.
fn clear_staged(dirs: &UpdateDirs, keep: Option<&str>) -> Result<(), Error> {
    let updates = dirs.updates();
    if let Ok(entries) = fs::read_dir(&updates) {
        for entry in entries.flatten() {
            if Some(entry.file_name().to_string_lossy().as_ref()) != keep {
                remove_if_present(&entry.path())?;
            }
        }
    }
    if keep.is_none() {
        remove_if_present(&dirs.ready())?;
    }
    Ok(())
}

fn candidates(feed: &dyn UpdateFeed, installed: &Version, channel: Channel) -> Result<Vec<Candidate>, Error> {
    let mut found = Vec::new();
    for release in feed.releases()? {
        let Some(version) = parse_tag(&release.tag) else { continue };
        if version <= *installed || !channel.accepts(&version) {
            continue;
        }
        let Some(asset) = release.asset(MANIFEST_ASSET) else {
            tracing::warn!(tag = %release.tag, "release has no release.json, skipped");
            continue;
        };
        let manifest = match ReleaseManifest::parse(&feed.fetch(asset)?) {
            Ok(m) if m.version == version && release.asset(&m.installer).is_some() => m,
            Ok(_) => {
                tracing::warn!(tag = %release.tag, "release.json disagrees with its release, skipped");
                continue;
            }
            Err(e) => {
                tracing::warn!(tag = %release.tag, error = %e, "release.json invalid, skipped");
                continue;
            }
        };
        found.push(Candidate { release, manifest });
    }
    Ok(found)
}

/// The `update-check` run: choose, download, check, and announce the package (D41).
pub fn check(
    ports: &mut Ports<'_>,
    dirs: &UpdateDirs,
    installed: &Version,
    trust: &TrustList,
) -> Result<CheckOutcome, Error> {
    let _lock = lock(dirs, ports.clock)?;
    let channel = read_channel(dirs)?;
    let candidates = candidates(ports.feed, installed, channel)?;
    tracing::info!(installed = %installed, ?channel, candidates = candidates.len(), "feed read");
    let Some(chosen) = choose(&candidates) else {
        clear_staged(dirs, None)?;
        return Ok(CheckOutcome::UpToDate);
    };
    let manifest = &chosen.manifest;
    let updates = dirs.updates();
    fs::create_dir_all(&updates).map_err(io(&updates))?;
    clear_staged(dirs, Some(&manifest.installer))?;
    let dest = updates.join(&manifest.installer);
    let have = dest.exists() && ports.files.sha256(&dest)?.eq_ignore_ascii_case(&manifest.sha256);
    if !have {
        let Some(asset) = chosen.release.asset(&manifest.installer) else {
            return Ok(CheckOutcome::UpToDate);
        };
        ports.feed.download(asset, &dest)?;
    }
    let expected = Expected { version: &manifest.version, sha256: &manifest.sha256 };
    match verdict(&expected, &dest, ports.files, trust)? {
        Verdict::Accepted => {
            let ready = UpdateReady {
                schema_version: 1,
                version: manifest.version.clone(),
                installer: manifest.installer.clone(),
                sha256: manifest.sha256.clone(),
            };
            write_versioned(&dirs.ready(), &ready)?;
            tracing::info!(version = %manifest.version, bridge = manifest.bridge, "package accepted");
            Ok(CheckOutcome::Ready(manifest.version.clone()))
        }
        Verdict::Refused(reason) => {
            clear_staged(dirs, None)?;
            tracing::warn!(version = %manifest.version, %reason, "package refused");
            Ok(CheckOutcome::Refused { version: manifest.version.clone(), reason })
        }
    }
}

/// The `update-apply` run: wait for deskhelper to close, check again, install, reopen (D42).
pub fn apply(
    ports: &mut Ports<'_>,
    dirs: &UpdateDirs,
    installed: &Version,
    trust: &TrustList,
) -> Result<ApplyOutcome, Error> {
    let _lock = lock(dirs, ports.clock)?;
    let Some(ready) = read_versioned::<UpdateReady>(&dirs.ready())? else {
        return Ok(ApplyOutcome::NothingReady);
    };
    if ready.version <= *installed {
        clear_staged(dirs, None)?;
        return Ok(ApplyOutcome::NothingReady);
    }
    let marker = NotedMarker(dirs.noted());
    remove_if_present(&marker.0)?;
    let mut noted = ports.programs.running_sessions()?;
    mark_noted(dirs, ports.clock.now())?;
    let mut waited = Duration::ZERO;
    loop {
        let running = ports.programs.running_sessions()?;
        for s in &running {
            if !noted.contains(s) {
                noted.push(*s);
            }
        }
        if running.is_empty() {
            break;
        }
        if waited >= EXIT_WAIT {
            tracing::info!(?running, "deskhelper still running, apply postponed");
            return Ok(ApplyOutcome::StillRunning(running));
        }
        ports.clock.sleep(EXIT_POLL);
        waited += EXIT_POLL;
    }
    noted.sort();
    let path = dirs.updates().join(&ready.installer);
    let expected = Expected { version: &ready.version, sha256: &ready.sha256 };
    if let Verdict::Refused(reason) = verdict(&expected, &path, ports.files, trust)? {
        clear_staged(dirs, None)?;
        tracing::warn!(version = %ready.version, %reason, "staged package refused");
        reopen(ports.programs, &noted);
        return Ok(ApplyOutcome::Refused(reason));
    }
    let code = ports.programs.run_installer(&path)?;
    remove_if_present(&dirs.ready())?;
    let reopened = reopen(ports.programs, &noted);
    if code != 0 {
        tracing::error!(code, version = %ready.version, "installer failed");
        return Ok(ApplyOutcome::InstallerFailed { code, reopened });
    }
    clear_staged(dirs, None)?;
    tracing::info!(version = %ready.version, ?reopened, "installed");
    Ok(ApplyOutcome::Installed { version: ready.version, reopened })
}

/// Removes the noted marker however `apply` ends.
struct NotedMarker(std::path::PathBuf);

impl Drop for NotedMarker {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn unix_ms(t: SystemTime) -> u128 {
    t.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_millis())
}

/// Writes the noted marker, holding the time `apply` noted the sessions.
pub fn mark_noted(dirs: &UpdateDirs, at: SystemTime) -> Result<(), Error> {
    let path = dirs.noted();
    fs::write(&path, unix_ms(at).to_string()).map_err(io(&path))
}

/// deskhelper's side of D42: waits until `apply` has noted the running sessions, so deskhelper
/// may exit and be reopened. A marker noted before `asked`, left by an `apply` that crashed, is
/// ignored. The time is read from the marker's content: file times are not updated alike on
/// every system.
pub fn wait_until_noted(dirs: &UpdateDirs, asked: SystemTime, timeout: Duration, poll: Duration) -> bool {
    let since = unix_ms(asked);
    let mut waited = Duration::ZERO;
    loop {
        let noted = fs::read_to_string(dirs.noted()).ok().and_then(|s| s.trim().parse::<u128>().ok());
        if noted.is_some_and(|t| t >= since) {
            return true;
        }
        if waited >= timeout {
            return false;
        }
        std::thread::sleep(poll);
        waited += poll;
    }
}

fn reopen(programs: &mut dyn ProgramControl, sessions: &[SessionId]) -> Vec<SessionId> {
    let mut reopened = Vec::new();
    for s in sessions {
        match programs.open_in(*s) {
            Ok(()) => reopened.push(*s),
            Err(e) => tracing::error!(session = s.0, error = %e, "could not reopen deskhelper"),
        }
    }
    reopened
}
