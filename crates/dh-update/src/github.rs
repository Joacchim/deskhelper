use std::io::Read;
use std::path::Path;
use std::time::Duration;

use serde::Deserialize;

use dh_ports::{Asset, FeedRelease, PortError, PortResult, UpdateFeed};

const MAX_SMALL: u64 = 1 << 20;
const MAX_INSTALLER: u64 = 512 << 20;
const PORT: &str = "UpdateFeed";

#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<ApiAsset>,
}

#[derive(Deserialize)]
struct ApiAsset {
    name: String,
    browser_download_url: String,
}

/// Parses the GitHub "list releases" answer, dropping drafts.
pub fn parse_releases(body: &[u8]) -> PortResult<Vec<FeedRelease>> {
    let releases: Vec<ApiRelease> =
        serde_json::from_slice(body).map_err(|e| PortError::new(PORT, false, format!("feed answer: {e}")))?;
    Ok(releases
        .into_iter()
        .filter(|r| !r.draft)
        .map(|r| FeedRelease {
            tag: r.tag_name,
            assets: r.assets.into_iter().map(|a| Asset { name: a.name, url: a.browser_download_url }).collect(),
        })
        .collect())
}

/// The update feed on the GitHub Releases API (D28).
pub struct GithubFeed {
    agent: ureq::Agent,
    releases_url: String,
}

impl GithubFeed {
    /// `api` is `https://api.github.com` in release builds; `repo` is `owner/name`.
    pub fn new(api: &str, repo: &str) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(30))
            .timeout_read(Duration::from_secs(120))
            .user_agent("deskhelper-updater")
            .build();
        Self { agent, releases_url: format!("{}/repos/{repo}/releases?per_page=100", api.trim_end_matches('/')) }
    }

    fn get(&self, url: &str) -> PortResult<ureq::Response> {
        self.agent.get(url).set("Accept", "application/vnd.github+json").call().map_err(|e| {
            let retry = !matches!(&e, ureq::Error::Status(code, _) if (400..500).contains(code) && *code != 429);
            PortError::new(PORT, retry, e.to_string())
        })
    }

    fn read_limited(&self, url: &str, limit: u64, sink: &mut dyn std::io::Write) -> PortResult<()> {
        let mut reader = self.get(url)?.into_reader().take(limit + 1);
        let copied = std::io::copy(&mut reader, sink).map_err(|e| PortError::new(PORT, true, e.to_string()))?;
        if copied > limit {
            return Err(PortError::new(PORT, false, format!("{url} exceeds {limit} bytes")));
        }
        Ok(())
    }
}

impl UpdateFeed for GithubFeed {
    fn releases(&self) -> PortResult<Vec<FeedRelease>> {
        let mut body = Vec::new();
        self.read_limited(&self.releases_url, 8 * MAX_SMALL, &mut body)?;
        parse_releases(&body)
    }

    fn fetch(&self, asset: &Asset) -> PortResult<Vec<u8>> {
        let mut body = Vec::new();
        self.read_limited(&asset.url, MAX_SMALL, &mut body)?;
        Ok(body)
    }

    fn download(&self, asset: &Asset, dest: &Path) -> PortResult<()> {
        let tmp = dest.with_extension("part");
        let result = (|| {
            let mut file = std::fs::File::create(&tmp).map_err(|e| PortError::new(PORT, true, e.to_string()))?;
            self.read_limited(&asset.url, MAX_INSTALLER, &mut file)?;
            file.sync_all().map_err(|e| PortError::new(PORT, true, e.to_string()))?;
            std::fs::rename(&tmp, dest).map_err(|e| PortError::new(PORT, true, e.to_string()))
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        result
    }
}
