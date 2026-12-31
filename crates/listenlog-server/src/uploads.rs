use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::Json;
use axum::body::Body;
use axum::extract::{Path as AxumPath, State};
use axum::http::{StatusCode, header};
use axum::response::Response;
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;

use crate::AppState;
use crate::error::ServerError;

/// Returns the sibling `<db_dir>/uploads/` directory for retained web uploads.
#[must_use]
pub fn uploads_dir(db_path: &Path) -> PathBuf {
    let dir = db_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    dir.join("uploads")
}

/// Sanitizes an uploaded filename into a safe single-component basename.
#[must_use]
pub fn sanitize_upload_filename(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("upload.bin");
    let cleaned: String = base
        .chars()
        .filter(|c| !c.is_control() && *c != '/' && *c != '\\')
        .collect();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        "upload.bin".to_string()
    } else {
        cleaned
    }
}

/// Persists an uploaded temp file into `<db_dir>/uploads/<filename>` atomically.
pub fn persist_uploaded_file(
    db_path: &Path,
    filename: &str,
    src_path: &Path,
) -> Result<PathBuf, ServerError> {
    let dir = uploads_dir(db_path);
    fs::create_dir_all(&dir).map_err(|e| ServerError::Internal(e.to_string()))?;
    let safe = sanitize_upload_filename(filename);
    let dest = dir.join(&safe);
    let tmp = dir.join(format!(".{safe}.tmp.{}", std::process::id()));
    let mut src = File::open(src_path).map_err(|e| ServerError::Internal(e.to_string()))?;
    let mut out = File::create(&tmp).map_err(|e| ServerError::Internal(e.to_string()))?;
    std::io::copy(&mut src, &mut out).map_err(|e| ServerError::Internal(e.to_string()))?;
    out.flush()
        .map_err(|e| ServerError::Internal(e.to_string()))?;
    drop(out);
    fs::rename(&tmp, &dest).map_err(|e| ServerError::Internal(e.to_string()))?;
    Ok(dest)
}

/// `GET /api/v1/imports/files` — lists retained uploaded filenames in `<db_dir>/uploads/`.
pub async fn list_import_files(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<String>>, ServerError> {
    let dir = uploads_dir(&state.config.db_path);
    let names = tokio::task::spawn_blocking(move || {
        let mut out = Vec::new();
        if let Ok(rd) = fs::read_dir(&dir) {
            for entry in rd.flatten() {
                let path = entry.path();
                if path.is_file()
                    && let Some(name) = path.file_name().and_then(|n| n.to_str())
                    && !name.starts_with('.')
                {
                    out.push(name.to_string());
                }
            }
        }
        out.sort();
        out
    })
    .await
    .map_err(|e| ServerError::Internal(e.to_string()))?;
    Ok(Json(names))
}

/// `GET /api/v1/imports/files/:filename` — streams a retained uploaded file for re-download.
pub async fn download_import_file(
    State(state): State<Arc<AppState>>,
    AxumPath(filename): AxumPath<String>,
) -> Result<Response, ServerError> {
    if filename.is_empty()
        || filename == "."
        || filename == ".."
        || filename.contains('/')
        || filename.contains('\\')
        || filename.starts_with('.')
    {
        return Err(ServerError::BadRequest("invalid filename".to_string()));
    }

    let path = uploads_dir(&state.config.db_path).join(&filename);
    let meta = fs::metadata(&path)
        .map_err(|_| ServerError::NotFound(format!("uploaded file '{filename}' not found")))?;
    if !meta.is_file() {
        return Err(ServerError::NotFound(format!(
            "uploaded file '{filename}' not found"
        )));
    }
    let file_len = meta.len();

    let (tx, rx) = mpsc::channel::<Result<Vec<u8>, std::io::Error>>(8);
    tokio::task::spawn_blocking(move || {
        let Ok(mut file) = File::open(&path) else {
            return;
        };
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            match file.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if tx.blocking_send(Ok(buf[..n].to_vec())).is_err() {
                        break;
                    }
                }
                Err(err) => {
                    let _ = tx.blocking_send(Err(err));
                    break;
                }
            }
        }
    });

    let safe_disp = filename.replace('"', "_");
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .header(header::CONTENT_LENGTH, file_len.to_string())
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{safe_disp}\""),
        )
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from_stream(ReceiverStream::new(rx)))
        .map_err(|err| ServerError::Internal(err.to_string()))
}
