#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Port(#[from] dh_ports::PortError),
    #[error(transparent)]
    Store(#[from] dh_store::Error),
    #[error("cannot access {path}: {source}")]
    Io { path: std::path::PathBuf, source: std::io::Error },
    #[error("another update run held the lock for 5 minutes")]
    Busy,
    #[error("invalid trust list: {0}")]
    TrustList(String),
}
