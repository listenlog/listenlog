-- Phase 3a: Keyset pagination & filtered server query indexes.
-- Drop redundant idx_listens_started_at (prefix-covered by idx_listens_started_id).
DROP INDEX IF EXISTS idx_listens_started_at;
CREATE INDEX IF NOT EXISTS idx_listens_started_id ON listens(started_at_utc DESC, id DESC);
CREATE INDEX IF NOT EXISTS idx_listens_artist_started ON listens(artist_norm, started_at_utc DESC);
