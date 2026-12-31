use listenlog_core::dto::{ImportBatchReport, ParseWarning};
use listenlog_core::{ProgressEvent, ProgressSink, RawEvent, SourceKind};
use rusqlite::{TransactionBehavior, params};

use crate::error::StoreError;
use crate::import::{MAX_REPORT_WARNINGS, MAX_STORED_WARNINGS_PER_BATCH};
use crate::{SqliteStore, now_utc_secs};

impl SqliteStore {
    /// Commits a parsed import batch in `chunk_size`-row `BEGIN IMMEDIATE` transactions so
    /// long server uploads do not starve live scrobbles on the single writer actor.
    #[allow(clippy::too_many_arguments)]
    pub fn record_import_batch_chunked(
        &mut self,
        source: SourceKind,
        origin: &str,
        events: &[RawEvent],
        events_skipped: u64,
        warnings: &[ParseWarning],
        chunk_size: usize,
        progress: &dyn ProgressSink,
    ) -> Result<ImportBatchReport, StoreError> {
        let started_at = now_utc_secs();
        let events_read = events.len() as u64;
        let warning_count = warnings.len() as u64;
        let step = chunk_size.max(500);

        progress.emit(ProgressEvent::StageStarted {
            stage: format!("import:{origin}"),
            total: Some(events_read),
        });

        let batch_id = {
            let tx = self
                .conn
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            tx.execute(
                "INSERT INTO import_batches (source, origin, started_at_utc, status)
                 VALUES (?1, ?2, ?3, 'running')",
                params![source.as_str(), origin, started_at],
            )?;
            let id = tx.last_insert_rowid();
            tx.commit()?;
            id
        };

        let mut inserted = 0u64;
        let mut processed = 0u64;
        for chunk in events.chunks(step) {
            let tx = self
                .conn
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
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
                for ev in chunk {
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
            tx.commit()?;
            processed += chunk.len() as u64;
            progress.emit(ProgressEvent::Progress {
                stage: format!("import:{origin}"),
                current: processed,
                total: Some(events_read),
                message: None,
            });
        }

        let finished_at = now_utc_secs();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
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
        tx.execute(
            "UPDATE import_batches
             SET finished_at_utc = ?1, events_read = ?2, events_inserted = ?3,
                 events_skipped = ?4, warning_count = ?5, status = 'completed'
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
}
