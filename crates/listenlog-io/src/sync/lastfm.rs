use std::io::Cursor;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use listenlog_core::parsers::{InputFormat, parse_reader};
use reqwest::StatusCode;
use reqwest::blocking::Client;
use serde_json::Value;

use crate::error::IoError;
use crate::sync::lastfm_auth::compute_lastfm_api_sig;
use crate::sync::{FetchedPage, SyncOptions, sleep_interruptible};

/// Official Last.fm API v2 endpoint.
pub const DEFAULT_LASTFM_BASE_URL: &str = "https://ws.audioscrobbler.com/2.0/";

const LASTFM_LIMIT: u32 = 200;

#[allow(clippy::too_many_arguments)]
pub(super) fn fetch_lastfm_page(
    client: &Client,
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
    let mut query: Vec<(&str, String)> = vec![
        ("method", "user.getRecentTracks".to_string()),
        ("user", user.to_string()),
        ("api_key", api_key.to_string()),
        ("limit", LASTFM_LIMIT.to_string()),
        ("page", "1".to_string()),
    ];
    if let Some(from) = from_ts {
        query.push(("from", from.to_string()));
    }
    if let Some(to) = to_ts {
        // Last.fm `to` is exclusive on some responses; add +1s for 1s overlap safety.
        query.push(("to", to.saturating_add(1).to_string()));
    }
    if let (Some(secret), Some(sk)) = (api_secret, session_key) {
        query.push(("sk", sk.to_string()));
        let sig = compute_lastfm_api_sig(&query, secret);
        query.push(("api_sig", sig));
    }
    query.push(("format", "json".to_string()));

    let mut attempt = 0u32;
    loop {
        if options.min_request_interval_ms > 0 && attempt == 0 {
            sleep_interruptible(
                Duration::from_millis(options.min_request_interval_ms),
                interrupted,
            )?;
        }

        let resp = match client.get(base_url).query(&query).send() {
            Ok(r) => r,
            Err(err) => {
                if attempt < options.max_retries {
                    backoff(attempt, options.initial_backoff_ms, interrupted)?;
                    attempt += 1;
                    continue;
                }
                return Err(IoError::Http(format!("Last.fm request failed: {err}")));
            }
        };

        let status = resp.status();
        let body = resp
            .bytes()
            .map_err(|err| IoError::Http(format!("failed reading Last.fm response: {err}")))?;

        if status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error() {
            if attempt < options.max_retries {
                backoff(attempt, options.initial_backoff_ms, interrupted)?;
                attempt += 1;
                continue;
            }
            return Err(IoError::Api(format!(
                "Last.fm HTTP {status} after {attempt} retries"
            )));
        }

        if !status.is_success() {
            if let Ok(json) = serde_json::from_slice::<Value>(&body)
                && let Some(err_code) = json.get("error").and_then(Value::as_i64)
            {
                let err_msg = json
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown Last.fm API error");
                let hint = if err_code == 17 && session_key.is_none() {
                    " — profile is private; run `listenlog auth lastfm` to obtain LASTFM_SESSION_KEY"
                } else {
                    ""
                };
                return Err(IoError::Api(format!(
                    "Last.fm HTTP {status} (error {err_code}: {err_msg}){hint}"
                )));
            }
            return Err(IoError::Api(format!("Last.fm HTTP {status}")));
        }

        let json: Value = serde_json::from_slice(&body)
            .map_err(|err| IoError::Api(format!("invalid Last.fm JSON: {err}")))?;

        // Last.fm reports transient/rate-limit errors inside HTTP 200 JSON (ADR-0005).
        if let Some(err_code) = json.get("error").and_then(Value::as_i64) {
            let err_msg = json
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("unknown Last.fm API error");
            if matches!(err_code, 8 | 16 | 29) && attempt < options.max_retries {
                backoff(attempt, options.initial_backoff_ms, interrupted)?;
                attempt += 1;
                continue;
            }
            return Err(IoError::Api(format!(
                "Last.fm API error {err_code}: {err_msg}"
            )));
        }

        let origin = format!("lastfm:{user}");
        let outcome = parse_reader(InputFormat::LastfmJson, &origin, Cursor::new(&body))?;
        return Ok(FetchedPage {
            events: outcome.events,
            skipped: outcome.skipped,
            warnings: outcome.warnings,
        });
    }
}

fn backoff(attempt: u32, initial_ms: u64, interrupted: &AtomicBool) -> Result<(), IoError> {
    let shift = attempt.min(6);
    let delay_ms = initial_ms.saturating_mul(1u64 << shift);
    sleep_interruptible(Duration::from_millis(delay_ms), interrupted)
}
