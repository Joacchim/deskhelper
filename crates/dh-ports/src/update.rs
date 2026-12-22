use std::path::Path;

use crate::PortResult;

/// A downloadable file of a release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: String,
}

/// One published release of the feed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedRelease {
    pub tag: String,
    pub assets: Vec<Asset>,
}

impl FeedRelease {
    pub fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == name)
    }
}

/// The update feed (D28).
pub trait UpdateFeed {
    /// Published releases, drafts excluded, in any order.
    fn releases(&self) -> PortResult<Vec<FeedRelease>>;
    /// A small asset's bytes, e.g. `release.json`.
    fn fetch(&self, asset: &Asset) -> PortResult<Vec<u8>>;
    /// Downloads an asset to `dest`, replacing it.
    fn download(&self, asset: &Asset, dest: &Path) -> PortResult<()>;
}
