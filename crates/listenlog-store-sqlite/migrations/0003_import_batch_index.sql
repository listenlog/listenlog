-- Covering index for O(log N) per-batch MIN/MAX(started_at_utc) lookups in GET /api/v1/imports.
CREATE INDEX IF NOT EXISTS idx_raw_events_batch_started
    ON raw_events(import_batch_id, started_at_utc);
