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

## Phase 3a — Server, Live Scrobbler & Core CAD Web Console (`v0.4.0`)
Goal: Always-on self-hosted hub and flight-instrument web console MVP.
- **`listenlog-server` (`axum`)**:
  - Dedicated single SQLite writer actor + `SQLITE_OPEN_READ_ONLY` read pool + keyset-paginated streaming exports
  - REST + SSE endpoints (`/api/v1/*`) with mandatory bearer auth on non-loopback binds
  - Opt-in ListenBrainz-compatible scrobble ingestion (`/1/submit-listens`, `/1/validate-token`) with partitioned incremental dedupe
  - Single-binary deployment via `rust-embed`
- **Web Console (`web/`)**:
  - `Vite` + `TypeScript 7.1` + `TanStack` (Table/Virtual/Query/Router) + `Base UI`
  - CAD / Flight Instrument design system (`DESIGN.md`) consuming `ts-rs` bindings from `web/src/generated/`
  - Core views: Instrument Deck, Flight Log + Provenance Drawer, Ingest & Sync Bay, Dedupe Workbench, Export Bay

## Phase 3b — Decentralized Media Enrichment & Rich Context (`v0.5.0` → `v1.0.0`)
Goal: Rich artwork and musical context in the Web Console with zero centralized ListenLog backend and local-first privacy ([ADR 0007](decisions/0007-decentralized-media-enrichment-and-local-cache.md)).
- **`listenlog-io` (`listenlog_io::media`)**:
  - Open-first provider cascade (MusicBrainz, Cover Art Archive, ListenBrainz Metadata/MBID Mapper/Similar Artists, Wikidata/Wikipedia) + zero-key fallbacks (Spotify oEmbed, YouTube thumbnails, Deezer) + optional BYOK (`LASTFM_API_KEY`, `FANARTTV_API_KEY`)
  - Coalesced per-provider rate-limited enrichment worker, magic-byte validation, sibling content-addressed `media/` cache with LRU disk cap
- **`listenlog-store-sqlite`, `listenlog-server` & `listenlog-cli`**:
  - Forward-only migration for `media_assets`, `entity_enrichment`, and `entity_overrides`
  - Local media proxy (`/api/v1/media/:hash`), entity context/refresh/override endpoints, `--offline` toggle, and `listenlog enrich` CLI pre-warmer
- **Web Console (`web/`)**:
  - Subtle thumbnails in lists/cards, dedicated Artist & Album detail views, rich Provenance/Entity drawers, deterministic CAD geometric/monogram placeholders, and inline match override controls
