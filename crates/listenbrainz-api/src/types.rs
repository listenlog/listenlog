use std::time::Duration;

use reqwest::header::HeaderMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::ListenBrainzError;

/// Official ListenBrainz API base URL.
pub const DEFAULT_BASE_URL: &str = "https://api.listenbrainz.org";

/// Retry configuration for transient failures and rate limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryConfig {
    pub max_retries: u32,
    pub initial_backoff_ms: u64,
}

impl Default for RetryConfig {
    fn default() -> Self {
        Self {
            max_retries: 5,
            initial_backoff_ms: 1_000,
        }
    }
}

/// Query parameters for `GET /1/user/{user}/listens`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListensRequest {
    pub user: String,
    pub count: u32,
    pub min_ts: Option<i64>,
    pub max_ts: Option<i64>,
}

impl ListensRequest {
    #[must_use]
    pub fn new(user: impl Into<String>) -> Self {
        Self {
            user: user.into(),
            count: 100,
            min_ts: None,
            max_ts: None,
        }
    }

    #[must_use]
    pub const fn count(mut self, count: u32) -> Self {
        self.count = count;
        self
    }

    #[must_use]
    pub const fn min_ts(mut self, min_ts: Option<i64>) -> Self {
        self.min_ts = min_ts;
        self
    }

    #[must_use]
    pub const fn max_ts(mut self, max_ts: Option<i64>) -> Self {
        self.max_ts = max_ts;
        self
    }
}

/// A single listen record from ListenBrainz / Koito.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Listen {
    pub listened_at: Option<i64>,
    pub track_metadata: TrackMetadata,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackMetadata {
    pub artist_name: String,
    pub track_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release_name: Option<String>,
    pub additional_info: AdditionalInfo,
    #[serde(skip_serializing)]
    pub mbid_mapping: MbidMapping,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AdditionalInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recording_mbid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release_mbid: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub artist_mbids: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spotify_id: Option<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct MbidMapping {
    pub recording_mbid: Option<String>,
    pub release_mbid: Option<String>,
    pub artist_mbids: Vec<String>,
}

/// Parsed page from `GET /1/user/{user}/listens`, preserving raw listen JSON objects if needed.
#[derive(Debug, Clone)]
pub struct ListensPage {
    pub listens: Vec<Listen>,
    pub raw_listens: Vec<Value>,
}

/// Response from `GET /1/validate-token`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ValidateTokenResponse {
    pub code: u16,
    pub message: String,
    pub valid: bool,
    pub user_name: Option<String>,
}

/// Submission type for `POST /1/submit-listens`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListenType {
    Single,
    PlayingNow,
    Import,
}

/// Individual listen entry for `POST /1/submit-listens`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SubmitListen {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub listened_at: Option<i64>,
    pub track_metadata: TrackMetadata,
}

/// Request body for `POST /1/submit-listens`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SubmitListensRequest {
    pub listen_type: ListenType,
    pub payload: Vec<SubmitListen>,
}

pub(crate) fn parse_listens_page(body: &[u8]) -> Result<ListensPage, ListenBrainzError> {
    let json: Value = serde_json::from_slice(body)
        .map_err(|err| ListenBrainzError::InvalidResponse(format!("invalid JSON: {err}")))?;
    let arr = json
        .get("payload")
        .and_then(|p| p.get("listens"))
        .and_then(Value::as_array)
        .ok_or_else(|| {
            ListenBrainzError::InvalidResponse("missing payload.listens array".to_string())
        })?;

    let mut listens = Vec::with_capacity(arr.len());
    for item in arr {
        if let Ok(parsed) = serde_json::from_value::<Listen>(item.clone()) {
            listens.push(parsed);
        }
    }

    Ok(ListensPage {
        listens,
        raw_listens: arr.clone(),
    })
}

pub(crate) fn proactive_rate_limit_delay(headers: &HeaderMap) -> Option<Duration> {
    let remaining = header_u64(headers, "x-ratelimit-remaining")?;
    if remaining == 0 {
        let reset_secs = header_u64(headers, "x-ratelimit-reset-in").unwrap_or(1);
        return Some(Duration::from_secs(reset_secs));
    }
    None
}

pub(crate) fn retry_delay_from_headers(
    headers: &HeaderMap,
    attempt: u32,
    initial_ms: u64,
) -> Duration {
    if let Some(secs) =
        header_u64(headers, "retry-after").or_else(|| header_u64(headers, "x-ratelimit-reset-in"))
    {
        return Duration::from_secs(secs);
    }
    Duration::from_millis(initial_ms.saturating_mul(1u64 << attempt.min(6)))
}

fn header_u64(headers: &HeaderMap, name: &str) -> Option<u64> {
    headers.get(name)?.to_str().ok()?.trim().parse::<u64>().ok()
}
