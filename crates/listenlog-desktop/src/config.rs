use std::fs;
use std::path::PathBuf;

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionMode {
    #[default]
    Local,
    Remote,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DesktopConfig {
    #[serde(default)]
    pub mode: ConnectionMode,
    #[serde(default)]
    pub db_path: Option<String>,
    #[serde(default)]
    pub remote_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DesktopStatus {
    pub mode: ConnectionMode,
    pub db_path: String,
    pub remote_url: Option<String>,
    pub local_url: String,
}

pub fn default_db_path() -> PathBuf {
    ProjectDirs::from("org", "listenlog", "ListenLog")
        .map(|d| d.data_dir().join("listenlog.sqlite"))
        .unwrap_or_else(|| PathBuf::from("listenlog.sqlite"))
}

pub fn config_file_path() -> PathBuf {
    ProjectDirs::from("org", "listenlog", "ListenLog")
        .map(|d| d.config_dir().join("desktop.json"))
        .unwrap_or_else(|| PathBuf::from("desktop.json"))
}

pub fn load_config() -> DesktopConfig {
    let path = config_file_path();
    fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub fn save_config(cfg: &DesktopConfig) -> Result<(), String> {
    let path = config_file_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_vec_pretty(cfg).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn resolved_db_path(cfg: &DesktopConfig) -> PathBuf {
    cfg.db_path
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(default_db_path)
}
