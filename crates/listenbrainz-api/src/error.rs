use thiserror::Error;

/// Errors returned by `listenbrainz-api`.
#[derive(Debug, Error)]
pub enum ListenBrainzError {
    #[error("HTTP transport error: {0}")]
    Http(String),

    #[error("ListenBrainz HTTP {status}: {message}")]
    Api { status: u16, message: String },

    #[error("invalid response from ListenBrainz: {0}")]
    InvalidResponse(String),

    #[error("serialization error: {0}")]
    Serialize(String),

    #[error("operation interrupted")]
    Interrupted,
}
