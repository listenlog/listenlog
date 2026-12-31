use rusqlite::{Connection, TransactionBehavior};

use crate::error::StoreError;

/// Current forward-only schema version managed via `PRAGMA user_version`.
pub const CURRENT_SCHEMA_VERSION: u32 = 5;

const MIGRATION_0001: &str = include_str!("../migrations/0001_init.sql");
const MIGRATION_0002: &str = include_str!("../migrations/0002_phase3a_indexes.sql");
const MIGRATION_0003: &str = include_str!("../migrations/0003_import_batch_index.sql");
const MIGRATION_0004: &str = include_str!("../migrations/0004_stats_covering_indexes.sql");
const MIGRATION_0005: &str = include_str!("../migrations/0005_import_batch_enabled.sql");

/// Role-differentiated SQLite page-cache profile protecting the `< 35 MB` server RSS budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionProfile {
    /// CLI bulk import/dedupe (`PRAGMA cache_size = -16000`, ~16 MiB).
    CliBulk,
    /// `listenlog-server` single writer actor (`PRAGMA cache_size = -4000`, ~4 MiB).
    ServerWriter,
    /// `listenlog-server` read-only pool (`PRAGMA cache_size = -2000`, ~2 MiB, `query_only = ON`).
    ServerReader,
}

impl ConnectionProfile {
    #[must_use]
    pub const fn cache_size_kib(self) -> i32 {
        match self {
            Self::CliBulk => -16_000,
            Self::ServerWriter => -4_000,
            Self::ServerReader => -2_000,
        }
    }
}

/// Applies required SQLite pragmas for the given `ConnectionProfile`.
pub(crate) fn apply_pragmas(
    conn: &Connection,
    profile: ConnectionProfile,
) -> Result<(), StoreError> {
    let cache = profile.cache_size_kib();
    let batch = match profile {
        ConnectionProfile::ServerReader => format!(
            "PRAGMA query_only = ON;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 15000;
             PRAGMA temp_store = FILE;
             PRAGMA cache_size = {cache};"
        ),
        ConnectionProfile::CliBulk | ConnectionProfile::ServerWriter => format!(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 15000;
             PRAGMA temp_store = FILE;
             PRAGMA cache_size = {cache};"
        ),
    };
    conn.execute_batch(&batch)?;
    Ok(())
}

/// Reads `PRAGMA user_version`.
pub(crate) fn read_user_version(conn: &Connection) -> Result<u32, StoreError> {
    let ver: u32 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    Ok(ver)
}

/// Verifies `user_version <= CURRENT_SCHEMA_VERSION` without mutating the database.
pub(crate) fn check_schema_version_read_only(conn: &Connection) -> Result<u32, StoreError> {
    let current = read_user_version(conn)?;
    if current > CURRENT_SCHEMA_VERSION {
        return Err(StoreError::UnsupportedSchemaVersion {
            found: current,
            supported: CURRENT_SCHEMA_VERSION,
        });
    }
    Ok(current)
}

/// Applies pending forward-only migrations inside a `BEGIN IMMEDIATE` transaction.
pub(crate) fn run_migrations(conn: &mut Connection) -> Result<u32, StoreError> {
    let current = read_user_version(conn)?;
    if current > CURRENT_SCHEMA_VERSION {
        return Err(StoreError::UnsupportedSchemaVersion {
            found: current,
            supported: CURRENT_SCHEMA_VERSION,
        });
    }
    if current == CURRENT_SCHEMA_VERSION {
        return Ok(current);
    }

    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let tx_ver: u32 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if tx_ver > CURRENT_SCHEMA_VERSION {
        return Err(StoreError::UnsupportedSchemaVersion {
            found: tx_ver,
            supported: CURRENT_SCHEMA_VERSION,
        });
    }
    if tx_ver < 1 {
        tx.execute_batch(MIGRATION_0001)?;
        tx.pragma_update(None, "user_version", 1u32)?;
    }
    if tx_ver < 2 {
        tx.execute_batch(MIGRATION_0002)?;
        tx.pragma_update(None, "user_version", 2u32)?;
    }
    if tx_ver < 3 {
        tx.execute_batch(MIGRATION_0003)?;
        tx.pragma_update(None, "user_version", 3u32)?;
    }
    if tx_ver < 4 {
        tx.execute_batch(MIGRATION_0004)?;
        tx.pragma_update(None, "user_version", 4u32)?;
    }
    if tx_ver < 5 {
        tx.execute_batch(MIGRATION_0005)?;
        tx.pragma_update(None, "user_version", 5u32)?;
    }
    tx.commit()?;
    Ok(CURRENT_SCHEMA_VERSION)
}
