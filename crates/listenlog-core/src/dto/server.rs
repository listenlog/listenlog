use serde::{Deserialize, Serialize};

use crate::dedupe::OverrideAction;
use crate::dto::CanonicalListen;
use crate::model::{ExportFormat, SourceKind};

/// Unified JSON error envelope for all `/api/v1/*` error responses.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct ApiError {
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(type = "unknown"))]
    pub details: Option<serde_json::Value>,
}

/// Request body for `POST /api/v1/auth/session`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct AuthSessionRequest {
    pub token: String,
}

/// Response payload for `GET /api/v1/health`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct HealthResponse {
    pub status: String,
    pub user_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub raw_count: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub listen_count: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scrobble_api_enabled: Option<bool>,
}

/// Monthly UTC (`YYYY-MM`) per-source coverage bucket for `LibraryStats`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct MonthlySourceBucket {
    pub month: String,
    pub source: SourceKind,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub count: u64,
}

/// Single row in a keyset-paginated `GET /api/v1/listens` response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct ListenListItem {
    pub listen: CanonicalListen,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album_image_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist_image_hash: Option<String>,
}

/// Keyset-paginated response envelope for `GET /api/v1/listens`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct ListensPage {
    pub items: Vec<ListenListItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

/// Per-source remote sync status card returned by `GET /api/v1/sync/status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct SyncStatusEntry {
    pub source: SourceKind,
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
    pub source: SourceKind,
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
    pub account: Option<String>,
    #[serde(default)]
    pub full: Option<bool>,
    #[serde(default)]
    pub no_dedupe: Option<bool>,
}

/// Request body for `POST /api/v1/dedupe/preview` and `POST /api/v1/dedupe/apply`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct DedupeRequest {
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub window_secs: Option<u64>,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub grace_secs: Option<u64>,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub same_source_secs: Option<u64>,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub coalesce_paused_secs: Option<u64>,
    #[serde(default)]
    pub fuzzy: Option<bool>,
    #[serde(default)]
    pub fuzzy_threshold: Option<f64>,
    #[serde(default)]
    pub save_defaults: Option<bool>,
}

/// Request body for `POST /api/v1/dedupe/overrides`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct DedupeOverrideRequest {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub raw_event_id_a: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub raw_event_id_b: i64,
    pub action: OverrideAction,
}

/// Request payload for `POST /api/v1/exports` and query contract for `GET /api/v1/exports`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct ExportRequest {
    pub format: ExportFormat,
    #[serde(default)]
    pub from: Option<String>,
    #[serde(default)]
    pub to: Option<String>,
    #[serde(default)]
    pub sources: Option<Vec<SourceKind>>,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub min_ms: Option<u64>,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub default_ms: Option<u64>,
    #[serde(default)]
    pub exclude_skipped: Option<bool>,
    #[serde(default)]
    pub raw_only: Option<bool>,
}

/// Request body for `PUT /api/v1/imports/batches/toggle` (reversible soft-disable/enable).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct ImportBatchToggleRequest {
    #[cfg_attr(feature = "ts", ts(type = "Array<number>"))]
    pub batch_ids: Vec<i64>,
    pub enabled: bool,
}

/// Request body for `POST /api/v1/imports/batches/delete` (permanent purge + dedupe rebuild).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct ImportBatchDeleteRequest {
    #[cfg_attr(feature = "ts", ts(type = "Array<number>"))]
    pub batch_ids: Vec<i64>,
    #[serde(default)]
    pub reset_sync_source: Option<SourceKind>,
    #[serde(default)]
    pub delete_upload_filename: Option<String>,
}

/// Request body for `POST /api/v1/sync/lastfm/auth/start`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct LastfmAuthStartRequest {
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
    pub token: String,
    pub authorize_url: String,
}

/// Request body for `POST /api/v1/sync/lastfm/auth/finish`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct LastfmAuthFinishRequest {
    pub token: String,
}

/// Response body for `POST /api/v1/sync/lastfm/auth/finish` (session key is stored server-side only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct LastfmAuthFinishResponse {
    pub username: String,
}
