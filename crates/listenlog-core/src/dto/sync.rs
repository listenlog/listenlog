use serde::{Deserialize, Serialize};

use crate::model::SourceKind;

/// Per-connection remote sync status card returned by `GET /api/v1/sync/status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct SyncStatusEntry {
    pub id: String,
    pub source: SourceKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    pub configured: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub forward_cursor_ts_utc: Option<i64>,
    pub backfill_complete: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub updated_at_utc: Option<i64>,
}

/// Write-only request body for `PUT /api/v1/sync/credentials`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct SyncCredentialsUpdate {
    #[serde(default)]
    pub connection_id: Option<String>,
    pub source: SourceKind,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub account: Option<String>,
    #[serde(default)]
    pub base_url: Option<String>,
    #[serde(default)]
    pub api_key: Option<String>,
    #[serde(default)]
    pub api_secret: Option<String>,
    #[serde(default)]
    pub session_key: Option<String>,
    #[serde(default)]
    pub token: Option<String>,
}

/// Optional request body for `POST /api/v1/sync/:source` (never accepts `base_url`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct SyncTriggerRequest {
    #[serde(default)]
    pub connection_id: Option<String>,
    #[serde(default)]
    pub account: Option<String>,
    #[serde(default)]
    pub full: Option<bool>,
    #[serde(default)]
    pub no_dedupe: Option<bool>,
}

/// Request body for `POST /api/v1/sync/lastfm/auth/start`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct LastfmAuthStartRequest {
    #[serde(default)]
    pub connection_id: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub api_key: Option<String>,
    #[serde(default)]
    pub api_secret: Option<String>,
}

/// Response body for `POST /api/v1/sync/lastfm/auth/start`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct LastfmAuthStartResponse {
    pub connection_id: String,
    pub token: String,
    pub authorize_url: String,
}

/// Request body for `POST /api/v1/sync/lastfm/auth/finish`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct LastfmAuthFinishRequest {
    #[serde(default)]
    pub connection_id: Option<String>,
    pub token: String,
}

/// Response body for `POST /api/v1/sync/lastfm/auth/finish` (session key is stored server-side only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct LastfmAuthFinishResponse {
    pub connection_id: String,
    pub username: String,
}
