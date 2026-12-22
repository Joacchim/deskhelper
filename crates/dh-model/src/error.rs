#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Port(#[from] dh_ports::PortError),
    #[error("the model's {kind} reply was malformed twice: {reason}")]
    Malformed { kind: &'static str, reason: String },
    #[error("no usable model for role {0:?}")]
    NoModel(dh_types::Role),
}
