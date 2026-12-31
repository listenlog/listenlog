pub mod auth;
pub mod dedupe;
pub mod export_stats;
pub mod import;
pub mod query_doctor;
pub mod serve;
pub mod sync;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use directories::ProjectDirs;
use thiserror::Error;

use crate::progress::CliProgress;

/// CLI error categories mapped to SPEC-API §1 exit codes (`1`, `2`, `130`).
#[derive(Debug, Error)]
pub enum CliError {
    #[error("{0}")]
    Validation(String),

    #[error("{0}")]
    Runtime(String),

    #[error("database integrity check failed")]
    IntegrityFailure,

    #[error("interrupted")]
    Interrupted,
}

impl CliError {
    #[must_use]
    pub const fn exit_code(&self) -> u8 {
        match self {
            Self::Runtime(_) => 1,
            Self::Validation(_) => 2,
            Self::IntegrityFailure => 3,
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
        match err {
            listenlog_io::IoError::Interrupted => Self::Interrupted,
            other => Self::Runtime(other.to_string()),
        }
    }
}

/// Shared execution context passed to all subcommands.
pub struct RunContext {
    pub db_path: PathBuf,
    pub json: bool,
    pub quiet: bool,
    pub verbose: bool,
    pub interrupted: Arc<AtomicBool>,
    pub sink: CliProgress,
}

impl RunContext {
    pub fn new(
        db: Option<PathBuf>,
        json: bool,
        quiet: bool,
        verbose: bool,
        interrupted: Arc<AtomicBool>,
    ) -> Result<Self, CliError> {
        let db_path = resolve_db_path(db)?;
        let sink = CliProgress::new(!json && !quiet, verbose);
        Ok(Self {
            db_path,
            json,
            quiet,
            verbose,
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

/// Formats an unsigned integer with thousands separators (e.g., `215790` -> `"215,790"`).
#[must_use]
pub fn fmt_count(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (idx, ch) in digits.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}
