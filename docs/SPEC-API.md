# SPEC-API.md — CLI, HTTP/SSE, and Type Contracts

## 1. CLI Contract (`listenlog`)

### Global Conventions
- **Global flags**:
  - `--db <PATH>` (env: `LISTENLOG_DB`, default: OS data dir `listenlog/listenlog.sqlite`; auto-creates parent directories on write, never creates a DB file on `--dry-run` if absent)
  - `--json` (emit exactly one structured JSON object to `stdout`; disable `indicatif` progress bars; route all logs/warnings/errors to `stderr`)
  - `--quiet` / `-q` (suppress progress bars and informational output)
  - `--verbose` / `-v` (show full technical details: batch/raw/canonical counters, throughput `events/s`, per-archive technical breakdowns, and `info`-level diagnostics on `stderr`)
- **Logging**:
  - Structured operational logs via `tracing` (controlled by `RUST_LOG`; `stderr` defaults to `warn`, daily rolling log file in OS data dir `listenlog/logs/listenlog.log` retains 7 days at `info`). Logs record operational timings, counts, and errors only — never track metadata or API secrets.
- **Exit codes**:
  - `0` — success
  - `1` — runtime / IO / SQLite / API / partial-import error
  - `2` — CLI argument or validation error
  - `3` — `doctor` integrity failure
  - `130` — interrupted (`SIGINT`)

### `listenlog import` *(Phase 1a)*
Ingest one or more local export files (`.zip`, `.json`, `.jsonl`, `.csv`) or directories.
```text
listenlog import <PATHS>... [OPTIONS]
  --source <auto|spotify-extended|spotify-standard|yt-music|lastfm-csv|lastfm-json|listenbrainz|koito>
  --no-dedupe              Skip automatic deduplication rebuild after import
  --dry-run                Parse and report counts without creating/mutating SQLite
  --fail-fast              Abort on first malformed file instead of continuing remaining files
```
- Accepts **multiple ZIPs** in a single invocation (e.g., `listenlog import spotify_1.zip spotify_2.zip takeout.zip`).
- Each file is tracked in its own `import_batches` row. On file failure, that batch is marked `failed`, remaining files continue (unless `--fail-fast`), and the CLI exits `1`.
- Renders `indicatif::MultiProgress` per-file bars + aggregate throughput (`events/s`).

### `listenlog dedupe` *(Phase 1a)*
Rebuild or inspect canonical `listens` from `raw_events` (single deterministic full-rebuild path).
```text
listenlog dedupe [OPTIONS] [SUBCOMMAND]
  --window-secs <N>           Point-to-point complete-linkage window (default: from db_meta, initially 180)
  --grace-secs <N>            Interval-to-point grace margin (default: from db_meta, initially 60)
  --same-source-secs <N>      Same-source double-scrobble guard (default: from db_meta, initially 5)
  --coalesce-paused-secs <N>  Optional max pause gap (secs) to coalesce consecutive same-source split plays (default: 0 = off)
  --fuzzy                     Enable opt-in Jaro-Winkler fuzzy track title matching within same artist_norm
  --fuzzy-threshold <0..1>    Jaro-Winkler similarity threshold when --fuzzy is enabled (default: 0.88)
  --save-defaults             Persist the resolved threshold flags to `db_meta` for future `dedupe`/`import` runs (cannot combine with `--dry-run`, exits `2`)
  --dry-run                   Compute and display merge report without mutating `listens`
  --show-samples <N>          Print N merged pairs for inspection (default: 10)

listenlog dedupe override <merge|split> <RAW_EVENT_ID_A> <RAW_EVENT_ID_B>
listenlog dedupe override list
listenlog dedupe override remove <RAW_EVENT_ID_A> <RAW_EVENT_ID_B>
```

### `listenlog export` *(Phase 1a)*
Emit a clean archive from canonical `listens` (writes atomically via temp file; refuses to overwrite unless `--force`).
```text
listenlog export --format <aurral|spotify-extended|listenbrainz|koito|csv|json> -o <PATH> [OPTIONS]
  --from <DATE>            Inclusive start date (YYYY-MM-DD -> 00:00:00Z, or RFC3339)
  --to <DATE>              Inclusive end date (YYYY-MM-DD -> 23:59:59Z, or RFC3339)
  --source <SOURCE>...     Restrict to listens with provenance in specified source(s)
  --min-ms <N>             Exclude plays where COALESCE(ms_played, default_ms) < N (default: 30000 for aurral, 0 otherwise)
  --default-ms <N>         Fallback duration for durationless plays (default: 180000 for aurral)
  --exclude-skipped        Exclude listens where skipped == 1
  --force                  Overwrite existing output file
```

### `listenlog stats` *(Phase 1a)*
```text
listenlog stats [--from DATE] [--to DATE] [--top N]
```
Summary of raw vs. canonical counts, dedupe ratio, per-source breakdown, date coverage, and top N artists/tracks (default `N = 10`).

### `listenlog sync` *(Phase 1b)*
Pull listening history incrementally from remote APIs using timestamp-bounded resumable cursors (`sync_state`).
```text
listenlog sync <lastfm|listenbrainz|koito> [OPTIONS]
  --user <USERNAME>        Account username
  --api-key <KEY>          Last.fm API key (env: LASTFM_API_KEY)
  --api-secret <SECRET>    Last.fm shared secret for signed/private profile sync (env: LASTFM_API_SECRET)
  --session-key <SK>       Last.fm session key for private profiles (env: LASTFM_SESSION_KEY)
  --token <TOKEN>          ListenBrainz/Koito user token (env: LISTENBRAINZ_TOKEN / KOITO_TOKEN)
  --base-url <URL>         Required for Koito; defaults to https://api.listenbrainz.org for ListenBrainz
  --from <DATE>            Optional lower-bound UTC timestamp / ISO date
  --request-interval-ms <N> Minimum delay between API requests in ms (default: 400 for Last.fm, 0 for ListenBrainz/Koito)
  --full                   Reset cursor and re-scan full history (idempotent via source_event_hash)
  --no-dedupe              Skip automatic deduplication rebuild after sync

listenlog auth lastfm [--api-key <KEY>] [--api-secret <SECRET>]
  Interactive desktop OAuth flow (`auth.getToken` -> browser approval -> `auth.getSession`) to obtain a non-expiring `LASTFM_SESSION_KEY` for private profiles. Automatically writes `LASTFM_SESSION_KEY` into `.env` (without printing the key to stdout) when `.env` is present; prints `export LASTFM_SESSION_KEY=...` only when using shell env vars without `.env`.
```
*(If a `.env` file is present in the working directory, environment variables such as `LASTFM_API_KEY`, `LISTENBRAINZ_TOKEN`, and `KOITO_TOKEN` are loaded automatically; existing shell environment variables and explicit CLI flags always take precedence.)*

### `listenlog query` *(Phase 2 explicit subcommands)* & `listenlog doctor` *(Phase 1b)*
- `listenlog query` requires an explicit subcommand (no ambiguous default):
  - `listenlog query plays [--artist STR] [--track STR] [--source SRC] [--from DATE] [--to DATE] [--limit N]` — Chronological play log (`started_at_utc DESC`, default `--limit 50`).
  - `listenlog query tracks [--artist STR] [--track STR] [--source SRC] [--from DATE] [--to DATE] [--limit N]` — Unique songs aggregated by `(artist_norm, track_norm)`, ranked by play count + total listening time (default `--limit 25`).
  - `listenlog query artists [--artist STR] [--source SRC] [--from DATE] [--to DATE] [--limit N]` — Unique artists aggregated by `artist_norm`, ranked by play count + unique tracks + total listening time (default `--limit 25`).
  - `listenlog query sources <LISTEN_ID>` — Provenance audit showing the canonical listen and all contributing `raw_events` (`id`, `source`, timestamps, duration, `match_reason`, `delta_secs`).
- `listenlog doctor`: Runs `PRAGMA integrity_check`, reports WAL size & `user_version`, and flags orphaned `raw_events` (not present in `listen_sources`) or stale `import_batches` stuck in `running`. Exits `3` on integrity failure.

### `listenlog tui` *(Phase 2)*, `listenlog serve` *(Phase 3a)* & `listenlog enrich` *(Phase 3b)*
- `listenlog tui`: Launch `ratatui` terminal cockpit.
- `listenlog serve [--bind 127.0.0.1:8787] [--enable-scrobble-api] [--offline] [--media-cache-dir <PATH>] [--media-cache-max-mb <N>]`: Launch `axum` HTTP/SSE server + embedded CAD web UI. `--offline` (env: `LISTENLOG_OFFLINE=1`) disables outbound media/metadata lookups while continuing to serve cached assets; `--media-cache-max-mb` defaults to `500`.
- `listenlog enrich [--top-artists <N>] [--top-albums <N>] [--recent-days <N>] [--refresh]`: Batch pre-warm local media & rich context cache via the rate-limited provider cascade (Phase 3b).

---

## 2. Type Contract (`ts-rs` — Day 1)

All shared domain and API DTOs live in `listenlog-core::dto` from Day 1 with:
```rust
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
```

Canonical exported types:
- `SourceKind` (snake_case string enum)
- `CanonicalListen`
- `RawEventSummary`
- `ParseWarning`
- `ImportBatchReport` (includes `warning_count` and bounded `warnings: Vec<ParseWarning>`)
- `DedupeReport` & `DedupeMatchSample`
- `ExportConfig` & `ExportReport`
- `LibraryStats` & `SourceBreakdown`
- `TrackAggregate`, `ArtistAggregate`, `ListenProvenance`, `DedupeOverrideEntry`
- `DoctorReport`
- `ProgressEvent` (shared by CLI `indicatif` and Phase 3 server SSE)
- *(Phase 3b)* `EntityEnrichment`, `ArtistContext`, `AlbumContext`, `MediaAssetRef`, `EnrichmentOverride`, `EnrichReport`

Regeneration gate: `cargo test -p listenlog-core --features ts export_bindings`.

---

## 3. HTTP & Scrobbler API *(Phase 3 — `listenlog-server`)*

### Authentication Boundary
- When `--bind` is loopback (`127.0.0.1` / `::1`), `/api/v1/*` may run unauthenticated for local desktop use.
- When `--bind` is non-loopback (e.g., `0.0.0.0`), `/api/v1/*` **MUST** require `Authorization: Bearer <LISTENLOG_API_TOKEN>` (startup refuses to bind non-loopback without a configured token unless explicitly overridden via `--unsafe-no-auth`).

### REST + SSE (`/api/v1/...`)
- `GET  /api/v1/health` — DB status, schema `user_version`, listen counts.
- `GET  /api/v1/stats` — Aggregate metrics, source breakdown, timeline histogram.
- `GET  /api/v1/listens` — Keyset/cursor-paginated, filterable (`q`, `artist`, `source`, `from`, `to`, `sort`) for TanStack Table virtual scrolling.
- `GET  /api/v1/listens/:id/sources` — Provenance drawer (linked `raw_events` + `match_reason` + `delta_secs`).
- `POST /api/v1/imports` — Multipart multi-ZIP upload; returns `job_id`.
- `GET  /api/v1/jobs/:id/events` — Server-Sent Events stream of `ProgressEvent`.
- `POST /api/v1/dedupe/preview` & `POST /api/v1/dedupe/apply` — Dry-run & commit dedupe rules.
- `POST /api/v1/exports` — Keyset-paginated streaming download (Aurral ZIP / ListenBrainz JSONL / CSV).

### Media & Rich Context Endpoints *(Phase 3b)*
- `GET  /api/v1/media/:hash` — Serve cached image bytes from the local `media/` directory (`ETag`, `Cache-Control: public, max-age=31536000, immutable`; updates LRU `last_accessed_utc`).
- `GET  /api/v1/entities/artist/:artist_norm` — Return cached `ArtistContext` (portrait `MediaAssetRef`, bio, tags/genres, external links, similar artists, and enrichment status) and enqueue a lazy background lookup on cache miss (unless `--offline`).
- `GET  /api/v1/entities/album/:artist_norm/:album_norm` — Return cached `AlbumContext` (cover `MediaAssetRef`, release year, tags, links, related releases, and enrichment status) and enqueue a lazy background lookup on cache miss (unless `--offline`).
- `POST /api/v1/entities/:kind/refresh` — Force re-fetch for an artist or album, bypassing negative-cache TTL.
- `PUT  /api/v1/entities/:kind/override` & `DELETE /api/v1/entities/:kind/override` — Pin or clear a manual MBID or image URL override (`entity_overrides`) to correct mismatches.

### ListenBrainz-Compatible Scrobble Endpoint *(Opt-in, Phase 3)*
- `POST /1/submit-listens` (authenticated via `Authorization: Token <LISTENLOG_SCROBBLE_TOKEN>`)
  - `playing_now`: validated and acknowledged (`200 {"status": "ok"}`), **not** written to `raw_events`.
  - `single` / `import`: persisted as `raw_events` (`source = 'scrobble_api'`) via the single writer actor; incremental partitioned dedupe updates affected `(artist_norm, track_norm)` listens.
- `GET  /1/validate-token` — Returns `{"code": 200, "message": "Token valid.", "valid": true, "user_name": "..."}` (compatible with Pano Scrobbler, Multi-Scrobbler, and Navidrome).
