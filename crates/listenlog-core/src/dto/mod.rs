mod reports;

use serde::{Deserialize, Serialize};

pub use crate::model::{DedupeConfig, ExportFormat, MatchReason, SourceKind};
pub use crate::progress::ProgressEvent;
pub use reports::{
    DedupeMatchSample, DedupeOverrideEntry, DedupeReport, DoctorReport, ExportConfig, ExportReport,
    ImportBatchReport, LibraryStats, ParseWarning, RankedCount, SourceBreakdown,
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
        ExportConfig::export_all(&cfg).expect("export ExportConfig");
        ExportReport::export_all(&cfg).expect("export ExportReport");
        SourceBreakdown::export_all(&cfg).expect("export SourceBreakdown");
        RankedCount::export_all(&cfg).expect("export RankedCount");
        LibraryStats::export_all(&cfg).expect("export LibraryStats");
        DoctorReport::export_all(&cfg).expect("export DoctorReport");
    }
}
