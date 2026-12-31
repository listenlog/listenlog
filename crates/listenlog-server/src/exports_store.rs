use std::fs;
use std::path::{Path, PathBuf};

use listenlog_core::ExportFormat;
use listenlog_core::dto::{ExportArtifact, ExportConfig};
use serde::{Deserialize, Serialize};

use crate::error::ServerError;

pub const MAX_EXPORT_ARTIFACTS: usize = 10;
pub const MAX_EXPORT_TOTAL_BYTES: u64 = 500 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredArtifactMeta {
    pub id: String,
    pub fingerprint: String,
    pub library_stamp: String,
    pub format: ExportFormat,
    pub filename: String,
    pub data_file: String,
    pub label: String,
    pub listens_count: u64,
    pub byte_size: u64,
    pub created_at_utc: i64,
}

impl StoredArtifactMeta {
    pub fn to_dto(&self, current_stamp: &str) -> ExportArtifact {
        ExportArtifact {
            id: self.id.clone(),
            fingerprint: self.fingerprint.clone(),
            format: self.format,
            filename: self.filename.clone(),
            label: self.label.clone(),
            listens_count: self.listens_count,
            byte_size: self.byte_size,
            created_at_utc: self.created_at_utc,
            fresh: self.library_stamp == current_stamp,
        }
    }
}

pub fn exports_dir(db_path: &Path) -> PathBuf {
    db_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .join("exports")
}

pub fn fingerprint_config(cfg: &ExportConfig, raw_only: bool) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(if raw_only { b"raw\0" } else { b"canon\0" });
    hasher.update(cfg.format.as_str().as_bytes());
    hasher.update(b"\0");
    if let Some(v) = cfg.from_utc {
        hasher.update(v.to_string().as_bytes());
    }
    hasher.update(b"\0");
    if let Some(v) = cfg.to_utc {
        hasher.update(v.to_string().as_bytes());
    }
    hasher.update(b"\0");
    let mut srcs: Vec<&str> = cfg.sources.iter().map(|s| s.as_str()).collect();
    srcs.sort_unstable();
    srcs.dedup();
    for s in srcs {
        hasher.update(s.as_bytes());
        hasher.update(b",");
    }
    hasher.update(b"\0");
    hasher.update(cfg.min_ms.to_string().as_bytes());
    hasher.update(b"\0");
    if let Some(v) = cfg.default_ms {
        hasher.update(v.to_string().as_bytes());
    }
    hasher.update(b"\0");
    hasher.update(if cfg.exclude_skipped { b"1" } else { b"0" });
    hasher.finalize().to_hex()[..16].to_string()
}

pub fn format_extension(format: ExportFormat) -> (&'static str, &'static str) {
    match format {
        ExportFormat::Aurral | ExportFormat::SpotifyExtended => ("zip", "application/zip"),
        ExportFormat::Listenbrainz | ExportFormat::Koito => ("jsonl", "application/x-ndjson"),
        ExportFormat::Csv => ("csv", "text/csv; charset=utf-8"),
        ExportFormat::Json => ("json", "application/json"),
    }
}

pub fn describe_config(cfg: &ExportConfig, raw_only: bool) -> (String, String) {
    let (ext, _) = format_extension(cfg.format);
    let prefix = if cfg.sources.len() == 1 {
        if raw_only {
            format!("listenlog-{}-raw", cfg.sources[0].as_str())
        } else {
            format!("listenlog-{}", cfg.sources[0].as_str())
        }
    } else {
        format!("listenlog-{}", cfg.format.as_str())
    };
    let filename = format!("{prefix}.{ext}");
    let format_name = match cfg.format {
        ExportFormat::Aurral => "Aurral Single ZIP",
        ExportFormat::SpotifyExtended => "Spotify Extended ZIP",
        ExportFormat::Listenbrainz => "ListenBrainz JSONL",
        ExportFormat::Koito => "Koito JSONL",
        ExportFormat::Csv => "CSV",
        ExportFormat::Json => "JSON",
    };
    let label = if cfg.sources.len() == 1 {
        if raw_only {
            format!("{} (Raw) · {format_name}", cfg.sources[0].as_str())
        } else {
            format!("{} · {format_name}", cfg.sources[0].as_str())
        }
    } else {
        format_name.to_string()
    };
    (filename, label)
}

pub fn write_meta_atomic(dir: &Path, meta: &StoredArtifactMeta) -> Result<(), ServerError> {
    fs::create_dir_all(dir).map_err(|e| ServerError::Internal(e.to_string()))?;
    let tmp_path = dir.join(format!("{}.meta.json.tmp", meta.id));
    let final_path = dir.join(format!("{}.meta.json", meta.id));
    let json = serde_json::to_vec_pretty(meta).map_err(|e| ServerError::Internal(e.to_string()))?;
    fs::write(&tmp_path, json).map_err(|e| ServerError::Internal(e.to_string()))?;
    fs::rename(&tmp_path, &final_path).map_err(|e| ServerError::Internal(e.to_string()))?;
    Ok(())
}

pub fn list_meta(dir: &Path) -> Vec<StoredArtifactMeta> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        let Ok(meta) = serde_json::from_slice::<StoredArtifactMeta>(&bytes) else {
            continue;
        };
        if dir.join(&meta.data_file).is_file() {
            items.push(meta);
        }
    }
    items.sort_by_key(|a| std::cmp::Reverse(a.created_at_utc));
    items
}

pub fn list_artifacts(dir: &Path, current_stamp: &str) -> Vec<ExportArtifact> {
    list_meta(dir)
        .into_iter()
        .map(|m| m.to_dto(current_stamp))
        .collect()
}

pub fn find_fresh_artifact(
    dir: &Path,
    fingerprint: &str,
    current_stamp: &str,
) -> Option<ExportArtifact> {
    list_meta(dir)
        .into_iter()
        .find(|m| m.fingerprint == fingerprint && m.library_stamp == current_stamp)
        .map(|m| m.to_dto(current_stamp))
}

pub fn validate_artifact_id(id: &str) -> Result<(), ServerError> {
    if id.is_empty()
        || id.len() > 64
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(ServerError::BadRequest(
            "invalid export artifact id".to_string(),
        ));
    }
    Ok(())
}

pub fn load_artifact_file(
    dir: &Path,
    id: &str,
) -> Result<(PathBuf, StoredArtifactMeta), ServerError> {
    validate_artifact_id(id)?;
    let meta_path = dir.join(format!("{id}.meta.json"));
    let bytes = fs::read(&meta_path)
        .map_err(|_| ServerError::NotFound(format!("export {id} not found")))?;
    let meta: StoredArtifactMeta =
        serde_json::from_slice(&bytes).map_err(|e| ServerError::Internal(e.to_string()))?;
    let data_path = dir.join(&meta.data_file);
    if !data_path.is_file() {
        return Err(ServerError::NotFound(format!("export {id} file missing")));
    }
    Ok((data_path, meta))
}

pub fn delete_artifact(dir: &Path, id: &str) -> Result<bool, ServerError> {
    validate_artifact_id(id)?;
    let meta_path = dir.join(format!("{id}.meta.json"));
    let Ok(bytes) = fs::read(&meta_path) else {
        return Ok(false);
    };
    if let Ok(meta) = serde_json::from_slice::<StoredArtifactMeta>(&bytes) {
        let _ = fs::remove_file(dir.join(&meta.data_file));
    }
    let _ = fs::remove_file(&meta_path);
    Ok(true)
}

pub fn enforce_fifo_cap(dir: &Path) {
    let mut items = list_meta(dir);
    let mut total_bytes: u64 = items.iter().map(|m| m.byte_size).sum();
    while items.len() > MAX_EXPORT_ARTIFACTS || total_bytes > MAX_EXPORT_TOTAL_BYTES {
        let Some(oldest) = items.pop() else {
            break;
        };
        total_bytes = total_bytes.saturating_sub(oldest.byte_size);
        let _ = fs::remove_file(dir.join(&oldest.data_file));
        let _ = fs::remove_file(dir.join(format!("{}.meta.json", oldest.id)));
    }
}
