use listenlog_core::dto::{CanonicalListen, ExportConfig, ExportPreview};
use listenlog_core::{ExportFormat, SourceKind};
use rusqlite::types::Value as SqlValue;
use rusqlite::{params, params_from_iter};

use crate::SqliteStore;
use crate::error::StoreError;

impl SqliteStore {
    /// Counts canonical listens matching `ExportConfig` and estimates serialized output bytes.
    pub fn query_export_preview(&self, config: &ExportConfig) -> Result<ExportPreview, StoreError> {
        let mut sql =
            String::from("SELECT COUNT(*) FROM listens l WHERE COALESCE(l.ms_played, ?) >= ?");
        let mut bind: Vec<SqlValue> = vec![
            SqlValue::Integer(config.default_ms.unwrap_or(0)),
            SqlValue::Integer(config.min_ms),
        ];

        if let Some(from) = config.from_utc {
            sql.push_str(" AND l.started_at_utc >= ?");
            bind.push(SqlValue::Integer(from));
        }
        if let Some(to) = config.to_utc {
            sql.push_str(" AND l.started_at_utc <= ?");
            bind.push(SqlValue::Integer(to));
        }
        if config.exclude_skipped {
            sql.push_str(" AND (l.skipped IS NULL OR l.skipped != 1)");
        }
        if !config.sources.is_empty() {
            let placeholders = vec!["?"; config.sources.len()].join(", ");
            sql.push_str(&format!(
                " AND EXISTS (
                    SELECT 1 FROM listen_sources ls
                    CROSS JOIN raw_events re ON re.id = ls.raw_event_id
                    WHERE ls.listen_id = l.id AND re.source IN ({placeholders})
                  )"
            ));
            for src in &config.sources {
                bind.push(SqlValue::Text(src.as_str().to_string()));
            }
        }

        let count: u64 = self
            .conn
            .query_row(&sql, params_from_iter(bind), |r| r.get::<_, i64>(0))?
            as u64;

        // Empirical bytes-per-listen estimates for each format (ZIP reflects deflate compression).
        let bytes_per_listen: u64 = match config.format {
            ExportFormat::Aurral | ExportFormat::SpotifyExtended => 115,
            ExportFormat::Listenbrainz | ExportFormat::Koito => 260,
            ExportFormat::Csv => 135,
            ExportFormat::Json => 310,
        };

        Ok(ExportPreview {
            listens_count: count,
            estimated_bytes: count.saturating_mul(bytes_per_listen),
        })
    }

    /// Returns a lightweight fingerprint of `listens` + `raw_events` for export cache freshness.
    pub fn query_library_stamp(&self) -> Result<String, StoreError> {
        let (count, max_id, sum_src, max_ts): (i64, i64, i64, i64) = self.conn.query_row(
            "SELECT COUNT(*), COALESCE(MAX(id), 0), COALESCE(SUM(source_count), 0),
                    COALESCE(MAX(started_at_utc), 0)
             FROM listens",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;
        let raw_count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM raw_events", [], |r| r.get(0))?;
        Ok(format!("{count}:{max_id}:{sum_src}:{max_ts}:{raw_count}"))
    }

    /// Counts unmerged raw events for a single synced service (`idx_raw_events_source_started`).
    pub fn query_raw_events_export_count(&self, source: SourceKind) -> Result<u64, StoreError> {
        let count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM raw_events WHERE source = ?1",
            params![source.as_str()],
            |r| r.get(0),
        )?;
        Ok(count.max(0) as u64)
    }

    /// Keyset-paginated read of unmerged `raw_events` for a single synced service.
    pub fn query_raw_events_for_export_page(
        &self,
        source: SourceKind,
        after: Option<(i64, i64)>,
        limit: usize,
    ) -> Result<Vec<CanonicalListen>, StoreError> {
        let (sql, bind): (&str, Vec<SqlValue>) = if let Some((ts, id)) = after {
            (
                "SELECT id, started_at_utc, ms_played, skipped, artist_raw, album_raw, track_raw,
                        artist_norm, track_norm, spotify_uri, yt_video_id, recording_mbid,
                        release_mbid, artist_mbid
                 FROM raw_events
                 WHERE source = ?1 AND (started_at_utc > ?2 OR (started_at_utc = ?3 AND id > ?4))
                 ORDER BY started_at_utc ASC, id ASC
                 LIMIT ?5",
                vec![
                    SqlValue::Text(source.as_str().to_string()),
                    SqlValue::Integer(ts),
                    SqlValue::Integer(ts),
                    SqlValue::Integer(id),
                    SqlValue::Integer(limit.max(1) as i64),
                ],
            )
        } else {
            (
                "SELECT id, started_at_utc, ms_played, skipped, artist_raw, album_raw, track_raw,
                        artist_norm, track_norm, spotify_uri, yt_video_id, recording_mbid,
                        release_mbid, artist_mbid
                 FROM raw_events
                 WHERE source = ?1
                 ORDER BY started_at_utc ASC, id ASC
                 LIMIT ?2",
                vec![
                    SqlValue::Text(source.as_str().to_string()),
                    SqlValue::Integer(limit.max(1) as i64),
                ],
            )
        };

        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map(params_from_iter(bind), |row| {
            let skipped_int: Option<i64> = row.get(3)?;
            Ok(CanonicalListen {
                id: row.get(0)?,
                started_at_utc: row.get(1)?,
                ms_played: row.get(2)?,
                skipped: skipped_int.map(|v| v != 0),
                artist: row.get(4)?,
                album: row.get(5)?,
                track: row.get(6)?,
                artist_norm: row.get(7)?,
                track_norm: row.get(8)?,
                primary_source: source,
                source_count: 1,
                spotify_uri: row.get(9)?,
                yt_video_id: row.get(10)?,
                recording_mbid: row.get(11)?,
                release_mbid: row.get(12)?,
                artist_mbid: row.get(13)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }
}
