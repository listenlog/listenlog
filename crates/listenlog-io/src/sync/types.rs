use listenlog_core::SourceKind;

use super::listenbrainz::DEFAULT_LISTENBRAINZ_BASE_URL;

/// Persisted timestamp-bounded cursor state matching `sync_state` (ADR-0005).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SyncCursor {
    pub forward_cursor_ts_utc: Option<i64>,
    pub backfill_to_ts_utc: Option<i64>,
    pub backfill_complete: bool,
}

/// Target remote scrobble service and credentials.
#[derive(Debug, Clone)]
pub enum SyncService {
    Lastfm {
        user: String,
        api_key: String,
        api_secret: Option<String>,
        session_key: Option<String>,
        base_url: String,
    },
    Listenbrainz {
        user: String,
        token: Option<String>,
        base_url: String,
    },
    Koito {
        user: String,
        token: Option<String>,
        base_url: String,
    },
}

impl SyncService {
    #[must_use]
    pub const fn source_kind(&self) -> SourceKind {
        match self {
            Self::Lastfm { .. } => SourceKind::Lastfm,
            Self::Listenbrainz { .. } => SourceKind::Listenbrainz,
            Self::Koito { .. } => SourceKind::Koito,
        }
    }

    /// Canonical `sync_state.account` identifier (`username` or `username@host` for custom URLs).
    #[must_use]
    pub fn account_key(&self) -> String {
        match self {
            Self::Lastfm { user, .. } => user.clone(),
            Self::Listenbrainz { user, base_url, .. } => {
                if base_url == DEFAULT_LISTENBRAINZ_BASE_URL {
                    user.clone()
                } else {
                    format!("{user}@{}", extract_host(base_url))
                }
            }
            Self::Koito { user, base_url, .. } => {
                format!("{user}@{}", extract_host(base_url))
            }
        }
    }
}

/// Tunable parameters for remote sync execution.
#[derive(Debug, Clone, Copy)]
pub struct SyncOptions {
    pub from_utc: Option<i64>,
    pub full: bool,
    pub max_retries: u32,
    pub initial_backoff_ms: u64,
    pub min_request_interval_ms: u64,
}

impl Default for SyncOptions {
    fn default() -> Self {
        Self {
            from_utc: None,
            full: false,
            max_retries: 5,
            initial_backoff_ms: 1_000,
            min_request_interval_ms: 400,
        }
    }
}

/// Summary metrics returned by `run_sync`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncRunReport {
    pub source: SourceKind,
    pub account: String,
    pub pages_fetched: u64,
    pub events_fetched: u64,
    pub events_inserted: u64,
    pub events_skipped: u64,
    pub warning_count: u64,
    pub cursor: SyncCursor,
}

fn extract_host(url: &str) -> String {
    let without_scheme = url.split_once("://").map_or(url, |(_, rest)| rest);
    without_scheme
        .split('/')
        .next()
        .unwrap_or(without_scheme)
        .to_string()
}
