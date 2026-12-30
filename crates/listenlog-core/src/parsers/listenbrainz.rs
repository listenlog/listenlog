use std::io::{BufRead, BufReader, Read};

use serde::Deserialize;

use crate::dto::ParseWarning;
use crate::error::CoreError;
use crate::hash::{HashInput, compute_source_event_hash};
use crate::model::{RawEvent, SourceKind};
use crate::normalize::normalize_key;

use super::ParseOutcome;

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct LbRow {
    listened_at: Option<i64>,
    track_metadata: LbTrackMetadata,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct LbTrackMetadata {
    artist_name: Option<String>,
    track_name: Option<String>,
    release_name: Option<String>,
    additional_info: LbAdditionalInfo,
    mbid_mapping: LbMbidMapping,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct LbAdditionalInfo {
    duration_ms: Option<i64>,
    duration: Option<i64>,
    recording_mbid: Option<String>,
    release_mbid: Option<String>,
    artist_mbids: Vec<String>,
    spotify_id: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct LbMbidMapping {
    recording_mbid: Option<String>,
    release_mbid: Option<String>,
    artist_mbids: Vec<String>,
}

pub(super) fn parse_listenbrainz_jsonl<R: Read>(
    source: SourceKind,
    origin: &str,
    reader: R,
) -> Result<ParseOutcome, CoreError> {
    let mut outcome = ParseOutcome::default();
    let buf = BufReader::new(reader);

    for (idx, line_res) in buf.lines().enumerate() {
        let record_index = (idx + 1) as u64;
        let line = line_res?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let row: LbRow = match serde_json::from_str(trimmed) {
            Ok(r) => r,
            Err(err) => {
                outcome.skipped += 1;
                outcome.warnings.push(ParseWarning {
                    origin: origin.to_string(),
                    record_index: Some(record_index),
                    reason: format!("invalid JSONL line: {err}"),
                });
                continue;
            }
        };

        let Some(started_at_utc) = row.listened_at else {
            outcome.skipped += 1;
            outcome.warnings.push(ParseWarning {
                origin: origin.to_string(),
                record_index: Some(record_index),
                reason: "missing listened_at".to_string(),
            });
            continue;
        };

        let Some(artist_raw) = row
            .track_metadata
            .artist_name
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
        else {
            outcome.skipped += 1;
            outcome.warnings.push(ParseWarning {
                origin: origin.to_string(),
                record_index: Some(record_index),
                reason: "missing track_metadata.artist_name".to_string(),
            });
            continue;
        };

        let Some(track_raw) = row
            .track_metadata
            .track_name
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
        else {
            outcome.skipped += 1;
            outcome.warnings.push(ParseWarning {
                origin: origin.to_string(),
                record_index: Some(record_index),
                reason: "missing track_metadata.track_name".to_string(),
            });
            continue;
        };

        let album_raw = row
            .track_metadata
            .release_name
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let add = row.track_metadata.additional_info;
        let map = row.track_metadata.mbid_mapping;

        let ms_played = add
            .duration_ms
            .or_else(|| add.duration.map(|secs| secs.saturating_mul(1000)))
            .map(|ms| ms.max(0));

        let recording_mbid =
            non_empty(add.recording_mbid).or_else(|| non_empty(map.recording_mbid));
        let release_mbid = non_empty(add.release_mbid).or_else(|| non_empty(map.release_mbid));
        let artist_mbid = add
            .artist_mbids
            .into_iter()
            .find(|s| !s.trim().is_empty())
            .or_else(|| map.artist_mbids.into_iter().find(|s| !s.trim().is_empty()));
        let spotify_uri = non_empty(add.spotify_id);

        let hash_input = match source {
            SourceKind::Koito => HashInput::Koito {
                started_at_utc,
                track_raw: &track_raw,
                artist_raw: &artist_raw,
                album_raw: album_raw.as_deref(),
            },
            _ => HashInput::Listenbrainz {
                started_at_utc,
                track_raw: &track_raw,
                artist_raw: &artist_raw,
                album_raw: album_raw.as_deref(),
            },
        };
        let source_event_hash = compute_source_event_hash(&hash_input);
        let artist_norm = normalize_key(&artist_raw);
        let track_norm = normalize_key(&track_raw);

        outcome.events.push(RawEvent {
            id: None,
            source,
            source_event_hash,
            started_at_utc,
            ended_at_utc: None,
            ms_played,
            skipped: None,
            artist_raw,
            album_raw,
            track_raw,
            artist_norm,
            track_norm,
            spotify_uri,
            yt_video_id: None,
            recording_mbid,
            release_mbid,
            artist_mbid,
        });
    }

    Ok(outcome)
}

fn non_empty(opt: Option<String>) -> Option<String> {
    opt.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}
