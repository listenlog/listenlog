use serde::{Deserialize, Serialize};

use crate::progress::ProgressEvent;

/// Response body returned (`202 Accepted`) when launching an async import or sync job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct JobAccepted {
    pub job_id: String,
}

/// Kind of asynchronous background job tracked by `listenlog-server`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub enum JobKind {
    Import,
    Sync,
    Export,
}

/// Lifecycle state of an asynchronous background job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub enum JobStatus {
    Running,
    Completed,
    Failed,
}

/// Snapshot returned by `GET /api/v1/jobs/:id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct JobStatusResponse {
    pub job_id: String,
    pub kind: JobKind,
    pub status: JobStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<ProgressEvent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Ephemeral in-memory currently-playing track pushed by `/1/submit-listens` (`playing_now`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct NowPlayingState {
    pub artist: String,
    pub track: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub started_at_utc: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub expires_at_utc: i64,
}

/// Entity enrichment lifecycle status (used in Phase 3b context & `ServerEvent::EntityEnriched`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub enum EnrichmentStatus {
    Pending,
    Ok,
    NotFound,
    Error,
    Offline,
}

/// Entity kind for Phase 3b enrichment events and routes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub enum EntityKind {
    Artist,
    Album,
}

/// Broadcast SSE event emitted on `GET /api/v1/events`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub enum ServerEvent {
    NowPlaying(NowPlayingState),
    ScrobbleIngested {
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        count: u64,
    },
    EntityEnriched {
        entity_kind: EntityKind,
        artist_norm: String,
        album_norm: String,
        status: EnrichmentStatus,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        image_hash: Option<String>,
    },
}
