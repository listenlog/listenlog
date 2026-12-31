-- Covering indexes for fast GET /api/v1/stats source breakdowns and monthly coverage histograms.
CREATE INDEX IF NOT EXISTS idx_raw_events_source_started
    ON raw_events(source, started_at_utc);

CREATE INDEX IF NOT EXISTS idx_listens_source_started
    ON listens(primary_source, started_at_utc);
