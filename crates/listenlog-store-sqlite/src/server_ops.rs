use std::str::FromStr;

use listenlog_core::SourceKind;
use listenlog_core::dto::{ImportBatchReport, ParseWarning};
use rusqlite::{TransactionBehavior, params};

use crate::error::StoreError;
use crate::import::MAX_REPORT_WARNINGS;
use crate::phase1b::SyncStateRow;
use crate::{SqliteStore, now_utc_secs};

/// Persisted `sync_state` row including source, account, and last-updated timestamp.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredSyncState {
    pub source: SourceKind,
    pub account: String,
    pub state: SyncStateRow,
    pub updated_at_utc: i64,
}

impl SqliteStore {
    /// Returns `(raw_events_count, canonical_listens_count)` for `GET /api/v1/health`.
    pub fn query_health_counts(&self) -> Result<(u64, u64), StoreError> {
        let raw: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM raw_events", [], |r| r.get(0))?;
        let listens: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM listens", [], |r| r.get(0))?;
        Ok((raw.max(0) as u64, listens.max(0) as u64))
    }

    /// Marks any stale `import_batches` stuck in `'running'` as `'failed'` on server startup.
    pub fn mark_stale_running_batches_failed(&mut self) -> Result<u64, StoreError> {
        let now = now_utc_secs();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let changed = tx.execute(
            "UPDATE import_batches SET status = 'failed', finished_at_utc = ?1 WHERE status = 'running'",
            params![now],
        )?;
        tx.commit()?;
        Ok(changed as u64)
    }

    /// Counts enabled `raw_events` not referenced in `listen_sources` (for startup orphan recovery).
    pub fn count_orphaned_raw_events(&self) -> Result<u64, StoreError> {
        let count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM raw_events r
             JOIN import_batches b ON b.id = r.import_batch_id
             WHERE b.enabled = 1
               AND NOT EXISTS (SELECT 1 FROM listen_sources ls WHERE ls.raw_event_id = r.id)",
            [],
            |r| r.get(0),
        )?;
        Ok(count.max(0) as u64)
    }

    /// Lists all `sync_state` rows ordered by source and account.
    pub fn list_sync_states(&self) -> Result<Vec<StoredSyncState>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT source, account, forward_cursor_ts_utc, backfill_to_ts_utc,
                    backfill_complete, updated_at_utc
             FROM sync_state
             ORDER BY source ASC, account ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<i64>>(2)?,
                row.get::<_, Option<i64>>(3)?,
                row.get::<_, i64>(4)? != 0,
                row.get::<_, i64>(5)?,
            ))
        })?;
        let mut out = Vec::new();
        for r in rows {
            let (
                src_str,
                account,
                forward_cursor_ts_utc,
                backfill_to_ts_utc,
                backfill_complete,
                updated_at_utc,
            ) = r?;
            out.push(StoredSyncState {
                source: SourceKind::from_str(&src_str)?,
                account,
                state: SyncStateRow {
                    forward_cursor_ts_utc,
                    backfill_to_ts_utc,
                    backfill_complete,
                },
                updated_at_utc,
            });
        }
        Ok(out)
    }

    /// Lists recent `import_batches` (newest first) with bounded inline warnings and date spans.
    ///
    /// Uses `idx_raw_events_batch_started` for O(log N) per-batch date ranges and skips
    /// querying `import_warnings` when `warning_count == 0`.
    pub fn query_import_batches(&self, limit: usize) -> Result<Vec<ImportBatchReport>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT b.id, b.source, b.origin, b.events_read, b.events_inserted,
                    b.events_skipped, b.warning_count, b.status,
                    (SELECT MIN(re.started_at_utc) FROM raw_events re WHERE re.import_batch_id = b.id),
                    (SELECT MAX(re.started_at_utc) FROM raw_events re WHERE re.import_batch_id = b.id),
                    b.enabled
             FROM import_batches b
             ORDER BY b.id DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit.clamp(1, 5000) as i64], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)? as u64,
                row.get::<_, i64>(4)? as u64,
                row.get::<_, i64>(5)? as u64,
                row.get::<_, i64>(6)? as u64,
                row.get::<_, String>(7)?,
                row.get::<_, Option<i64>>(8)?,
                row.get::<_, Option<i64>>(9)?,
                row.get::<_, i64>(10)? != 0,
            ))
        })?;

        let mut warn_stmt = self.conn.prepare(
            "SELECT origin, record_index, reason
             FROM import_warnings
             WHERE import_batch_id = ?1
             ORDER BY id ASC
             LIMIT ?2",
        )?;

        let mut reports = Vec::new();
        for r in rows {
            let (
                id,
                src_str,
                origin,
                events_read,
                events_inserted,
                events_skipped,
                warning_count,
                status,
                earliest_utc,
                latest_utc,
                enabled,
            ) = r?;
            let warnings = if warning_count > 0 {
                warn_stmt
                    .query_map(params![id, MAX_REPORT_WARNINGS as i64], |w| {
                        Ok(ParseWarning {
                            origin: w.get(0)?,
                            record_index: w.get::<_, Option<i64>>(1)?.map(|n| n as u64),
                            reason: w.get(2)?,
                        })
                    })?
                    .collect::<Result<Vec<_>, _>>()?
            } else {
                Vec::new()
            };
            reports.push(ImportBatchReport {
                batch_id: Some(id),
                source: SourceKind::from_str(&src_str).ok(),
                origin,
                events_read,
                events_inserted,
                events_skipped,
                warning_count,
                warnings,
                status,
                error: None,
                earliest_utc,
                latest_utc,
                enabled,
            });
        }
        Ok(reports)
    }
}
