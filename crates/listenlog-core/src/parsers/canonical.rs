use std::io::Read;
use std::str::FromStr;

use crate::dto::{CanonicalListen, ParseWarning};
use crate::error::CoreError;
use crate::hash::{HashInput, compute_source_event_hash};
use crate::model::{RawEvent, SourceKind};
use crate::normalize::normalize_key;

use super::{ParseOutcome, parse_rfc3339_utc};

/// Parses a ListenLog canonical CSV export (SPEC-ARCHITECTURE §6) back into immutable `RawEvent`s.
pub(crate) fn parse_listenlog_csv<R: Read>(
    origin: &str,
    reader: R,
) -> Result<ParseOutcome, CoreError> {
    let mut rdr = csv::ReaderBuilder::new()
        .has_headers(true)
        .flexible(true)
        .from_reader(reader);

    let mut out = ParseOutcome::default();
    for (idx, row_res) in rdr.records().enumerate() {
        let record_num = (idx + 2) as u64;
        let record = match row_res {
            Ok(r) => r,
            Err(err) => {
                out.warnings.push(ParseWarning {
                    origin: origin.to_string(),
                    record_index: Some(record_num),
                    reason: format!("csv read error: {err}"),
                });
                continue;
            }
        };

        let ts_raw = record.get(0).unwrap_or("").trim();
        let iso_raw = record.get(1).unwrap_or("").trim();
        let started_at_utc = if let Ok(v) = ts_raw.parse::<i64>() {
            v
        } else if let Ok(v) = parse_rfc3339_utc(iso_raw) {
            v
        } else {
            out.warnings.push(ParseWarning {
                origin: origin.to_string(),
                record_index: Some(record_num),
                reason: format!("invalid started_at_utc '{ts_raw}'"),
            });
            continue;
        };

        let ms_played = record
            .get(2)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(|s| s.parse::<i64>().ok());
        let artist_raw = record.get(3).unwrap_or("").trim();
        let album_raw = record
            .get(4)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let track_raw = record.get(5).unwrap_or("").trim();
        if artist_raw.is_empty() || track_raw.is_empty() {
            out.skipped += 1;
            continue;
        }

        let source = record
            .get(6)
            .map(str::trim)
            .and_then(|s| SourceKind::from_str(s).ok())
            .unwrap_or(SourceKind::Lastfm);
        let spotify_uri = record
            .get(8)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let recording_mbid = record
            .get(9)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);

        out.events.push(build_canonical_raw_event(
            source,
            started_at_utc,
            ms_played,
            None,
            artist_raw,
            album_raw,
            track_raw,
            spotify_uri,
            None,
            recording_mbid,
            None,
            None,
        ));
    }

    Ok(out)
}

/// Parses a ListenLog canonical JSON array export (`Vec<CanonicalListen>`) back into `RawEvent`s.
pub(crate) fn parse_listenlog_json<R: Read>(
    origin: &str,
    reader: R,
) -> Result<ParseOutcome, CoreError> {
    let rows: Vec<CanonicalListen> = serde_json::from_reader(reader)
        .map_err(|err| CoreError::Parse(format!("{origin}: invalid ListenLog JSON: {err}")))?;

    let mut out = ParseOutcome::default();
    for listen in rows {
        let artist_raw = listen.artist.trim();
        let track_raw = listen.track.trim();
        if artist_raw.is_empty() || track_raw.is_empty() {
            out.skipped += 1;
            continue;
        }
        out.events.push(build_canonical_raw_event(
            listen.primary_source,
            listen.started_at_utc,
            listen.ms_played,
            listen.skipped,
            artist_raw,
            listen.album.filter(|s| !s.trim().is_empty()),
            track_raw,
            listen.spotify_uri.filter(|s| !s.trim().is_empty()),
            listen.yt_video_id.filter(|s| !s.trim().is_empty()),
            listen.recording_mbid.filter(|s| !s.trim().is_empty()),
            listen.release_mbid.filter(|s| !s.trim().is_empty()),
            listen.artist_mbid.filter(|s| !s.trim().is_empty()),
        ));
    }

    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn build_canonical_raw_event(
    source: SourceKind,
    started_at_utc: i64,
    ms_played: Option<i64>,
    skipped: Option<bool>,
    artist_raw: &str,
    album_raw: Option<String>,
    track_raw: &str,
    spotify_uri: Option<String>,
    yt_video_id: Option<String>,
    recording_mbid: Option<String>,
    release_mbid: Option<String>,
    artist_mbid: Option<String>,
) -> RawEvent {
    let ended_at_utc = ms_played.map(|ms| started_at_utc.saturating_add(ms / 1000));
    let hash_input = match source {
        SourceKind::SpotifyExtended => HashInput::SpotifyExtended {
            ended_at_utc: ended_at_utc.unwrap_or(started_at_utc),
            ms_played: ms_played.unwrap_or(0),
            track_raw,
            artist_raw,
            album_raw: album_raw.as_deref(),
            spotify_uri: spotify_uri.as_deref(),
        },
        SourceKind::SpotifyStandard => HashInput::SpotifyStandard {
            ended_at_utc: ended_at_utc.unwrap_or(started_at_utc),
            ms_played: ms_played.unwrap_or(0),
            track_raw,
            artist_raw,
            intra_minute_seq: 0,
        },
        SourceKind::YtMusic => HashInput::YtMusic {
            started_at_utc,
            track_raw,
            artist_raw,
            yt_video_id: yt_video_id.as_deref(),
        },
        SourceKind::Lastfm => HashInput::Lastfm {
            started_at_utc,
            track_raw,
            artist_raw,
        },
        SourceKind::Listenbrainz => HashInput::Listenbrainz {
            started_at_utc,
            track_raw,
            artist_raw,
            album_raw: album_raw.as_deref(),
        },
        SourceKind::Koito => HashInput::Koito {
            started_at_utc,
            track_raw,
            artist_raw,
            album_raw: album_raw.as_deref(),
        },
        SourceKind::ScrobbleApi => HashInput::ScrobbleApi {
            started_at_utc,
            track_raw,
            artist_raw,
            album_raw: album_raw.as_deref(),
        },
    };

    RawEvent {
        id: None,
        source,
        source_event_hash: compute_source_event_hash(&hash_input),
        started_at_utc,
        ended_at_utc,
        ms_played,
        skipped,
        artist_raw: artist_raw.to_string(),
        album_raw,
        track_raw: track_raw.to_string(),
        artist_norm: normalize_key(artist_raw),
        track_norm: normalize_key(track_raw),
        spotify_uri,
        yt_video_id,
        recording_mbid,
        release_mbid,
        artist_mbid,
    }
}
