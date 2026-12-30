use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::CoreError;

/// Canonical origin service/format stored in `raw_events.source`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub enum SourceKind {
    SpotifyExtended,
    SpotifyStandard,
    YtMusic,
    Lastfm,
    Listenbrainz,
    Koito,
    ScrobbleApi,
}

impl SourceKind {
    /// Canonical database string representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SpotifyExtended => "spotify_extended",
            Self::SpotifyStandard => "spotify_standard",
            Self::YtMusic => "yt_music",
            Self::Lastfm => "lastfm",
            Self::Listenbrainz => "listenbrainz",
            Self::Koito => "koito",
            Self::ScrobbleApi => "scrobble_api",
        }
    }

    /// Source metadata priority for canonical field selection (lower value wins).
    ///
    /// Order per SPEC-ARCHITECTURE §5:
    /// `spotify_extended` > `listenbrainz` > `koito` > `scrobble_api` > `lastfm` > `spotify_standard` > `yt_music`.
    #[must_use]
    pub const fn priority(self) -> u8 {
        match self {
            Self::SpotifyExtended => 0,
            Self::Listenbrainz => 1,
            Self::Koito => 2,
            Self::ScrobbleApi => 3,
            Self::Lastfm => 4,
            Self::SpotifyStandard => 5,
            Self::YtMusic => 6,
        }
    }
}

impl fmt::Display for SourceKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for SourceKind {
    type Err = CoreError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "spotify_extended" | "spotify-extended" => Ok(Self::SpotifyExtended),
            "spotify_standard" | "spotify-standard" => Ok(Self::SpotifyStandard),
            "yt_music" | "yt-music" => Ok(Self::YtMusic),
            "lastfm" => Ok(Self::Lastfm),
            "listenbrainz" => Ok(Self::Listenbrainz),
            "koito" => Ok(Self::Koito),
            "scrobble_api" | "scrobble-api" => Ok(Self::ScrobbleApi),
            other => Err(CoreError::UnknownSourceKind(other.to_string())),
        }
    }
}

/// Reason a `raw_event` was linked to a canonical `listen`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub enum MatchReason {
    Primary,
    IntervalWindow,
    ExactWindow,
    FuzzyWindow,
    Manual,
}

impl MatchReason {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Primary => "primary",
            Self::IntervalWindow => "interval_window",
            Self::ExactWindow => "exact_window",
            Self::FuzzyWindow => "fuzzy_window",
            Self::Manual => "manual",
        }
    }
}

impl fmt::Display for MatchReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for MatchReason {
    type Err = CoreError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "primary" => Ok(Self::Primary),
            "interval_window" => Ok(Self::IntervalWindow),
            "exact_window" => Ok(Self::ExactWindow),
            "fuzzy_window" => Ok(Self::FuzzyWindow),
            "manual" => Ok(Self::Manual),
            other => Err(CoreError::UnknownMatchReason(other.to_string())),
        }
    }
}

/// Supported export formats for `listenlog export`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub enum ExportFormat {
    Aurral,
    SpotifyExtended,
    Listenbrainz,
    Koito,
    Csv,
    Json,
}

impl ExportFormat {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Aurral => "aurral",
            Self::SpotifyExtended => "spotify-extended",
            Self::Listenbrainz => "listenbrainz",
            Self::Koito => "koito",
            Self::Csv => "csv",
            Self::Json => "json",
        }
    }
}

impl fmt::Display for ExportFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ExportFormat {
    type Err = CoreError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "aurral" => Ok(Self::Aurral),
            "spotify-extended" | "spotify_extended" => Ok(Self::SpotifyExtended),
            "listenbrainz" => Ok(Self::Listenbrainz),
            "koito" => Ok(Self::Koito),
            "csv" => Ok(Self::Csv),
            "json" => Ok(Self::Json),
            other => Err(CoreError::UnknownExportFormat(other.to_string())),
        }
    }
}

/// Immutable source event record corresponding to `raw_events`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawEvent {
    pub id: Option<i64>,
    pub source: SourceKind,
    pub source_event_hash: String,
    pub started_at_utc: i64,
    pub ended_at_utc: Option<i64>,
    pub ms_played: Option<i64>,
    pub skipped: Option<bool>,
    pub artist_raw: String,
    pub album_raw: Option<String>,
    pub track_raw: String,
    pub artist_norm: String,
    pub track_norm: String,
    pub spotify_uri: Option<String>,
    pub yt_video_id: Option<String>,
    pub recording_mbid: Option<String>,
    pub release_mbid: Option<String>,
    pub artist_mbid: Option<String>,
}

/// Default Jaro-Winkler similarity threshold for opt-in `--fuzzy` matching.
pub const DEFAULT_FUZZY_THRESHOLD: f64 = 0.88;

fn default_fuzzy_threshold() -> f64 {
    DEFAULT_FUZZY_THRESHOLD
}

/// Threshold parameters controlling deterministic deduplication.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub struct DedupeConfig {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub window_secs: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub grace_secs: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub same_source_secs: i64,
    /// Optional max pause gap (secs) to coalesce consecutive same-source split plays (`0` = off).
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub coalesce_paused_secs: i64,
    /// Opt-in Jaro-Winkler fuzzy track title matching within the same `artist_norm`.
    #[serde(default)]
    pub fuzzy_enabled: bool,
    /// Minimum Jaro-Winkler similarity in `[0.0, 1.0]` when `fuzzy_enabled` is true.
    #[serde(default = "default_fuzzy_threshold")]
    pub fuzzy_threshold: f64,
}

impl Default for DedupeConfig {
    fn default() -> Self {
        Self {
            window_secs: 180,
            grace_secs: 60,
            same_source_secs: 5,
            coalesce_paused_secs: 0,
            fuzzy_enabled: false,
            fuzzy_threshold: DEFAULT_FUZZY_THRESHOLD,
        }
    }
}
