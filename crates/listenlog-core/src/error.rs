use thiserror::Error;

/// Errors produced by pure core domain, parsing, or serialization operations.
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("unknown source kind: {0}")]
    UnknownSourceKind(String),

    #[error("unknown match reason: {0}")]
    UnknownMatchReason(String),

    #[error("unknown export format: {0}")]
    UnknownExportFormat(String),

    #[error("invalid timestamp: {0}")]
    InvalidTimestamp(String),

    #[error("parse error: {0}")]
    Parse(String),

    #[error("serialization error: {0}")]
    Serialize(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}
