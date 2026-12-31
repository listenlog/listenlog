use listenlog_core::dto::{ImportBatchReport, ParseWarning};
use listenlog_core::{ProgressEvent, ProgressSink, RawEvent, SourceKind};
use rusqlite::{TransactionBehavior, params};

use crate::error::StoreError;
use crate::{SqliteStore, now_utc_secs};

/// Safety cap for persisted warning rows per batch in `import_warnings`.
pub const MAX_STORED_WARNINGS_PER_BATCH: usize = 1_000;

/// Maximum warning entries serialized inline inside `ImportBatchReport`.
pub const MAX_REPORT_WARNINGS: usize = 50;

impl SqliteStore {
    /// Persists a parsed batch of raw events idempotently inside a `BEGIN IMMEDIATE` transaction.
    ///
    /// Duplicate `(source, source_event_hash)` rows are ignored via `INSERT OR IGNORE`.
    pub fn record_import_batch(
        &mut self,
        source: SourceKind,
        origin: &str,
        events: &[RawEvent],
        events_skipped: u64,
        warnings: &[ParseWarning],
        progress: &dyn ProgressSink,
    ) -> Result<ImportBatchReport, StoreError> {
        let started_at = now_utc_secs();
        let events_read = events.len() as u64;
        let warning_count = warnings.len() as u64;

        progress.emit(ProgressEvent::StageStarted {
            stage: format!("import:{origin}"),
            total: Some(events_read),
        });

        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;

        tx.execute(
            "INSERT INTO import_batches (source, origin, started_at_utc, status)
             VALUES (?1, ?2, ?3, 'running')",
            params![source.as_str(), origin, started_at],
        )?;
        let batch_id = tx.last_insert_rowid();

        let mut inserted: u64 = 0;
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

            for (idx, ev) in events.iter().enumerate() {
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

                if (idx + 1) % 5_000 == 0 {
                    progress.emit(ProgressEvent::Progress {
                        stage: format!("import:{origin}"),
                        current: (idx + 1) as u64,
                        total: Some(events_read),
                        message: None,
                    });
                }
            }
        }

        if !warnings.is_empty() {
            let mut warn_stmt = tx.prepare(
                "INSERT INTO import_warnings (import_batch_id, origin, record_index, reason)
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for w in warnings.iter().take(MAX_STORED_WARNINGS_PER_BATCH) {
                warn_stmt.execute(params![
                    batch_id,
                    &w.origin,
                    w.record_index.map(|n| n as i64),
                    &w.reason,
                ])?;
            }
        }

        let finished_at = now_utc_secs();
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
                finished_at,
                events_read as i64,
                inserted as i64,
                events_skipped as i64,
                warning_count as i64,
                batch_id,
            ],
        )?;

        tx.commit()?;

        progress.emit(ProgressEvent::StageFinished {
            stage: format!("import:{origin}"),
            processed: events_read,
        });

        let earliest_utc = events.iter().map(|e| e.started_at_utc).min();
        let latest_utc = events.iter().map(|e| e.started_at_utc).max();
        Ok(ImportBatchReport {
            batch_id: Some(batch_id),
            source: Some(source),
            origin: origin.to_string(),
            events_read,
            events_inserted: inserted,
            events_skipped,
            warning_count,
            warnings: warnings.iter().take(MAX_REPORT_WARNINGS).cloned().collect(),
            status: "completed".to_string(),
            error: None,
            earliest_utc,
            latest_utc,
            enabled: true,
        })
    }

    /// Records a failed import batch in `import_batches` inside a `BEGIN IMMEDIATE` transaction.
    pub fn record_failed_batch(
        &mut self,
        source: Option<SourceKind>,
        origin: &str,
        error_msg: &str,
    ) -> Result<ImportBatchReport, StoreError> {
        let now = now_utc_secs();
        let source_str = source.map(SourceKind::as_str).unwrap_or("unknown");

        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO import_batches (source, origin, started_at_utc, finished_at_utc, status)
             VALUES (?1, ?2, ?3, ?4, 'failed')",
            params![source_str, origin, now, now],
        )?;
        let batch_id = tx.last_insert_rowid();
        tx.commit()?;

        Ok(ImportBatchReport {
            batch_id: Some(batch_id),
            source,
            origin: origin.to_string(),
            events_read: 0,
            events_inserted: 0,
            events_skipped: 0,
            warning_count: 0,
            warnings: Vec::new(),
            status: "failed".to_string(),
            error: Some(error_msg.to_string()),
            earliest_utc: None,
            latest_utc: None,
            enabled: true,
        })
    }
}
