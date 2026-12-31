-- Reversible soft-disable support for import_batches (1 = active in dedupe, 0 = excluded).
ALTER TABLE import_batches ADD COLUMN enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1));
