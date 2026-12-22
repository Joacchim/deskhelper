/// A failure of an outside capability.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{port}: {message}")]
pub struct PortError {
    /// The port that failed, e.g. `UpdateFeed`.
    pub port: &'static str,
    /// Whether trying again later may succeed.
    pub retry: bool,
    pub message: String,
}

impl PortError {
    pub fn new(port: &'static str, retry: bool, message: impl Into<String>) -> Self {
        Self { port, retry, message: message.into() }
    }
}
