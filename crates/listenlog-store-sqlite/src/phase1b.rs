use std::path::Path;
use std::str::FromStr;

use listenlog_core::dto::{CanonicalListen, DoctorReport, ParseWarning};
use listenlog_core::{RawEvent, SourceKind};
use rusqlite::types::Value as SqlValue;
use rusqlite::{TransactionBehavior, params, params_from_iter};

use crate::error::StoreError;
use crate::import::MAX_STORED_WARNINGS_PER_BATCH;
use crate::{SqliteStore, now_utc_secs};

/// Persisted cursor state for a `(source, account)` pair in `sync_state`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SyncStateRow {
    pub forward_cursor_ts_utc: Option<i64>,
    pub backfill_to_ts_utc: Option<i64>,
    pub backfill_complete: bool,
}

/// Filter parameters for `listenlog query` and TUI search/pagination.
#[derive(Debug, Default, Clone)]
pub struct ListenQueryFilter {
    pub artist: Option<String>,
    pub track: Option<String>,
    /// Case-insensitive substring matched against artist, track, or album.
    pub search: Option<String>,
    pub source: Option<SourceKind>,
    pub from_utc: Option<i64>,
    pub to_utc: Option<i64>,
    pub limit: usize,
    pub offset: usize,
}

impl SqliteStore {
    /// Reads the saved `sync_state` cursor for `(source, account)`, if any.
    pub fn read_sync_state(
        &self,
        source: SourceKind,
        account: &str,
    ) -> Result<Option<SyncStateRow>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT forward_cursor_ts_utc, backfill_to_ts_utc, backfill_complete
             FROM sync_state
             WHERE source = ?1 AND account = ?2",
        )?;
        let mut rows = stmt.query(params![source.as_str(), account])?;
        if let Some(row) = rows.next()? {
            let complete: i64 = row.get(2)?;
            Ok(Some(SyncStateRow {
                forward_cursor_ts_utc: row.get(0)?,
                backfill_to_ts_utc: row.get(1)?,
                backfill_complete: complete != 0,
            }))
        } else {
            Ok(None)
        }
    }

    /// Opens a single `'running'` `import_batches` row for a multi-page remote sync run.
    pub fn begin_sync_batch(
        &mut self,
        source: SourceKind,
        account: &str,
    ) -> Result<i64, StoreError> {
        let now = now_utc_secs();
        let origin = format!("sync:{source}:{account}");
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO import_batches (source, origin, started_at_utc, status)
             VALUES (?1, ?2, ?3, 'running')",
            params![source.as_str(), &origin, now],
        )?;
        let batch_id = tx.last_insert_rowid();
        tx.commit()?;
        Ok(batch_id)
    }

    /// Finalizes a sync run's `import_batches` row; drops empty no-op batches on success.
    pub fn finish_sync_batch(&mut self, batch_id: i64, succeeded: bool) -> Result<(), StoreError> {
        let now = now_utc_secs();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (events_read, warning_count): (i64, i64) = tx.query_row(
            "SELECT events_read, warning_count FROM import_batches WHERE id = ?1",
            params![batch_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if succeeded && events_read == 0 && warning_count == 0 {
            tx.execute(
                "DELETE FROM import_batches WHERE id = ?1",
                params![batch_id],
            )?;
        } else {
            let status = if succeeded { "completed" } else { "failed" };
            tx.execute(
                "UPDATE import_batches SET finished_at_utc = ?1, status = ?2 WHERE id = ?3",
                params![now, status, batch_id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Atomically commits a fetched sync page's raw events, warnings, and updated `sync_state`
    /// inside a single `BEGIN IMMEDIATE` transaction (ADR-0005).
    pub fn commit_sync_page(
        &mut self,
        source: SourceKind,
        account: &str,
        events: &[RawEvent],
        events_skipped: u64,
        warnings: &[ParseWarning],
        state: &SyncStateRow,
    ) -> Result<u64, StoreError> {
        self.commit_sync_page_into_batch(
            None,
            source,
            account,
            events,
            events_skipped,
            warnings,
            state,
        )
    }

    /// Atomically commits a fetched sync page into an existing `'running'` batch (if `batch_id`
    /// is `Some`) or a standalone completed batch (if `None`), updating `sync_state` in the same
    /// `BEGIN IMMEDIATE` transaction (ADR-0005).
    #[allow(clippy::too_many_arguments)]
    pub fn commit_sync_page_into_batch(
        &mut self,
        existing_batch_id: Option<i64>,
        source: SourceKind,
        account: &str,
        events: &[RawEvent],
        events_skipped: u64,
        warnings: &[ParseWarning],
        state: &SyncStateRow,
    ) -> Result<u64, StoreError> {
        let now = now_utc_secs();
        let origin = format!("sync:{source}:{account}");

        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;

        let mut inserted = 0u64;
        if !events.is_empty() || !warnings.is_empty() {
            let (batch_id, standalone) = match existing_batch_id {
                Some(id) => (id, false),
                None => {
                    tx.execute(
                        "INSERT INTO import_batches (source, origin, started_at_utc, status)
                         VALUES (?1, ?2, ?3, 'running')",
                        params![source.as_str(), &origin, now],
                    )?;
                    (tx.last_insert_rowid(), true)
                }
            };

            {
                let mut stmt = tx.prepare(
                    "INSERT OR IGNORE INTO raw_events (
                        source, source_event_hash, import_batch_id,
                        started_at_utc, ended_at_utc, ms_played, skipped,
                        artist_raw, album_raw, track_raw, artist_norm, track_norm,
                        spotify_uri, yt_video_id, recording_mbid, release_mbid, artist_mbid
                    ) VALUES (
                        ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17
                    )",
                )?;
                for ev in events {
                    let changed = stmt.execute(params![
                        ev.source.as_str(),
                        &ev.source_event_hash,
                        batch_id,
                        ev.started_at_utc,
                        ev.ended_at_utc,
                        ev.ms_played,
                        ev.skipped.map(i64::from),
                        &ev.artist_raw,
                        &ev.album_raw,
                        &ev.track_raw,
                        &ev.artist_norm,
                        &ev.track_norm,
                        &ev.spotify_uri,
                        &ev.yt_video_id,
                        &ev.recording_mbid,
                        &ev.release_mbid,
                        &ev.artist_mbid,
                    ])?;
                    inserted += changed as u64;
                }
            }

            if !warnings.is_empty() {
                let stored_so_far: i64 = tx.query_row(
                    "SELECT COUNT(*) FROM import_warnings WHERE import_batch_id = ?1",
                    params![batch_id],
                    |r| r.get(0),
                )?;
                let remaining =
                    MAX_STORED_WARNINGS_PER_BATCH.saturating_sub(stored_so_far.max(0) as usize);
                if remaining > 0 {
                    let mut wstmt = tx.prepare(
                        "INSERT INTO import_warnings (import_batch_id, origin, record_index, reason)
                         VALUES (?1, ?2, ?3, ?4)",
                    )?;
                    for w in warnings.iter().take(remaining) {
                        wstmt.execute(params![
                            batch_id,
                            &w.origin,
                            w.record_index.map(|n| n as i64),
                            &w.reason,
                        ])?;
                    }
                }
            }

            if standalone {
                tx.execute(
                    "UPDATE import_batches
                     SET finished_at_utc = ?1,
                         events_read = ?2,
                         events_inserted = ?3,
                         events_skipped = ?4,
                         warning_count = ?5,
                         status = 'completed'
                     WHERE id = ?6",
                    params![
                        now,
                        events.len() as i64,
                        inserted as i64,
                        events_skipped as i64,
                        warnings.len() as i64,
                        batch_id,
                    ],
                )?;
            } else {
                tx.execute(
                    "UPDATE import_batches
                     SET events_read = events_read + ?1,
                         events_inserted = events_inserted + ?2,
                         events_skipped = events_skipped + ?3,
                         warning_count = warning_count + ?4
                     WHERE id = ?5",
                    params![
                        events.len() as i64,
                        inserted as i64,
                        events_skipped as i64,
                        warnings.len() as i64,
                        batch_id,
                    ],
                )?;
            }
        }

        tx.execute(
            "INSERT INTO sync_state (
                source, account, forward_cursor_ts_utc, backfill_to_ts_utc,
                backfill_complete, updated_at_utc
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(source, account) DO UPDATE SET
                forward_cursor_ts_utc = excluded.forward_cursor_ts_utc,
                backfill_to_ts_utc = excluded.backfill_to_ts_utc,
                backfill_complete = excluded.backfill_complete,
                updated_at_utc = excluded.updated_at_utc",
            params![
                source.as_str(),
                account,
                state.forward_cursor_ts_utc,
                state.backfill_to_ts_utc,
                i64::from(state.backfill_complete),
                now,
            ],
        )?;

        tx.commit()?;
        Ok(inserted)
    }

    /// Counts total canonical listens matching `filter` across the full database.
    pub fn count_listens(&self, filter: &ListenQueryFilter) -> Result<u64, StoreError> {
        let mut sql = String::from("SELECT COUNT(*) FROM listens l WHERE 1 = 1");
        let bind = append_listen_where(&mut sql, filter);
        let count: i64 = self
            .conn
            .query_row(&sql, params_from_iter(bind), |row| row.get(0))?;
        Ok(count.max(0) as u64)
    }

    /// Queries canonical listens matching case-insensitive substring filters, ordered `started_at_utc DESC`.
    pub fn query_listens(
        &self,
        filter: &ListenQueryFilter,
    ) -> Result<Vec<CanonicalListen>, StoreError> {
        let mut sql = String::from(
            "SELECT l.id, l.started_at_utc, l.ms_played, l.skipped, l.artist, l.album, l.track,
                    l.artist_norm, l.track_norm, l.primary_source, l.source_count,
                    l.spotify_uri, l.yt_video_id, l.recording_mbid, l.release_mbid, l.artist_mbid
             FROM listens l
             WHERE 1 = 1",
        );
        let mut bind = append_listen_where(&mut sql, filter);

        let limit = if filter.limit == 0 { 50 } else { filter.limit };
        sql.push_str(" ORDER BY l.started_at_utc DESC, l.id DESC LIMIT ? OFFSET ?");
        bind.push(SqlValue::Integer(limit as i64));
        bind.push(SqlValue::Integer(filter.offset as i64));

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

    /// Runs `PRAGMA integrity_check`, inspects WAL size, orphaned `raw_events`, and stale `import_batches`.
    pub fn run_doctor(&self, db_path: Option<&Path>) -> Result<DoctorReport, StoreError> {
        let mut stmt = self.conn.prepare("PRAGMA integrity_check")?;
        let integrity_messages: Vec<String> = stmt
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        let ok = integrity_messages.len() == 1 && integrity_messages[0] == "ok";

        let schema_version = self.schema_version()?;

        let wal_bytes = db_path
            .map(|p| {
                let mut os = p.as_os_str().to_os_string();
                os.push("-wal");
                std::fs::metadata(os).map(|m| m.len()).unwrap_or(0)
            })
            .unwrap_or(0);

        let orphaned_raw_events: u64 = self.conn.query_row(
            "SELECT COUNT(*) FROM raw_events r
             JOIN import_batches b ON b.id = r.import_batch_id
             WHERE b.enabled = 1
               AND NOT EXISTS (
                   SELECT 1 FROM listen_sources ls WHERE ls.raw_event_id = r.id
               )",
            [],
            |row| row.get::<_, i64>(0),
        )? as u64;

        let stale_running_batches: u64 = self.conn.query_row(
            "SELECT COUNT(*) FROM import_batches WHERE status = 'running'",
            [],
            |row| row.get::<_, i64>(0),
        )? as u64;

        Ok(DoctorReport {
            ok,
            integrity_messages,
            schema_version,
            wal_bytes,
            orphaned_raw_events,
            stale_running_batches,
        })
    }
}

fn append_listen_where(sql: &mut String, filter: &ListenQueryFilter) -> Vec<SqlValue> {
    let mut bind = Vec::new();
    if let Some(ref artist) = filter.artist {
        sql.push_str(" AND LOWER(l.artist) LIKE LOWER(?)");
        bind.push(SqlValue::Text(format!("%{artist}%")));
    }
    if let Some(ref track) = filter.track {
        sql.push_str(" AND LOWER(l.track) LIKE LOWER(?)");
        bind.push(SqlValue::Text(format!("%{track}%")));
    }
    if let Some(ref q) = filter.search {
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
