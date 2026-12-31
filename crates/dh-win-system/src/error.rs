use std::path::PathBuf;

/// Failures of the setup hooks, which run once at install and uninstall.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{what}: {source}")]
    Windows { what: &'static str, source: windows::core::Error },
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
    #[error("{0} failed")]
    Call(&'static str),
}

impl Error {
    pub(crate) fn win(what: &'static str) -> impl FnOnce(windows::core::Error) -> Self {
        move |source| Self::Windows { what, source }
    }
}

/// A Windows failure as a port error.
pub(crate) fn port(port: &'static str, what: &str, e: windows::core::Error) -> dh_ports::PortError {
    dh_ports::PortError::new(port, false, format!("{what}: {e}"))
}
