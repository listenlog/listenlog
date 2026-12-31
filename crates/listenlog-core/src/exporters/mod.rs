mod formats;
mod spotify;
mod streaming;

use chrono::{DateTime, NaiveDate, SecondsFormat};

use crate::dto::{CanonicalListen, ExportConfig};
use crate::error::CoreError;

pub use formats::{
    write_csv, write_json, write_lastfm_raw_csv_chunk, write_lastfm_raw_csv_header,
    write_listenbrainz_jsonl,
};
pub use spotify::{
    SPOTIFY_CHUNK_SIZE, SpotifyExtendedExportRow, build_spotify_extended_rows,
    write_spotify_extended_chunk,
};
pub use streaming::{
    CSV_HEADERS, JsonArrayStreamWriter, write_csv_chunk, write_csv_header,
    write_listenbrainz_jsonl_chunk,
};

/// Evaluates export filters including `COALESCE(ms_played, default_ms) >= min_ms` (ADR-0006).
#[must_use]
pub fn filter_listens<'a>(
    listens: &'a [CanonicalListen],
    config: &ExportConfig,
) -> Vec<&'a CanonicalListen> {
    listens
        .iter()
        .filter(|listen| {
            if let Some(from) = config.from_utc
                && listen.started_at_utc < from
            {
                return false;
            }
            if let Some(to) = config.to_utc
                && listen.started_at_utc > to
            {
                return false;
            }
            if config.exclude_skipped && listen.skipped == Some(true) {
                return false;
            }
            let effective_ms = listen.ms_played.or(config.default_ms).unwrap_or(0);
            effective_ms >= config.min_ms
        })
        .collect()
}

/// Formats a UTC Unix timestamp (seconds) as `YYYY-MM-DDTHH:MM:SSZ`.
#[must_use]
pub fn format_utc_iso(ts_utc: i64) -> String {
    DateTime::from_timestamp(ts_utc, 0)
        .map(|dt| dt.to_rfc3339_opts(SecondsFormat::Secs, true))
        .unwrap_or_else(|| "1970-01-01T00:00:00Z".to_string())
}

/// Parses a CLI/API date bound (`YYYY-MM-DD` or RFC 3339).
///
/// When `YYYY-MM-DD` is provided:
/// - `end_of_day = false` expands to `00:00:00Z` inclusive
/// - `end_of_day = true` expands to `23:59:59Z` inclusive
pub fn parse_date_bound(raw: &str, end_of_day: bool) -> Result<i64, CoreError> {
    if let Ok(dt) = DateTime::parse_from_rfc3339(raw) {
        return Ok(dt.timestamp());
    }
    if let Ok(date) = NaiveDate::parse_from_str(raw, "%Y-%m-%d") {
        let time_opt = if end_of_day {
            date.and_hms_opt(23, 59, 59)
        } else {
            date.and_hms_opt(0, 0, 0)
        };
        if let Some(dt) = time_opt {
            return Ok(dt.and_utc().timestamp());
        }
    }
    Err(CoreError::InvalidTimestamp(format!(
        "expected YYYY-MM-DD or RFC3339 timestamp, got '{raw}'"
    )))
}

#[cfg(test)]
mod tests;
