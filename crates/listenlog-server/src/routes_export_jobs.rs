use std::fs::{self, File};
use std::io::Read;
use std::sync::Arc;

use axum::Json;
use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::Response;
use listenlog_core::dto::{
    ExportArtifact, ExportJobResponse, ExportJobStatus, ExportRequest, JobKind, ProgressEvent,
};
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;

use crate::AppState;
use crate::error::ServerError;
use crate::export_runner::run_export_task;
use crate::exports_store::{
    delete_artifact, exports_dir, find_fresh_artifact, fingerprint_config, format_extension,
    list_artifacts, load_artifact_file,
};
use crate::routes_export::build_export_config;

/// `POST /api/v1/exports/jobs` — returns fresh cached artifact, reattaches running job, or spawns new export job.
pub async fn post_export_job(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ExportRequest>,
) -> Result<(StatusCode, Json<ExportJobResponse>), ServerError> {
    let raw_only = req.raw_only.unwrap_or(false);
    let cfg = build_export_config(&req)?;
    let raw_source = if raw_only {
        if cfg.sources.len() != 1 {
            return Err(ServerError::BadRequest(
                "raw_only export requires exactly one source".to_string(),
            ));
        }
        Some(cfg.sources[0])
    } else {
        None
    };
    let fp = fingerprint_config(&cfg, raw_only);
    let dir = exports_dir(&state.config.db_path);

    let cfg_preview = cfg.clone();
    let (stamp, total_est) = state
        .read_pool
        .run(move |store| {
            let stamp = store.query_library_stamp()?;
            let count = if let Some(src) = raw_source {
                store.query_raw_events_export_count(src)?
            } else {
                store.query_export_preview(&cfg_preview)?.listens_count
            };
            Ok((stamp, count))
        })
        .await?;

    if let Some(artifact) = find_fresh_artifact(&dir, &fp, &stamp) {
        return Ok((
            StatusCode::OK,
            Json(ExportJobResponse {
                status: ExportJobStatus::Ready,
                job_id: None,
                artifact: Some(artifact),
            }),
        ));
    }

    if let Some(existing_id) = state.jobs.find_running_export(&fp) {
        return Ok((
            StatusCode::ACCEPTED,
            Json(ExportJobResponse {
                status: ExportJobStatus::Running,
                job_id: Some(existing_id),
                artifact: None,
            }),
        ));
    }

    let (job_id, cancel) = state.jobs.create_with_cancel(JobKind::Export);
    if !state.jobs.try_acquire_export(&fp, &job_id) {
        state.jobs.emit(
            &job_id,
            ProgressEvent::JobFailed {
                error: "Another export is already running (max 2 concurrent)".to_string(),
            },
        );
        return Err(ServerError::Conflict(
            "Maximum concurrent exports (2) already running".to_string(),
        ));
    }

    let state_bg = Arc::clone(&state);
    let job_id_bg = job_id.clone();
    let fp_bg = fp.clone();
    tokio::spawn(async move {
        let sink = crate::jobs::JobProgressSink::new(Arc::clone(&state_bg.jobs), job_id_bg.clone());
        let res = run_export_task(
            Arc::clone(&state_bg),
            cfg,
            raw_source,
            fp_bg.clone(),
            stamp,
            total_est,
            Arc::clone(&cancel),
            sink,
        )
        .await;
        match res {
            Ok(meta) => state_bg.jobs.emit(
                &job_id_bg,
                ProgressEvent::JobCompleted {
                    summary: format!("export_ready:{}:{}", meta.id, meta.filename),
                },
            ),
            Err(err) => state_bg
                .jobs
                .emit(&job_id_bg, ProgressEvent::JobFailed { error: err }),
        }
        state_bg.jobs.release_export(&fp_bg);
    });

    Ok((
        StatusCode::ACCEPTED,
        Json(ExportJobResponse {
            status: ExportJobStatus::Running,
            job_id: Some(job_id),
            artifact: None,
        }),
    ))
}

/// `GET /api/v1/exports/artifacts` — lists retained exports with live library freshness.
pub async fn get_export_artifacts(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<ExportArtifact>>, ServerError> {
    let dir = exports_dir(&state.config.db_path);
    let stamp = state
        .read_pool
        .run(|store| store.query_library_stamp())
        .await?;
    Ok(Json(list_artifacts(&dir, &stamp)))
}

/// `GET /api/v1/exports/artifacts/:id/download` — streams a retained export artifact.
pub async fn download_export_artifact(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Response, ServerError> {
    let dir = exports_dir(&state.config.db_path);
    let (data_path, meta) = load_artifact_file(&dir, &id)?;
    let (_, content_type) = format_extension(meta.format);
    let file_len = fs::metadata(&data_path)
        .map_err(|e| ServerError::Internal(e.to_string()))?
        .len();

    let (tx, rx) = mpsc::channel::<Result<Vec<u8>, std::io::Error>>(8);
    tokio::task::spawn_blocking(move || {
        if let Ok(mut f) = File::open(&data_path) {
            let mut buf = vec![0u8; 64 * 1024];
            loop {
                match f.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        if tx.blocking_send(Ok(buf[..n].to_vec())).is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        let _ = tx.blocking_send(Err(e));
                        break;
                    }
                }
            }
        }
    });

    let mut resp = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CONTENT_LENGTH, file_len.to_string())
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", meta.filename),
        )
        .body(Body::from_stream(ReceiverStream::new(rx)))
        .map_err(|e| ServerError::Internal(e.to_string()))?;
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(resp)
}

/// `DELETE /api/v1/exports/artifacts/:id` — removes a retained export artifact.
pub async fn delete_export_artifact(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<StatusCode, ServerError> {
    let dir = exports_dir(&state.config.db_path);
    if !delete_artifact(&dir, &id)? {
        return Err(ServerError::NotFound(format!("export {id} not found")));
    }
    Ok(StatusCode::NO_CONTENT)
}
