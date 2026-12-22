#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{cert, thumb, trust};
use dh_ports::fakes::{sha256_hex, FakeTrust, MemoryTrust};
use dh_ports::{FeedRelease, RootCert, Thumbprint};
use dh_types::{ReleaseManifest, Version};
use dh_update::{
    apply_sync, choose, remove_all_ours, trust_sync, verdict, Candidate, Expected, Refusal, TrustList, Verdict,
};

fn candidate(version: &str, bridge: bool) -> Candidate {
    Candidate {
        release: FeedRelease { tag: format!("v{version}"), assets: vec![] },
        manifest: ReleaseManifest {
            schema_version: 1,
            version: Version::parse(version).unwrap(),
            installer: "x.exe".into(),
            sha256: "0".repeat(64),
            bridge,
        },
    }
}

#[test]
fn newest_candidate_wins_without_a_bridge() {
    let c = [candidate("0.2.0", false), candidate("0.4.0", false), candidate("0.3.0", false)];
    assert_eq!(choose(&c).unwrap().version().to_string(), "0.4.0");
}

#[test]
fn oldest_bridge_is_never_skipped() {
    let c = [candidate("0.5.0", false), candidate("0.4.0", true), candidate("0.3.0", true), candidate("0.2.0", false)];
    assert_eq!(choose(&c).unwrap().version().to_string(), "0.3.0");
}

#[test]
fn no_candidate_chooses_nothing() {
    assert!(choose(&[]).is_none());
}

fn verdict_of(file: &[u8], expected_version: &str, expected_sha: Option<&str>, list: &TrustList) -> Verdict {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("setup.exe");
    std::fs::write(&path, file).unwrap();
    let sha = expected_sha.map(str::to_string).unwrap_or_else(|| sha256_hex(file));
    let version = Version::parse(expected_version).unwrap();
    verdict(&Expected { version: &version, sha256: &sha }, &path, &FakeTrust, list).unwrap()
}

#[test]
fn package_signed_by_a_listed_certificate_with_matching_digest_and_version_is_accepted() {
    let file = FakeTrust::signed_file(&thumb('A'), "0.2.0", "p");
    assert_eq!(verdict_of(&file, "0.2.0", None, &trust("A")), Verdict::Accepted);
}

#[test]
fn each_check_refuses_on_its_own() {
    let good = FakeTrust::signed_file(&thumb('A'), "0.2.0", "p");
    assert!(matches!(
        verdict_of(&good, "0.2.0", Some(&"1".repeat(64)), &trust("A")),
        Verdict::Refused(Refusal::DigestMismatch { .. })
    ));
    assert_eq!(verdict_of(b"unsigned", "0.2.0", None, &trust("A")), Verdict::Refused(Refusal::Unsigned));
    let stranger = FakeTrust::signed_file(&thumb('B'), "0.2.0", "p");
    assert_eq!(verdict_of(&stranger, "0.2.0", None, &trust("A")), Verdict::Refused(Refusal::UnknownSigner(thumb('B'))));
    assert!(matches!(verdict_of(&good, "0.3.0", None, &trust("A")), Verdict::Refused(Refusal::VersionMismatch { .. })));
}

fn store(roots: &[(char, &str)]) -> MemoryTrust {
    MemoryTrust {
        roots: roots.iter().map(|(c, s)| RootCert { thumbprint: thumb(*c), subject: s.to_string() }).collect(),
    }
}

fn thumbs(store: &MemoryTrust) -> Vec<Thumbprint> {
    let mut t: Vec<_> = store.roots.iter().map(|r| r.thumbprint.clone()).collect();
    t.sort();
    t
}

#[test]
fn bridge_then_switch_leaves_only_the_new_certificate_and_spares_other_publishers() {
    let mut roots = store(&[('A', "CN=deskhelper release A"), ('F', "CN=Some Other Root")]);
    let bridge = trust("AB");
    apply_sync(&trust_sync(&bridge, &roots).unwrap(), &mut roots).unwrap();
    assert_eq!(thumbs(&roots), vec![thumb('A'), thumb('B'), thumb('F')]);
    let switch = trust("B");
    let plan = trust_sync(&switch, &roots).unwrap();
    assert_eq!(plan.remove, vec![thumb('A')]);
    apply_sync(&plan, &mut roots).unwrap();
    assert_eq!(thumbs(&roots), vec![thumb('B'), thumb('F')]);
    assert!(trust_sync(&switch, &roots).unwrap().is_empty());
}

#[test]
fn uninstall_removes_only_our_roots() {
    let mut roots = store(&[('A', "CN=deskhelper release A"), ('F', "CN=Some Other Root")]);
    assert_eq!(remove_all_ours(&mut roots).unwrap(), 1);
    assert_eq!(thumbs(&roots), vec![thumb('F')]);
}

#[test]
fn trust_list_rejects_empty_lists_and_foreign_subjects() {
    let ok = serde_json::to_vec(&trust("A")).unwrap();
    assert!(TrustList::parse(&ok).is_ok());
    let empty = serde_json::to_vec(&TrustList { schema_version: 1, certs: vec![] }).unwrap();
    assert!(TrustList::parse(&empty).is_err());
    let mut foreign = cert('C');
    foreign.subject = "CN=Microsoft Root".into();
    let foreign = serde_json::to_vec(&TrustList { schema_version: 1, certs: vec![foreign] }).unwrap();
    assert!(TrustList::parse(&foreign).is_err());
}

#[test]
fn github_answer_parses_and_drops_drafts() {
    let body = include_bytes!("fixtures/github-releases.json");
    let releases = dh_update::parse_releases(body).unwrap();
    let tags: Vec<_> = releases.iter().map(|r| r.tag.as_str()).collect();
    assert_eq!(tags, ["v0.2.0-rc.1", "v0.1.0"]);
    assert!(releases[0].asset("release.json").is_some());
}
