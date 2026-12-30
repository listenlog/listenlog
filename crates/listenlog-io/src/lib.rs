#![forbid(unsafe_code)]

//! Multi-ZIP discovery, source auto-detection, atomic archive writers, and remote API sync for ListenLog.

pub mod detect;
pub mod discover;
pub mod error;
pub mod export;
pub mod sync;

pub use detect::SourceHint;
pub use discover::{ParsedFileBatch, discover_input_files, parse_input_path};
pub use error::IoError;
pub use export::write_export_file;
pub use sync::{
    DEFAULT_LASTFM_BASE_URL, DEFAULT_LISTENBRAINZ_BASE_URL, LastfmSession, SyncCursor, SyncOptions,
    SyncRunReport, SyncService, exchange_lastfm_session, lastfm_authorize_url,
    request_lastfm_auth_token, run_sync,
};

#[cfg(test)]
mod tests;
