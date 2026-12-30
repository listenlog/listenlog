use listenlog_core::OverrideAction;
use listenlog_core::dto::DedupeOverrideEntry;
use rusqlite::{TransactionBehavior, params};

use crate::error::StoreError;
use crate::{SqliteStore, now_utc_secs};

impl SqliteStore {
    /// Persists or updates a durable `force_merge` / `force_split` override between two raw events.
    pub fn upsert_dedupe_override(
        &mut self,
        id_a: i64,
        id_b: i64,
        action: OverrideAction,
    ) -> Result<DedupeOverrideEntry, StoreError> {
        if id_a == id_b {
            return Err(StoreError::InvalidData(
                "cannot create override between identical raw_event IDs".to_string(),
            ));
        }
        let (a, b) = if id_a < id_b {
            (id_a, id_b)
        } else {
            (id_b, id_a)
        };
        let action_str = match action {
            OverrideAction::ForceMerge => "force_merge",
            OverrideAction::ForceSplit => "force_split",
        };
        let now = now_utc_secs();

        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO dedupe_overrides (raw_event_id_a, raw_event_id_b, action, created_at_utc)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(raw_event_id_a, raw_event_id_b)
             DO UPDATE SET action = excluded.action, created_at_utc = excluded.created_at_utc",
            params![a, b, action_str, now],
        )?;
        tx.commit()?;

        Ok(DedupeOverrideEntry {
            raw_event_id_a: a,
            raw_event_id_b: b,
            action: action_str.to_string(),
            created_at_utc: now,
        })
    }

    /// Lists all durable manual overrides ordered by creation time descending.
    pub fn list_dedupe_overrides(&self) -> Result<Vec<DedupeOverrideEntry>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT raw_event_id_a, raw_event_id_b, action, created_at_utc
             FROM dedupe_overrides
             ORDER BY created_at_utc DESC, raw_event_id_a ASC, raw_event_id_b ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(DedupeOverrideEntry {
                raw_event_id_a: row.get(0)?,
                raw_event_id_b: row.get(1)?,
                action: row.get(2)?,
                created_at_utc: row.get(3)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Removes a durable override between two raw event IDs. Returns `true` if a row was deleted.
    pub fn remove_dedupe_override(&mut self, id_a: i64, id_b: i64) -> Result<bool, StoreError> {
        let (a, b) = if id_a < id_b {
            (id_a, id_b)
        } else {
            (id_b, id_a)
        };
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let deleted = tx.execute(
            "DELETE FROM dedupe_overrides WHERE raw_event_id_a = ?1 AND raw_event_id_b = ?2",
            params![a, b],
        )?;
        tx.commit()?;
        Ok(deleted > 0)
    }
}
