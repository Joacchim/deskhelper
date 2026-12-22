#![allow(clippy::unwrap_used, clippy::expect_used)]

use dh_types::{parse_tag, Channel, ReleaseManifest, Version};

const MANIFEST: &str = r#"{
  "schema_version": 1,
  "version": "1.3.0-rc.2",
  "installer": "deskhelper-1.3.0-rc.2-setup.exe",
  "sha256": "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
  "bridge": false
}"#;

#[test]
fn candidate_sorts_below_its_final_and_numerically_among_candidates() {
    let rc2 = Version::parse("1.3.0-rc.2").unwrap();
    let rc10 = Version::parse("1.3.0-rc.10").unwrap();
    let fin = Version::parse("1.3.0").unwrap();
    assert!(rc2 < rc10);
    assert!(rc10 < fin);
}

#[test]
fn group_takes_only_finals_pilot_takes_both() {
    let rc = Version::parse("1.3.0-rc.1").unwrap();
    let fin = Version::parse("1.3.0").unwrap();
    assert!(!Channel::Group.accepts(&rc));
    assert!(Channel::Group.accepts(&fin));
    assert!(Channel::Pilot.accepts(&rc));
    assert!(Channel::Pilot.accepts(&fin));
}

#[test]
fn tags_outside_the_release_scheme_are_ignored() {
    assert_eq!(parse_tag("v1.3.0"), Some(Version::parse("1.3.0").unwrap()));
    assert_eq!(parse_tag("v1.3.0-rc.4"), Some(Version::parse("1.3.0-rc.4").unwrap()));
    for tag in ["1.3.0", "v1.3", "v1.3.0-beta.1", "v1.3.0-rc", "v1.3.0-rc.x", "v1.3.0+build", "m1-core"] {
        assert_eq!(parse_tag(tag), None, "{tag}");
    }
}

#[test]
fn manifest_parses() {
    let m = ReleaseManifest::parse(MANIFEST.as_bytes()).unwrap();
    assert_eq!(m.version, Version::parse("1.3.0-rc.2").unwrap());
    assert!(!m.bridge);
}

#[test]
fn manifest_rejects_unknown_fields_bad_digest_paths_and_versions() {
    let cases = [
        MANIFEST.replace("\"bridge\": false", "\"bridge\": false, \"extra\": 1"),
        MANIFEST.replace("9f86d0", "9F86D0"),
        MANIFEST.replace("9f86d0", "9f86"),
        MANIFEST.replace("deskhelper-1.3.0-rc.2-setup.exe", "../evil.exe"),
        MANIFEST.replace("deskhelper-1.3.0-rc.2-setup.exe", "setup.msi"),
        MANIFEST.replace("\"schema_version\": 1", "\"schema_version\": 2"),
    ];
    for case in cases {
        assert!(ReleaseManifest::parse(case.as_bytes()).is_err(), "{case}");
    }
}
