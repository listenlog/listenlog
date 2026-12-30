use std::io::Read;

use serde_json::Value;

use crate::dto::ParseWarning;
use crate::error::CoreError;

use super::ParseOutcome;
use super::lastfm_csv::build_lastfm_event;

pub(super) fn parse_lastfm_json<R: Read>(
    origin: &str,
    reader: R,
) -> Result<ParseOutcome, CoreError> {
    let root: Value = serde_json::from_reader(reader)
        .map_err(|err| CoreError::Parse(format!("{origin}: invalid Last.fm JSON: {err}")))?;

    let tracks: Vec<&Value> = if let Some(arr) = root.as_array() {
        arr.iter().collect()
    } else if let Some(t) = root.get("recenttracks").and_then(|rt| rt.get("track")) {
        if let Some(arr) = t.as_array() {
            arr.iter().collect()
        } else if t.is_object() {
            vec![t]
        } else {
            Vec::new()
        }
    } else {
        return Err(CoreError::Parse(format!(
            "{origin}: unrecognized Last.fm JSON structure"
        )));
    };

    let mut outcome = ParseOutcome::default();

    for (idx, item) in tracks.into_iter().enumerate() {
        let record_index = (idx + 1) as u64;
        if item
            .get("@attr")
            .and_then(|a| a.get("nowplaying"))
            .and_then(Value::as_str)
            == Some("true")
        {
            outcome.skipped += 1;
            continue;
        }

        let Some(track_raw) = item
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            outcome.skipped += 1;
            outcome.warnings.push(ParseWarning {
                origin: origin.to_string(),
                record_index: Some(record_index),
                reason: "missing track name".to_string(),
            });
            continue;
        };

        let Some(artist_raw) = extract_text(item.get("artist")) else {
            outcome.skipped += 1;
            outcome.warnings.push(ParseWarning {
                origin: origin.to_string(),
                record_index: Some(record_index),
                reason: "missing artist name".to_string(),
            });
            continue;
        };

        let Some(started_at_utc) = extract_uts(item.get("date")) else {
            outcome.skipped += 1;
            outcome.warnings.push(ParseWarning {
                origin: origin.to_string(),
                record_index: Some(record_index),
                reason: "missing or invalid date.uts".to_string(),
            });
            continue;
        };

        let album_raw = extract_text(item.get("album"));
        let recording_mbid = extract_non_empty(item.get("mbid"));
        let artist_mbid = item
            .get("artist")
            .and_then(|a| extract_non_empty(a.get("mbid")));
        let release_mbid = item
            .get("album")
            .and_then(|a| extract_non_empty(a.get("mbid")));

        outcome.events.push(build_lastfm_event(
            started_at_utc,
            artist_raw,
            album_raw,
            track_raw.to_string(),
            recording_mbid,
            release_mbid,
            artist_mbid,
        ));
    }

    Ok(outcome)
}

fn extract_text(val: Option<&Value>) -> Option<String> {
    let v = val?;
    if let Some(s) = v.as_str() {
        let trimmed = s.trim();
        return (!trimmed.is_empty()).then(|| trimmed.to_string());
    }
    v.get("#text")
        .or_else(|| v.get("name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

fn extract_non_empty(val: Option<&Value>) -> Option<String> {
    val.and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

fn extract_uts(date_val: Option<&Value>) -> Option<i64> {
    let uts = date_val?.get("uts")?;
    if let Some(n) = uts.as_i64() {
        return Some(n);
    }
    uts.as_str()?.trim().parse::<i64>().ok()
}
