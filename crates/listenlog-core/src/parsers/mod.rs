mod canonical;
mod lastfm_csv;
mod lastfm_json;
mod listenbrainz;
mod spotify;
mod yt_music;

use std::io::Read;

use chrono::DateTime;

use crate::dto::ParseWarning;
use crate::error::CoreError;
use crate::model::{RawEvent, SourceKind};

/// Concrete file/stream format accepted by `listenlog-core` parsers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InputFormat {
    SpotifyExtended,
    SpotifyStandard,
    YtMusic,
    LastfmCsv,
    LastfmJson,
    Listenbrainz,
    Koito,
    ListenlogCsv,
    ListenlogJson,
}

impl InputFormat {
    /// Maps an input format to its canonical `raw_events.source` value.
    #[must_use]
    pub const fn source_kind(self) -> SourceKind {
        match self {
            Self::SpotifyExtended => SourceKind::SpotifyExtended,
            Self::SpotifyStandard => SourceKind::SpotifyStandard,
            Self::YtMusic => SourceKind::YtMusic,
            Self::LastfmCsv | Self::LastfmJson | Self::ListenlogCsv | Self::ListenlogJson => {
                SourceKind::Lastfm
            }
            Self::Listenbrainz => SourceKind::Listenbrainz,
            Self::Koito => SourceKind::Koito,
        }
    }
}

/// Result of parsing a single input stream.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ParseOutcome {
    pub events: Vec<RawEvent>,
    pub skipped: u64,
    pub warnings: Vec<ParseWarning>,
}

/// Parses a reader using the specified `InputFormat`.
///
/// Fails if a non-empty stream produces zero valid events while encountering parse warnings.
pub fn parse_reader<R: Read>(
    format: InputFormat,
    origin: &str,
    reader: R,
) -> Result<ParseOutcome, CoreError> {
    let outcome = match format {
        InputFormat::SpotifyExtended => spotify::parse_spotify_extended(origin, reader)?,
        InputFormat::SpotifyStandard => spotify::parse_spotify_standard(origin, reader)?,
        InputFormat::YtMusic => yt_music::parse_yt_music(origin, reader)?,
        InputFormat::LastfmCsv => lastfm_csv::parse_lastfm_csv(origin, reader)?,
        InputFormat::LastfmJson => lastfm_json::parse_lastfm_json(origin, reader)?,
        InputFormat::Listenbrainz => {
            listenbrainz::parse_listenbrainz_jsonl(SourceKind::Listenbrainz, origin, reader)?
        }
        InputFormat::Koito => {
            listenbrainz::parse_listenbrainz_jsonl(SourceKind::Koito, origin, reader)?
        }
        InputFormat::ListenlogCsv => canonical::parse_listenlog_csv(origin, reader)?,
        InputFormat::ListenlogJson => canonical::parse_listenlog_json(origin, reader)?,
    };

    if outcome.events.is_empty() && !outcome.warnings.is_empty() {
        return Err(CoreError::Parse(format!(
            "{origin}: 0 valid events parsed with {} row error(s); first error: {}",
            outcome.warnings.len(),
            outcome.warnings[0].reason
        )));
    }

    Ok(outcome)
}

/// Pure content sniffer for standalone `.json`, `.jsonl`, or `.csv` byte samples.
#[must_use]
pub fn sniff_format(sample: &[u8]) -> Option<InputFormat> {
    let text = std::str::from_utf8(sample).ok()?.trim_start();
    if text.is_empty() {
        return None;
    }

    if text.starts_with('[') || text.starts_with('{') {
        if text.contains("\"master_metadata_track_name\"") {
            return Some(InputFormat::SpotifyExtended);
        }
        if text.contains("\"endTime\"") && text.contains("\"msPlayed\"") {
            return Some(InputFormat::SpotifyStandard);
        }
        if text.contains("\"header\"") && text.contains("\"titleUrl\"") {
            return Some(InputFormat::YtMusic);
        }
        if text.contains("\"listened_at\"") && text.contains("\"track_metadata\"") {
            return Some(InputFormat::Listenbrainz);
        }
        if text.contains("\"started_at_utc\"") && text.contains("\"primary_source\"") {
            return Some(InputFormat::ListenlogJson);
        }
        if text.contains("\"recenttracks\"")
            || (text.contains("\"uts\"") && text.contains("\"artist\""))
        {
            return Some(InputFormat::LastfmJson);
        }
        return None;
    }

    let first_line = text.lines().find(|l| !l.trim().is_empty())?;
    let mut rdr = csv::ReaderBuilder::new()
        .has_headers(false)
        .from_reader(first_line.as_bytes());
    if let Some(Ok(record)) = rdr.records().next() {
        if record.len() >= 7
            && record.get(0).map(str::trim) == Some("started_at_utc")
            && record.get(6).map(str::trim) == Some("primary_source")
        {
            return Some(InputFormat::ListenlogCsv);
        }
        if record.len() == 4 {
            return Some(InputFormat::LastfmCsv);
        }
    }

    None
}

pub(crate) fn parse_rfc3339_utc(raw: &str) -> Result<i64, CoreError> {
    DateTime::parse_from_rfc3339(raw)
        .map(|dt| dt.timestamp())
        .map_err(|err| CoreError::InvalidTimestamp(format!("{raw}: {err}")))
}

#[cfg(test)]
mod tests;
