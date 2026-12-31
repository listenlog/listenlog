use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use listenlog_core::NoopProgressSink;
use listenlog_core::dto::{DedupeReport, ImportBatchDeleteRequest, ImportBatchToggleRequest};

use crate::AppState;
use crate::error::ServerError;

/// `PUT /api/v1/imports/batches/toggle` — soft-disables or re-enables import batches and rebuilds `listens`.
pub async fn put_toggle_import_batches(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ImportBatchToggleRequest>,
) -> Result<Json<DedupeReport>, ServerError> {
    if req.batch_ids.is_empty() {
        return Err(ServerError::BadRequest(
            "batch_ids must not be empty".to_string(),
        ));
    }
    let report = state
        .writer
        .run(move |store| {
            store.set_import_batches_enabled(&req.batch_ids, req.enabled)?;
            let cfg = store.read_dedupe_config()?;
            store.run_dedupe(cfg, false, false, 0, &NoopProgressSink)
        })
        .await?;
    Ok(Json(report))
}

/// `POST /api/v1/imports/batches/delete` — permanently purges raw events & batches, optionally
/// resets `sync_state` and removes retained upload file, and rebuilds `listens`.
pub async fn post_delete_import_batches(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ImportBatchDeleteRequest>,
) -> Result<Json<DedupeReport>, ServerError> {
    if req.batch_ids.is_empty() && req.reset_sync_source.is_none() {
        return Err(ServerError::BadRequest(
            "batch_ids or reset_sync_source is required".to_string(),
        ));
    }

    if let Some(ref name) = req.delete_upload_filename {
        let valid =
            !name.is_empty() && !name.contains('/') && !name.contains('\\') && !name.contains("..");
        if valid {
            let uploads_dir = state
                .config
                .db_path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| std::path::Path::new("."))
                .join("uploads");
            let _ = std::fs::remove_file(uploads_dir.join(name));
        }
    }

    let report = state
        .writer
        .run(move |store| {
            store.delete_import_batches(&req.batch_ids, req.reset_sync_source)?;
            let cfg = store.read_dedupe_config()?;
            store.run_dedupe(cfg, false, false, 0, &NoopProgressSink)
        })
        .await?;
    Ok(Json(report))
}
