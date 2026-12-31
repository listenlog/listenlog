mod events;
mod insights;
mod reports;
mod server;
mod sync;

use serde::{Deserialize, Serialize};

pub use crate::dedupe::OverrideAction;
pub use crate::model::{DedupeConfig, ExportFormat, MatchReason, SourceKind};
pub use crate::progress::ProgressEvent;
pub use events::{
    EnrichmentStatus, EntityKind, JobAccepted, JobKind, JobStatus, JobStatusResponse,
    NowPlayingState, ServerEvent,
};
pub use insights::{
    ArtistSparkline, CircadianCell, ConcentrationStats, DailyActivity, DeltaBucket, DiscoveryMonth,
    ExportArtifact, ExportJobResponse, ExportJobStatus, ExportPreview, LibraryInsights,
    ReasonCount, SessionStats, StreakSummary,
};
pub use reports::{
    ArtistAggregate, DedupeMatchSample, DedupeOverrideEntry, DedupeReport, DoctorReport,
    ExportConfig, ExportReport, ImportBatchReport, LibraryStats, ParseWarning, RankedCount,
    SourceBreakdown, TrackAggregate,
};
pub use server::{
    ApiError, AuthSessionRequest, DedupeOverrideRequest, DedupeRequest, ExportRequest,
    HealthResponse, ImportBatchDeleteRequest, ImportBatchToggleRequest, ListenListItem,
    ListensPage, MonthlySourceBucket,
};
pub use sync::{
    LastfmAuthFinishRequest, LastfmAuthFinishResponse, LastfmAuthStartRequest,
    LastfmAuthStartResponse, SyncCredentialsUpdate, SyncStatusEntry, SyncTriggerRequest,
};

/// Canonical deduplicated play materialized in `listens`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct CanonicalListen {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub id: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub started_at_utc: i64,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub ms_played: Option<i64>,
    pub skipped: Option<bool>,
    pub artist: String,
    pub album: Option<String>,
    pub track: String,
    pub artist_norm: String,
    pub track_norm: String,
    pub primary_source: SourceKind,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub source_count: i64,
    pub spotify_uri: Option<String>,
    pub yt_video_id: Option<String>,
    pub recording_mbid: Option<String>,
    pub release_mbid: Option<String>,
    pub artist_mbid: Option<String>,
}

/// Provenance summary for a single `raw_event` linked to a canonical listen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct RawEventSummary {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub id: i64,
    pub source: SourceKind,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub started_at_utc: i64,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub ended_at_utc: Option<i64>,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub ms_played: Option<i64>,
    pub artist_raw: String,
    pub album_raw: Option<String>,
    pub track_raw: String,
    pub match_reason: MatchReason,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub delta_secs: i64,
}

/// Canonical listen paired with all contributing immutable raw source records.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct ListenProvenance {
    pub listen: CanonicalListen,
    pub sources: Vec<RawEventSummary>,
}

#[cfg(all(test, feature = "ts"))]
mod ts_tests {
    use super::*;
    use ts_rs::{Config, TS};

    #[test]
    fn export_bindings() {
        let cfg = Config::from_env();
        SourceKind::export_all(&cfg).expect("export SourceKind");
        MatchReason::export_all(&cfg).expect("export MatchReason");
        ExportFormat::export_all(&cfg).expect("export ExportFormat");
        DedupeConfig::export_all(&cfg).expect("export DedupeConfig");
        ProgressEvent::export_all(&cfg).expect("export ProgressEvent");
        CanonicalListen::export_all(&cfg).expect("export CanonicalListen");
        RawEventSummary::export_all(&cfg).expect("export RawEventSummary");
        ParseWarning::export_all(&cfg).expect("export ParseWarning");
        ImportBatchReport::export_all(&cfg).expect("export ImportBatchReport");
        DedupeMatchSample::export_all(&cfg).expect("export DedupeMatchSample");
        DedupeReport::export_all(&cfg).expect("export DedupeReport");
        DedupeOverrideEntry::export_all(&cfg).expect("export DedupeOverrideEntry");
        TrackAggregate::export_all(&cfg).expect("export TrackAggregate");
        ArtistAggregate::export_all(&cfg).expect("export ArtistAggregate");
        ListenProvenance::export_all(&cfg).expect("export ListenProvenance");
        ExportConfig::export_all(&cfg).expect("export ExportConfig");
        ExportReport::export_all(&cfg).expect("export ExportReport");
        SourceBreakdown::export_all(&cfg).expect("export SourceBreakdown");
        RankedCount::export_all(&cfg).expect("export RankedCount");
        LibraryStats::export_all(&cfg).expect("export LibraryStats");
        DoctorReport::export_all(&cfg).expect("export DoctorReport");
        OverrideAction::export_all(&cfg).expect("export OverrideAction");
        ApiError::export_all(&cfg).expect("export ApiError");
        AuthSessionRequest::export_all(&cfg).expect("export AuthSessionRequest");
        HealthResponse::export_all(&cfg).expect("export HealthResponse");
        MonthlySourceBucket::export_all(&cfg).expect("export MonthlySourceBucket");
        ListenListItem::export_all(&cfg).expect("export ListenListItem");
        ListensPage::export_all(&cfg).expect("export ListensPage");
        JobAccepted::export_all(&cfg).expect("export JobAccepted");
        JobKind::export_all(&cfg).expect("export JobKind");
        JobStatus::export_all(&cfg).expect("export JobStatus");
        JobStatusResponse::export_all(&cfg).expect("export JobStatusResponse");
        SyncStatusEntry::export_all(&cfg).expect("export SyncStatusEntry");
        SyncCredentialsUpdate::export_all(&cfg).expect("export SyncCredentialsUpdate");
        SyncTriggerRequest::export_all(&cfg).expect("export SyncTriggerRequest");
        DedupeRequest::export_all(&cfg).expect("export DedupeRequest");
        DedupeOverrideRequest::export_all(&cfg).expect("export DedupeOverrideRequest");
        ExportRequest::export_all(&cfg).expect("export ExportRequest");
        ImportBatchToggleRequest::export_all(&cfg).expect("export ImportBatchToggleRequest");
        ImportBatchDeleteRequest::export_all(&cfg).expect("export ImportBatchDeleteRequest");
        LastfmAuthStartRequest::export_all(&cfg).expect("export LastfmAuthStartRequest");
        LastfmAuthStartResponse::export_all(&cfg).expect("export LastfmAuthStartResponse");
        LastfmAuthFinishRequest::export_all(&cfg).expect("export LastfmAuthFinishRequest");
        LastfmAuthFinishResponse::export_all(&cfg).expect("export LastfmAuthFinishResponse");
        NowPlayingState::export_all(&cfg).expect("export NowPlayingState");
        EnrichmentStatus::export_all(&cfg).expect("export EnrichmentStatus");
        EntityKind::export_all(&cfg).expect("export EntityKind");
        ServerEvent::export_all(&cfg).expect("export ServerEvent");
        ReasonCount::export_all(&cfg).expect("export ReasonCount");
        DeltaBucket::export_all(&cfg).expect("export DeltaBucket");
        ExportPreview::export_all(&cfg).expect("export ExportPreview");
        ExportArtifact::export_all(&cfg).expect("export ExportArtifact");
        ExportJobStatus::export_all(&cfg).expect("export ExportJobStatus");
        ExportJobResponse::export_all(&cfg).expect("export ExportJobResponse");
        CircadianCell::export_all(&cfg).expect("export CircadianCell");
        DailyActivity::export_all(&cfg).expect("export DailyActivity");
        StreakSummary::export_all(&cfg).expect("export StreakSummary");
        DiscoveryMonth::export_all(&cfg).expect("export DiscoveryMonth");
        SessionStats::export_all(&cfg).expect("export SessionStats");
        ArtistSparkline::export_all(&cfg).expect("export ArtistSparkline");
        ConcentrationStats::export_all(&cfg).expect("export ConcentrationStats");
        LibraryInsights::export_all(&cfg).expect("export LibraryInsights");
    }
}
