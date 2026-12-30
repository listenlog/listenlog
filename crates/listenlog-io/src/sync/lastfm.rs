use std::io::Cursor;
use std::sync::atomic::AtomicBool;

use lastfm_api::blocking::Client;
use lastfm_api::{LastfmError, RecentTracksRequest, RetryConfig};
use listenlog_core::parsers::{InputFormat, parse_reader};

use crate::error::IoError;
use crate::sync::{FetchedPage, SyncOptions};

/// Official Last.fm API v2 endpoint.
pub const DEFAULT_LASTFM_BASE_URL: &str = lastfm_api::DEFAULT_BASE_URL;

#[allow(clippy::too_many_arguments)]
pub(super) fn fetch_lastfm_page(
    base_url: &str,
    user: &str,
    api_key: &str,
    api_secret: Option<&str>,
    session_key: Option<&str>,
    from_ts: Option<i64>,
    to_ts: Option<i64>,
    options: SyncOptions,
    interrupted: &AtomicBool,
) -> Result<FetchedPage, IoError> {
    let mut builder = Client::builder(api_key)
        .base_url(base_url)
        .user_agent(format!("listenlog/{}", listenlog_core::VERSION))
        .retry(RetryConfig {
            max_retries: options.max_retries,
            initial_backoff_ms: options.initial_backoff_ms,
            min_request_interval_ms: options.min_request_interval_ms,
        });
    if let Some(secret) = api_secret {
        builder = builder.api_secret(secret);
    }
    if let Some(sk) = session_key {
        builder = builder.session_key(sk);
    }

    let client = builder.build().map_err(map_lastfm_err)?;
    let req = RecentTracksRequest::new(user)
        .limit(200)
        .page(1)
        .from_ts(from_ts)
        // Last.fm `to` is exclusive on some responses; add +1s for 1s overlap safety.
        .to_ts(to_ts.map(|t| t.saturating_add(1)));

    let page = client
        .get_recent_tracks(&req, Some(interrupted))
        .map_err(|err| map_lastfm_err_with_hint(err, session_key.is_none()))?;

    let origin = format!("lastfm:{user}");
    let outcome = parse_reader(
        InputFormat::LastfmJson,
        &origin,
        Cursor::new(&page.raw_json),
    )?;
    Ok(FetchedPage {
        events: outcome.events,
        skipped: outcome.skipped,
        warnings: outcome.warnings,
    })
}

pub(crate) fn map_lastfm_err(err: LastfmError) -> IoError {
    map_lastfm_err_with_hint(err, false)
}

fn map_lastfm_err_with_hint(err: LastfmError, missing_session: bool) -> IoError {
    match err {
        LastfmError::Interrupted => IoError::Interrupted,
        LastfmError::Http(msg) => IoError::Http(msg),
        LastfmError::Api { code: 17, message } if missing_session => IoError::Api(format!(
            "Last.fm error 17: {message} — profile is private; run `listenlog auth lastfm` to obtain LASTFM_SESSION_KEY"
        )),
        other => IoError::Api(other.to_string()),
    }
}
