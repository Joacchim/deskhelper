#![allow(clippy::unwrap_used, clippy::expect_used, dead_code)]

use dh_ports::fakes::{sha256_hex, FakeFeed, FakeTrust};
use dh_ports::{Cert, Thumbprint};
use dh_update::TrustList;

pub fn thumb(c: char) -> Thumbprint {
    Thumbprint::parse(&c.to_string().repeat(40)).unwrap()
}

pub fn cert(c: char) -> Cert {
    Cert { thumbprint: thumb(c), subject: format!("CN=deskhelper release {c}"), der_base64: String::new() }
}

pub fn trust(chars: &str) -> TrustList {
    TrustList { schema_version: 1, certs: chars.chars().map(cert).collect() }
}

pub fn installer_name(version: &str) -> String {
    format!("deskhelper-{version}-setup.exe")
}

/// Publishes a release whose installer is signed by `signer` and stamped `version`.
pub fn publish(feed: &mut FakeFeed, version: &str, signer: char, bridge: bool) {
    publish_with(feed, version, &FakeTrust::signed_file(&thumb(signer), version, "payload"), bridge);
}

pub fn publish_with(feed: &mut FakeFeed, version: &str, installer: &[u8], bridge: bool) {
    let name = installer_name(version);
    let manifest = serde_json::json!({
        "schema_version": 1, "version": version, "installer": name,
        "sha256": sha256_hex(installer), "bridge": bridge,
    });
    feed.publish(
        &format!("v{version}"),
        vec![("release.json", serde_json::to_vec(&manifest).unwrap()), (name.as_str(), installer.to_vec())],
    );
}
