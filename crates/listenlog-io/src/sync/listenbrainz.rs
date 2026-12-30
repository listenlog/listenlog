use std::io::Cursor;
use std::sync::atomic::AtomicBool;

use listenbrainz_api::blocking::Client;
use listenbrainz_api::{ListenBrainzError, ListensRequest, RetryConfig};
use listenlog_core::SourceKind;
use listenlog_core::parsers::{InputFormat, parse_reader};

use crate::error::IoError;
use crate::sync::{FetchedPage, SyncOptions};

/// Official ListenBrainz API base URL.
pub const DEFAULT_LISTENBRAINZ_BASE_URL: &str = listenbrainz_api::DEFAULT_BASE_URL;

pub(super) fn build_lb_client(
    base_url: &str,
    token: Option<&str>,
    options: SyncOptions,
) -> Result<Client, IoError> {
    let mut builder = Client::builder()
        .base_url(base_url)
        .user_agent(format!("listenlog/{}", listenlog_core::VERSION))
        .retry(RetryConfig {
            max_retries: options.max_retries,
            initial_backoff_ms: options.initial_backoff_ms,
        });
    if let Some(tok) = token
        && !tok.is_empty()
    {
        builder = builder.token(tok);
    }
    builder.build().map_err(map_lb_err)
}

pub(super) fn fetch_lb_page(
    client: &Client,
    source: SourceKind,
    user: &str,
    min_ts: Option<i64>,
    max_ts: Option<i64>,
    interrupted: &AtomicBool,
) -> Result<FetchedPage, IoError> {
    let req = ListensRequest::new(user)
        .count(100)
        // ListenBrainz `max_ts` is `<` and `min_ts` is `>`; +/-1s ensures 1s overlap safety.
        .max_ts(max_ts.map(|t| t.saturating_add(1)))
        .min_ts(min_ts.map(|t| t.saturating_sub(1)));

    let page = client
        .get_listens(&req, Some(interrupted))
        .map_err(map_lb_err)?;

    if page.raw_listens.is_empty() {
        return Ok(FetchedPage {
            events: Vec::new(),
            skipped: 0,
            warnings: Vec::new(),
        });
    }

    let mut jsonl = Vec::new();
    for item in &page.raw_listens {
        serde_json::to_writer(&mut jsonl, item)
            .map_err(|err| IoError::Api(format!("failed re-encoding listen: {err}")))?;
        jsonl.push(b'\n');
    }

    let input_fmt = match source {
        SourceKind::Koito => InputFormat::Koito,
        _ => InputFormat::Listenbrainz,
    };
    let origin = format!("{source}:{user}");
    let outcome = parse_reader(input_fmt, &origin, Cursor::new(&jsonl))?;
    Ok(FetchedPage {
        events: outcome.events,
        skipped: outcome.skipped,
        warnings: outcome.warnings,
    })
}

fn map_lb_err(err: ListenBrainzError) -> IoError {
    match err {
        ListenBrainzError::Interrupted => IoError::Interrupted,
        ListenBrainzError::Http(msg) => IoError::Http(msg),
        other => IoError::Api(other.to_string()),
    }
}
