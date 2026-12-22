#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("unsupported schema_version {found}, this program knows {known}")]
    SchemaVersion { found: u32, known: u32 },
    #[error("invalid field `{field}`: {reason}")]
    Invalid { field: &'static str, reason: String },
    #[error("malformed JSON: {0}")]
    Json(#[from] serde_json::Error),
}
