use serde::{Deserialize, Serialize};

use crate::dto::{DeltaBucket, MonthlySourceBucket, ReasonCount};
use crate::model::{DedupeConfig, ExportFormat, MatchReason, SourceKind};

fn default_true() -> bool {
    true
}

/// Non-fatal row-level parse warning captured during import.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct ParseWarning {
    pub origin: String,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub record_index: Option<u64>,
    pub reason: String,
}

/// Per-file/per-source import batch outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct ImportBatchReport {
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub batch_id: Option<i64>,
    pub source: Option<SourceKind>,
    pub origin: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub events_read: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub events_inserted: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub events_skipped: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub warning_count: u64,
    pub warnings: Vec<ParseWarning>,
    pub status: String,
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub earliest_utc: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub latest_utc: Option<i64>,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

/// Sample merged event pair surfaced by `listenlog dedupe --show-samples`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct DedupeMatchSample {
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub primary_raw_id: i64,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub merged_raw_id: i64,
    pub artist: String,
    pub track: String,
    pub primary_source: SourceKind,
    pub merged_source: SourceKind,
    pub match_reason: MatchReason,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub delta_secs: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub primary_started_at_utc: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub merged_started_at_utc: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub confidence: Option<f64>,
}

/// Summary report emitted by deterministic deduplication.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct DedupeReport {
    pub config: DedupeConfig,
    pub dry_run: bool,
    pub defaults_saved: bool,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub raw_events_scanned: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub canonical_listens: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub duplicates_merged: u64,
    pub samples: Vec<DedupeMatchSample>,
    #[serde(default)]
    pub reason_counts: Vec<ReasonCount>,
    #[serde(default)]
    pub delta_histogram: Vec<DeltaBucket>,
}

/// Filter and duration parameters for `listenlog export`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct ExportConfig {
    pub format: ExportFormat,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub from_utc: Option<i64>,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub to_utc: Option<i64>,
    pub sources: Vec<SourceKind>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub min_ms: i64,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub default_ms: Option<i64>,
    pub exclude_skipped: bool,
}

impl ExportConfig {
    /// Returns format-appropriate defaults per SPEC-API §1 and ADR-0006.
    #[must_use]
    pub fn for_format(format: ExportFormat) -> Self {
        match format {
            ExportFormat::Aurral => Self {
                format,
                from_utc: None,
                to_utc: None,
                sources: Vec::new(),
                min_ms: 30_000,
                default_ms: Some(180_000),
                exclude_skipped: false,
            },
            _ => Self {
                format,
                from_utc: None,
                to_utc: None,
                sources: Vec::new(),
                min_ms: 0,
                default_ms: None,
                exclude_skipped: false,
            },
        }
    }
}

/// Result summary emitted by `listenlog export`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct ExportReport {
    pub format: ExportFormat,
    pub output_path: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub listens_exported: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub chunks_written: u64,
}

/// Per-source raw and canonical play counts for `listenlog stats`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct SourceBreakdown {
    pub source: SourceKind,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub raw_events: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub primary_listens: u64,
}

/// Top artist or track play count entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct RankedCount {
    pub label: String,
    pub secondary: Option<String>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub play_count: u64,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total_ms: u64,
}

/// Aggregate library metrics emitted by `listenlog stats`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct LibraryStats {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub raw_events: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub canonical_listens: u64,
    pub dedupe_ratio: f64,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total_ms_played: u64,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub unique_artists: u64,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub unique_tracks: u64,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub earliest_utc: Option<i64>,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub latest_utc: Option<i64>,
    pub sources: Vec<SourceBreakdown>,
    #[serde(default)]
    pub monthly_coverage: Vec<MonthlySourceBucket>,
    pub top_artists: Vec<RankedCount>,
    pub top_tracks: Vec<RankedCount>,
}

/// Aggregated unique track statistics for `listenlog query tracks`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct TrackAggregate {
    pub artist: String,
    pub track: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub play_count: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total_ms: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub first_played_utc: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub last_played_utc: i64,
}

/// Aggregated artist statistics for `listenlog query artists`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct ArtistAggregate {
    pub artist: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub play_count: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub unique_tracks: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total_ms: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub first_played_utc: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub last_played_utc: i64,
}

/// Durable manual deduplication override stored in `dedupe_overrides`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct DedupeOverrideEntry {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub raw_event_id_a: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub raw_event_id_b: i64,
    pub action: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at_utc: i64,
}

/// Database health and integrity summary for `listenlog doctor`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct DoctorReport {
    pub ok: bool,
    pub integrity_messages: Vec<String>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub schema_version: u32,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub wal_bytes: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub orphaned_raw_events: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub stale_running_batches: u64,
}
