#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::time::{Duration, SystemTime};

use common::{installer_name, publish, publish_with, trust};
use dh_ports::fakes::{FakeFeed, FakePrograms, FakeTrust, ManualClock};
use dh_ports::SessionId;
use dh_store::write_versioned;
use dh_types::{Channel, ChannelFile, UpdateReady, Version};
use dh_update::{apply, check, wait_until_noted, ApplyOutcome, CheckOutcome, Ports, Refusal, UpdateDirs};

struct World {
    _tmp: tempfile::TempDir,
    dirs: UpdateDirs,
    feed: FakeFeed,
    programs: FakePrograms,
    clock: ManualClock,
}

impl World {
    fn new(channel: Option<Channel>) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = UpdateDirs::new(tmp.path().join("deskhelper"));
        if let Some(c) = channel {
            write_versioned(&dirs.channel(), &ChannelFile::new(c)).unwrap();
        }
        Self {
            _tmp: tmp,
            dirs,
            feed: FakeFeed::default(),
            programs: FakePrograms::default(),
            clock: ManualClock::at(SystemTime::UNIX_EPOCH),
        }
    }

    fn check(&mut self, installed: &str, list: &str) -> CheckOutcome {
        let mut ports = Ports { feed: &self.feed, files: &FakeTrust, programs: &mut self.programs, clock: &self.clock };
        check(&mut ports, &self.dirs, &v(installed), &trust(list)).unwrap()
    }

    fn apply(&mut self, installed: &str, list: &str) -> ApplyOutcome {
        let mut ports = Ports { feed: &self.feed, files: &FakeTrust, programs: &mut self.programs, clock: &self.clock };
        apply(&mut ports, &self.dirs, &v(installed), &trust(list)).unwrap()
    }

    fn staged(&self) -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(self.dirs.updates())
            .map(|e| e.flatten().map(|e| e.file_name().into_string().unwrap()).collect())
            .unwrap_or_default();
        names.sort();
        names
    }

    fn ready(&self) -> Option<UpdateReady> {
        dh_store::read_versioned(&self.dirs.ready()).unwrap()
    }
}

fn v(s: &str) -> Version {
    Version::parse(s).unwrap()
}

#[test]
fn group_pc_ignores_candidates_and_takes_the_newest_final() {
    let mut w = World::new(None);
    publish(&mut w.feed, "0.2.0", 'A', false);
    publish(&mut w.feed, "0.3.0-rc.1", 'A', false);
    assert_eq!(w.check("0.1.0", "A"), CheckOutcome::Ready(v("0.2.0")));
    assert_eq!(w.staged(), vec![installer_name("0.2.0")]);
    assert_eq!(w.ready().unwrap().version, v("0.2.0"));
}

#[test]
fn pilot_pc_takes_the_newest_candidate() {
    let mut w = World::new(Some(Channel::Pilot));
    publish(&mut w.feed, "0.2.0", 'A', false);
    publish(&mut w.feed, "0.3.0-rc.1", 'A', false);
    assert_eq!(w.check("0.1.0", "A"), CheckOutcome::Ready(v("0.3.0-rc.1")));
}

#[test]
fn nothing_newer_is_up_to_date_and_clears_stale_staging() {
    let mut w = World::new(None);
    publish(&mut w.feed, "0.2.0", 'A', false);
    assert_eq!(w.check("0.1.0", "A"), CheckOutcome::Ready(v("0.2.0")));
    assert_eq!(w.check("0.2.0", "A"), CheckOutcome::UpToDate);
    assert!(w.staged().is_empty());
    assert!(w.ready().is_none());
}

#[test]
fn second_check_reuses_the_downloaded_installer() {
    let mut w = World::new(None);
    publish(&mut w.feed, "0.2.0", 'A', false);
    w.check("0.1.0", "A");
    w.check("0.1.0", "A");
    assert_eq!(w.feed.downloads.lock().unwrap().len(), 1);
}

#[test]
fn unknown_signer_is_refused_and_nothing_stays_staged() {
    let mut w = World::new(None);
    publish(&mut w.feed, "0.2.0", 'E', false);
    let outcome = w.check("0.1.0", "A");
    assert!(matches!(outcome, CheckOutcome::Refused { reason: Refusal::UnknownSigner(_), .. }));
    assert!(w.staged().is_empty());
    assert!(w.ready().is_none());
}

#[test]
fn tampered_installer_is_refused() {
    let mut w = World::new(None);
    publish(&mut w.feed, "0.2.0", 'A', false);
    let url = "fake://v0.2.0/".to_string() + &installer_name("0.2.0");
    w.feed.files.get_mut(&url).unwrap().extend_from_slice(b"tampered");
    assert!(matches!(w.check("0.1.0", "A"), CheckOutcome::Refused { reason: Refusal::DigestMismatch { .. }, .. }));
}

#[test]
fn malformed_or_mismatched_manifests_are_skipped() {
    let mut w = World::new(None);
    w.feed.publish("v0.3.0", vec![("release.json", b"{".to_vec())]);
    let installer = FakeTrust::signed_file(&common::thumb('A'), "0.2.0", "p");
    publish_with(&mut w.feed, "0.2.0", &installer, false);
    w.feed.releases.last_mut().unwrap().tag = "v0.4.0".into();
    assert_eq!(w.check("0.1.0", "A"), CheckOutcome::UpToDate);
}

#[test]
fn rotation_installs_the_bridge_first_then_the_switch() {
    let mut w = World::new(None);
    publish(&mut w.feed, "0.2.0", 'A', true);
    publish(&mut w.feed, "0.3.0", 'B', false);
    assert_eq!(w.check("0.1.0", "A"), CheckOutcome::Ready(v("0.2.0")));
    // Installing the bridge put B in the trust list.
    assert_eq!(w.check("0.2.0", "AB"), CheckOutcome::Ready(v("0.3.0")));
    // A PC that missed the bridge cannot accept the switch.
    let mut late = World::new(None);
    publish(&mut late.feed, "0.3.0", 'B', false);
    assert!(matches!(late.check("0.1.0", "A"), CheckOutcome::Refused { .. }));
}

#[test]
fn apply_waits_for_deskhelper_to_close_installs_and_reopens_every_noted_session() {
    let mut w = World::new(None);
    publish(&mut w.feed, "0.2.0", 'A', false);
    w.check("0.1.0", "A");
    w.programs.sessions_over_time = vec![vec![SessionId(1)], vec![SessionId(1), SessionId(2)], vec![]];
    let outcome = w.apply("0.1.0", "A");
    assert_eq!(outcome, ApplyOutcome::Installed { version: v("0.2.0"), reopened: vec![SessionId(1), SessionId(2)] });
    assert_eq!(w.programs.installed.len(), 1);
    assert!(w.staged().is_empty());
    assert!(w.ready().is_none());
}

#[test]
fn apply_marks_the_sessions_noted_after_the_first_look_and_clears_the_mark() {
    let mut w = World::new(None);
    publish(&mut w.feed, "0.2.0", 'A', false);
    w.check("0.1.0", "A");
    std::fs::write(w.dirs.noted(), b"").unwrap();
    w.programs.watch = Some(w.dirs.noted());
    w.programs.sessions_over_time = vec![vec![SessionId(1)], vec![SessionId(1)], vec![]];
    w.apply("0.1.0", "A");
    // A stale mark is gone before the first look, and present for every later one.
    assert_eq!(*w.programs.watched.borrow(), vec![false, true, true]);
    assert!(!w.dirs.noted().exists());
}

#[test]
fn deskhelper_waits_for_a_fresh_mark_and_ignores_a_stale_one() {
    let w = World::new(None);
    std::fs::create_dir_all(w.dirs.root()).unwrap();
    let poll = Duration::from_millis(20);
    let asked = SystemTime::now();
    assert!(!wait_until_noted(&w.dirs, asked, Duration::from_millis(100), poll));
    let stale = std::fs::File::create(w.dirs.noted()).unwrap();
    stale.set_modified(asked - Duration::from_secs(60)).unwrap();
    assert!(!wait_until_noted(&w.dirs, asked, Duration::from_millis(100), poll));
    let dirs = w.dirs.clone();
    let writer = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        std::fs::write(dirs.noted(), b"").unwrap();
    });
    assert!(wait_until_noted(&w.dirs, asked, Duration::from_secs(5), poll));
    writer.join().unwrap();
}

#[test]
fn apply_gives_up_after_sixty_seconds_without_installing() {
    let mut w = World::new(None);
    publish(&mut w.feed, "0.2.0", 'A', false);
    w.check("0.1.0", "A");
    w.programs.sessions_over_time = vec![vec![SessionId(3)]];
    assert_eq!(w.apply("0.1.0", "A"), ApplyOutcome::StillRunning(vec![SessionId(3)]));
    assert!(w.programs.installed.is_empty());
    assert!(w.clock.slept() >= Duration::from_secs(60));
    assert!(w.ready().is_some());
}

#[test]
fn apply_rechecks_and_refuses_a_package_swapped_after_the_check() {
    let mut w = World::new(None);
    publish(&mut w.feed, "0.2.0", 'A', false);
    w.check("0.1.0", "A");
    let staged = w.dirs.updates().join(installer_name("0.2.0"));
    std::fs::write(&staged, FakeTrust::signed_file(&common::thumb('E'), "0.2.0", "evil")).unwrap();
    w.programs.sessions_over_time = vec![vec![SessionId(1)], vec![]];
    assert!(matches!(w.apply("0.1.0", "A"), ApplyOutcome::Refused(Refusal::DigestMismatch { .. })));
    assert!(w.programs.installed.is_empty());
    assert_eq!(w.programs.opened, vec![SessionId(1)]);
}

#[test]
fn failed_installer_still_reopens_deskhelper() {
    let mut w = World::new(None);
    publish(&mut w.feed, "0.2.0", 'A', false);
    w.check("0.1.0", "A");
    w.programs.sessions_over_time = vec![vec![SessionId(1)], vec![]];
    w.programs.installer_exit = 2;
    assert_eq!(w.apply("0.1.0", "A"), ApplyOutcome::InstallerFailed { code: 2, reopened: vec![SessionId(1)] });
    assert!(w.ready().is_none());
}

#[test]
fn apply_with_nothing_ready_or_already_installed_does_nothing() {
    let mut w = World::new(None);
    assert_eq!(w.apply("0.1.0", "A"), ApplyOutcome::NothingReady);
    publish(&mut w.feed, "0.2.0", 'A', false);
    w.check("0.1.0", "A");
    assert_eq!(w.apply("0.2.0", "A"), ApplyOutcome::NothingReady);
    assert!(w.staged().is_empty());
}
