use std::fmt;
use std::path::Path;

use dh_ports::{FileTrust, PortResult, Thumbprint};
use dh_types::Version;

use crate::TrustList;

/// What the package must be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expected<'a> {
    pub version: &'a Version,
    pub sha256: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    DigestMismatch { found: String },
    Unsigned,
    UnknownSigner(Thumbprint),
    VersionMismatch { found: Option<Version> },
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::DigestMismatch { found } => write!(f, "sha256 {found} differs from the manifest"),
            Refusal::Unsigned => write!(f, "no valid signature"),
            Refusal::UnknownSigner(t) => write!(f, "signed by {}, which is not in the trust list", t.as_str()),
            Refusal::VersionMismatch { found } => write!(f, "file version {found:?} differs from the manifest"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Accepted,
    Refused(Refusal),
}

/// Whether the file at `path` is the expected package, signed by a certificate of `trust`.
/// A valid signature from any other publisher is refused (D41).
pub fn verdict(expected: &Expected<'_>, path: &Path, files: &dyn FileTrust, trust: &TrustList) -> PortResult<Verdict> {
    let found = files.sha256(path)?;
    if !found.eq_ignore_ascii_case(expected.sha256) {
        return Ok(Verdict::Refused(Refusal::DigestMismatch { found }));
    }
    let Some(signer) = files.signer(path)? else {
        return Ok(Verdict::Refused(Refusal::Unsigned));
    };
    if !trust.holds(&signer.thumbprint) {
        return Ok(Verdict::Refused(Refusal::UnknownSigner(signer.thumbprint)));
    }
    let version = files.product_version(path)?;
    if version.as_ref() != Some(expected.version) {
        return Ok(Verdict::Refused(Refusal::VersionMismatch { found: version }));
    }
    Ok(Verdict::Accepted)
}
