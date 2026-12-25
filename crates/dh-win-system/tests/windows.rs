#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

//! Read-only checks against the real Windows APIs, run by CI's Windows job. Changing the
//! Root store, tasks and permissions is left to the installer tests on the pilot PC (T3).

use dh_ports::{FileTrust, ProgramControl, TrustStore};
use dh_win_system::{WinFiles, WinPrograms, WinRoots};

#[test]
fn the_machine_root_store_lists_microsofts_roots_with_their_thumbprints_and_subjects() {
    let roots = WinRoots.roots().unwrap();
    assert!(roots.iter().any(|r| r.subject.contains("Microsoft")), "{roots:#?}");
    assert!(roots.iter().all(|r| r.subject.contains("=")), "X.500 subjects, as trust_sync matches them");
}

#[test]
fn a_file_is_hashed_and_an_unsigned_one_has_no_signer_nor_version() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plain.bin");
    std::fs::write(&path, b"abc").unwrap();
    let sha = WinFiles.sha256(&path).unwrap();
    assert_eq!(sha, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(WinFiles.signer(&path).unwrap(), None);
    assert_eq!(WinFiles.product_version(&path).unwrap(), None);
}

#[test]
fn no_session_runs_deskhelper_on_a_build_machine() {
    let programs = WinPrograms::new(std::path::Path::new("C:\\nowhere"));
    assert_eq!(programs.running_sessions().unwrap(), vec![]);
}
