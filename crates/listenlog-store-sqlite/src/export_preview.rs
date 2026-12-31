use listenlog_core::ExportFormat;
use listenlog_core::dto::{ExportConfig, ExportPreview};
use rusqlite::params_from_iter;
use rusqlite::types::Value as SqlValue;

use crate::SqliteStore;
use crate::error::StoreError;

impl SqliteStore {
    /// Counts canonical listens matching `ExportConfig` and estimates serialized output bytes.
    pub fn query_export_preview(&self, config: &ExportConfig) -> Result<ExportPreview, StoreError> {
        let mut sql =
            String::from("SELECT COUNT(*) FROM listens l WHERE COALESCE(l.ms_played, ?) >= ?");
        let mut bind: Vec<SqlValue> = vec![
            SqlValue::Integer(config.default_ms.unwrap_or(0)),
            SqlValue::Integer(config.min_ms),
        ];

        if let Some(from) = config.from_utc {
            sql.push_str(" AND l.started_at_utc >= ?");
            bind.push(SqlValue::Integer(from));
        }
        if let Some(to) = config.to_utc {
            sql.push_str(" AND l.started_at_utc <= ?");
            bind.push(SqlValue::Integer(to));
        }
        if config.exclude_skipped {
            sql.push_str(" AND (l.skipped IS NULL OR l.skipped != 1)");
        }
        if !config.sources.is_empty() {
            let placeholders = vec!["?"; config.sources.len()].join(", ");
            sql.push_str(&format!(
                " AND EXISTS (
                    SELECT 1 FROM listen_sources ls
                    CROSS JOIN raw_events re ON re.id = ls.raw_event_id
                    WHERE ls.listen_id = l.id AND re.source IN ({placeholders})
                  )"
            ));
            for src in &config.sources {
                bind.push(SqlValue::Text(src.as_str().to_string()));
            }
        }

        let count: u64 = self
            .conn
            .query_row(&sql, params_from_iter(bind), |r| r.get::<_, i64>(0))?
            as u64;

        // Empirical bytes-per-listen estimates for each format (ZIP reflects deflate compression).
        let bytes_per_listen: u64 = match config.format {
            ExportFormat::Aurral | ExportFormat::SpotifyExtended => 115,
            ExportFormat::Listenbrainz | ExportFormat::Koito => 260,
            ExportFormat::Csv => 135,
            ExportFormat::Json => 310,
        };

        Ok(ExportPreview {
            listens_count: count,
            estimated_bytes: count.saturating_mul(bytes_per_listen),
        })
    }

    /// Returns a lightweight fingerprint of the canonical `listens` table for export cache freshness.
    pub fn query_library_stamp(&self) -> Result<String, StoreError> {
        let (count, max_id, sum_src, max_ts): (i64, i64, i64, i64) = self.conn.query_row(
            "SELECT COUNT(*), COALESCE(MAX(id), 0), COALESCE(SUM(source_count), 0),
                    COALESCE(MAX(started_at_utc), 0)
             FROM listens",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;
        Ok(format!("{count}:{max_id}:{sum_src}:{max_ts}"))
    }
}
