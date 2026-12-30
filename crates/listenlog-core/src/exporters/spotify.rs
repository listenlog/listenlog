use std::io::Write;

use serde::Serialize;

use crate::dto::{CanonicalListen, ExportConfig};
use crate::error::CoreError;

use super::{filter_listens, format_utc_iso};

/// Maximum entries per Spotify Extended JSON chunk inside a single ZIP archive (ADR-0006).
pub const SPOTIFY_CHUNK_SIZE: usize = 100_000;

/// Full Spotify Extended Streaming History JSON object schema for strict downstream parsers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SpotifyExtendedExportRow {
    pub ts: String,
    pub username: Option<String>,
    pub platform: Option<String>,
    pub ms_played: i64,
    pub conn_country: Option<String>,
    pub ip_addr_decrypted: Option<String>,
    pub user_agent_decrypted: Option<String>,
    pub master_metadata_track_name: String,
    pub master_metadata_album_artist_name: String,
    pub master_metadata_album_album_name: Option<String>,
    pub spotify_track_uri: Option<String>,
    pub episode_name: Option<String>,
    pub episode_show_name: Option<String>,
    pub spotify_episode_uri: Option<String>,
    pub audiobook_title: Option<String>,
    pub audiobook_uri: Option<String>,
    pub audiobook_chapter_uri: Option<String>,
    pub audiobook_chapter_title: Option<String>,
    pub reason_start: Option<String>,
    pub reason_end: Option<String>,
    pub shuffle: bool,
    pub skipped: bool,
    pub offline: bool,
    pub offline_timestamp: Option<i64>,
    pub incognito_mode: bool,
}

/// Builds chronologically sorted Spotify Extended / Aurral rows applying `COALESCE` duration semantics.
#[must_use]
pub fn build_spotify_extended_rows(
    listens: &[CanonicalListen],
    config: &ExportConfig,
) -> Vec<SpotifyExtendedExportRow> {
    let filtered = filter_listens(listens, config);
    let mut keyed: Vec<(i64, SpotifyExtendedExportRow)> = filtered
        .into_iter()
        .map(|listen| {
            let effective_ms = listen.ms_played.or(config.default_ms).unwrap_or(0).max(0);
            let ended_at_utc = listen.started_at_utc.saturating_add(effective_ms / 1000);
            let row = SpotifyExtendedExportRow {
                ts: format_utc_iso(ended_at_utc),
                username: None,
                platform: None,
                ms_played: effective_ms,
                conn_country: None,
                ip_addr_decrypted: None,
                user_agent_decrypted: None,
                master_metadata_track_name: listen.track.clone(),
                master_metadata_album_artist_name: listen.artist.clone(),
                master_metadata_album_album_name: listen.album.clone(),
                spotify_track_uri: listen.spotify_uri.clone(),
                episode_name: None,
                episode_show_name: None,
                spotify_episode_uri: None,
                audiobook_title: None,
                audiobook_uri: None,
                audiobook_chapter_uri: None,
                audiobook_chapter_title: None,
                reason_start: None,
                reason_end: None,
                shuffle: false,
                skipped: listen.skipped == Some(true),
                offline: false,
                offline_timestamp: None,
                incognito_mode: false,
            };
            (ended_at_utc, row)
        })
        .collect();

    keyed.sort_by_key(|(ended_ts, _)| *ended_ts);
    keyed.into_iter().map(|(_, row)| row).collect()
}

/// Writes a single Spotify Extended JSON array chunk to `writer`.
pub fn write_spotify_extended_chunk<W: Write>(
    rows: &[SpotifyExtendedExportRow],
    writer: W,
) -> Result<(), CoreError> {
    serde_json::to_writer_pretty(writer, rows).map_err(|err| {
        CoreError::Serialize(format!("failed to serialize Spotify JSON chunk: {err}"))
    })
}
