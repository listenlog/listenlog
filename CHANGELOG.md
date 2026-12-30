# Changelog

All notable changes to **ListenLog** are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.3.0] - 2026-12-29

### Added
- **Interactive Terminal UI (`listenlog tui`, `LL-16`)**:
  - Feature-gated `ratatui` TUI (`default = ["tui"]` in `listenlog-cli`) with 4 primary tabs (`Plays`, `Tracks`, `Artists`, `Overview`) and a secondary **Dedupe Manager** (`[d]`).
  - Full-database SQL search (`/`), source filter cycling (`[f]`), automatic scroll pagination, drill-down from `Tracks`/`Artists` into `Plays` (`Enter`), `Source Details` side-pane, and interactive split (`[s]`) / keep-merged (`[m]`) override actions with live rebuild.
- **Explicit `listenlog query` subcommands (`LL-13`)**:
  - Replaced flat `query` with 4 explicit subcommands: `query plays`, `query tracks`, `query artists`, and `query sources <LISTEN_ID>`.
  - Exported new `ts-rs` DTOs: `TrackAggregate`, `ArtistAggregate`, `ListenProvenance`, and `DedupeOverrideEntry`.
- **Durable manual deduplication overrides (`LL-15`)**:
  - Added `dedupe_overrides` SQLite CRUD and `listenlog dedupe override <merge|split|list|remove>`.
- **Opt-in Jaro-Winkler fuzzy track matching (`LL-14`)**:
  - Added pure-Rust Jaro-Winkler matching within the same `artist_norm` behind `--fuzzy` and `--fuzzy-threshold` (default `0.88`), reporting `match_reason = fuzzy_window` and `confidence` on `DedupeMatchSample`.
- **Opt-in paused-segment coalescing (`LL-12`)**:
  - Added `--coalesce-paused-secs <N>` (default `0`, persistable via `--save-defaults`) to coalesce consecutive same-source split plays with no intervening tracks and sum `ms_played`.

## [0.2.1] - 2026-12-29

### Added
- **Standalone publishable vendor API crates** (`LL-11`):
  - `lastfm-api` (`v0.1.0`): Dual `async` + `blocking` Last.fm API v2 client with `native-tls`/`rustls`, MD5 `api_sig` signing, desktop session auth, and Error `8`/`16`/`29` exponential backoff.
  - `listenbrainz-api` (`v0.1.0`): Dual `async` + `blocking` ListenBrainz / Koito client with dynamic `X-RateLimit-*` / `Retry-After` throttling, `get_listens`, `validate_token`, and `submit_listens`.
- Full crates.io publishing metadata (`description`, `readme`, `keywords`, `categories`, explicit workspace dependency versions) across all 6 workspace crates.

### Changed
- Refactored `listenlog-io` to delegate Last.fm and ListenBrainz/Koito HTTP, signing, and rate-limiting to `lastfm-api` and `listenbrainz-api`.
- Reused HTTP/TLS keep-alive clients across sync pages in `listenlog-io` and switched `lastfm-api` pacing to elapsed-aware intervals (`min_gap - elapsed`).

## [0.2.0] - 2026-12-29

### Added
- **4-crate Rust 2024 workspace** (`listenlog-core`, `listenlog-store-sqlite`, `listenlog-io`, `listenlog-cli`) with `#![forbid(unsafe_code)]`, strict crate dependency edges, and Day-1 `ts-rs` TypeScript bindings in `web/src/generated/`.
- **Pure core engine (`listenlog-core`)**:
  - Versioned `v1` BLAKE3 `source_event_hash` over raw immutable fields for idempotent re-imports and Last.fm CSV/JSON/API convergence.
  - `v1` text normalization (`normalize_key`) preserving `&`/`,` in `artist_norm` and stripping YouTube Music & edition suffixes.
  - Single deterministic interval-vs-point complete-linkage deduplication engine with same-source repeat guard and durable `dedupe_overrides` support.
  - Streaming `Read`-based parsers for Spotify Extended, Spotify Standard (with `intra_minute_seq`), YouTube Music Takeout, Last.fm CSV/JSON, and ListenBrainz/Koito JSONL with structured `ParseWarning` reporting.
  - Streaming `Write`-based exporters for Aurral / Spotify Extended (full keyset, 100k chunks, `COALESCE(ms_played, default_ms) >= min_ms`), ListenBrainz/Koito JSONL, CSV, and JSON.
- **SQLite WAL store (`listenlog-store-sqlite`)**:
  - Bundled `rusqlite` with WAL pragmas, `BEGIN IMMEDIATE`, forward-only `PRAGMA user_version` migrations (`0001_init.sql`), immutable `raw_events` ledger, `import_warnings` (1,000-row safety cap + exact `warning_count`), `sync_state` checkpointing, and `doctor` diagnostics.
- **Multi-ZIP & Remote Sync (`listenlog-io`)**:
  - Multi-ZIP discovery, `--source auto` filename + content sniffing, ZIP noise skipping (`Streaming_History_Video_*`, `StreamingHistory_podcast_*`), atomic `.tmp` rename export writers (`--force`), and ListenBrainz `.zip` auto-wrapping.
  - Resumable timestamp-bounded API sync clients for Last.fm (HTTP 200 JSON error `8`/`16`/`29` backoff, configurable `--request-interval-ms`, and MD5 `api_sig` session-key signing for private profiles) and ListenBrainz/Koito (`X-RateLimit-*` / `Retry-After` throttling).
- **CLI (`listenlog-cli`)**:
  - Subcommands: `import`, `dedupe` (with `--save-defaults`), `export`, `stats`, `sync`, `auth lastfm` (auto-populating `.env` without printing secrets), `query` (with `(m:ss)` durations), and `doctor` (exit code `3` on integrity failure).
  - Human-friendly default output with lazy 2-line transient `indicatif` cockpit, `-v`/`--verbose` technical counters, `--json` single-object stdout contract, `.env` auto-loading, and daily rolling `tracing` logs.

### Spec & Architecture Foundation
- Initialized repository with `.gaugeblock/` and `storypole` (`LL` prefix).
- Authored canonical 9-document specification suite and MADR 4.0 ADRs (`0001`–`0006`).
