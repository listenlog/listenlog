use std::io::Cursor;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use listenlog_core::SourceKind;
use listenlog_core::parsers::{InputFormat, parse_reader};
use reqwest::StatusCode;
use reqwest::blocking::Client;
use reqwest::header::HeaderMap;
use serde_json::Value;

use crate::error::IoError;
use crate::sync::{FetchedPage, SyncOptions, sleep_interruptible};

/// Official ListenBrainz API base URL.
pub const DEFAULT_LISTENBRAINZ_BASE_URL: &str = "https://api.listenbrainz.org";

const LB_PAGE_COUNT: u32 = 100;

#[allow(clippy::too_many_arguments)]
pub(super) fn fetch_lb_page(
    client: &Client,
    source: SourceKind,
    base_url: &str,
    user: &str,
    token: Option<&str>,
    min_ts: Option<i64>,
    max_ts: Option<i64>,
    options: SyncOptions,
    interrupted: &AtomicBool,
) -> Result<FetchedPage, IoError> {
    let trimmed_base = base_url.trim_end_matches('/');
    let url = format!("{trimmed_base}/1/user/{user}/listens");

    let mut query: Vec<(&str, String)> = vec![("count", LB_PAGE_COUNT.to_string())];
    if let Some(mx) = max_ts {
        // ListenBrainz `max_ts` is strictly `< max_ts`; add +1s for 1s overlap safety.
        query.push(("max_ts", mx.saturating_add(1).to_string()));
    }
    if let Some(mn) = min_ts {
        // ListenBrainz `min_ts` is strictly `> min_ts`; subtract 1s for 1s overlap safety.
        query.push(("min_ts", mn.saturating_sub(1).to_string()));
    }

    let mut attempt = 0u32;
    loop {
        let mut req = client.get(&url).query(&query);
        if let Some(tok) = token
            && !tok.is_empty()
        {
            req = req.header("Authorization", format!("Token {tok}"));
        }

        let resp = match req.send() {
            Ok(r) => r,
            Err(err) => {
                if attempt < options.max_retries {
                    backoff(attempt, options.initial_backoff_ms, interrupted)?;
                    attempt += 1;
                    continue;
                }
                return Err(IoError::Http(format!("{source} request failed: {err}")));
            }
        };

        let status = resp.status();
        let headers = resp.headers().clone();
        let body = resp
            .bytes()
            .map_err(|err| IoError::Http(format!("failed reading {source} response: {err}")))?;

        if status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error() {
            if attempt < options.max_retries {
                let wait = retry_delay_from_headers(&headers, attempt, options.initial_backoff_ms);
                sleep_interruptible(wait, interrupted)?;
                attempt += 1;
                continue;
            }
            return Err(IoError::Api(format!(
                "{source} HTTP {status} after {attempt} retries"
            )));
        }

        if !status.is_success() {
            return Err(IoError::Api(format!("{source} HTTP {status}")));
        }

        // Honor X-RateLimit-Remaining / X-RateLimit-Reset-In proactively after successful response.
        if let Some(wait) = proactive_rate_limit_delay(&headers) {
            sleep_interruptible(wait, interrupted)?;
        }

        let json: Value = serde_json::from_slice(&body)
            .map_err(|err| IoError::Api(format!("invalid {source} JSON: {err}")))?;

        let listens_arr = json
            .get("payload")
            .and_then(|p| p.get("listens"))
            .and_then(Value::as_array)
            .ok_or_else(|| {
                IoError::Api(format!("{source} response missing payload.listens array"))
            })?;

        if listens_arr.is_empty() {
            return Ok(FetchedPage {
                events: Vec::new(),
                skipped: 0,
                warnings: Vec::new(),
            });
        }

        // Convert payload.listens[] into JSONL lines and delegate to listenlog-core parser.
        let mut jsonl = Vec::with_capacity(body.len());
        for item in listens_arr {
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
        return Ok(FetchedPage {
            events: outcome.events,
            skipped: outcome.skipped,
            warnings: outcome.warnings,
        });
    }
}

fn proactive_rate_limit_delay(headers: &HeaderMap) -> Option<Duration> {
    let remaining = header_u64(headers, "x-ratelimit-remaining")?;
    if remaining == 0 {
        let reset_secs = header_u64(headers, "x-ratelimit-reset-in").unwrap_or(1);
        return Some(Duration::from_secs(reset_secs));
    }
    None
}

fn retry_delay_from_headers(headers: &HeaderMap, attempt: u32, initial_ms: u64) -> Duration {
    if let Some(secs) =
        header_u64(headers, "retry-after").or_else(|| header_u64(headers, "x-ratelimit-reset-in"))
    {
        return Duration::from_secs(secs);
    }
    let shift = attempt.min(6);
    Duration::from_millis(initial_ms.saturating_mul(1u64 << shift))
}

fn header_u64(headers: &HeaderMap, name: &str) -> Option<u64> {
    headers.get(name)?.to_str().ok()?.trim().parse::<u64>().ok()
}

fn backoff(attempt: u32, initial_ms: u64, interrupted: &AtomicBool) -> Result<(), IoError> {
    let shift = attempt.min(6);
    let delay_ms = initial_ms.saturating_mul(1u64 << shift);
    sleep_interruptible(Duration::from_millis(delay_ms), interrupted)
}
