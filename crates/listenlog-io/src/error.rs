use std::path::PathBuf;

use thiserror::Error;

/// Errors returned by `listenlog-io`.
#[derive(Debug, Error)]
pub enum IoError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("ZIP archive error: {0}")]
    Zip(#[from] zip::result::ZipError),

    #[error("directory traversal error: {0}")]
    WalkDir(#[from] walkdir::Error),

    #[error("core error: {0}")]
    Core(#[from] listenlog_core::CoreError),

    #[error("output file already exists: {} (pass --force to overwrite)", .0.display())]
    OutputExists(PathBuf),

    #[error("unrecognized input format: {0}")]
    UnrecognizedFormat(String),

    #[error("HTTP request error: {0}")]
    Http(String),

    #[error("remote API error: {0}")]
    Api(String),

    #[error("sync interrupted")]
    Interrupted,
}
