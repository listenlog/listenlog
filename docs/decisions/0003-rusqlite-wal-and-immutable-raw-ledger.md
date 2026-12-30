---
status: accepted
date: 2026-12-29
decision-makers: Colin Wolff (owner)
---

# `rusqlite` WAL store with immutable `raw_events` ledger and BLAKE3 hashing

## Context and Problem Statement

ListenLog needs fast bulk ingestion (`>= 50k` events/sec), zero external database administration, idempotent re-imports across overlapping ZIPs and API syncs, and safe evolution into a Phase 3 server accepting live scrobbles.

## Decision Drivers

* Single-file local database with fast synchronous bulk writes in the CLI.
* Idempotency across re-imports and format variants (e.g., Last.fm CSV vs. API) that never breaks when text normalization rules improve.
* Non-destructive provenance so deduplication can be re-run without original ZIP files.
* Avoiding SQLite `BEGIN DEFERRED` deadlocks and `AUTOINCREMENT` overhead.

## Considered Options

* `rusqlite` (bundled SQLite, WAL, `BEGIN IMMEDIATE`, `PRAGMA user_version`, no `AUTOINCREMENT`) + immutable `raw_events` + versioned raw-field BLAKE3 `source_event_hash`
* `sqlx` async SQLite with runtime/compile-time query macros
* Single mutable `listens` table updated in place on import

## Decision Outcome

Chosen option: "`rusqlite` WAL store with immutable `raw_events` ledger and BLAKE3 hashing", because synchronous `rusqlite` gives minimal overhead for CLI bulk transactions, wraps cleanly behind a single writer actor in Phase 3, and keeps raw provenance immutable while `source_event_hash` (`"v1\0..."` over raw fields only) guarantees idempotent re-imports.

### Consequences

* Good, because re-importing multi-part ZIPs or re-running `dedupe` after a normalization fix is completely lossless and idempotent.
* Good, because dropping `AUTOINCREMENT` and using `BEGIN IMMEDIATE` avoids `sqlite_sequence` overhead and read-to-write upgrade `SQLITE_BUSY` deadlocks.
* Bad, because Phase 3 `listenlog-server` must explicitly isolate writes behind a dedicated writer thread/actor rather than sharing an async pool.

### Confirmation

Integration tests in `listenlog-store-sqlite` verify: (1) re-importing identical fixtures inserts 0 new `raw_events`, (2) Last.fm CSV and API fixtures for the same scrobble produce identical `source_event_hash`, and (3) `PRAGMA user_version` rejects newer schema versions cleanly.
