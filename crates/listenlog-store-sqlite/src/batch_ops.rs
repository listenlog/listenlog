use listenlog_core::SourceKind;
use rusqlite::types::Value as SqlValue;
use rusqlite::{TransactionBehavior, params, params_from_iter};

use crate::SqliteStore;
use crate::error::StoreError;

impl SqliteStore {
    /// Toggles `import_batches.enabled` for the given batch IDs inside a single transaction.
    pub fn set_import_batches_enabled(
        &mut self,
        batch_ids: &[i64],
        enabled: bool,
    ) -> Result<u64, StoreError> {
        if batch_ids.is_empty() {
            return Ok(0);
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let placeholders = vec!["?"; batch_ids.len()].join(", ");
        let sql = format!("UPDATE import_batches SET enabled = ? WHERE id IN ({placeholders})");
        let mut bind: Vec<SqlValue> = Vec::with_capacity(batch_ids.len() + 1);
        bind.push(SqlValue::Integer(i64::from(enabled)));
        for &id in batch_ids {
            bind.push(SqlValue::Integer(id));
        }
        let updated = tx.execute(&sql, params_from_iter(bind))? as u64;
        tx.commit()?;
        Ok(updated)
    }

    /// Permanently deletes `raw_events` and `import_batches` for `batch_ids`, optionally resetting
    /// `sync_state` for `reset_sync_source` so a future sync can re-pull from scratch.
    pub fn delete_import_batches(
        &mut self,
        batch_ids: &[i64],
        reset_sync_source: Option<SourceKind>,
    ) -> Result<u64, StoreError> {
        if batch_ids.is_empty() && reset_sync_source.is_none() {
            return Ok(0);
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut deleted_events = 0u64;
        if !batch_ids.is_empty() {
            let placeholders = vec!["?"; batch_ids.len()].join(", ");
            let bind: Vec<SqlValue> = batch_ids.iter().map(|&id| SqlValue::Integer(id)).collect();
            let del_raw =
                format!("DELETE FROM raw_events WHERE import_batch_id IN ({placeholders})");
            deleted_events = tx.execute(&del_raw, params_from_iter(bind.clone()))? as u64;
            let del_batch = format!("DELETE FROM import_batches WHERE id IN ({placeholders})");
            tx.execute(&del_batch, params_from_iter(bind))?;
        }
        if let Some(src) = reset_sync_source {
            tx.execute(
                "DELETE FROM sync_state WHERE source = ?1",
                params![src.as_str()],
            )?;
        }
        tx.commit()?;
        Ok(deleted_events)
    }
}
