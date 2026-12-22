#![allow(clippy::unwrap_used, clippy::expect_used)]

use dh_store::{prune_dated, read_versioned, write_versioned};
use dh_types::{Channel, ChannelFile};
use time::macros::date;

#[test]
fn versioned_file_round_trips_and_leaves_no_temporary_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("channel.json");
    write_versioned(&path, &ChannelFile::new(Channel::Pilot)).unwrap();
    let read: Option<ChannelFile> = read_versioned(&path).unwrap();
    assert_eq!(read, Some(ChannelFile::new(Channel::Pilot)));
    let names: Vec<_> = std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(names, vec![std::ffi::OsString::from("channel.json")]);
}

#[test]
fn missing_file_reads_as_absent() {
    let dir = tempfile::tempdir().unwrap();
    let read: Option<ChannelFile> = read_versioned(&dir.path().join("nope.json")).unwrap();
    assert_eq!(read, None);
}

#[test]
fn newer_schema_reads_as_absent_and_stays_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("channel.json");
    let newer = r#"{"schema_version": 2, "channel": "pilot", "future": true}"#;
    std::fs::write(&path, newer).unwrap();
    let read: Option<ChannelFile> = read_versioned(&path).unwrap();
    assert_eq!(read, None);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), newer);
}

#[test]
fn corrupt_file_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("channel.json");
    std::fs::write(&path, "{").unwrap();
    assert!(read_versioned::<ChannelFile>(&path).is_err());
}

#[test]
fn pruning_removes_only_dated_logs_older_than_retention() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["2026-11-21.log", "2026-11-22.log", "2026-12-22.log", "notes.log", "2026-01-01.txt"] {
        std::fs::write(dir.path().join(name), "x").unwrap();
    }
    let removed = prune_dated(dir.path(), date!(2026 - 12 - 22), 30).unwrap();
    assert_eq!(removed, 1);
    let mut left: Vec<_> =
        std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    left.sort();
    assert_eq!(left, ["2026-01-01.txt", "2026-11-22.log", "2026-12-22.log", "notes.log"]);
}
