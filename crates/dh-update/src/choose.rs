use dh_ports::FeedRelease;
use dh_types::{ReleaseManifest, Version};

/// A release above the installed version, eligible on the PC's channel, with its manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub release: FeedRelease,
    pub manifest: ReleaseManifest,
}

impl Candidate {
    pub fn version(&self) -> &Version {
        &self.manifest.version
    }
}

/// The release to install: the oldest bridge release among the candidates when there is
/// one, since no PC may skip a bridge (D30); otherwise the newest candidate.
pub fn choose(candidates: &[Candidate]) -> Option<&Candidate> {
    let oldest_bridge = candidates.iter().filter(|c| c.manifest.bridge).min_by(|a, b| a.version().cmp(b.version()));
    oldest_bridge.or_else(|| candidates.iter().max_by(|a, b| a.version().cmp(b.version())))
}
