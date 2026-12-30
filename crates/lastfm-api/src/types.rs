use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::LastfmError;

/// Official Last.fm API v2 base URL.
pub const DEFAULT_BASE_URL: &str = "https://ws.audioscrobbler.com/2.0/";

/// Retry and pacing configuration for Last.fm requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryConfig {
    pub max_retries: u32,
    pub initial_backoff_ms: u64,
    pub min_request_interval_ms: u64,
}

impl Default for RetryConfig {
    fn default() -> Self {
        Self {
            max_retries: 5,
            initial_backoff_ms: 1_000,
            min_request_interval_ms: 400,
        }
    }
}

/// Query parameters for `user.getRecentTracks`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentTracksRequest {
    pub user: String,
    pub limit: u32,
    pub page: u32,
    pub from: Option<i64>,
    pub to: Option<i64>,
}

impl RecentTracksRequest {
    #[must_use]
    pub fn new(user: impl Into<String>) -> Self {
        Self {
            user: user.into(),
            limit: 200,
            page: 1,
            from: None,
            to: None,
        }
    }

    #[must_use]
    pub const fn limit(mut self, limit: u32) -> Self {
        self.limit = limit;
        self
    }

    #[must_use]
    pub const fn page(mut self, page: u32) -> Self {
        self.page = page;
        self
    }

    #[must_use]
    pub const fn from_ts(mut self, from: Option<i64>) -> Self {
        self.from = from;
        self
    }

    #[must_use]
    pub const fn to_ts(mut self, to: Option<i64>) -> Self {
        self.to = to;
        self
    }
}

/// A single track item returned by `user.getRecentTracks`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentTrack {
    pub artist: String,
    pub artist_mbid: Option<String>,
    pub album: Option<String>,
    pub album_mbid: Option<String>,
    pub name: String,
    pub mbid: Option<String>,
    pub url: Option<String>,
    pub timestamp_utc: Option<i64>,
    pub now_playing: bool,
}

/// Parsed page of `user.getRecentTracks` plus raw JSON bytes for downstream parsers if needed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentTracksPage {
    pub tracks: Vec<RecentTrack>,
    pub page: u32,
    pub total_pages: u32,
    pub total: u64,
    pub raw_json: Vec<u8>,
}

/// Summary profile returned by `user.getInfo`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserInfo {
    pub name: String,
    pub realname: Option<String>,
    pub url: Option<String>,
    pub playcount: u64,
    pub registered_utc: Option<i64>,
}

pub(crate) fn parse_recent_tracks_page(body: Vec<u8>) -> Result<RecentTracksPage, LastfmError> {
    let json: Value = serde_json::from_slice(&body)
        .map_err(|err| LastfmError::InvalidResponse(format!("invalid JSON: {err}")))?;
    let rt = json
        .get("recenttracks")
        .ok_or_else(|| LastfmError::InvalidResponse("missing recenttracks object".to_string()))?;

    let attr = rt.get("@attr");
    let page = attr.and_then(|a| parse_u32(a.get("page"))).unwrap_or(1);
    let total_pages = attr
        .and_then(|a| parse_u32(a.get("totalPages")))
        .unwrap_or(1);
    let total = attr.and_then(|a| parse_u64(a.get("total"))).unwrap_or(0);

    let items: Vec<&Value> = match rt.get("track") {
        Some(Value::Array(arr)) => arr.iter().collect(),
        Some(obj @ Value::Object(_)) => vec![obj],
        _ => Vec::new(),
    };

    let mut tracks = Vec::with_capacity(items.len());
    for item in items {
        let now_playing = item
            .get("@attr")
            .and_then(|a| a.get("nowplaying"))
            .and_then(Value::as_str)
            == Some("true");
        let Some(name) = extract_str(item.get("name")) else {
            continue;
        };
        let Some(artist) = extract_text(item.get("artist")) else {
            continue;
        };
        tracks.push(RecentTrack {
            artist,
            artist_mbid: item.get("artist").and_then(|a| extract_str(a.get("mbid"))),
            album: extract_text(item.get("album")),
            album_mbid: item.get("album").and_then(|a| extract_str(a.get("mbid"))),
            name,
            mbid: extract_str(item.get("mbid")),
            url: extract_str(item.get("url")),
            timestamp_utc: item.get("date").and_then(|d| parse_i64(d.get("uts"))),
            now_playing,
        });
    }

    Ok(RecentTracksPage {
        tracks,
        page,
        total_pages,
        total,
        raw_json: body,
    })
}

pub(crate) fn parse_user_info(body: &[u8]) -> Result<UserInfo, LastfmError> {
    let json: Value = serde_json::from_slice(body)
        .map_err(|err| LastfmError::InvalidResponse(format!("invalid JSON: {err}")))?;
    let user = json
        .get("user")
        .ok_or_else(|| LastfmError::InvalidResponse("missing user object".to_string()))?;
    let name = extract_str(user.get("name"))
        .ok_or_else(|| LastfmError::InvalidResponse("missing user.name".to_string()))?;
    Ok(UserInfo {
        name,
        realname: extract_str(user.get("realname")),
        url: extract_str(user.get("url")),
        playcount: parse_u64(user.get("playcount")).unwrap_or(0),
        registered_utc: user
            .get("registered")
            .and_then(|r| parse_i64(r.get("unixtime").or_else(|| r.get("#text")))),
    })
}

pub(crate) fn check_json_error(body: &[u8]) -> Option<LastfmError> {
    let json: Value = serde_json::from_slice(body).ok()?;
    let code = json.get("error").and_then(Value::as_i64)?;
    let message = json
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("unknown Last.fm API error")
        .to_string();
    Some(LastfmError::Api { code, message })
}

fn extract_str(val: Option<&Value>) -> Option<String> {
    val.and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

fn extract_text(val: Option<&Value>) -> Option<String> {
    let v = val?;
    if let Some(s) = v.as_str() {
        let t = s.trim();
        return (!t.is_empty()).then(|| t.to_string());
    }
    extract_str(v.get("#text").or_else(|| v.get("name")))
}

fn parse_u32(val: Option<&Value>) -> Option<u32> {
    let v = val?;
    v.as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .or_else(|| v.as_str()?.trim().parse().ok())
}

fn parse_u64(val: Option<&Value>) -> Option<u64> {
    let v = val?;
    v.as_u64().or_else(|| v.as_str()?.trim().parse().ok())
}

fn parse_i64(val: Option<&Value>) -> Option<i64> {
    let v = val?;
    v.as_i64().or_else(|| v.as_str()?.trim().parse().ok())
}
