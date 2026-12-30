use std::collections::HashMap;
use std::io::Read;

use chrono::NaiveDateTime;
use serde::Deserialize;

use crate::dto::ParseWarning;
use crate::error::CoreError;
use crate::hash::{HashInput, compute_source_event_hash};
use crate::model::{RawEvent, SourceKind};
use crate::normalize::normalize_key;

use super::{ParseOutcome, parse_rfc3339_utc};

#[derive(Debug, Deserialize)]
struct SpotifyExtendedRow {
    ts: Option<String>,
    ms_played: Option<i64>,
    master_metadata_track_name: Option<String>,
    master_metadata_album_artist_name: Option<String>,
    master_metadata_album_album_name: Option<String>,
    spotify_track_uri: Option<String>,
    skipped: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SpotifyStandardRow {
    end_time: Option<String>,
    artist_name: Option<String>,
    track_name: Option<String>,
    ms_played: Option<i64>,
}

pub(super) fn parse_spotify_extended<R: Read>(
    origin: &str,
    reader: R,
) -> Result<ParseOutcome, CoreError> {
    let rows: Vec<SpotifyExtendedRow> = serde_json::from_reader(reader).map_err(|err| {
        CoreError::Parse(format!("{origin}: invalid Spotify Extended JSON: {err}"))
    })?;

    let mut outcome = ParseOutcome::default();
    for (idx, row) in rows.into_iter().enumerate() {
        let Some(track_raw) = row.master_metadata_track_name.filter(|s| !s.is_empty()) else {
            outcome.skipped += 1;
            continue;
        };
        let Some(artist_raw) = row
            .master_metadata_album_artist_name
            .filter(|s| !s.is_empty())
        else {
            outcome.skipped += 1;
            continue;
        };

        let Some(ts_str) = row.ts else {
            outcome.skipped += 1;
            outcome.warnings.push(ParseWarning {
                origin: origin.to_string(),
                record_index: Some((idx + 1) as u64),
                reason: "missing ts field".to_string(),
            });
            continue;
        };

        let ended_at_utc = match parse_rfc3339_utc(&ts_str) {
            Ok(ts) => ts,
            Err(err) => {
                outcome.skipped += 1;
                outcome.warnings.push(ParseWarning {
                    origin: origin.to_string(),
                    record_index: Some((idx + 1) as u64),
                    reason: err.to_string(),
                });
                continue;
            }
        };

        let ms_played = row.ms_played.unwrap_or(0).max(0);
        let started_at_utc = ended_at_utc.saturating_sub(ms_played / 1000);
        let album_raw = row
            .master_metadata_album_album_name
            .filter(|s| !s.is_empty());
        let spotify_uri = row.spotify_track_uri.filter(|s| !s.is_empty());

        let source_event_hash = compute_source_event_hash(&HashInput::SpotifyExtended {
            ended_at_utc,
            ms_played,
            track_raw: &track_raw,
            artist_raw: &artist_raw,
            album_raw: album_raw.as_deref(),
            spotify_uri: spotify_uri.as_deref(),
        });

        let artist_norm = normalize_key(&artist_raw);
        let track_norm = normalize_key(&track_raw);

        outcome.events.push(RawEvent {
            id: None,
            source: SourceKind::SpotifyExtended,
            source_event_hash,
            started_at_utc,
            ended_at_utc: Some(ended_at_utc),
            ms_played: Some(ms_played),
            skipped: row.skipped,
            artist_raw,
            album_raw,
            track_raw,
            artist_norm,
            track_norm,
            spotify_uri,
            yt_video_id: None,
            recording_mbid: None,
            release_mbid: None,
            artist_mbid: None,
        });
    }

    Ok(outcome)
}

pub(super) fn parse_spotify_standard<R: Read>(
    origin: &str,
    reader: R,
) -> Result<ParseOutcome, CoreError> {
    let rows: Vec<SpotifyStandardRow> = serde_json::from_reader(reader).map_err(|err| {
        CoreError::Parse(format!("{origin}: invalid Spotify Standard JSON: {err}"))
    })?;

    let mut outcome = ParseOutcome::default();
    let mut seq_counts: HashMap<(i64, i64, String, String), u32> = HashMap::new();

    for (idx, row) in rows.into_iter().enumerate() {
        let Some(track_raw) = row.track_name.filter(|s| !s.is_empty()) else {
            outcome.skipped += 1;
            continue;
        };
        let Some(artist_raw) = row.artist_name.filter(|s| !s.is_empty()) else {
            outcome.skipped += 1;
            continue;
        };
        let Some(end_time_str) = row.end_time else {
            outcome.skipped += 1;
            outcome.warnings.push(ParseWarning {
                origin: origin.to_string(),
                record_index: Some((idx + 1) as u64),
                reason: "missing endTime field".to_string(),
            });
            continue;
        };

        let ended_at_utc = match NaiveDateTime::parse_from_str(&end_time_str, "%Y-%m-%d %H:%M") {
            Ok(dt) => dt.and_utc().timestamp(),
            Err(err) => {
                outcome.skipped += 1;
                outcome.warnings.push(ParseWarning {
                    origin: origin.to_string(),
                    record_index: Some((idx + 1) as u64),
                    reason: format!("invalid endTime '{end_time_str}': {err}"),
                });
                continue;
            }
        };

        let ms_played = row.ms_played.unwrap_or(0).max(0);
        let started_at_utc = ended_at_utc.saturating_sub(ms_played / 1000);

        let key = (
            ended_at_utc,
            ms_played,
            track_raw.clone(),
            artist_raw.clone(),
        );
        let entry = seq_counts.entry(key).or_insert(0);
        let intra_minute_seq = *entry;
        *entry = entry.saturating_add(1);

        let source_event_hash = compute_source_event_hash(&HashInput::SpotifyStandard {
            ended_at_utc,
            ms_played,
            track_raw: &track_raw,
            artist_raw: &artist_raw,
            intra_minute_seq,
        });

        let artist_norm = normalize_key(&artist_raw);
        let track_norm = normalize_key(&track_raw);

        outcome.events.push(RawEvent {
            id: None,
            source: SourceKind::SpotifyStandard,
            source_event_hash,
            started_at_utc,
            ended_at_utc: Some(ended_at_utc),
            ms_played: Some(ms_played),
            skipped: None,
            artist_raw,
            album_raw: None,
            track_raw,
            artist_norm,
            track_norm,
            spotify_uri: None,
            yt_video_id: None,
            recording_mbid: None,
            release_mbid: None,
            artist_mbid: None,
        });
    }

    Ok(outcome)
}
