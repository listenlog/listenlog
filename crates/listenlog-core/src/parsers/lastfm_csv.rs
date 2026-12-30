use std::io::Read;

use chrono::NaiveDateTime;

use crate::dto::ParseWarning;
use crate::error::CoreError;
use crate::hash::{HashInput, compute_source_event_hash};
use crate::model::{RawEvent, SourceKind};
use crate::normalize::normalize_key;

use super::ParseOutcome;

pub(super) fn parse_lastfm_csv<R: Read>(
    origin: &str,
    reader: R,
) -> Result<ParseOutcome, CoreError> {
    let mut csv_reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .from_reader(reader);

    let mut outcome = ParseOutcome::default();

    for (idx, result) in csv_reader.records().enumerate() {
        let record_index = (idx + 1) as u64;
        let record = match result {
            Ok(r) => r,
            Err(err) => {
                outcome.skipped += 1;
                outcome.warnings.push(ParseWarning {
                    origin: origin.to_string(),
                    record_index: Some(record_index),
                    reason: format!("malformed CSV row: {err}"),
                });
                continue;
            }
        };

        if record.len() < 4 {
            outcome.skipped += 1;
            outcome.warnings.push(ParseWarning {
                origin: origin.to_string(),
                record_index: Some(record_index),
                reason: format!("expected 4 CSV columns, got {}", record.len()),
            });
            continue;
        }

        let artist_raw = record[0].trim();
        let album_raw = record[1].trim();
        let track_raw = record[2].trim();
        let date_str = record[3].trim();

        if idx == 0 && is_csv_header(artist_raw, album_raw, track_raw, date_str) {
            continue;
        }

        if artist_raw.is_empty() || track_raw.is_empty() {
            outcome.skipped += 1;
            outcome.warnings.push(ParseWarning {
                origin: origin.to_string(),
                record_index: Some(record_index),
                reason: "empty artist or track".to_string(),
            });
            continue;
        }

        let Some(started_at_utc) = parse_lastfm_date(date_str) else {
            outcome.skipped += 1;
            outcome.warnings.push(ParseWarning {
                origin: origin.to_string(),
                record_index: Some(record_index),
                reason: format!("invalid Last.fm date '{date_str}'"),
            });
            continue;
        };

        let album_opt = (!album_raw.is_empty()).then(|| album_raw.to_string());
        outcome.events.push(build_lastfm_event(
            started_at_utc,
            artist_raw.to_string(),
            album_opt,
            track_raw.to_string(),
            None,
            None,
            None,
        ));
    }

    Ok(outcome)
}

pub(super) fn build_lastfm_event(
    started_at_utc: i64,
    artist_raw: String,
    album_raw: Option<String>,
    track_raw: String,
    recording_mbid: Option<String>,
    release_mbid: Option<String>,
    artist_mbid: Option<String>,
) -> RawEvent {
    let source_event_hash = compute_source_event_hash(&HashInput::Lastfm {
        started_at_utc,
        track_raw: &track_raw,
        artist_raw: &artist_raw,
    });
    let artist_norm = normalize_key(&artist_raw);
    let track_norm = normalize_key(&track_raw);

    RawEvent {
        id: None,
        source: SourceKind::Lastfm,
        source_event_hash,
        started_at_utc,
        ended_at_utc: None,
        ms_played: None,
        skipped: None,
        artist_raw,
        album_raw,
        track_raw,
        artist_norm,
        track_norm,
        spotify_uri: None,
        yt_video_id: None,
        recording_mbid,
        release_mbid,
        artist_mbid,
    }
}

fn is_csv_header(artist: &str, album: &str, track: &str, date: &str) -> bool {
    artist.eq_ignore_ascii_case("artist")
        && album.eq_ignore_ascii_case("album")
        && track.eq_ignore_ascii_case("track")
        && (date.eq_ignore_ascii_case("date")
            || date.eq_ignore_ascii_case("uts")
            || date.eq_ignore_ascii_case("utc_time"))
}

fn parse_lastfm_date(raw: &str) -> Option<i64> {
    if let Ok(uts) = raw.parse::<i64>() {
        return Some(uts);
    }
    for fmt in ["%d %b %Y %H:%M", "%d %b %Y, %H:%M", "%d %b %Y %H:%M:%S"] {
        if let Ok(dt) = NaiveDateTime::parse_from_str(raw, fmt) {
            return Some(dt.and_utc().timestamp());
        }
    }
    None
}
