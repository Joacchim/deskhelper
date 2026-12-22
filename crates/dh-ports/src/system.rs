use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::PortResult;

/// A certificate's SHA-1 thumbprint, 40 uppercase hex digits, as Windows shows it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Thumbprint(String);

impl Thumbprint {
    pub fn parse(text: &str) -> Option<Self> {
        let upper = text.trim().to_ascii_uppercase();
        let ok = upper.len() == 40 && upper.bytes().all(|b| b.is_ascii_hexdigit());
        ok.then_some(Self(upper))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Thumbprint {
    type Error = String;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value).ok_or_else(|| format!("not a thumbprint: {value}"))
    }
}

impl From<Thumbprint> for String {
    fn from(value: Thumbprint) -> Self {
        value.0
    }
}

/// The certificate that signed a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signer {
    pub thumbprint: Thumbprint,
    pub subject: String,
}

/// A certificate to place in the machine's Trusted Root store.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cert {
    pub thumbprint: Thumbprint,
    pub subject: String,
    /// DER bytes, base64 in `trust.json`.
    pub der_base64: String,
}

/// A certificate already in the Trusted Root store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RootCert {
    pub thumbprint: Thumbprint,
    pub subject: String,
}

/// Signature and content checks on a file.
pub trait FileTrust {
    /// The certificate of a valid signature chaining to a trusted root, or `None` when the
    /// file is unsigned or its signature is invalid.
    fn signer(&self, path: &Path) -> PortResult<Option<Signer>>;
    /// Lowercase hex SHA-256 of the file.
    fn sha256(&self, path: &Path) -> PortResult<String>;
    /// The product version stamped in the file, when it has one.
    fn product_version(&self, path: &Path) -> PortResult<Option<dh_types::Version>>;
}

/// The machine's Trusted Root certificate store.
pub trait TrustStore {
    fn add_root(&mut self, cert: &Cert) -> PortResult<()>;
    fn remove_root(&mut self, thumbprint: &Thumbprint) -> PortResult<()>;
    fn roots(&self) -> PortResult<Vec<RootCert>>;
}

/// A Windows sign-in session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SessionId(pub u32);

/// Starting and watching deskhelper itself, as the Updater needs to.
pub trait ProgramControl {
    /// Every session where a deskhelper process is running.
    fn running_sessions(&self) -> PortResult<Vec<SessionId>>;
    /// Runs the installer silently and returns its exit code.
    fn run_installer(&mut self, path: &Path) -> PortResult<i32>;
    /// Starts deskhelper as the person signed in to `session`.
    fn open_in(&mut self, session: SessionId) -> PortResult<()>;
}
