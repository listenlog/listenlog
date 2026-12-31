use serde::{Deserialize, Serialize};

use crate::model::{ExportFormat, MatchReason};

/// Count of merged raw events grouped by match reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct ReasonCount {
    pub reason: MatchReason,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub count: u64,
}

/// Histogram bucket of absolute timestamp offsets (`|delta_secs|`) across merged pairs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct DeltaBucket {
    pub label: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub min_secs: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub max_secs: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub count: u64,
}

/// Pre-download listen count and byte-size estimate for `GET /api/v1/exports/preview`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct ExportPreview {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub listens_count: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub estimated_bytes: u64,
}

/// Retained export archive stored in `<db_dir>/exports/` with live library freshness.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct ExportArtifact {
    pub id: String,
    pub fingerprint: String,
    pub format: ExportFormat,
    pub filename: String,
    pub label: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub listens_count: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub byte_size: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at_utc: i64,
    pub fresh: bool,
}

/// Status returned by `POST /api/v1/exports/jobs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub enum ExportJobStatus {
    Ready,
    Running,
}

/// Response returned by `POST /api/v1/exports/jobs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct ExportJobResponse {
    pub status: ExportJobStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact: Option<ExportArtifact>,
}

/// Single cell in the 7x24 circadian listening matrix (`day_of_week`: 0=Mon..6=Sun, `hour`: 0..23).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct CircadianCell {
    pub day_of_week: u8,
    pub hour: u8,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub count: u64,
}

/// Daily activity bucket for the 365-day calendar heatmap.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct DailyActivity {
    pub date: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub count: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub ms_played: u64,
}

/// Listening streak and daily cadence summary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct StreakSummary {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub current_days: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub longest_days: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub active_days: u64,
    pub peak_day: Option<String>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub peak_day_count: u64,
    pub avg_per_active_day: f64,
}

/// Monthly first-ever discovery vs. returning catalog plays.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct DiscoveryMonth {
    pub month: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub new_artists: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub repeat_artists: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub new_tracks: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub repeat_tracks: u64,
}

/// Listening session and skip telemetry computed over 30-minute session gaps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct SessionStats {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub session_count: u64,
    pub avg_listens_per_session: f64,
    pub avg_session_mins: f64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub longest_session_listens: u64,
    pub longest_session_mins: f64,
    pub skip_rate: Option<f64>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub skipped_count: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub known_skip_total: u64,
}

/// 12-month play trajectory for a top artist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct ArtistSparkline {
    pub artist: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total_plays: u64,
    #[cfg_attr(feature = "ts", ts(type = "Array<number>"))]
    pub monthly: Vec<u64>,
}

/// Catalog concentration ratios and top-artist trajectories.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct ConcentrationStats {
    pub top10_artist_share: f64,
    pub top50_artist_share: f64,
    pub top10_track_share: f64,
    pub sparkline_months: Vec<String>,
    pub artist_sparklines: Vec<ArtistSparkline>,
}

/// Behavioral listening analytics returned by `GET /api/v1/insights`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct LibraryInsights {
    pub circadian: Vec<CircadianCell>,
    pub daily_calendar: Vec<DailyActivity>,
    pub streaks: StreakSummary,
    pub discovery_monthly: Vec<DiscoveryMonth>,
    pub sessions: SessionStats,
    pub concentration: ConcentrationStats,
}
