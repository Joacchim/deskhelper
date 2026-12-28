use std::path::{Path, PathBuf};

/// The Updater's machine-wide folder, `%ProgramData%\deskhelper\` on Windows.
#[derive(Debug, Clone)]
pub struct UpdateDirs {
    root: PathBuf,
}

impl UpdateDirs {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    /// The one folder every account may change, so the panel can switch the channel (D43).
    /// SYSTEM only reads from it.
    pub fn shared(&self) -> PathBuf {
        self.root.join("shared")
    }
    /// Absent means `group`.
    pub fn channel(&self) -> PathBuf {
        self.shared().join("channel.json")
    }
    /// Writable by SYSTEM only (D41).
    pub fn updates(&self) -> PathBuf {
        self.root.join("updates")
    }
    pub fn ready(&self) -> PathBuf {
        self.root.join("update-ready.json")
    }
    /// Written by `apply` once it has noted the sessions running deskhelper, which exits only
    /// after it appears: an earlier exit leaves no session to reopen (D42).
    pub fn noted(&self) -> PathBuf {
        self.root.join("apply-noted")
    }
    pub fn lock(&self) -> PathBuf {
        self.root.join("update.lock")
    }
    pub fn diag(&self) -> PathBuf {
        self.root.join("diag")
    }
}
