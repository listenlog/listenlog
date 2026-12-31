# ROADMAP.md — ListenLog Delivery Plan

ListenLog follows strict SemVer (`0.x` milestones building cleanly toward `1.0.0`, no rushed or polluted releases).

## Phase 0 — Specification & Contracts *(Complete)*
- [x] Initialize `~/dev2027/listenlog` with `.gaugeblock/` and `storypole` (`LL-*`)
- [x] Author canonical 9-document specification suite
- [x] Run EGM review (`egm-design`, `egm-implementation-readiness`, `egm-zoom-out`) and fold findings into specs
- [x] Decompose Phase 1a & 1b into `storypole` tickets (`LL-1 .. LL-10`)

## Phase 1a — Offline Core, SQLite Store & CLI (`v0.1.0` — Complete)
Goal: End-to-end multi-ZIP offline import → deterministic deduplication → single-ZIP Aurral & ListenBrainz/Koito export from the CLI, with Day-1 4-crate seams and `ts-rs` bindings.
- **`listenlog-core`**:
  - Domain models, `SourceKind`, canonical `source_event_hash` (BLAKE3 v1 framing), `ProgressSink` + `ProgressEvent`, `ts-rs` DTOs behind `ts` feature
  - `normalize_key` (v1, preserving `&`/`,` in `artist_norm`) & complete-linkage interval/point deduplication engine
  - Streaming parsers (`Read`): Spotify Extended, Spotify Standard (with `intra_minute_seq`), YouTube Music Takeout, Last.fm CSV/JSON, ListenBrainz/Koito JSONL
  - Streaming serializers (`Write`): Aurral / Spotify Extended JSON chunks (full keyset, `COALESCE(ms_played, default_ms) >= min_ms`), ListenBrainz/Koito JSONL, CSV, JSON
- **`listenlog-store-sqlite`**:
  - `rusqlite` (bundled), WAL pragmas, `BEGIN IMMEDIATE`, `PRAGMA user_version` migrations (`0001_init.sql`)
  - Idempotent batched inserts (`raw_events`, `import_batches`), single full-rebuild dedupe transaction, `stats` queries
- **`listenlog-io`**:
  - Multi-ZIP discovery, auto-detection, streaming ZIP reader/writer, atomic output file writes
- **`listenlog-cli`**:
  - `clap` subcommands: `import`, `dedupe`, `export`, `stats`
  - `indicatif::MultiProgress` bars, `--json` stdout/stderr contract, documented exit codes

## Phase 1b — Remote API Sync & Diagnostics (`v0.2.0` — Complete)
Goal: Pull full & incremental history directly from remote scrobblers, plus CLI query & integrity tooling.
- **`listenlog-io`**:
  - Timestamp-bounded resumable Last.fm API client (`user.getRecentTracks`, HTTP 200 JSON error retry/backoff)
  - ListenBrainz / Koito API client (dynamic `X-RateLimit-*` handling, `duration`/`mbid_mapping` schema variants)
- **`listenlog-store-sqlite` & `listenlog-cli`**:
  - `sync_state` checkpointing
  - `listenlog sync <lastfm|listenbrainz|koito>`
  - `listenlog query` & `listenlog doctor` (exit code `3` on integrity failure)

## Phase 2 — Fuzzy Matching, Overrides & Terminal UI (`v0.3.0` — Complete)
Goal: Measure real-world dedupe residuals, add opt-in fuzzy matching + durable overrides, explicit query subcommands, and an interactive TUI.
- [x] Opt-in `--coalesce-paused-secs` for consecutive same-source split plays (`LL-12`)
- [x] Opt-in `--fuzzy` Jaro-Winkler track matching with confidence reporting (`LL-14`)
- [x] Durable `dedupe_overrides` (`force_merge` / `force_split`) CLI & TUI workflow (`LL-15`)
- [x] Explicit `listenlog query <plays|tracks|artists|sources>` subcommands (`LL-13`)
- [x] `listenlog tui` (`ratatui`): full-DB searchable `Plays`, `Tracks`, `Artists`, `Overview`, and `[d]` Dedupe Manager (`LL-16`)
- [ ] Optional `--include-podcasts` support for Spotify Extended (deferred P3: `LL-17`)

## Phase 3a — Server, Live Scrobbler, Web Console & Desktop App (`v0.4.0` — Complete)
Goal: Always-on self-hosted hub, embedded Web Console, and dual-mode Tauri v2 Desktop App ([ADR 0008](decisions/0008-server-architecture-and-security-model.md)).
- **`listenlog-store-sqlite` & `listenlog-io`**:
  - `ConnectionProfile` (`CliBulk = -16000`, `ServerWriter = -4000`, `ServerReader = -2000`), `SqliteStore::open_read_only`, keyset-paginated listen/export queries, and `0002_phase3a_indexes.sql`
  - Refactor `listenlog-io` remote API sync (`lastfm-api` / `listenbrainz-api`) to async `reqwest`
- **`listenlog-server` (`axum` library crate, `server` feature on `listenlog-cli`)**:
  - Single dedicated SQLite writer thread (`mpsc` cap `64`, `503 Retry-After`) + 2 persistent `SQLITE_OPEN_READ_ONLY` connections (`<= 8 MiB` cache) + temp-file spooled uploads/ZIP exports & chunked streaming JSONL/CSV/JSON exports
  - REST + SSE endpoints (`/api/v1/*`, `/api/v1/events`, `/api/v1/sync/*`, `/api/v1/dedupe/overrides`) with dual-mode Bearer + `HttpOnly; SameSite=Strict` cookie auth on non-loopback, `Host`/`Origin` CSRF guard on loopback, sibling `0600` `credentials.toml`, `--no-ui` headless mode, and `--cors-origin` decoupled frontend support
  - Opt-in ListenBrainz-compatible scrobble ingestion (`/1/submit-listens`, `/1/validate-token`) with debounced single deterministic `run_dedupe` and in-memory `NOW PLAYING` SSE push
  - Single-binary deployment via `rust-embed` (`embed-ui` fallback for headless Cargo builds) + Docker/Litestream S3/R2 deployment guide
- **Web Console (`web/`)**:
  - `bun` + latest `React` + latest `Vite` + `TypeScript 7.1` (`tsc`) + `TanStack` (Table/Virtual/Query/Router) + `Base UI`
  - CAD / Flight Instrument design system (`DESIGN.md`) consuming `ts-rs` bindings from `web/src/generated/`
  - Core views: Instrument Deck, Flight Log + Provenance Drawer, Ingest & Sync Bay (with credential config & "Sync Now"), Dedupe Workbench (with overrides), Export Bay, live `NOW PLAYING` strip, and non-loopback token unlock modal

## Phase 3b — Decentralized Media Enrichment & Entity Views (`v0.5.0`)
Goal: Local-first artwork and entity metadata in the Web Console with zero centralized ListenLog backend, zero SSRF, and lean FIFO caching ([ADR 0007](decisions/0007-decentralized-media-enrichment-and-local-cache.md)).
- **`listenlog-core` & `listenlog-io` (`listenlog_io::media`)**:
  - `normalize_album_key` and Phase 3b `ts-rs` DTOs (`ArtistContext`, `AlbumContext`, `MediaAssetRef`, `EnrichReport`, plus `artist_norm`/`album_norm`/`image_hash` on aggregates and `DoctorReport` media fields)
  - Extend `listenbrainz-api` (MBID Mapper/Metadata) and `lastfm-api` (artist bios/tags), and implement Medium-MVP `MediaProvider` cascade: Tier 1 (`listenbrainz-api`, Cover Art Archive, Wikidata/Wikimedia Commons), Tier 2 (Deezer public API), Tier 3 (optional `lastfm-api` BYOK)
  - Bounded coalesced background queue (`256`), per-provider rate limiters, magic-byte validation (`<= 2 MiB`), atomic `.tmp` + rename writes, and sibling `media/` FIFO cache (`500 MiB` default, excluding pinned overrides)
- **`listenlog-store-sqlite`, `listenlog-server` & `listenlog-cli`**:
  - Forward-only migration (`0003_phase3b_enrichment.sql`) adding `listens.album_norm`, `media_assets`, `entity_enrichment`, and `entity_overrides`
  - Zero-write local media proxy (`/api/v1/media/:hash`), `/api/v1/artists`, `/api/v1/tracks`, query-param entity lookup/refresh/UUID-override/local-image-upload endpoints, `--offline` toggle, `doctor` media reconciliation, and `listenlog enrich` CLI pre-warmer
- **Web Console (`web/`)**:
  - `24px`/`32px` thumbnails in lists/cards, dedicated Artist & Album detail views, metadata drawers, deterministic CAD geometric/monogram placeholders (`FETCH`/`OFFLINE`/`UNMATCHED`/`ERR`), and inline UUID/local-upload override dialog

## `v1.0.0` Graduation Criteria
- Zero open P0/P1 defects across CLI, TUI, `listenlog-server`, and Web Console
- Verified `< 35 MB` idle server RSS and `>= 50k` events/s bulk import benchmarks
- Complete Litestream S3/R2 restore-and-replicate soak test and published `lastfm-api` / `listenbrainz-api` crates
