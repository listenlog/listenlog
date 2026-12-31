use std::collections::BTreeMap;
use std::str::FromStr;

use listenlog_core::SourceKind;
use listenlog_core::dto::{
    CanonicalListen, ExportConfig, LibraryStats, RankedCount, SourceBreakdown,
};
use rusqlite::types::Value as SqlValue;
use rusqlite::{params, params_from_iter};

use crate::SqliteStore;
use crate::error::StoreError;

impl SqliteStore {
    /// Queries canonical listens matching `ExportConfig` (date bounds, provenance source filter,
    /// `exclude_skipped`, and `COALESCE(ms_played, default_ms) >= min_ms`).
    pub fn query_listens_for_export(
        &self,
        config: &ExportConfig,
    ) -> Result<Vec<CanonicalListen>, StoreError> {
        let mut sql = String::from(
            "SELECT l.id, l.started_at_utc, l.ms_played, l.skipped, l.artist, l.album, l.track,
                    l.artist_norm, l.track_norm, l.primary_source, l.source_count,
                    l.spotify_uri, l.yt_video_id, l.recording_mbid, l.release_mbid, l.artist_mbid
             FROM listens l
             WHERE COALESCE(l.ms_played, ?) >= ?",
        );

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

        sql.push_str(" ORDER BY l.started_at_utc ASC, l.id ASC");

        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(bind), |row| {
            let skipped_int: Option<i64> = row.get(3)?;
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, Option<i64>>(2)?,
                skipped_int.map(|v| v != 0),
                row.get::<_, String>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, String>(7)?,
                row.get::<_, String>(8)?,
                row.get::<_, String>(9)?,
                row.get::<_, i64>(10)?,
                row.get::<_, Option<String>>(11)?,
                row.get::<_, Option<String>>(12)?,
                row.get::<_, Option<String>>(13)?,
                row.get::<_, Option<String>>(14)?,
                row.get::<_, Option<String>>(15)?,
            ))
        })?;

        let mut listens = Vec::new();
        for r in rows {
            let (
                id,
                started_at_utc,
                ms_played,
                skipped,
                artist,
                album,
                track,
                artist_norm,
                track_norm,
                primary_source_str,
                source_count,
                spotify_uri,
                yt_video_id,
                recording_mbid,
                release_mbid,
                artist_mbid,
            ) = r?;
            listens.push(CanonicalListen {
                id,
                started_at_utc,
                ms_played,
                skipped,
                artist,
                album,
                track,
                artist_norm,
                track_norm,
                primary_source: SourceKind::from_str(&primary_source_str)?,
                source_count,
                spotify_uri,
                yt_video_id,
                recording_mbid,
                release_mbid,
                artist_mbid,
            });
        }
        Ok(listens)
    }

    /// Computes library summary metrics, per-source breakdown, and top N artists/tracks.
    pub fn query_stats(
        &self,
        from_utc: Option<i64>,
        to_utc: Option<i64>,
        top_n: usize,
    ) -> Result<LibraryStats, StoreError> {
        let bounded = from_utc.is_some() || to_utc.is_some();
        let from_bound = from_utc.unwrap_or(i64::MIN);
        let to_bound = to_utc.unwrap_or(i64::MAX);

        let (
            canonical_listens,
            earliest_utc,
            latest_utc,
            total_ms_played,
            unique_artists,
            unique_tracks,
        ): (u64, Option<i64>, Option<i64>, u64, u64, u64) = if bounded {
            self.conn.query_row(
                "SELECT COUNT(*), MIN(started_at_utc), MAX(started_at_utc),
                        COALESCE(SUM(COALESCE(ms_played, 0)), 0),
                        COUNT(DISTINCT artist_norm),
                        COUNT(DISTINCT artist_norm || char(31) || track_norm)
                 FROM listens
                 WHERE started_at_utc BETWEEN ?1 AND ?2",
                params![from_bound, to_bound],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)? as u64,
                        row.get(1)?,
                        row.get(2)?,
                        row.get::<_, i64>(3)?.max(0) as u64,
                        row.get::<_, i64>(4)? as u64,
                        row.get::<_, i64>(5)? as u64,
                    ))
                },
            )?
        } else {
            self.conn.query_row(
                "SELECT COUNT(*), MIN(started_at_utc), MAX(started_at_utc),
                        COALESCE(SUM(COALESCE(ms_played, 0)), 0),
                        COUNT(DISTINCT artist_norm),
                        COUNT(DISTINCT artist_norm || char(31) || track_norm)
                 FROM listens",
                [],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)? as u64,
                        row.get(1)?,
                        row.get(2)?,
                        row.get::<_, i64>(3)?.max(0) as u64,
                        row.get::<_, i64>(4)? as u64,
                        row.get::<_, i64>(5)? as u64,
                    ))
                },
            )?
        };

        let mut by_source: BTreeMap<SourceKind, (u64, u64)> = BTreeMap::new();
        let mut raw_events = 0u64;
        {
            let sql = if bounded {
                "SELECT source, COUNT(*) FROM raw_events
                 WHERE started_at_utc BETWEEN ?1 AND ?2
                 GROUP BY source"
            } else {
                "SELECT source, COUNT(*) FROM raw_events GROUP BY source"
            };
            let mut stmt = self.conn.prepare(sql)?;
            let mut rows = if bounded {
                stmt.query(params![from_bound, to_bound])?
            } else {
                stmt.query([])?
            };
            while let Some(row) = rows.next()? {
                let src_str: String = row.get(0)?;
                let count = row.get::<_, i64>(1)? as u64;
                let src = SourceKind::from_str(&src_str)?;
                by_source.entry(src).or_default().0 = count;
                raw_events += count;
            }
        }
        {
            let sql = if bounded {
                "SELECT primary_source, COUNT(*) FROM listens
                 WHERE started_at_utc BETWEEN ?1 AND ?2
                 GROUP BY primary_source"
            } else {
                "SELECT primary_source, COUNT(*) FROM listens GROUP BY primary_source"
            };
            let mut stmt = self.conn.prepare(sql)?;
            let mut rows = if bounded {
                stmt.query(params![from_bound, to_bound])?
            } else {
                stmt.query([])?
            };
            while let Some(row) = rows.next()? {
                let src_str: String = row.get(0)?;
                let count = row.get::<_, i64>(1)? as u64;
                let src = SourceKind::from_str(&src_str)?;
                by_source.entry(src).or_default().1 = count;
            }
        }

        let dedupe_ratio = if raw_events == 0 {
            0.0
        } else {
            (raw_events.saturating_sub(canonical_listens)) as f64 / raw_events as f64
        };

        let sources = by_source
            .into_iter()
            .map(|(source, (raw_events, primary_listens))| SourceBreakdown {
                source,
                raw_events,
                primary_listens,
            })
            .collect();

        let top_artists = self.query_top_artists(bounded, from_bound, to_bound, top_n)?;
        let top_tracks = self.query_top_tracks(bounded, from_bound, to_bound, top_n)?;
        let monthly_coverage = self.query_monthly_coverage(from_utc, to_utc)?;

        Ok(LibraryStats {
            raw_events,
            canonical_listens,
            dedupe_ratio,
            total_ms_played,
            unique_artists,
            unique_tracks,
            earliest_utc,
            latest_utc,
            sources,
            monthly_coverage,
            top_artists,
            top_tracks,
        })
    }

    fn query_top_artists(
        &self,
        bounded: bool,
        from_bound: i64,
        to_bound: i64,
        top_n: usize,
    ) -> Result<Vec<RankedCount>, StoreError> {
        let sql = if bounded {
            "SELECT MIN(artist), COUNT(*) AS c, COALESCE(SUM(COALESCE(ms_played, 0)), 0)
             FROM listens
             WHERE started_at_utc BETWEEN ?1 AND ?2
             GROUP BY artist_norm
             ORDER BY c DESC, MIN(artist) ASC
             LIMIT ?3"
        } else {
            "SELECT MIN(artist), COUNT(*) AS c, COALESCE(SUM(COALESCE(ms_played, 0)), 0)
             FROM listens
             GROUP BY artist_norm
             ORDER BY c DESC, MIN(artist) ASC
             LIMIT ?1"
        };
        let mut stmt = self.conn.prepare(sql)?;
        let mut rows = if bounded {
            stmt.query(params![from_bound, to_bound, top_n as i64])?
        } else {
            stmt.query(params![top_n as i64])?
        };
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            out.push(RankedCount {
                label: row.get(0)?,
                secondary: None,
                play_count: row.get::<_, i64>(1)? as u64,
                total_ms: row.get::<_, i64>(2)?.max(0) as u64,
            });
        }
        Ok(out)
    }

    fn query_top_tracks(
        &self,
        bounded: bool,
        from_bound: i64,
        to_bound: i64,
        top_n: usize,
    ) -> Result<Vec<RankedCount>, StoreError> {
        let sql = if bounded {
            "SELECT MIN(track), MIN(artist), COUNT(*) AS c, COALESCE(SUM(COALESCE(ms_played, 0)), 0)
             FROM listens
             WHERE started_at_utc BETWEEN ?1 AND ?2
             GROUP BY artist_norm, track_norm
             ORDER BY c DESC, MIN(track) ASC
             LIMIT ?3"
        } else {
            "SELECT MIN(track), MIN(artist), COUNT(*) AS c, COALESCE(SUM(COALESCE(ms_played, 0)), 0)
             FROM listens
             GROUP BY artist_norm, track_norm
             ORDER BY c DESC, MIN(track) ASC
             LIMIT ?1"
        };
        let mut stmt = self.conn.prepare(sql)?;
        let mut rows = if bounded {
            stmt.query(params![from_bound, to_bound, top_n as i64])?
        } else {
            stmt.query(params![top_n as i64])?
        };
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            out.push(RankedCount {
                label: row.get(0)?,
                secondary: Some(row.get(1)?),
                play_count: row.get::<_, i64>(2)? as u64,
                total_ms: row.get::<_, i64>(3)?.max(0) as u64,
            });
        }
        Ok(out)
    }
}
