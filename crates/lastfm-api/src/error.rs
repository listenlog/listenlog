use thiserror::Error;

/// Errors returned by `lastfm-api`.
#[derive(Debug, Error)]
pub enum LastfmError {
    #[error("HTTP transport error: {0}")]
    Http(String),

    #[error("Last.fm API error {code}: {message}")]
    Api { code: i64, message: String },

    #[error("Last.fm HTTP {status}: {message}")]
    HttpStatus { status: u16, message: String },

    #[error("invalid response from Last.fm: {0}")]
    InvalidResponse(String),

    #[error("operation interrupted")]
    Interrupted,
}

impl LastfmError {
    /// Returns `true` for Last.fm transient/rate-limit error codes (`8`, `16`, `29`).
    #[must_use]
    pub const fn is_retryable_code(code: i64) -> bool {
        matches!(code, 8 | 16 | 29)
    }
}
