#![forbid(unsafe_code)]

//! SQLite WAL persistence, schema migrations, and canonical deduplication transactions for ListenLog.

mod batch_ops;
mod cursor;
mod dedupe;
mod error;
mod export_preview;
mod import;
mod import_chunked;
mod insights;
mod insights_calc;
mod migrate;
mod overrides;
mod phase1b;
mod queries;
mod query_agg;
mod server_ops;
mod server_queries;

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use listenlog_core::DedupeConfig;
use rusqlite::{Connection, OpenFlags, TransactionBehavior};

pub use cursor::{KeysetCursor, ListenSortOrder};
pub use error::StoreError;
pub use import::{MAX_REPORT_WARNINGS, MAX_STORED_WARNINGS_PER_BATCH};
pub use migrate::{CURRENT_SCHEMA_VERSION, ConnectionProfile};
pub use phase1b::{ListenQueryFilter, SyncStateRow};
pub use server_ops::StoredSyncState;
pub use server_queries::ListenPageFilter;

/// Synchronous `rusqlite` store backed by a single WAL-mode SQLite database.
pub struct SqliteStore {
    pub(crate) conn: Connection,
}

impl SqliteStore {
    /// Opens (or creates) a SQLite database at `path` using the CLI bulk profile.
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        Self::open_with_profile(path, ConnectionProfile::CliBulk)
    }

    /// Opens (or creates) a SQLite database at `path` with an explicit `ConnectionProfile`.
    pub fn open_with_profile(path: &Path, profile: ConnectionProfile) -> Result<Self, StoreError> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let mut conn = Connection::open(path)?;
        migrate::apply_pragmas(&conn, profile)?;
        migrate::run_migrations(&mut conn)?;
        Ok(Self { conn })
    }

    /// Opens an existing SQLite database strictly read-only (`SQLITE_OPEN_READ_ONLY`,
    /// `PRAGMA query_only = ON`, `ConnectionProfile::ServerReader`) without mutating pragmas
    /// or running migrations. Caller must ensure the writer has already migrated the DB.
    pub fn open_read_only(path: &Path) -> Result<Self, StoreError> {
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let conn = Connection::open_with_flags(path, flags)?;
        migrate::apply_pragmas(&conn, ConnectionProfile::ServerReader)?;
        migrate::check_schema_version_read_only(&conn)?;
        Ok(Self { conn })
    }

    /// Opens an in-memory SQLite database with full pragmas and schema migrations applied.
    pub fn open_in_memory() -> Result<Self, StoreError> {
        let mut conn = Connection::open_in_memory()?;
        migrate::apply_pragmas(&conn, ConnectionProfile::CliBulk)?;
        migrate::run_migrations(&mut conn)?;
        Ok(Self { conn })
    }

    /// Returns the current `PRAGMA user_version`.
    pub fn schema_version(&self) -> Result<u32, StoreError> {
        migrate::read_user_version(&self.conn)
    }

    /// Reads the saved deduplication thresholds from `db_meta`, falling back to defaults.
    pub fn read_dedupe_config(&self) -> Result<DedupeConfig, StoreError> {
        let defaults = DedupeConfig::default();
        Ok(DedupeConfig {
            window_secs: self
                .read_meta_i64("dedupe_window_secs")?
                .unwrap_or(defaults.window_secs),
            grace_secs: self
                .read_meta_i64("dedupe_grace_secs")?
                .unwrap_or(defaults.grace_secs),
            same_source_secs: self
                .read_meta_i64("dedupe_same_source_secs")?
                .unwrap_or(defaults.same_source_secs),
            coalesce_paused_secs: self
                .read_meta_i64("dedupe_coalesce_paused_secs")?
                .unwrap_or(defaults.coalesce_paused_secs),
            fuzzy_enabled: self
                .read_meta_i64("dedupe_fuzzy_enabled")?
                .is_some_and(|v| v != 0),
            fuzzy_threshold: self
                .read_meta_f64("dedupe_fuzzy_threshold")?
                .unwrap_or(defaults.fuzzy_threshold),
        })
    }

    /// Persists deduplication thresholds into `db_meta` inside a `BEGIN IMMEDIATE` transaction.
    pub fn save_dedupe_config(&mut self, config: DedupeConfig) -> Result<(), StoreError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        write_dedupe_meta(&tx, config)?;
        tx.commit()?;
        Ok(())
    }

    pub(crate) fn read_meta_i64(&self, key: &str) -> Result<Option<i64>, StoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT value FROM db_meta WHERE key = ?1")?;
        let mut rows = stmt.query([key])?;
        if let Some(row) = rows.next()? {
            let val: String = row.get(0)?;
            let parsed = val
                .parse::<i64>()
                .map_err(|err| StoreError::InvalidData(format!("db_meta.{key}='{val}': {err}")))?;
            Ok(Some(parsed))
        } else {
            Ok(None)
        }
    }
    pub(crate) fn read_meta_f64(&self, key: &str) -> Result<Option<f64>, StoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT value FROM db_meta WHERE key = ?1")?;
        let mut rows = stmt.query([key])?;
        if let Some(row) = rows.next()? {
            let val: String = row.get(0)?;
            let parsed = val
                .parse::<f64>()
                .map_err(|err| StoreError::InvalidData(format!("db_meta.{key}='{val}': {err}")))?;
            Ok(Some(parsed))
        } else {
            Ok(None)
        }
    }
}

pub(crate) fn write_dedupe_meta(
    tx: &rusqlite::Transaction<'_>,
    config: DedupeConfig,
) -> Result<(), StoreError> {
    let pairs = [
        ("dedupe_window_secs", config.window_secs.to_string()),
        ("dedupe_grace_secs", config.grace_secs.to_string()),
        (
            "dedupe_same_source_secs",
            config.same_source_secs.to_string(),
        ),
        (
            "dedupe_coalesce_paused_secs",
            config.coalesce_paused_secs.to_string(),
        ),
        (
            "dedupe_fuzzy_enabled",
            if config.fuzzy_enabled { "1" } else { "0" }.to_string(),
        ),
        (
            "dedupe_fuzzy_threshold",
            format!("{:.4}", config.fuzzy_threshold),
        ),
    ];
    let mut stmt =
        tx.prepare("INSERT INTO db_meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value")?;
    for (k, v) in pairs {
        stmt.execute([k, v.as_str()])?;
    }
    Ok(())
}

pub(crate) fn now_utc_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_phase3a;
