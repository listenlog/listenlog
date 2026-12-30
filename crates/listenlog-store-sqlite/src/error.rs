use thiserror::Error;

/// Errors returned by `listenlog-store-sqlite`.
#[derive(Debug, Error)]
pub enum StoreError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("core error: {0}")]
    Core(#[from] listenlog_core::CoreError),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error(
        "database schema version {found} is newer than supported version {supported}; upgrade listenlog"
    )]
    UnsupportedSchemaVersion { found: u32, supported: u32 },

    #[error("invalid database value: {0}")]
    InvalidData(String),
}
