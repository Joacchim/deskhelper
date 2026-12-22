use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot access {path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
    #[error("{path} is not valid: {source}")]
    Json { path: PathBuf, source: serde_json::Error },
    #[error("{path} breaks a rule: {source}")]
    Invalid { path: PathBuf, source: dh_types::Error },
    #[error(transparent)]
    Port(#[from] dh_ports::PortError),
    #[error("{path} cannot be imported: {reason}")]
    Refused { path: PathBuf, reason: String },
    #[error("provider {0} cannot be removed: {1}")]
    Provider(String, &'static str),
}
