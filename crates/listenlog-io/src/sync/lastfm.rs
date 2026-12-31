use std::io::Cursor;

use lastfm_api::{Client, LastfmError, RecentTracksRequest, RetryConfig};
use listenlog_core::parsers::{InputFormat, parse_reader};

use crate::error::IoError;
use crate::sync::{FetchedPage, SyncOptions};

/// Official Last.fm API v2 endpoint.
pub const DEFAULT_LASTFM_BASE_URL: &str = lastfm_api::DEFAULT_BASE_URL;

pub(super) fn build_lastfm_client(
    base_url: &str,
    api_key: &str,
    api_secret: Option<&str>,
    session_key: Option<&str>,
    options: SyncOptions,
) -> Result<Client, IoError> {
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
    builder.build().map_err(map_lastfm_err)
}

pub(super) async fn fetch_lastfm_page(
    client: &Client,
    user: &str,
    missing_session: bool,
    from_ts: Option<i64>,
    to_ts: Option<i64>,
) -> Result<FetchedPage, IoError> {
    let req = RecentTracksRequest::new(user)
        .limit(200)
        .page(1)
        .from_ts(from_ts)
        // Last.fm `to` is exclusive on some responses; add +1s for 1s overlap safety.
        .to_ts(to_ts.map(|t| t.saturating_add(1)));

    let page = client
        .get_recent_tracks(&req)
        .await
        .map_err(|err| map_lastfm_err_with_hint(err, missing_session))?;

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
        total_events: (page.total > 0).then_some(page.total),
        total_pages: (page.total_pages > 0).then_some(page.total_pages),
    })
}

pub(crate) fn map_lastfm_err(err: LastfmError) -> IoError {
    map_lastfm_err_with_hint(err, false)
}

fn map_lastfm_err_with_hint(err: LastfmError, _missing_session: bool) -> IoError {
    match err {
        LastfmError::Interrupted => IoError::Interrupted,
        LastfmError::Http(msg) => IoError::Http(msg),
        LastfmError::Api { code: 17, message } => IoError::Api(format!(
            "Last.fm error 17: {message} — private profiles require API Key, API Secret (LASTFM_API_SECRET), and Session Key (LASTFM_SESSION_KEY). Add them in Configure or run `listenlog auth lastfm`."
        )),
        other => IoError::Api(other.to_string()),
    }
}
