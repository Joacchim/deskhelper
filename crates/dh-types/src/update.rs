use serde::{Deserialize, Serialize};

use crate::{Error, Version, Versioned};

/// The update channel of a PC (D28, D43).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    Pilot,
    Group,
}

impl Channel {
    /// Whether a PC on this channel may install `version`.
    pub fn accepts(self, version: &Version) -> bool {
        match self {
            Channel::Pilot => true,
            Channel::Group => version.pre.is_empty(),
        }
    }
}

/// `%ProgramData%\deskhelper\channel.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChannelFile {
    pub schema_version: u32,
    pub channel: Channel,
}

impl Versioned for ChannelFile {
    const SCHEMA_VERSION: u32 = 1;
}

impl ChannelFile {
    pub fn new(channel: Channel) -> Self {
        Self { schema_version: Self::SCHEMA_VERSION, channel }
    }
}

/// `%ProgramData%\deskhelper\update-ready.json`: the version waiting to be installed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateReady {
    pub schema_version: u32,
    pub version: Version,
    /// File name of the checked installer inside the `updates` folder.
    pub installer: String,
    /// The installer's digest, checked again before it runs.
    pub sha256: String,
}

impl Versioned for UpdateReady {
    const SCHEMA_VERSION: u32 = 1;
}

/// The `release.json` asset of every release in the feed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReleaseManifest {
    pub schema_version: u32,
    pub version: Version,
    pub installer: String,
    pub sha256: String,
    pub bridge: bool,
}

impl Versioned for ReleaseManifest {
    const SCHEMA_VERSION: u32 = 1;
}

impl ReleaseManifest {
    /// Parses and validates a manifest read from the feed.
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let manifest: Self = serde_json::from_slice(bytes)?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn validate(&self) -> Result<(), Error> {
        if self.schema_version != Self::SCHEMA_VERSION {
            return Err(Error::SchemaVersion { found: self.schema_version, known: Self::SCHEMA_VERSION });
        }
        let digest_ok =
            self.sha256.len() == 64 && self.sha256.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if !digest_ok {
            return Err(Error::Invalid { field: "sha256", reason: "expected 64 lowercase hex digits".into() });
        }
        let name_ok = !self.installer.is_empty()
            && !self.installer.contains(['/', '\\'])
            && self.installer != ".."
            && self.installer.ends_with(".exe");
        if !name_ok {
            return Err(Error::Invalid { field: "installer", reason: "expected a plain .exe file name".into() });
        }
        Ok(())
    }
}

/// Parses a release tag `vX.Y.Z` or `vX.Y.Z-rc.N`. Any other tag is not a deskhelper release.
pub fn parse_tag(tag: &str) -> Option<Version> {
    let version = Version::parse(tag.strip_prefix('v')?).ok()?;
    if !version.build.is_empty() {
        return None;
    }
    let pre = version.pre.as_str();
    let pre_ok = pre.is_empty()
        || pre.strip_prefix("rc.").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    pre_ok.then_some(version)
}
