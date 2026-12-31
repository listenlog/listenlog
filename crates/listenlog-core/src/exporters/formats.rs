use std::io::Write;

use serde::Serialize;

use crate::dto::{CanonicalListen, ExportConfig};
use crate::error::CoreError;

use super::{filter_listens, format_utc_iso};

#[derive(Debug, Serialize)]
struct LbExportRow<'a> {
    listened_at: i64,
    track_metadata: LbExportMetadata<'a>,
}

#[derive(Debug, Serialize)]
struct LbExportMetadata<'a> {
    artist_name: &'a str,
    track_name: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    release_name: Option<&'a str>,
    additional_info: LbExportAdditionalInfo<'a>,
}

#[derive(Debug, Serialize)]
struct LbExportAdditionalInfo<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    duration_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    recording_mbid: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    release_mbid: Option<&'a str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    artist_mbids: Vec<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    spotify_id: Option<&'a str>,
}

/// Streams canonical listens as ListenBrainz / Koito JSONL sorted ascending by `listened_at`.
pub fn write_listenbrainz_jsonl<W: Write>(
    listens: &[CanonicalListen],
    config: &ExportConfig,
    mut writer: W,
) -> Result<u64, CoreError> {
    let mut filtered = filter_listens(listens, config);
    filtered.sort_by_key(|l| l.started_at_utc);

    let mut count = 0u64;
    for listen in filtered {
        let artist_mbids = listen.artist_mbid.as_deref().into_iter().collect();
        let row = LbExportRow {
            listened_at: listen.started_at_utc,
            track_metadata: LbExportMetadata {
                artist_name: &listen.artist,
                track_name: &listen.track,
                release_name: listen.album.as_deref(),
                additional_info: LbExportAdditionalInfo {
                    duration_ms: listen.ms_played.or(config.default_ms),
                    recording_mbid: listen.recording_mbid.as_deref(),
                    release_mbid: listen.release_mbid.as_deref(),
                    artist_mbids,
                    spotify_id: listen.spotify_uri.as_deref(),
                },
            },
        };
        serde_json::to_writer(&mut writer, &row).map_err(|err| {
            CoreError::Serialize(format!("failed to serialize ListenBrainz JSONL: {err}"))
        })?;
        writer.write_all(b"\n")?;
        count += 1;
    }

    writer.flush()?;
    Ok(count)
}

/// Streams canonical listens as UTF-8 CSV with the canonical header row (SPEC-ARCHITECTURE §6).
pub fn write_csv<W: Write>(
    listens: &[CanonicalListen],
    config: &ExportConfig,
    writer: W,
) -> Result<u64, CoreError> {
    let mut filtered = filter_listens(listens, config);
    filtered.sort_by_key(|l| l.started_at_utc);

    let mut csv_writer = csv::Writer::from_writer(writer);
    csv_writer
        .write_record([
            "started_at_utc",
            "started_at_iso",
            "ms_played",
            "artist",
            "album",
            "track",
            "primary_source",
            "source_count",
            "spotify_uri",
            "recording_mbid",
        ])
        .map_err(|err| CoreError::Serialize(format!("failed to write CSV header: {err}")))?;

    let mut count = 0u64;
    for listen in filtered {
        let ms_str = listen
            .ms_played
            .or(config.default_ms)
            .map(|ms| ms.to_string())
            .unwrap_or_default();
        csv_writer
            .write_record([
                listen.started_at_utc.to_string(),
                format_utc_iso(listen.started_at_utc),
                ms_str,
                listen.artist.clone(),
                listen.album.clone().unwrap_or_default(),
                listen.track.clone(),
                listen.primary_source.as_str().to_string(),
                listen.source_count.to_string(),
                listen.spotify_uri.clone().unwrap_or_default(),
                listen.recording_mbid.clone().unwrap_or_default(),
            ])
            .map_err(|err| CoreError::Serialize(format!("failed to write CSV row: {err}")))?;
        count += 1;
    }

    csv_writer
        .flush()
        .map_err(|err| CoreError::Serialize(format!("failed to flush CSV: {err}")))?;
    Ok(count)
}

/// Writes canonical listens as a JSON array of `CanonicalListen` DTOs.
pub fn write_json<W: Write>(
    listens: &[CanonicalListen],
    config: &ExportConfig,
    writer: W,
) -> Result<u64, CoreError> {
    let mut filtered = filter_listens(listens, config);
    filtered.sort_by_key(|l| l.started_at_utc);
    let count = filtered.len() as u64;

    serde_json::to_writer_pretty(writer, &filtered)
        .map_err(|err| CoreError::Serialize(format!("failed to serialize JSON export: {err}")))?;
    Ok(count)
}

/// Writes the standard 4-column Last.fm raw CSV header (`artist,album,track,uts`).
pub fn write_lastfm_raw_csv_header<W: Write>(writer: W) -> Result<(), CoreError> {
    let mut csv_writer = csv::Writer::from_writer(writer);
    csv_writer
        .write_record(["artist", "album", "track", "uts"])
        .map_err(|err| {
            CoreError::Serialize(format!("failed to write Last.fm CSV header: {err}"))
        })?;
    csv_writer.flush().map_err(|err| {
        CoreError::Serialize(format!("failed to flush Last.fm CSV header: {err}"))
    })?;
    Ok(())
}

/// Appends one chunk of raw Last.fm events as standard 4-column Last.fm CSV (`artist,album,track,uts`).
pub fn write_lastfm_raw_csv_chunk<W: Write>(
    chunk: &[CanonicalListen],
    writer: W,
) -> Result<u64, CoreError> {
    let mut csv_writer = csv::Writer::from_writer(writer);
    let mut count = 0u64;
    for listen in chunk {
        csv_writer
            .write_record([
                listen.artist.as_str(),
                listen.album.as_deref().unwrap_or(""),
                listen.track.as_str(),
                &listen.started_at_utc.to_string(),
            ])
            .map_err(|err| {
                CoreError::Serialize(format!("failed to write Last.fm CSV row: {err}"))
            })?;
        count += 1;
    }
    csv_writer
        .flush()
        .map_err(|err| CoreError::Serialize(format!("failed to flush Last.fm CSV chunk: {err}")))?;
    Ok(count)
}
