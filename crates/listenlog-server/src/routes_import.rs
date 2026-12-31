use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::Arc;

use axum::Json;
use axum::extract::{Multipart, State};
use axum::http::StatusCode;
use futures_util::stream::{self, StreamExt};
use listenlog_core::ProgressSink;
use listenlog_core::dto::{ImportBatchReport, JobAccepted, JobKind, ProgressEvent};
use listenlog_io::{SourceHint, parse_input_path};
use tempfile::NamedTempFile;

use crate::AppState;
use crate::error::ServerError;
use crate::jobs::JobProgressSink;

const MAX_ZIP_ENTRIES: usize = 1_000;
const MAX_ZIP_DECOMPRESSED_BYTES: u64 = 512 * 1024 * 1024;
const IMPORT_COMMIT_CHUNK_SIZE: usize = 5_000;
const MAX_PARALLEL_PARSERS: usize = 4;

/// `GET /api/v1/imports` — returns recent `import_batches` with bounded inline warnings.
pub async fn get_imports(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<ImportBatchReport>>, ServerError> {
    let batches = state
        .read_pool
        .run(|store| store.query_import_batches(2000))
        .await?;
    Ok(Json(batches))
}

/// `POST /api/v1/imports` — multipart multi-ZIP/file upload spooled to `NamedTempFile` (`202`).
pub async fn post_imports(
    State(state): State<Arc<AppState>>,
    mut multipart: Multipart,
) -> Result<(StatusCode, Json<JobAccepted>), ServerError> {
    if !state.jobs.try_acquire_import() {
        return Err(ServerError::Conflict(
            "an import job is already running".to_string(),
        ));
    }

    let max_bytes = state.config.max_upload_mb * 1024 * 1024;
    let parsed = match spool_multipart_upload(&mut multipart, max_bytes).await {
        Ok(res) => res,
        Err(err) => {
            state.jobs.release_import();
            return Err(err);
        }
    };

    if parsed.files.is_empty() {
        state.jobs.release_import();
        return Err(ServerError::BadRequest(
            "multipart upload must include at least one file in 'files[]'".to_string(),
        ));
    }

    let job_id = state.jobs.create(JobKind::Import);
    let job_id_ret = job_id.clone();
    let state_bg = Arc::clone(&state);

    tokio::spawn(async move {
        let sink = Arc::new(JobProgressSink::new(
            Arc::clone(&state_bg.jobs),
            job_id.clone(),
        ));
        let res = run_spooled_import(
            Arc::clone(&state_bg),
            parsed.files,
            parsed.source_hint,
            parsed.no_dedupe,
            Arc::clone(&sink),
        )
        .await;
        match res {
            Ok(summary) => sink.emit(ProgressEvent::JobCompleted { summary }),
            Err(err) => sink.emit(ProgressEvent::JobFailed { error: err }),
        }
        state_bg.jobs.release_import();
    });

    Ok((
        StatusCode::ACCEPTED,
        Json(JobAccepted { job_id: job_id_ret }),
    ))
}

struct SpooledUpload {
    files: Vec<(String, NamedTempFile)>,
    source_hint: SourceHint,
    no_dedupe: bool,
}

async fn spool_multipart_upload(
    multipart: &mut Multipart,
    max_bytes: u64,
) -> Result<SpooledUpload, ServerError> {
    let mut files = Vec::new();
    let mut source_hint = SourceHint::Auto;
    let mut no_dedupe = false;
    let mut total_bytes = 0u64;

    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|err| ServerError::BadRequest(format!("invalid multipart body: {err}")))?
    {
        let name = field.name().unwrap_or("").to_string();
        if name == "source" {
            let txt = field
                .text()
                .await
                .map_err(|err| ServerError::BadRequest(err.to_string()))?;
            source_hint = parse_source_hint(txt.trim())?;
            continue;
        }
        if name == "no_dedupe" {
            let txt = field
                .text()
                .await
                .map_err(|err| ServerError::BadRequest(err.to_string()))?;
            no_dedupe = matches!(txt.trim(), "1" | "true" | "yes");
            continue;
        }
        if name != "files[]" && name != "files" && name != "file" {
            continue;
        }

        let filename =
            crate::uploads::sanitize_upload_filename(field.file_name().unwrap_or("upload.bin"));

        let suffix = Path::new(&filename)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| format!(".{e}"))
            .unwrap_or_default();
        let mut tmp = tempfile::Builder::new()
            .prefix("listenlog-upload-")
            .suffix(&suffix)
            .tempfile()
            .map_err(|err| ServerError::Internal(err.to_string()))?;

        while let Some(chunk) = field
            .chunk()
            .await
            .map_err(|err| ServerError::BadRequest(format!("failed reading upload chunk: {err}")))?
        {
            total_bytes = total_bytes.saturating_add(chunk.len() as u64);
            if total_bytes > max_bytes {
                return Err(ServerError::PayloadTooLarge(format!(
                    "upload exceeds max size of {} MiB",
                    max_bytes / (1024 * 1024)
                )));
            }
            tmp.as_file_mut()
                .write_all(&chunk)
                .map_err(|err| ServerError::Internal(err.to_string()))?;
        }

        if suffix.eq_ignore_ascii_case(".zip") {
            validate_zip_limits(tmp.path())?;
        }
        files.push((filename, tmp));
    }

    Ok(SpooledUpload {
        files,
        source_hint,
        no_dedupe,
    })
}

fn validate_zip_limits(path: &Path) -> Result<(), ServerError> {
    let file = File::open(path).map_err(|err| ServerError::Internal(err.to_string()))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|err| ServerError::BadRequest(format!("invalid ZIP archive: {err}")))?;
    if archive.len() > MAX_ZIP_ENTRIES {
        return Err(ServerError::PayloadTooLarge(format!(
            "ZIP archive exceeds maximum entry limit ({MAX_ZIP_ENTRIES})"
        )));
    }
    let mut total_uncompressed = 0u64;
    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|err| ServerError::BadRequest(format!("corrupt ZIP entry: {err}")))?;
        total_uncompressed = total_uncompressed.saturating_add(entry.size());
        if total_uncompressed > MAX_ZIP_DECOMPRESSED_BYTES {
            return Err(ServerError::PayloadTooLarge(
                "ZIP archive exceeds maximum decompressed size (512 MiB)".to_string(),
            ));
        }
    }
    Ok(())
}

/// Parses up to `MAX_PARALLEL_PARSERS` files concurrently on blocking threads, then pipelines
/// each parsed file's batches sequentially into the single SQLite writer actor.
async fn run_spooled_import(
    state: Arc<AppState>,
    files: Vec<(String, NamedTempFile)>,
    source_hint: SourceHint,
    no_dedupe: bool,
    sink: Arc<JobProgressSink>,
) -> Result<String, String> {
    let mut parse_stream = stream::iter(files)
        .map(|(display_name, tmp)| {
            let sink_parse = Arc::clone(&sink);
            let db_path = state.config.db_path.clone();
            async move {
                sink_parse.emit(ProgressEvent::StageStarted {
                    stage: format!("parse:{display_name}"),
                    total: None,
                });
                let path = tmp.path().to_path_buf();
                let save_name = display_name.clone();
                let res = tokio::task::spawn_blocking(move || {
                    let _ = crate::uploads::persist_uploaded_file(&db_path, &save_name, &path);
                    let parsed =
                        parse_input_path(&path, source_hint, &listenlog_core::NoopProgressSink);
                    drop(tmp);
                    parsed
                })
                .await
                .map_err(|err| format!("parse task failed: {err}"))
                .and_then(|r| r.map_err(|err| err.to_string()));
                (display_name, res)
            }
        })
        .buffer_unordered(MAX_PARALLEL_PARSERS);

    let mut total_inserted = 0u64;
    let mut total_batches = 0u64;
    let mut failed_files = 0u64;

    while let Some((display_name, parsed_res)) = parse_stream.next().await {
        let batches = match parsed_res {
            Ok(b) => b,
            Err(err) => {
                failed_files += 1;
                sink.emit(ProgressEvent::Warning {
                    origin: display_name,
                    message: err,
                });
                continue;
            }
        };

        let file_total: u64 = batches.iter().map(|b| b.outcome.events.len() as u64).sum();
        sink.emit(ProgressEvent::StageStarted {
            stage: format!("import:{display_name}"),
            total: Some(file_total),
        });

        let mut file_saved = 0u64;
        let mut file_inserted = 0u64;
        for batch in batches {
            let batch_len = batch.outcome.events.len() as u64;
            let batch_origin = if let Some((_, inner)) = batch.origin.split_once("::") {
                format!("{display_name}::{inner}")
            } else {
                display_name.clone()
            };
            let report = state
                .writer
                .run(move |store| {
                    store.record_import_batch_chunked(
                        batch.source,
                        &batch_origin,
                        &batch.outcome.events,
                        batch.outcome.skipped,
                        &batch.outcome.warnings,
                        IMPORT_COMMIT_CHUNK_SIZE,
                        &listenlog_core::NoopProgressSink,
                    )
                })
                .await
                .map_err(|err| format!("{display_name}: {err:?}"))?;
            file_saved += batch_len;
            file_inserted += report.events_inserted;
            total_inserted += report.events_inserted;
            total_batches += 1;

            sink.emit(ProgressEvent::Progress {
                stage: format!("import:{display_name}"),
                current: file_saved,
                total: Some(file_total),
                message: Some(format!(
                    "{file_inserted} new plays ({} duplicates skipped)",
                    file_saved.saturating_sub(file_inserted)
                )),
            });
        }

        sink.emit(ProgressEvent::StageFinished {
            stage: format!("import:{display_name}"),
            processed: file_inserted,
        });
    }

    if !no_dedupe && total_batches > 0 {
        let sink_d = Arc::clone(&sink);
        state
            .writer
            .run(move |store| {
                let cfg = store.read_dedupe_config()?;
                store.run_dedupe(cfg, false, false, 0, sink_d.as_ref())
            })
            .await
            .map_err(|err| format!("dedupe failed: {err:?}"))?;
    }

    if failed_files > 0 && total_batches == 0 {
        return Err(format!("Failed to import {failed_files} file(s)"));
    }
    Ok(format!(
        "Imported {total_inserted} new plays across {total_batches} batch(es){}",
        if failed_files > 0 {
            format!(" ({failed_files} file(s) had errors)")
        } else {
            String::new()
        }
    ))
}

fn parse_source_hint(raw: &str) -> Result<SourceHint, ServerError> {
    use listenlog_core::parsers::InputFormat;
    match raw {
        "" | "auto" => Ok(SourceHint::Auto),
        "spotify-extended" => Ok(SourceHint::Explicit(InputFormat::SpotifyExtended)),
        "spotify-standard" => Ok(SourceHint::Explicit(InputFormat::SpotifyStandard)),
        "yt-music" => Ok(SourceHint::Explicit(InputFormat::YtMusic)),
        "lastfm-csv" => Ok(SourceHint::Explicit(InputFormat::LastfmCsv)),
        "lastfm-json" => Ok(SourceHint::Explicit(InputFormat::LastfmJson)),
        "listenbrainz" => Ok(SourceHint::Explicit(InputFormat::Listenbrainz)),
        "koito" => Ok(SourceHint::Explicit(InputFormat::Koito)),
        "listenlog-csv" => Ok(SourceHint::Explicit(InputFormat::ListenlogCsv)),
        "listenlog-json" => Ok(SourceHint::Explicit(InputFormat::ListenlogJson)),
        other => Err(ServerError::BadRequest(format!(
            "unsupported import source '{other}'"
        ))),
    }
}
