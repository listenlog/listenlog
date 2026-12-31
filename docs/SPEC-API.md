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

### `listenlog tui` *(Phase 2)*
```text
listenlog tui
```
Launch the `ratatui` terminal cockpit.

### `listenlog serve` *(Phase 3a)*
Launch the `axum` HTTP/SSE server, optional ListenBrainz-compatible scrobbler, and embedded CAD Web Console.
```text
listenlog serve [OPTIONS]
  --bind <ADDR:PORT>                  Bind address (default: 127.0.0.1:8787)
  --enable-scrobble-api               Enable /1/submit-listens and /1/validate-token (requires LISTENLOG_SCROBBLE_TOKEN; exits 2 if unset)
  --scrobble-dedupe-debounce-secs <N> Debounce window for live scrobble dedupe (default: 3; max-wait ceiling: 15)
  --no-ui                             Disable embedded Web Console SPA (headless API/scrobbler mode)
  --cors-origin <ORIGIN>              Explicit allowed CORS origin with credentials for a decoupled frontend (env: LISTENLOG_CORS_ORIGIN; default: disabled)
  --trust-proxy                       Trust X-Forwarded-Proto: https from a reverse proxy when setting Secure session cookies
  --max-upload-mb <N>                 Maximum multipart upload size in MiB for POST /api/v1/imports (default: 256)
  --unsafe-no-auth                    Allow unauthenticated non-loopback bind without LISTENLOG_API_TOKEN
  --offline                           (Phase 3b) Suppress outbound media enrichment while serving cached assets (env: LISTENLOG_OFFLINE=1)
  --media-cache-dir <PATH>            (Phase 3b) Override sibling media/ directory (default: <db_dir>/media)
  --media-cache-max-mb <N>            (Phase 3b) FIFO disk budget in MiB for non-pinned cached media assets (default: 500)
```
- **Environment variables**: `LISTENLOG_API_TOKEN` (when set, authentication is ALWAYS enforced even on loopback; required on non-loopback binds unless `--unsafe-no-auth`, exits `2` if missing), `LISTENLOG_SCROBBLE_TOKEN` (required with `--enable-scrobble-api`, exits `2` if missing), `LISTENLOG_SCROBBLE_USER` (returned as `user_name` in `/1/validate-token`, default `"listenlog"`), `LISTENLOG_CORS_ORIGIN`, `LISTENLOG_OFFLINE`.
- **Web-configured sync credentials (`<db_dir>/credentials.toml`)**: Stored with `0600` permissions (created via `0o600` temp file + `sync_all` + atomic `rename`, serialized behind an in-process mutex; write-only via API, never in SQLite). TOML tables: `[lastfm]` (`account`, `api_key`, `api_secret`, `session_key`), `[listenbrainz]` (`account`, `token`), `[koito]` (`account`, `base_url`, `token`). Env/`.env` variables always take precedence.
- **Startup recovery**: Any stale `import_batches` stuck in `running` from a prior crash are marked `failed` on startup, and if orphaned `raw_events` (absent from `listen_sources`) exist from a prior crash, a recovery `run_dedupe` executes before serving. On graceful shutdown (`SIGTERM`/`SIGINT`), any pending debounced dedupe is flushed before exiting.

### `listenlog enrich` *(Phase 3b)*
Batch pre-warm local media & entity metadata cache via the rate-limited provider cascade.
```text
listenlog enrich [OPTIONS]
  --top-artists <N>           Pre-warm top N artists by play count (default: 50)
  --top-albums <N>            Pre-warm top N albums by play count (default: 50)
  --recent-days <N>           Pre-warm entities played in the last N days (default: 30)
  --refresh                   Force re-fetch, bypassing both positive and negative cache TTLs
  --media-cache-dir <PATH>    Override sibling media/ directory (default: <db_dir>/media)
  --media-cache-max-mb <N>    FIFO disk budget in MiB for cached media assets (default: 500)
```
Exits `2` if `LISTENLOG_OFFLINE=1` is set.

---

## 2. Type Contract (`ts-rs` — Day 1)

All shared domain and API DTOs live in `listenlog-core::dto` from Day 1 with:
```rust
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
```
Every new DTO MUST be registered in `listenlog_core::dto::ts_tests::export_bindings`, and all new `i64`/`u64` fields MUST carry `#[cfg_attr(feature = "ts", ts(type = "number"))]` (or `"number | null"`) to avoid TypeScript `bigint` drift.

Canonical exported types:
- **Phase 1–2 (extended in Phase 3)**:
  - `SourceKind` (snake_case string enum), `CanonicalListen` *(Phase 3b adds `album_norm: String`)*, `RawEventSummary`, `ParseWarning`, `ImportBatchReport`, `DedupeReport` *(includes `reason_counts: Vec<ReasonCount>` and `delta_histogram: Vec<DeltaBucket>`)*, `DedupeMatchSample` *(includes `primary_raw_id: i64`, `merged_raw_id: i64`)*, `ExportConfig`, `ExportReport`, `SourceBreakdown`, `ListenProvenance`, `DedupeOverrideEntry`.
  - `LibraryStats` *(Phase 3a adds `total_ms_played: u64`, `unique_artists: u64`, `unique_tracks: u64`, `monthly_coverage: Vec<MonthlySourceBucket>`)* and `RankedCount` *(includes `total_ms: u64`; Phase 3b adds `artist_norm?: String`, `image_hash?: String`)*.
  - `ArtistAggregate` *(Phase 3b adds `artist_norm: String`, `image_hash?: String`)* and `TrackAggregate` *(Phase 3b adds `artist_norm: String`, `album_norm?: String`, `image_hash?: String`)*.
  - `DoctorReport` *(Phase 3b adds `orphaned_media_files: u64`, `dangling_media_assets: u64`)*.
  - `ProgressEvent` *(Phase 3a adds terminal variants `JobCompleted { summary: String }` and `JobFailed { error: String }`)*.
- **Phase 3a (Server & Web Console)**:
  - `ApiError { code: String, message: String, #[cfg_attr(feature = "ts", ts(type = "unknown"))] details?: serde_json::Value }`
  - `AuthSessionRequest { token: String }`
  - `HealthResponse { status: "ok", user_version: u32, raw_count?: u64, listen_count?: u64, scrobble_api_enabled?: bool }` *(counts omitted when unauthenticated)*
  - `MonthlySourceBucket { month: String /* UTC YYYY-MM */, source: SourceKind, count: u64 }`
  - `ListenListItem { listen: CanonicalListen, album_image_hash?: String, artist_image_hash?: String }` *(image hashes populated in Phase 3b)*
  - `ListensPage { items: Vec<ListenListItem>, next_cursor?: String, has_more: bool }`
  - `JobAccepted { job_id: String }`
  - `JobStatusResponse { job_id: String, kind: "import" | "sync" | "export", status: "running" | "completed" | "failed", progress?: ProgressEvent, error?: String }`
  - `SyncStatusEntry { id: String, source: SourceKind, label?: String, account?: String, base_url?: String, configured: bool, forward_cursor_ts_utc?: i64, backfill_complete: bool, updated_at_utc?: i64 }`
  - `SyncCredentialsUpdate { connection_id?: String, source: SourceKind, label?: String, account?: String, base_url?: String /* koito only */, api_key?: String, api_secret?: String, session_key?: String, token?: String }` *(write-only; `None` preserves existing value, `Some("")` clears)*
  - `LastfmAuthStartRequest { connection_id?: String, label?: String, api_key?: String, api_secret?: String }` *(saves non-empty values onto the target/new connection before requesting a Last.fm auth token)*
  - `LastfmAuthStartResponse { connection_id: String, token: String, authorize_url: String }`
  - `LastfmAuthFinishRequest { connection_id?: String, token: String }`
  - `LastfmAuthFinishResponse { connection_id: String, username: String }` *(raw `session_key` is saved server-side and never returned)*
  - `SyncTriggerRequest { connection_id?: String, account?: String, full?: bool, no_dedupe?: bool }` *(never accepts `base_url`)*
  - `DedupeRequest { window_secs?: u64, grace_secs?: u64, same_source_secs?: u64, coalesce_paused_secs?: u64, fuzzy?: bool, fuzzy_threshold?: f64, save_defaults?: bool }`
  - `DedupeOverrideRequest { raw_event_id_a: i64, raw_event_id_b: i64, action: OverrideAction }`
  - `ImportBatchToggleRequest { batch_ids: Vec<i64>, enabled: bool }` & `ImportBatchDeleteRequest { batch_ids: Vec<i64>, reset_sync_source?: SourceKind, delete_upload_filename?: String }`
  - `ExportRequest { format: ExportFormat, from?: String, to?: String, sources?: Vec<SourceKind>, min_ms?: u64, default_ms?: u64, exclude_skipped?: bool, raw_only?: bool }`
  - `ExportPreview { listens_count: u64, estimated_bytes: u64 }`
  - `ExportArtifact { id: String, fingerprint: String, format: ExportFormat, filename: String, label: String, listens_count: u64, byte_size: u64, created_at_utc: i64, fresh: bool }`
  - `ExportJobResponse { status: "ready" | "running", job_id?: String, artifact?: ExportArtifact }`
  - `LibraryInsights { circadian: Vec<CircadianCell>, daily_calendar: Vec<DailyActivity>, streaks: StreakSummary, discovery_monthly: Vec<DiscoveryMonth>, sessions: SessionStats, concentration: ConcentrationStats }`
  - `ReasonCount { reason: MatchReason, count: u64 }` & `DeltaBucket { label: String, min_secs: i64, max_secs: i64, count: u64 }`
  - `NowPlayingState { artist: String, track: String, album?: String, started_at_utc: i64, expires_at_utc: i64 }`
  - `ServerEvent` (tagged enum: `NowPlaying(NowPlayingState)` | `ScrobbleIngested { count: u64 }` | `EntityEnriched { entity_kind: "artist" | "album", artist_norm: String, album_norm: String, status: EnrichmentStatus, image_hash?: String }`)
- **Phase 3b (Media & Entity Metadata)**:
  - `EnrichmentStatus` (`"pending" | "ok" | "not_found" | "error" | "offline"`)
  - `MediaAssetRef { hash: String, url: String, mime_type: String, byte_size: u64 }`
  - `EntityLink { label: String, url: String }`
  - `ArtistContext { artist_norm: String, status: EnrichmentStatus, image?: MediaAssetRef, mbid?: String, bio_summary?: String, tags: Vec<String>, links: Vec<EntityLink>, source_provider?: String, has_override: bool }`
  - `AlbumContext { artist_norm: String, album_norm: String, status: EnrichmentStatus, image?: MediaAssetRef, mbid?: String, release_year?: i32, tags: Vec<String>, links: Vec<EntityLink>, source_provider?: String, has_override: bool }`
  - `EnrichmentOverrideRequest { pinned_mbid?: String }` *(UUID-validated)*
  - `EnrichReport { artists_checked: u64, albums_checked: u64, fetched: u64, cached: u64, not_found: u64, errors: u64 }`

Regeneration gate: `cargo test -p listenlog-core --features ts export_bindings`.

---

## 3. HTTP, SSE & Scrobbler API *(Phase 3 — `listenlog-server`)*

### Authentication, CSRF, CORS & Routing Boundary
- **Authenticated mode (non-loopback OR whenever `LISTENLOG_API_TOKEN` is set)**:
  - Non-loopback binds fail closed at startup (exit `2`) unless `LISTENLOG_API_TOKEN` is set or `--unsafe-no-auth` is passed. When `LISTENLOG_API_TOKEN` is set, auth is **always** enforced (even on loopback behind a reverse proxy, and loopback-only `Host` restrictions do not apply).
  - All `/api/v1/*` routes (except `GET /api/v1/health` and `POST /api/v1/auth/session`) require either:
    1. `Authorization: Bearer <LISTENLOG_API_TOKEN>` (constant-time comparison), OR
    2. Session cookie `listenlog_session` (`Path=/api/v1; HttpOnly`; value = keyed BLAKE3 digest of `LISTENLOG_API_TOKEN`, stateless across restarts without exposing the raw token) issued by `POST /api/v1/auth/session`.
  - **Cookie attributes & `--cors-origin`**: By default, `listenlog_session` sets `SameSite=Strict` (plus `Secure` when `--trust-proxy` sees `X-Forwarded-Proto: https`). When `--cors-origin <ORIGIN>` is configured with a cross-site `https://` origin, `listenlog_session` sets `SameSite=None; Secure` and ALL mutating `/api/v1/*` requests MUST pass strict `Origin == <cors-origin>` validation to preserve CSRF protection.
- **Unauthenticated loopback mode (`127.0.0.1` / `::1` without `LISTENLOG_API_TOKEN`)**:
  - `/api/v1/*` runs unauthenticated for local desktop use. All `/api/v1/*` requests MUST pass RFC 3986 `Host` authority validation (`localhost`, `127.0.0.1`, `[::1]`, parsed via `http::uri::Authority`), and all mutating `/api/v1/*` requests (`POST`, `PUT`, `DELETE`) MUST pass `Origin` or `Sec-Fetch-Site: same-origin` validation (failing closed `403` when both headers are absent; local `curl` scripts pass `-H 'Sec-Fetch-Site: same-origin'`). Loopback `Host` validation never blocks token-authenticated `/1/*` scrobbler routes.
- **CORS**: Cross-origin requests are disallowed by default. Setting `--cors-origin <ORIGIN>` enables explicit `Access-Control-Allow-Origin: <ORIGIN>` with `Access-Control-Allow-Credentials: true`.
- **SPA fallback**: When `--no-ui` is not set and compiled with `embed-ui`, unknown non-API paths serve embedded `index.html` (`200`); unknown `/api/*` paths return JSON `404` (`ApiError`); unknown `/1/*` paths return ListenBrainz JSON `404 {"code": 404, "error": "Not found"}`.
- **Unified error envelope**: All `/api/v1/*` errors return `ApiError` JSON with standard HTTP status codes (`400`, `401`, `403`, `404`, `409`, `413`, `422`, `503` with `Retry-After` on writer actor saturation).

### Phase 3a REST + SSE Endpoints (`/api/v1/...`)
- `POST /api/v1/auth/session` — Body `AuthSessionRequest`; constant-time check against `LISTENLOG_API_TOKEN` (with basic rate-limit backoff on repeated `401`s) → `204 No Content` + `Set-Cookie: listenlog_session=...` (or `401`).
- `DELETE /api/v1/auth/session` — Clears `listenlog_session` cookie → `204 No Content`.
- `GET  /api/v1/health` — Exempt from auth; returns `200 HealthResponse` (`status` + `user_version`; counts included only when authenticated or on unauthenticated loopback) for Docker/K8s probes.
- `GET  /api/v1/doctor` — Runs `PRAGMA integrity_check`, WAL size, schema version, orphaned enabled `raw_events`, and stale batch audit → `200 DoctorReport`.
- `GET  /api/v1/stats` — Optional `?from=&to=&top=`; returns `200 LibraryStats` (including `total_ms_played`, `unique_artists`, `unique_tracks`, and `monthly_coverage` UTC `YYYY-MM` histogram).
- `GET  /api/v1/insights` — Optional `?from=&to=&tz_offset_mins=`; returns `200 LibraryInsights` (7×24 circadian heatmap, 365-day calendar, streak summary, monthly discovery vs. repeat counts, session & skip telemetry, catalog concentration, and top-artist 12-month sparklines).
- `GET  /api/v1/listens` — Keyset-paginated `200 ListensPage`:
  - Query params: `cursor` (opaque base64url `(sort_key, id)`), `limit` (default `100`, max `500`), `sort` (`started_at_desc` default | `started_at_asc`), `q` (case-insensitive substring over `artist`, `track`, `album`), `artist` (`artist_norm` exact match), repeatable `source`, `from`, `to` *(Phase 3b adds `album` = `album_norm` exact match)*.
- `GET  /api/v1/listens/:id/sources` — Returns `200 ListenProvenance` (or `404`).
- `GET  /api/v1/imports` — Returns `200 Vec<ImportBatchReport>` (recent batches & bounded warnings, including `enabled` flag).
- `PUT  /api/v1/imports/batches/toggle` — Body `ImportBatchToggleRequest`; toggles `import_batches.enabled` (soft-disable/re-enable) and rebuilds canonical `listens` via `run_dedupe` → `200 DedupeReport`.
- `POST /api/v1/imports/batches/delete` — Body `ImportBatchDeleteRequest`; permanently deletes `raw_events` and `import_batches` for the specified batch IDs, optionally resets `sync_state` for a service and removes a retained upload file, and rebuilds `listens` via `run_dedupe` → `200 DedupeReport`.
- `GET  /api/v1/imports/files` — Returns `200 Vec<String>` of retained uploaded filenames in `<db_dir>/uploads/`.
- `GET  /api/v1/imports/files/:filename` — Streams a retained uploaded file from `<db_dir>/uploads/` (`Content-Disposition: attachment`; rejects path traversal with `400`, missing file with `404`).
- `POST /api/v1/imports` — `multipart/form-data` (`files[]`, optional `source`, `no_dedupe`), streamed directly to disk (max `--max-upload-mb`, zip-bomb cap `512 MiB` decompressed / `1,000` entries; max `1` concurrent import job → `409 Conflict`, `413` on size cap), retained in `<db_dir>/uploads/<filename>` for re-download, and parsed in parallel (up to 4 files) → `202 Accepted` with `JobAccepted`.
- `GET  /api/v1/jobs` — Returns `200 Vec<JobStatusResponse>` of active and recently retained jobs (newest first) from the bounded 32-job ring buffer so clients can reattach SSE streams after a page reload.
- `GET  /api/v1/jobs/:id` — Returns `200 JobStatusResponse` (or `404`) from the bounded 32-job in-memory ring buffer (15-min retention).
- `POST /api/v1/jobs/:id/cancel` — Signals cooperative cancellation for a running job (`200 JobStatusResponse` or `404`); remote syncs stop cleanly after committing the current page checkpoint.
- `GET  /api/v1/jobs/:id/events` — SSE stream of `ProgressEvent` (`event: progress | completed | failed`); immediately emits current snapshot/terminal event on connect (eliminating late-subscriber races) plus `: keep-alive` comments every 15s.
- `GET  /api/v1/events` — Broadcast SSE stream (`tokio::sync::broadcast`) emitting `ServerEvent` (`now_playing`, `scrobble_ingested`, and Phase 3b `entity_enriched`) with 15s `: keep-alive` comments; immediately emits any active (non-expired) `NowPlayingState` upon connect.
- `GET  /api/v1/sync/status` — Returns `200 Vec<SyncStatusEntry>` for all configured/saved service connections (supports multiple accounts per service; reads `sync_state` + `credentials.toml`; never returns raw secrets).
- `PUT  /api/v1/sync/credentials` — Body `SyncCredentialsUpdate` (`400` if `source` is non-syncable; `base_url` allowed ONLY for `koito`, validated as `http://` or `https://` and rejecting link-local/cloud metadata IPs `169.254.0.0/16`, `fe80::/10`, `fd00:ec2::254`); atomically creates or updates the connection in `<db_dir>/credentials.toml` → `204 No Content`.
- `DELETE /api/v1/sync/connections/:id` — Removes a saved connection (and clears matching legacy credentials if `default-<source>`) from `<db_dir>/credentials.toml` without deleting already-imported plays → `204 No Content` (or `404`).
- `POST /api/v1/sync/lastfm/auth/start` — Body `LastfmAuthStartRequest`; saves any provided `api_key`/`api_secret`/`label` onto the target (or newly created) Last.fm connection in `<db_dir>/credentials.toml`, requests a temporary Last.fm auth token (`auth.getToken`), and returns `200 LastfmAuthStartResponse` (`connection_id`, `token`, browser `authorize_url`).
- `POST /api/v1/sync/lastfm/auth/finish` — Body `LastfmAuthFinishRequest`; exchanges the approved Last.fm token via `auth.getSession`, persists `account` and `session_key` onto the target connection in `0600` `<db_dir>/credentials.toml`, and returns `200 LastfmAuthFinishResponse` (`connection_id`, `username`; raw `session_key` is never echoed).
- `POST /api/v1/sync/:source` — Optional body `SyncTriggerRequest` (never accepts `base_url`; ListenBrainz/Last.fm use hardcoded official origins, Koito uses saved `credentials.toml`/env `base_url`); runs async `listenlog-io` sync job → `202 Accepted` with `JobAccepted` (`400` if source unconfigured/non-syncable, `409` if sync for that connection is already running).
- `GET  /api/v1/dedupe/config` — Returns the currently saved `DedupeConfig` defaults from `db_meta` → `200 DedupeConfig`.
- `POST /api/v1/dedupe/preview` & `POST /api/v1/dedupe/apply` — Body `DedupeRequest` → `200 DedupeReport`.
- `GET  /api/v1/dedupe/overrides`, `POST /api/v1/dedupe/overrides` (`DedupeOverrideRequest` → `201`), `DELETE /api/v1/dedupe/overrides/:a/:b` (`204`).
- `GET  /api/v1/exports/preview` — Same query params as `GET /api/v1/exports`; returns `200 ExportPreview` (`listens_count` + `estimated_bytes`) without generating the full archive.
- `POST /api/v1/exports/jobs` — Body `ExportRequest`; checks `<db_dir>/exports/` for a fresh matching artifact (`200 ExportJobResponse { status: "ready", artifact }`), reattaches to an identical in-flight export job (`202`), or queues a new async `JobKind::Export` job (max `2` concurrent → `409 Conflict`) emitting row-level `ProgressEvent`s on `GET /api/v1/jobs/:id/events` (`202 ExportJobResponse { status: "running", job_id }`).
- `GET  /api/v1/exports/artifacts` — Lists retained artifacts in `<db_dir>/exports/` (bounded FIFO cap: 10 files / 500 MiB) with live `fresh: bool` against the current library stamp.
- `GET  /api/v1/exports/artifacts/:id/download` — Streams a completed export artifact with `Content-Length` and `Content-Disposition: attachment`.
- `DELETE /api/v1/exports/artifacts/:id` — Removes a retained export artifact and its sidecar metadata (`204 No Content`).
- `GET  /api/v1/exports` *(query params matching `ExportRequest`, for native `<a download>` browser streaming)* & `POST /api/v1/exports` *(JSON body `ExportRequest`)* — Returns `200` with format-appropriate `Content-Type` and `Content-Disposition: attachment; filename="..."` (JSONL/CSV/JSON streamed in 5k-row keyset chunks; Aurral/Spotify ZIP spooled to ephemeral `tempfile::NamedTempFile` via 5k-row keyset reads + `ZipWriter` and streamed with `Content-Length`).

### Phase 3b Media, Aggregate & Entity Endpoints
- `GET  /api/v1/artists` & `GET /api/v1/tracks` — Optional `?q=&source=&from=&to=&limit=50`; returns `200 Vec<ArtistAggregate>` / `Vec<TrackAggregate>`.
- `GET  /api/v1/media/:hash` — Validates 64-char lowercase ASCII hex (`400` otherwise); zero-write read path querying `media_assets.mime_type` to derive `.<ext>` and serving cached image bytes with `ETag`, `Cache-Control: private, max-age=31536000, immutable`, and `X-Content-Type-Options: nosniff`. Missing file on disk (`ENOENT`) enqueues stale `media_assets` cleanup and returns `404`.
- `GET  /api/v1/entities/artist?artist=<artist_norm>` — Returns `200 ArtistContext` (`status: pending` on cache miss while enqueuing background lookup unless `--offline`).
- `GET  /api/v1/entities/album?artist=<artist_norm>&album=<album_norm>` — Returns `200 AlbumContext` (`status: pending` on cache miss while enqueuing background lookup unless `--offline`).
- `POST /api/v1/entities/refresh?kind=<artist|album>&artist=<artist_norm>[&album=<album_norm>]` — Bypasses TTLs and enqueues re-fetch → `202 Accepted` (`409` under `--offline`).
- `PUT  /api/v1/entities/override?kind=<artist|album>&artist=<artist_norm>[&album=<album_norm>]` — Body `EnrichmentOverrideRequest` (strictly UUID-validated `pinned_mbid`; populates `artist_raw`/`album_raw` from `listens`); triggers re-enrichment unless `--offline` and returns `200 ArtistContext` / `AlbumContext` (or `422`).
- `DELETE /api/v1/entities/override?kind=<artist|album>&artist=<artist_norm>[&album=<album_norm>]` — Clears manual MBID and uploaded image override → `204 No Content`.
- `PUT  /api/v1/entities/image?kind=<artist|album>&artist=<artist_norm>[&album=<album_norm>]` — Direct local image upload (`multipart/form-data` field `file`, or raw `image/*` body; max `2 MiB`, magic-byte validated as JPEG/PNG/WebP); stores in `media/` + `media_assets` (`source_provider = 'local_upload'`), populates `artist_raw`/`album_raw` from `listens`, and updates `entity_overrides.pinned_image_hash` (excluded from FIFO eviction) → `200 MediaAssetRef` (`413`/`422` on size/format violation; works identically under `--offline`).

### ListenBrainz-Compatible Scrobble Endpoint *(Opt-in, Phase 3a)*
- `POST /1/submit-listens` (authenticated via `Authorization: Token <LISTENLOG_SCROBBLE_TOKEN>`, constant-time comparison; max `1 MiB` body / `1,000` listens → `413`; ListenBrainz-compatible error JSON `{"code": 400|401, "error": "..."}`):
  - `playing_now`: validated (`listened_at` omitted), acknowledged (`200 {"status": "ok"}`), stored in memory for 5 minutes (not written to `raw_events`), and broadcast as `ServerEvent::NowPlaying` on `/api/v1/events`.
  - `single` / `import`: persisted as `raw_events` (`source = 'scrobble_api'`) via the single writer actor; when `events_inserted > 0`, schedules the single deterministic `run_dedupe` with `--scrobble-dedupe-debounce-secs` (default `3s`, `15s` max-wait ceiling) and broadcasts `ServerEvent::ScrobbleIngested` **after** `run_dedupe` commits so Web Console invalidations always read materialized `listens`.
- `GET  /1/validate-token` (authenticated via `Authorization: Token <token>`) — Returns `200 {"code": 200, "message": "Token valid.", "valid": true, "user_name": "<LISTENLOG_SCROBBLE_USER>"}` on match, or `200 {"code": 200, "message": "Token invalid.", "valid": false}` otherwise (compatible with Pano Scrobbler, Web Scrobbler, Multi-Scrobbler, Navidrome, Jellyfin, and rescrobbled).
