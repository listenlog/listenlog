use std::str::FromStr;

use listenlog_core::dto::DedupeReport;
use listenlog_core::{
    DedupeConfig, DedupeOverride, NORMALIZATION_VERSION, OverrideAction, ProgressEvent,
    ProgressSink, RawEvent, SourceKind, deduplicate, normalize_key,
};
use rusqlite::{TransactionBehavior, params};

use crate::error::StoreError;
use crate::{SqliteStore, write_dedupe_meta};

impl SqliteStore {
    /// Read-only dry-run deduplication preview that can safely execute on a `ReadPool` connection.
    pub fn preview_dedupe(
        &self,
        config: DedupeConfig,
        show_samples: usize,
    ) -> Result<DedupeReport, StoreError> {
        let stored_norm_ver = self
            .read_meta_i64("normalization_version")?
            .unwrap_or(NORMALIZATION_VERSION as i64);
        let mut events = self.load_all_raw_events()?;
        if stored_norm_ver < NORMALIZATION_VERSION as i64 {
            for ev in &mut events {
                ev.artist_norm = normalize_key(&ev.artist_raw);
                ev.track_norm = normalize_key(&ev.track_raw);
            }
        }
        let overrides = self.load_dedupe_overrides()?;
        let output = deduplicate(&events, &overrides, config, show_samples);
        Ok(DedupeReport {
            config,
            dry_run: true,
            defaults_saved: false,
            raw_events_scanned: output.raw_events_scanned,
            canonical_listens: output.listens.len() as u64,
            duplicates_merged: output.duplicates_merged,
            samples: output.samples,
            reason_counts: output.reason_counts,
            delta_histogram: output.delta_histogram,
        })
    }

    /// Executes the single deterministic full-rebuild deduplication path (ADR-0004).
    ///
    /// When `dry_run` is `true`, computes the report without mutating `listens`, `listen_sources`,
    /// or `db_meta`. When `save_defaults` is `true` (and `!dry_run`), persists `config` into `db_meta`.
    pub fn run_dedupe(
        &mut self,
        config: DedupeConfig,
        dry_run: bool,
        save_defaults: bool,
        show_samples: usize,
        progress: &dyn ProgressSink,
    ) -> Result<DedupeReport, StoreError> {
        progress.emit(ProgressEvent::StageStarted {
            stage: "dedupe".to_string(),
            total: None,
        });

        let stored_norm_ver = self
            .read_meta_i64("normalization_version")?
            .unwrap_or(NORMALIZATION_VERSION as i64);
        let needs_renorm = stored_norm_ver < NORMALIZATION_VERSION as i64;

        let mut events = self.load_all_raw_events()?;
        if needs_renorm {
            for ev in &mut events {
                ev.artist_norm = normalize_key(&ev.artist_raw);
                ev.track_norm = normalize_key(&ev.track_raw);
            }
        }

        let overrides = self.load_dedupe_overrides()?;
        let output = deduplicate(&events, &overrides, config, show_samples);

        if !dry_run {
            let tx = self
                .conn
                .transaction_with_behavior(TransactionBehavior::Immediate)?;

            if needs_renorm {
                let mut upd = tx.prepare(
                    "UPDATE raw_events SET artist_norm = ?1, track_norm = ?2 WHERE id = ?3",
                )?;
                for ev in &events {
                    if let Some(id) = ev.id {
                        upd.execute(params![&ev.artist_norm, &ev.track_norm, id])?;
                    }
                }
                tx.execute(
                    "INSERT INTO db_meta (key, value) VALUES ('normalization_version', ?1)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    [NORMALIZATION_VERSION.to_string()],
                )?;
            }

            tx.execute("DELETE FROM listens", [])?;

            {
                let mut ins_listen = tx.prepare(
                    "INSERT INTO listens (
                        started_at_utc, ms_played, skipped, artist, album, track,
                        artist_norm, track_norm, primary_source, source_count,
                        spotify_uri, yt_video_id, recording_mbid, release_mbid, artist_mbid
                    ) VALUES (
                        ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15
                    )",
                )?;
                let mut ins_src = tx.prepare(
                    "INSERT INTO listen_sources (listen_id, raw_event_id, match_reason, delta_secs)
                     VALUES (?1, ?2, ?3, ?4)",
                )?;

                let total = output.listens.len() as u64;
                for (idx, item) in output.listens.iter().enumerate() {
                    let l = &item.listen;
                    ins_listen.execute(params![
                        l.started_at_utc,
                        l.ms_played,
                        l.skipped.map(i64::from),
                        &l.artist,
                        &l.album,
                        &l.track,
                        &l.artist_norm,
                        &l.track_norm,
                        l.primary_source.as_str(),
                        l.source_count,
                        &l.spotify_uri,
                        &l.yt_video_id,
                        &l.recording_mbid,
                        &l.release_mbid,
                        &l.artist_mbid,
                    ])?;
                    let listen_id = tx.last_insert_rowid();

                    for src in &item.sources {
                        ins_src.execute(params![
                            listen_id,
                            src.raw_event_id,
                            src.match_reason.as_str(),
                            src.delta_secs,
                        ])?;
                    }

                    if (idx + 1) % 5_000 == 0 {
                        progress.emit(ProgressEvent::Progress {
                            stage: "dedupe".to_string(),
                            current: (idx + 1) as u64,
                            total: Some(total),
                            message: None,
                        });
                    }
                }
            }

            if save_defaults {
                write_dedupe_meta(&tx, config)?;
            }

            tx.commit()?;
        }

        progress.emit(ProgressEvent::StageFinished {
            stage: "dedupe".to_string(),
            processed: output.raw_events_scanned,
        });

        Ok(DedupeReport {
            config,
            dry_run,
            defaults_saved: !dry_run && save_defaults,
            raw_events_scanned: output.raw_events_scanned,
            canonical_listens: output.listens.len() as u64,
            duplicates_merged: output.duplicates_merged,
            samples: output.samples,
            reason_counts: output.reason_counts,
            delta_histogram: output.delta_histogram,
        })
    }

    fn load_all_raw_events(&self) -> Result<Vec<RawEvent>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT r.id, r.source, r.source_event_hash, r.started_at_utc, r.ended_at_utc,
                    r.ms_played, r.skipped, r.artist_raw, r.album_raw, r.track_raw,
                    r.artist_norm, r.track_norm, r.spotify_uri, r.yt_video_id,
                    r.recording_mbid, r.release_mbid, r.artist_mbid
             FROM raw_events r
             JOIN import_batches b ON b.id = r.import_batch_id
             WHERE b.enabled = 1
             ORDER BY r.started_at_utc ASC, r.id ASC",
        )?;

        let rows = stmt.query_map([], |row| {
            let source_str: String = row.get(1)?;
            let skipped_int: Option<i64> = row.get(6)?;
            Ok((
                row.get::<_, i64>(0)?,
                source_str,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, Option<i64>>(4)?,
                row.get::<_, Option<i64>>(5)?,
                skipped_int.map(|v| v != 0),
                row.get::<_, String>(7)?,
                row.get::<_, Option<String>>(8)?,
                row.get::<_, String>(9)?,
                row.get::<_, String>(10)?,
                row.get::<_, String>(11)?,
                row.get::<_, Option<String>>(12)?,
                row.get::<_, Option<String>>(13)?,
                row.get::<_, Option<String>>(14)?,
                row.get::<_, Option<String>>(15)?,
                row.get::<_, Option<String>>(16)?,
            ))
        })?;

        let mut events = Vec::new();
        for r in rows {
            let (
                id,
                source_str,
                source_event_hash,
                started_at_utc,
                ended_at_utc,
                ms_played,
                skipped,
                artist_raw,
                album_raw,
                track_raw,
                artist_norm,
                track_norm,
                spotify_uri,
                yt_video_id,
                recording_mbid,
                release_mbid,
                artist_mbid,
            ) = r?;
            let source = SourceKind::from_str(&source_str)?;
            events.push(RawEvent {
                id: Some(id),
                source,
                source_event_hash,
                started_at_utc,
                ended_at_utc,
                ms_played,
                skipped,
                artist_raw,
                album_raw,
                track_raw,
                artist_norm,
                track_norm,
                spotify_uri,
                yt_video_id,
                recording_mbid,
                release_mbid,
                artist_mbid,
            });
        }
        Ok(events)
    }

    fn load_dedupe_overrides(&self) -> Result<Vec<DedupeOverride>, StoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT raw_event_id_a, raw_event_id_b, action FROM dedupe_overrides")?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;

        let mut out = Vec::new();
        for row in rows {
            let (a, b, action_str) = row?;
            let action = match action_str.as_str() {
                "force_merge" => OverrideAction::ForceMerge,
                "force_split" => OverrideAction::ForceSplit,
                other => {
                    return Err(StoreError::InvalidData(format!(
                        "unknown dedupe_override action: {other}"
                    )));
                }
            };
            out.push(DedupeOverride {
                raw_event_id_a: a,
                raw_event_id_b: b,
                action,
            });
        }
        Ok(out)
    }
}
