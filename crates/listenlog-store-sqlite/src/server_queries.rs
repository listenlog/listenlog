use std::str::FromStr;

use listenlog_core::SourceKind;
use listenlog_core::dto::{
    CanonicalListen, ExportConfig, ListenListItem, ListensPage, MonthlySourceBucket,
};
use rusqlite::types::Value as SqlValue;
use rusqlite::{params, params_from_iter};

use crate::SqliteStore;
use crate::cursor::{KeysetCursor, ListenSortOrder};
use crate::error::StoreError;

/// Filter and pagination parameters for `GET /api/v1/listens`.
#[derive(Debug, Default, Clone)]
pub struct ListenPageFilter {
    pub q: Option<String>,
    pub artist_norm: Option<String>,
    pub sources: Vec<SourceKind>,
    pub from_utc: Option<i64>,
    pub to_utc: Option<i64>,
    pub sort: ListenSortOrder,
    pub cursor: Option<KeysetCursor>,
    pub limit: usize,
}

const LISTEN_SELECT: &str =
    "SELECT l.id, l.started_at_utc, l.ms_played, l.skipped, l.artist, l.album, l.track,
        l.artist_norm, l.track_norm, l.primary_source, l.source_count,
        l.spotify_uri, l.yt_video_id, l.recording_mbid, l.release_mbid, l.artist_mbid
 FROM listens l";

impl SqliteStore {
    /// Queries a keyset-paginated slice of canonical listens for `GET /api/v1/listens`.
    pub fn query_listens_page(&self, filter: &ListenPageFilter) -> Result<ListensPage, StoreError> {
        let limit = filter.limit.clamp(1, 500);
        let mut sql = format!("{LISTEN_SELECT} WHERE 1 = 1");
        let mut bind = Vec::new();
        if let Some(ref q) = filter.q {
            let trimmed = q.trim();
            if !trimmed.is_empty() {
                let pat = format!("%{trimmed}%");
                sql.push_str(
                    " AND (LOWER(l.artist) LIKE LOWER(?) OR LOWER(l.track) LIKE LOWER(?) OR LOWER(COALESCE(l.album, '')) LIKE LOWER(?))",
                );
                bind.push(SqlValue::Text(pat.clone()));
                bind.push(SqlValue::Text(pat.clone()));
                bind.push(SqlValue::Text(pat));
            }
        }
        if let Some(ref artist_norm) = filter.artist_norm {
            sql.push_str(" AND l.artist_norm = ?");
            bind.push(SqlValue::Text(artist_norm.clone()));
        }
        append_sources_and_bounds(
            &mut sql,
            &mut bind,
            &filter.sources,
            filter.from_utc,
            filter.to_utc,
        );
        if let Some(cursor) = filter.cursor {
            let op = match filter.sort {
                ListenSortOrder::StartedAtDesc => "<",
                ListenSortOrder::StartedAtAsc => ">",
            };
            sql.push_str(&format!(
                " AND (l.started_at_utc {op} ? OR (l.started_at_utc = ? AND l.id {op} ?))"
            ));
            bind.push(SqlValue::Integer(cursor.started_at_utc));
            bind.push(SqlValue::Integer(cursor.started_at_utc));
            bind.push(SqlValue::Integer(cursor.id));
        }

        let dir = match filter.sort {
            ListenSortOrder::StartedAtDesc => "DESC",
            ListenSortOrder::StartedAtAsc => "ASC",
        };
        sql.push_str(&format!(
            " ORDER BY l.started_at_utc {dir}, l.id {dir} LIMIT ?"
        ));
        bind.push(SqlValue::Integer((limit + 1) as i64));

        let mut listens = self.run_canonical_listen_query(&sql, bind)?;
        let has_more = listens.len() > limit;
        if has_more {
            listens.truncate(limit);
        }
        let next_cursor = has_more
            .then(|| {
                listens.last().map(|l| {
                    KeysetCursor {
                        started_at_utc: l.started_at_utc,
                        id: l.id,
                    }
                    .encode()
                })
            })
            .flatten();
        let items = listens
            .into_iter()
            .map(|listen| ListenListItem {
                listen,
                album_image_hash: None,
                artist_image_hash: None,
            })
            .collect();
        Ok(ListensPage {
            items,
            next_cursor,
            has_more,
        })
    }

    /// Queries one keyset-paginated chunk of canonical listens for streaming/spooled exports.
    pub fn query_listens_for_export_page(
        &self,
        config: &ExportConfig,
        after: Option<(i64, i64)>,
        limit: usize,
    ) -> Result<Vec<CanonicalListen>, StoreError> {
        let mut sql = format!("{LISTEN_SELECT} WHERE COALESCE(l.ms_played, ?) >= ?");
        let mut bind = vec![
            SqlValue::Integer(config.default_ms.unwrap_or(0)),
            SqlValue::Integer(config.min_ms),
        ];
        if config.exclude_skipped {
            sql.push_str(" AND (l.skipped IS NULL OR l.skipped != 1)");
        }
        append_sources_and_bounds(
            &mut sql,
            &mut bind,
            &config.sources,
            config.from_utc,
            config.to_utc,
        );
        if let Some((ts, id)) = after {
            sql.push_str(" AND (l.started_at_utc > ? OR (l.started_at_utc = ? AND l.id > ?))");
            bind.push(SqlValue::Integer(ts));
            bind.push(SqlValue::Integer(ts));
            bind.push(SqlValue::Integer(id));
        }
        sql.push_str(" ORDER BY l.started_at_utc ASC, l.id ASC LIMIT ?");
        bind.push(SqlValue::Integer(limit.max(1) as i64));

        self.run_canonical_listen_query(&sql, bind)
    }

    /// Computes UTC `YYYY-MM` monthly coverage buckets grouped by `primary_source`.
    pub fn query_monthly_coverage(
        &self,
        from_utc: Option<i64>,
        to_utc: Option<i64>,
    ) -> Result<Vec<MonthlySourceBucket>, StoreError> {
        let bounded = from_utc.is_some() || to_utc.is_some();
        let sql = if bounded {
            "SELECT strftime('%Y-%m', started_at_utc, 'unixepoch') AS ym, primary_source, COUNT(*)
             FROM listens
             WHERE started_at_utc BETWEEN ?1 AND ?2
             GROUP BY ym, primary_source
             ORDER BY ym ASC, primary_source ASC"
        } else {
            "SELECT strftime('%Y-%m', started_at_utc, 'unixepoch') AS ym, primary_source, COUNT(*)
             FROM listens
             GROUP BY ym, primary_source
             ORDER BY ym ASC, primary_source ASC"
        };
        let mut stmt = self.conn.prepare(sql)?;
        let mut rows = if bounded {
            stmt.query(params![
                from_utc.unwrap_or(i64::MIN),
                to_utc.unwrap_or(i64::MAX)
            ])?
        } else {
            stmt.query([])?
        };
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            let month: String = row.get(0)?;
            let src_str: String = row.get(1)?;
            let count = row.get::<_, i64>(2)? as u64;
            out.push(MonthlySourceBucket {
                month,
                source: SourceKind::from_str(&src_str)?,
                count,
            });
        }
        Ok(out)
    }

    fn run_canonical_listen_query(
        &self,
        sql: &str,
        bind: Vec<SqlValue>,
    ) -> Result<Vec<CanonicalListen>, StoreError> {
        let mut stmt = self.conn.prepare(sql)?;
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
        let mut out = Vec::new();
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
                src_str,
                source_count,
                spotify_uri,
                yt_video_id,
                recording_mbid,
                release_mbid,
                artist_mbid,
            ) = r?;
            out.push(CanonicalListen {
                id,
                started_at_utc,
                ms_played,
                skipped,
                artist,
                album,
                track,
                artist_norm,
                track_norm,
                primary_source: SourceKind::from_str(&src_str)?,
                source_count,
                spotify_uri,
                yt_video_id,
                recording_mbid,
                release_mbid,
                artist_mbid,
            });
        }
        Ok(out)
    }
}

fn append_sources_and_bounds(
    sql: &mut String,
    bind: &mut Vec<SqlValue>,
    sources: &[SourceKind],
    from_utc: Option<i64>,
    to_utc: Option<i64>,
) {
    if !sources.is_empty() {
        let placeholders = vec!["?"; sources.len()].join(", ");
        sql.push_str(&format!(
            " AND EXISTS (
                SELECT 1 FROM listen_sources ls
                CROSS JOIN raw_events re ON re.id = ls.raw_event_id
                WHERE ls.listen_id = l.id AND re.source IN ({placeholders})
              )"
        ));
        for src in sources {
            bind.push(SqlValue::Text(src.as_str().to_string()));
        }
    }
    if let Some(from) = from_utc {
        sql.push_str(" AND l.started_at_utc >= ?");
        bind.push(SqlValue::Integer(from));
    }
    if let Some(to) = to_utc {
        sql.push_str(" AND l.started_at_utc <= ?");
        bind.push(SqlValue::Integer(to));
    }
}
