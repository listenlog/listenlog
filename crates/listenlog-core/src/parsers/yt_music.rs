use std::io::Read;

use serde::Deserialize;

use crate::dto::ParseWarning;
use crate::error::CoreError;
use crate::hash::{HashInput, compute_source_event_hash};
use crate::model::{RawEvent, SourceKind};
use crate::normalize::normalize_key;

use super::{ParseOutcome, parse_rfc3339_utc};

#[derive(Debug, Deserialize)]
struct YtSubtitle {
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct YtWatchRow {
    header: Option<String>,
    title: Option<String>,
    title_url: Option<String>,
    time: Option<String>,
    #[serde(default)]
    subtitles: Vec<YtSubtitle>,
}

pub(super) fn parse_yt_music<R: Read>(origin: &str, reader: R) -> Result<ParseOutcome, CoreError> {
    let rows: Vec<YtWatchRow> = serde_json::from_reader(reader).map_err(|err| {
        CoreError::Parse(format!("{origin}: invalid YouTube Takeout JSON: {err}"))
    })?;

    let mut outcome = ParseOutcome::default();

    for (idx, row) in rows.into_iter().enumerate() {
        if row.header.as_deref() != Some("YouTube Music") {
            outcome.skipped += 1;
            continue;
        }

        let Some(raw_artist) = row
            .subtitles
            .first()
            .and_then(|s| s.name.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            outcome.skipped += 1;
            continue;
        };

        let Some(raw_title) = row
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            outcome.skipped += 1;
            continue;
        };

        let Some(time_str) = row.time else {
            outcome.skipped += 1;
            outcome.warnings.push(ParseWarning {
                origin: origin.to_string(),
                record_index: Some((idx + 1) as u64),
                reason: "missing time field".to_string(),
            });
            continue;
        };

        let started_at_utc = match parse_rfc3339_utc(&time_str) {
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

        let track_raw = raw_title
            .strip_prefix("Watched ")
            .unwrap_or(raw_title)
            .trim()
            .to_string();
        let artist_raw = raw_artist
            .strip_suffix(" - Topic")
            .unwrap_or(raw_artist)
            .trim()
            .to_string();

        if track_raw.is_empty() || artist_raw.is_empty() {
            outcome.skipped += 1;
            continue;
        }

        let yt_video_id = row.title_url.as_deref().and_then(extract_video_id);

        let source_event_hash = compute_source_event_hash(&HashInput::YtMusic {
            started_at_utc,
            track_raw: &track_raw,
            artist_raw: &artist_raw,
            yt_video_id: yt_video_id.as_deref(),
        });

        let artist_norm = normalize_key(&artist_raw);
        let track_norm = normalize_key(&track_raw);

        outcome.events.push(RawEvent {
            id: None,
            source: SourceKind::YtMusic,
            source_event_hash,
            started_at_utc,
            ended_at_utc: None,
            ms_played: None,
            skipped: None,
            artist_raw,
            album_raw: None,
            track_raw,
            artist_norm,
            track_norm,
            spotify_uri: None,
            yt_video_id,
            recording_mbid: None,
            release_mbid: None,
            artist_mbid: None,
        });
    }

    Ok(outcome)
}

fn extract_video_id(url: &str) -> Option<String> {
    let (_, query) = url.split_once('?')?;
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=')
            && k == "v"
            && !v.is_empty()
        {
            return Some(v.to_string());
        }
    }
    None
}
