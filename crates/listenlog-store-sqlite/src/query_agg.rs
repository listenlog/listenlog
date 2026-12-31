use std::str::FromStr;

use listenlog_core::dto::{
    ArtistAggregate, CanonicalListen, ListenProvenance, RawEventSummary, TrackAggregate,
};
use listenlog_core::{MatchReason, SourceKind};
use rusqlite::types::Value as SqlValue;
use rusqlite::{params, params_from_iter};

use crate::SqliteStore;
use crate::error::StoreError;
use crate::phase1b::ListenQueryFilter;

impl SqliteStore {
    /// Aggregates canonical listens by `(artist_norm, track_norm)`, ranked by play count descending.
    pub fn query_tracks(
        &self,
        filter: &ListenQueryFilter,
    ) -> Result<Vec<TrackAggregate>, StoreError> {
        let mut sql = String::from(
            "SELECT MIN(l.artist), MIN(l.track), COUNT(*) AS c,
                    COALESCE(SUM(COALESCE(l.ms_played, 0)), 0),
                    MIN(l.started_at_utc), MAX(l.started_at_utc)
             FROM listens l
             WHERE 1 = 1",
        );
        let mut bind = push_common_filters(&mut sql, filter, true);
        let limit = if filter.limit == 0 { 25 } else { filter.limit };
        sql.push_str(
            " GROUP BY l.artist_norm, l.track_norm
              ORDER BY c DESC, MIN(l.artist) ASC, MIN(l.track) ASC
              LIMIT ?",
        );
        bind.push(SqlValue::Integer(limit as i64));

        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(bind), |row| {
            Ok(TrackAggregate {
                artist: row.get(0)?,
                track: row.get(1)?,
                play_count: row.get::<_, i64>(2)? as u64,
                total_ms: row.get(3)?,
                first_played_utc: row.get(4)?,
                last_played_utc: row.get(5)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Aggregates canonical listens by `artist_norm`, ranked by play count descending.
    pub fn query_artists(
        &self,
        filter: &ListenQueryFilter,
    ) -> Result<Vec<ArtistAggregate>, StoreError> {
        let mut sql = String::from(
            "SELECT MIN(l.artist), COUNT(*) AS c, COUNT(DISTINCT l.track_norm),
                    COALESCE(SUM(COALESCE(l.ms_played, 0)), 0),
                    MIN(l.started_at_utc), MAX(l.started_at_utc)
             FROM listens l
             WHERE 1 = 1",
        );
        let mut bind = push_common_filters(&mut sql, filter, false);
        let limit = if filter.limit == 0 { 25 } else { filter.limit };
        sql.push_str(" GROUP BY l.artist_norm ORDER BY c DESC, MIN(l.artist) ASC LIMIT ?");
        bind.push(SqlValue::Integer(limit as i64));

        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(bind), |row| {
            Ok(ArtistAggregate {
                artist: row.get(0)?,
                play_count: row.get::<_, i64>(1)? as u64,
                unique_tracks: row.get::<_, i64>(2)? as u64,
                total_ms: row.get(3)?,
                first_played_utc: row.get(4)?,
                last_played_utc: row.get(5)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Loads a canonical listen and all contributing raw source provenance records.
    pub fn query_listen_provenance(
        &self,
        listen_id: i64,
    ) -> Result<Option<ListenProvenance>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, started_at_utc, ms_played, skipped, artist, album, track,
                    artist_norm, track_norm, primary_source, source_count,
                    spotify_uri, yt_video_id, recording_mbid, release_mbid, artist_mbid
             FROM listens WHERE id = ?1",
        )?;
        let mut rows = stmt.query(params![listen_id])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        let skipped_int: Option<i64> = row.get(3)?;
        let src_str: String = row.get(9)?;
        let listen = CanonicalListen {
            id: row.get(0)?,
            started_at_utc: row.get(1)?,
            ms_played: row.get(2)?,
            skipped: skipped_int.map(|v| v != 0),
            artist: row.get(4)?,
            album: row.get(5)?,
            track: row.get(6)?,
            artist_norm: row.get(7)?,
            track_norm: row.get(8)?,
            primary_source: SourceKind::from_str(&src_str)?,
            source_count: row.get(10)?,
            spotify_uri: row.get(11)?,
            yt_video_id: row.get(12)?,
            recording_mbid: row.get(13)?,
            release_mbid: row.get(14)?,
            artist_mbid: row.get(15)?,
        };

        let sources = self.load_listen_sources(listen_id)?;
        Ok(Some(ListenProvenance { listen, sources }))
    }

    /// Loads the most recent merged listens (`source_count > 1`) with their source records.
    pub fn query_merged_listens(&self, limit: usize) -> Result<Vec<ListenProvenance>, StoreError> {
        self.query_merged_listens_filtered(None, limit, 0)
    }

    /// Counts merged listens (`source_count > 1`) matching an optional full-DB search string.
    pub fn count_merged_listens(&self, search: Option<&str>) -> Result<u64, StoreError> {
        let mut sql = String::from("SELECT COUNT(*) FROM listens l WHERE l.source_count > 1");
        let mut bind = Vec::new();
        if let Some(q) = search.map(str::trim).filter(|s| !s.is_empty()) {
            let pat = format!("%{q}%");
            sql.push_str(
                " AND (LOWER(l.artist) LIKE LOWER(?) OR LOWER(l.track) LIKE LOWER(?) OR LOWER(COALESCE(l.album, '')) LIKE LOWER(?))",
            );
            bind.push(SqlValue::Text(pat.clone()));
            bind.push(SqlValue::Text(pat.clone()));
            bind.push(SqlValue::Text(pat));
        }
        let count: i64 = self
            .conn
            .query_row(&sql, params_from_iter(bind), |row| row.get(0))?;
        Ok(count.max(0) as u64)
    }

    /// Loads merged listens (`source_count > 1`) matching an optional full-DB search string with pagination.
    pub fn query_merged_listens_filtered(
        &self,
        search: Option<&str>,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<ListenProvenance>, StoreError> {
        let mut sql = String::from("SELECT l.id FROM listens l WHERE l.source_count > 1");
        let mut bind = Vec::new();
        if let Some(q) = search.map(str::trim).filter(|s| !s.is_empty()) {
            let pat = format!("%{q}%");
            sql.push_str(
                " AND (LOWER(l.artist) LIKE LOWER(?) OR LOWER(l.track) LIKE LOWER(?) OR LOWER(COALESCE(l.album, '')) LIKE LOWER(?))",
            );
            bind.push(SqlValue::Text(pat.clone()));
            bind.push(SqlValue::Text(pat.clone()));
            bind.push(SqlValue::Text(pat));
        }
        sql.push_str(" ORDER BY l.started_at_utc DESC, l.id DESC LIMIT ? OFFSET ?");
        bind.push(SqlValue::Integer(limit as i64));
        bind.push(SqlValue::Integer(offset as i64));

        let mut stmt = self.conn.prepare(&sql)?;
        let ids: Vec<i64> = stmt
            .query_map(params_from_iter(bind), |row| row.get(0))?
            .collect::<Result<Vec<_>, _>>()?;
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(prov) = self.query_listen_provenance(id)? {
                out.push(prov);
            }
        }
        Ok(out)
    }

    fn load_listen_sources(&self, listen_id: i64) -> Result<Vec<RawEventSummary>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT r.id, r.source, r.started_at_utc, r.ended_at_utc, r.ms_played,
                    r.artist_raw, r.album_raw, r.track_raw, ls.match_reason, ls.delta_secs
             FROM listen_sources ls
             JOIN raw_events r ON r.id = ls.raw_event_id
             WHERE ls.listen_id = ?1
             ORDER BY CASE WHEN ls.match_reason = 'primary' THEN 0 ELSE 1 END,
                      r.started_at_utc ASC, r.id ASC",
        )?;
        let rows = stmt.query_map(params![listen_id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, Option<i64>>(3)?,
                row.get::<_, Option<i64>>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, String>(7)?,
                row.get::<_, String>(8)?,
                row.get::<_, i64>(9)?,
            ))
        })?;

        let mut sources = Vec::new();
        for r in rows {
            let (
                id,
                source_str,
                started_at_utc,
                ended_at_utc,
                ms_played,
                artist_raw,
                album_raw,
                track_raw,
                reason_str,
                delta_secs,
            ) = r?;
            sources.push(RawEventSummary {
                id,
                source: SourceKind::from_str(&source_str)?,
                started_at_utc,
                ended_at_utc,
                ms_played,
                artist_raw,
                album_raw,
                track_raw,
                match_reason: MatchReason::from_str(&reason_str)?,
                delta_secs,
            });
        }
        Ok(sources)
    }
}

fn push_common_filters(
    sql: &mut String,
    filter: &ListenQueryFilter,
    include_track: bool,
) -> Vec<SqlValue> {
    let mut bind = Vec::new();
    if let Some(ref artist) = filter.artist {
        sql.push_str(" AND LOWER(l.artist) LIKE LOWER(?)");
        bind.push(SqlValue::Text(format!("%{artist}%")));
    }
    if include_track && let Some(ref track) = filter.track {
        sql.push_str(" AND LOWER(l.track) LIKE LOWER(?)");
        bind.push(SqlValue::Text(format!("%{track}%")));
    }
    if let Some(ref q) = filter.search {
        let trimmed = q.trim();
        if !trimmed.is_empty() {
            let pat = format!("%{trimmed}%");
            if include_track {
                sql.push_str(
                    " AND (LOWER(l.artist) LIKE LOWER(?) OR LOWER(l.track) LIKE LOWER(?) OR LOWER(COALESCE(l.album, '')) LIKE LOWER(?))",
                );
                bind.push(SqlValue::Text(pat.clone()));
                bind.push(SqlValue::Text(pat.clone()));
                bind.push(SqlValue::Text(pat));
            } else {
                sql.push_str(" AND LOWER(l.artist) LIKE LOWER(?)");
                bind.push(SqlValue::Text(pat));
            }
        }
    }
    if let Some(src) = filter.source {
        sql.push_str(
            " AND EXISTS (
                SELECT 1 FROM listen_sources ls
                CROSS JOIN raw_events re ON re.id = ls.raw_event_id
                WHERE ls.listen_id = l.id AND re.source = ?
              )",
        );
        bind.push(SqlValue::Text(src.as_str().to_string()));
    }
    if let Some(from) = filter.from_utc {
        sql.push_str(" AND l.started_at_utc >= ?");
        bind.push(SqlValue::Integer(from));
    }
    if let Some(to) = filter.to_utc {
        sql.push_str(" AND l.started_at_utc <= ?");
        bind.push(SqlValue::Integer(to));
    }
    bind
}
