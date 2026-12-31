use std::io::Write;

use serde::Serialize;

use crate::dto::{CanonicalListen, ExportConfig};
use crate::error::CoreError;

use super::{filter_listens, format_utc_iso};

/// Canonical CSV header row matching SPEC-ARCHITECTURE §6.
pub const CSV_HEADERS: [&str; 10] = [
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
];

#[derive(Debug, Serialize)]
struct LbChunkRow<'a> {
    listened_at: i64,
    track_metadata: LbChunkMetadata<'a>,
}

#[derive(Debug, Serialize)]
struct LbChunkMetadata<'a> {
    artist_name: &'a str,
    track_name: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    release_name: Option<&'a str>,
    additional_info: LbChunkAdditionalInfo<'a>,
}

#[derive(Debug, Serialize)]
struct LbChunkAdditionalInfo<'a> {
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

/// Appends one keyset-ordered chunk of listens as ListenBrainz / Koito JSONL lines.
pub fn write_listenbrainz_jsonl_chunk<W: Write>(
    chunk: &[CanonicalListen],
    config: &ExportConfig,
    mut writer: W,
) -> Result<u64, CoreError> {
    let mut count = 0u64;
    for listen in filter_listens(chunk, config) {
        let artist_mbids = listen.artist_mbid.as_deref().into_iter().collect();
        let row = LbChunkRow {
            listened_at: listen.started_at_utc,
            track_metadata: LbChunkMetadata {
                artist_name: &listen.artist,
                track_name: &listen.track,
                release_name: listen.album.as_deref(),
                additional_info: LbChunkAdditionalInfo {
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

/// Writes the canonical CSV header row once at the beginning of a streaming CSV export.
pub fn write_csv_header<W: Write>(writer: W) -> Result<(), CoreError> {
    let mut csv_writer = csv::Writer::from_writer(writer);
    csv_writer
        .write_record(CSV_HEADERS)
        .map_err(|err| CoreError::Serialize(format!("failed to write CSV header: {err}")))?;
    csv_writer
        .flush()
        .map_err(|err| CoreError::Serialize(format!("failed to flush CSV header: {err}")))?;
    Ok(())
}

/// Appends one keyset-ordered chunk of listens as CSV rows (without repeating the header).
pub fn write_csv_chunk<W: Write>(
    chunk: &[CanonicalListen],
    config: &ExportConfig,
    writer: W,
) -> Result<u64, CoreError> {
    let mut csv_writer = csv::WriterBuilder::new()
        .has_headers(false)
        .from_writer(writer);
    let mut count = 0u64;
    for listen in filter_listens(chunk, config) {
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
        .map_err(|err| CoreError::Serialize(format!("failed to flush CSV chunk: {err}")))?;
    Ok(count)
}

/// Incremental streaming JSON array writer for chunked `CanonicalListen` HTTP exports.
pub struct JsonArrayStreamWriter<W: Write> {
    writer: W,
    started: bool,
    count: u64,
}

impl<W: Write> JsonArrayStreamWriter<W> {
    #[must_use]
    pub fn new(writer: W) -> Self {
        Self {
            writer,
            started: false,
            count: 0,
        }
    }

    pub fn write_chunk(
        &mut self,
        chunk: &[CanonicalListen],
        config: &ExportConfig,
    ) -> Result<u64, CoreError> {
        if !self.started {
            self.writer.write_all(b"[")?;
            self.started = true;
        }
        let mut added = 0u64;
        for listen in filter_listens(chunk, config) {
            if self.count > 0 {
                self.writer.write_all(b",")?;
            }
            serde_json::to_writer(&mut self.writer, listen).map_err(|err| {
                CoreError::Serialize(format!("failed to serialize JSON listen: {err}"))
            })?;
            self.count += 1;
            added += 1;
        }
        self.writer.flush()?;
        Ok(added)
    }

    pub fn finish(mut self) -> Result<(W, u64), CoreError> {
        if !self.started {
            self.writer.write_all(b"[]")?;
        } else {
            self.writer.write_all(b"]")?;
        }
        self.writer.flush()?;
        Ok((self.writer, self.count))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exporters::{write_csv, write_listenbrainz_jsonl};
    use crate::model::{ExportFormat, SourceKind};

    fn sample_listen(id: i64, ts: i64) -> CanonicalListen {
        CanonicalListen {
            id,
            started_at_utc: ts,
            ms_played: Some(180_000),
            skipped: Some(false),
            artist: format!("Artist {id}"),
            album: Some(format!("Album {id}")),
            track: format!("Track {id}"),
            artist_norm: format!("artist {id}"),
            track_norm: format!("track {id}"),
            primary_source: SourceKind::SpotifyExtended,
            source_count: 1,
            spotify_uri: None,
            yt_video_id: None,
            recording_mbid: None,
            release_mbid: None,
            artist_mbid: None,
        }
    }

    #[test]
    fn chunked_csv_and_jsonl_match_full_slice_and_json_array_parses() {
        let listens = vec![
            sample_listen(1, 1_700_000_000),
            sample_listen(2, 1_700_000_500),
        ];
        let cfg = ExportConfig::for_format(ExportFormat::Csv);

        let mut full_csv = Vec::new();
        write_csv(&listens, &cfg, &mut full_csv).unwrap();
        let mut chunk_csv = Vec::new();
        write_csv_header(&mut chunk_csv).unwrap();
        write_csv_chunk(&listens[..1], &cfg, &mut chunk_csv).unwrap();
        write_csv_chunk(&listens[1..], &cfg, &mut chunk_csv).unwrap();
        assert_eq!(full_csv, chunk_csv);

        let mut full_jsonl = Vec::new();
        write_listenbrainz_jsonl(&listens, &cfg, &mut full_jsonl).unwrap();
        let mut chunk_jsonl = Vec::new();
        write_listenbrainz_jsonl_chunk(&listens[..1], &cfg, &mut chunk_jsonl).unwrap();
        write_listenbrainz_jsonl_chunk(&listens[1..], &cfg, &mut chunk_jsonl).unwrap();
        assert_eq!(full_jsonl, chunk_jsonl);

        let mut jw = JsonArrayStreamWriter::new(Vec::new());
        jw.write_chunk(&listens[..1], &cfg).unwrap();
        jw.write_chunk(&listens[1..], &cfg).unwrap();
        let (buf, count) = jw.finish().unwrap();
        assert_eq!(count, 2);
        let parsed: Vec<CanonicalListen> = serde_json::from_slice(&buf).unwrap();
        assert_eq!(parsed, listens);
    }
}
