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
    pub fn channel(&self) -> PathBuf {
        self.root.join("channel.json")
    }
    /// Writable by SYSTEM only (D41).
    pub fn updates(&self) -> PathBuf {
        self.root.join("updates")
    }
    pub fn ready(&self) -> PathBuf {
        self.root.join("update-ready.json")
    }
    pub fn lock(&self) -> PathBuf {
        self.root.join("update.lock")
    }
    pub fn diag(&self) -> PathBuf {
        self.root.join("diag")
    }
}
