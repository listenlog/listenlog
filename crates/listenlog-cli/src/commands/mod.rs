pub mod dedupe;
pub mod export_stats;
pub mod import;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use directories::ProjectDirs;
use listenlog_core::{NoopProgressSink, ProgressSink};
use thiserror::Error;

use crate::progress::IndicatifSink;

/// CLI error categories mapped to SPEC-API §1 exit codes (`1`, `2`, `130`).
#[derive(Debug, Error)]
pub enum CliError {
    #[error("{0}")]
    Validation(String),

    #[error("{0}")]
    Runtime(String),

    #[error("interrupted")]
    Interrupted,
}

impl CliError {
    #[must_use]
    pub const fn exit_code(&self) -> u8 {
        match self {
            Self::Runtime(_) => 1,
            Self::Validation(_) => 2,
            Self::Interrupted => 130,
        }
    }
}

impl From<listenlog_core::CoreError> for CliError {
    fn from(err: listenlog_core::CoreError) -> Self {
        Self::Runtime(err.to_string())
    }
}

impl From<listenlog_store_sqlite::StoreError> for CliError {
    fn from(err: listenlog_store_sqlite::StoreError) -> Self {
        Self::Runtime(err.to_string())
    }
}

impl From<listenlog_io::IoError> for CliError {
    fn from(err: listenlog_io::IoError) -> Self {
        Self::Runtime(err.to_string())
    }
}

/// Shared execution context passed to all subcommands.
pub struct RunContext {
    pub db_path: PathBuf,
    pub json: bool,
    pub quiet: bool,
    pub interrupted: Arc<AtomicBool>,
    pub sink: Box<dyn ProgressSink>,
}

impl RunContext {
    pub fn new(
        db: Option<PathBuf>,
        json: bool,
        quiet: bool,
        interrupted: Arc<AtomicBool>,
    ) -> Result<Self, CliError> {
        let db_path = resolve_db_path(db)?;
        let sink: Box<dyn ProgressSink> = if json || quiet {
            Box::new(NoopProgressSink)
        } else {
            Box::new(IndicatifSink::new())
        };
        Ok(Self {
            db_path,
            json,
            quiet,
            interrupted,
            sink,
        })
    }

    pub fn check_interrupted(&self) -> Result<(), CliError> {
        if self.interrupted.load(Ordering::SeqCst) {
            return Err(CliError::Interrupted);
        }
        Ok(())
    }
}

/// Resolves `--db` / `LISTENLOG_DB` or falls back to OS data dir `listenlog/listenlog.sqlite`.
pub fn resolve_db_path(explicit: Option<PathBuf>) -> Result<PathBuf, CliError> {
    if let Some(path) = explicit {
        return Ok(path);
    }
    let dirs = ProjectDirs::from("", "", "listenlog")
        .ok_or_else(|| CliError::Runtime("unable to determine OS data directory".to_string()))?;
    Ok(dirs.data_dir().join("listenlog.sqlite"))
}

pub fn emit_json<T: serde::Serialize>(value: &T) -> Result<(), CliError> {
    let text = serde_json::to_string_pretty(value)
        .map_err(|err| CliError::Runtime(format!("failed to serialize JSON output: {err}")))?;
    println!("{text}");
    Ok(())
}
