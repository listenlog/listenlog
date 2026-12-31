use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use listenlog_core::dto::{ExportConfig, ProgressEvent};
use listenlog_core::exporters::{
    JsonArrayStreamWriter, write_csv_chunk, write_csv_header, write_lastfm_raw_csv_chunk,
    write_lastfm_raw_csv_header, write_listenbrainz_jsonl_chunk,
};
use listenlog_core::{ExportFormat, ProgressSink, SourceKind};
use listenlog_io::{IoError, spool_export_zip_pages};

use crate::AppState;
use crate::exports_store::{
    StoredArtifactMeta, describe_config, enforce_fifo_cap, exports_dir, format_extension,
    write_meta_atomic,
};
use crate::scrobble::now_utc_secs;

const EXPORT_PAGE_SIZE: usize = 5_000;

#[allow(clippy::too_many_arguments)]
pub(crate) async fn run_export_task(
    state: Arc<AppState>,
    cfg: ExportConfig,
    raw_source: Option<SourceKind>,
    fingerprint: String,
    library_stamp: String,
    total_est: u64,
    cancel: Arc<AtomicBool>,
    sink: crate::jobs::JobProgressSink,
) -> Result<StoredArtifactMeta, String> {
    let dir = exports_dir(&state.config.db_path);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let (filename, label) = describe_config(&cfg, raw_source.is_some());
    let (ext, _) = format_extension(cfg.format);
    let now = now_utc_secs();
    let id = format!("{fingerprint}-{now}");
    let data_file = format!("{id}.{ext}");
    let tmp_path = dir.join(format!("{data_file}.tmp"));
    let final_path = dir.join(&data_file);

    sink.emit(ProgressEvent::StageStarted {
        stage: "export".to_string(),
        total: Some(total_est),
    });

    let written = match cfg.format {
        ExportFormat::Aurral | ExportFormat::SpotifyExtended => {
            write_zip_artifact(&state, &cfg, &tmp_path, total_est, &label, &cancel, sink).await?
        }
        _ => {
            write_flat_artifact(
                &state, &cfg, raw_source, &tmp_path, total_est, &label, &cancel, sink,
            )
            .await?
        }
    };

    if cancel.load(Ordering::SeqCst) {
        let _ = fs::remove_file(&tmp_path);
        return Err("Export cancelled".to_string());
    }

    fs::rename(&tmp_path, &final_path).map_err(|e| e.to_string())?;
    let byte_size = fs::metadata(&final_path).map_err(|e| e.to_string())?.len();
    let meta = StoredArtifactMeta {
        id,
        fingerprint,
        library_stamp,
        format: cfg.format,
        filename,
        data_file,
        label,
        listens_count: written,
        byte_size,
        created_at_utc: now,
    };
    write_meta_atomic(&dir, &meta).map_err(|e| format!("{e:?}"))?;
    enforce_fifo_cap(&dir);
    Ok(meta)
}

async fn write_zip_artifact(
    state: &Arc<AppState>,
    cfg: &ExportConfig,
    tmp_path: &Path,
    total_est: u64,
    label: &str,
    cancel: &Arc<AtomicBool>,
    sink: crate::jobs::JobProgressSink,
) -> Result<u64, String> {
    let read_pool = state.read_pool.clone();
    let cfg_clone = cfg.clone();
    let cancel_bg = Arc::clone(cancel);
    let label_bg = label.to_string();
    let dest = tmp_path.to_path_buf();

    tokio::task::spawn_blocking(move || {
        let rt = tokio::runtime::Handle::current();
        let mut processed = 0u64;
        let (tmp, listens_exported) = spool_export_zip_pages(&cfg_clone, |after| {
            if cancel_bg.load(Ordering::SeqCst) {
                return Err(IoError::Api("Export cancelled".to_string()));
            }
            let pool = read_pool.clone();
            let c = cfg_clone.clone();
            let page = rt
                .block_on(pool.run(move |store| {
                    store.query_listens_for_export_page(&c, after, EXPORT_PAGE_SIZE)
                }))
                .map_err(|err| IoError::Api(format!("export query failed: {err:?}")))?;
            processed += page.len() as u64;
            sink.emit(ProgressEvent::Progress {
                stage: "export".to_string(),
                current: processed,
                total: Some(total_est.max(processed)),
                message: Some(label_bg.clone()),
            });
            Ok(page)
        })
        .map_err(|e| e.to_string())?;
        fs::copy(tmp.path(), &dest).map_err(|e| e.to_string())?;
        Ok(listens_exported)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[allow(clippy::too_many_arguments)]
async fn write_flat_artifact(
    state: &Arc<AppState>,
    cfg: &ExportConfig,
    raw_source: Option<SourceKind>,
    tmp_path: &Path,
    total_est: u64,
    label: &str,
    cancel: &Arc<AtomicBool>,
    sink: crate::jobs::JobProgressSink,
) -> Result<u64, String> {
    let file = File::create(tmp_path).map_err(|e| e.to_string())?;
    let mut writer = BufWriter::new(file);
    let is_lastfm_raw_csv =
        cfg.format == ExportFormat::Csv && raw_source == Some(SourceKind::Lastfm);
    if cfg.format == ExportFormat::Csv {
        if is_lastfm_raw_csv {
            write_lastfm_raw_csv_header(&mut writer).map_err(|e| e.to_string())?;
        } else {
            write_csv_header(&mut writer).map_err(|e| e.to_string())?;
        }
    }
    let mut after: Option<(i64, i64)> = None;
    let mut written = 0u64;
    let mut json_started = false;

    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err("Export cancelled".to_string());
        }
        let c = cfg.clone();
        let page = state
            .read_pool
            .run(move |store| {
                if let Some(src) = raw_source {
                    store.query_raw_events_for_export_page(src, after, EXPORT_PAGE_SIZE)
                } else {
                    store.query_listens_for_export_page(&c, after, EXPORT_PAGE_SIZE)
                }
            })
            .await
            .map_err(|e| format!("{e:?}"))?;
        if page.is_empty() {
            break;
        }
        after = page.last().map(|l| (l.started_at_utc, l.id));
        let added = match cfg.format {
            ExportFormat::Listenbrainz | ExportFormat::Koito => {
                write_listenbrainz_jsonl_chunk(&page, cfg, &mut writer)
                    .map_err(|e| e.to_string())?
            }
            ExportFormat::Csv => {
                if is_lastfm_raw_csv {
                    write_lastfm_raw_csv_chunk(&page, &mut writer).map_err(|e| e.to_string())?
                } else {
                    write_csv_chunk(&page, cfg, &mut writer).map_err(|e| e.to_string())?
                }
            }
            ExportFormat::Json => {
                if !json_started {
                    writer.write_all(b"[").map_err(|e| e.to_string())?;
                    json_started = true;
                }
                let mut chunk_buf = Vec::new();
                let mut jw = JsonArrayStreamWriter::new(&mut chunk_buf);
                let n = jw.write_chunk(&page, cfg).map_err(|e| e.to_string())?;
                if n > 0 {
                    if written > 0 {
                        writer.write_all(b",").map_err(|e| e.to_string())?;
                    }
                    let slice = if chunk_buf.first() == Some(&b'[') {
                        &chunk_buf[1..]
                    } else {
                        &chunk_buf[..]
                    };
                    writer.write_all(slice).map_err(|e| e.to_string())?;
                }
                n
            }
            ExportFormat::Aurral | ExportFormat::SpotifyExtended => 0,
        };
        written += added;
        sink.emit(ProgressEvent::Progress {
            stage: "export".to_string(),
            current: written,
            total: Some(total_est.max(written)),
            message: Some(label.to_string()),
        });
        tokio::task::yield_now().await;
    }

    if cfg.format == ExportFormat::Json {
        writer
            .write_all(if json_started { b"]" } else { b"[]" })
            .map_err(|e| e.to_string())?;
    }
    writer.flush().map_err(|e| e.to_string())?;
    Ok(written)
}
