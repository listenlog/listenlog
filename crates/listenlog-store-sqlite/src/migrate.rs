use rusqlite::{Connection, TransactionBehavior};

use crate::error::StoreError;

/// Current forward-only schema version managed via `PRAGMA user_version`.
pub const CURRENT_SCHEMA_VERSION: u32 = 1;

const MIGRATION_0001: &str = include_str!("../migrations/0001_init.sql");

/// Applies required WAL, foreign key, busy timeout, and cache pragmas on every connection open.
pub(crate) fn apply_pragmas(conn: &Connection) -> Result<(), StoreError> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA foreign_keys = ON;
         PRAGMA busy_timeout = 15000;
         PRAGMA temp_store = FILE;
         PRAGMA cache_size = -16000;",
    )?;
    Ok(())
}

/// Reads `PRAGMA user_version`.
pub(crate) fn read_user_version(conn: &Connection) -> Result<u32, StoreError> {
    let ver: u32 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    Ok(ver)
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
    tx.commit()?;
    Ok(CURRENT_SCHEMA_VERSION)
}
