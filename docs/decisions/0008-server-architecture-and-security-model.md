---
status: accepted
date: 2026-12-29
decision-makers: Colin Wolff (owner)
---

# Server architecture, security model, and single-binary deployment (`listenlog-server`)

## Context and Problem Statement

Phase 3a adds an always-on HTTP/SSE server, an opt-in ListenBrainz-compatible live scrobbler, and an embedded CAD Web Console (`web/`) while preserving ListenLog's hard engineering budgets ([PROJECT.md](../../PROJECT.md)):

* **Single-binary deployment**: `listenlog serve` is a subcommand of the primary `listenlog` binary, with an embedded frontend bundle (`rust-embed`) and an optional headless mode (`--no-ui`) for Docker/Kubernetes.
* **Tight RSS budget (`< 35 MB` idle)**: Reusing the CLI bulk-import SQLite pragma (`PRAGMA cache_size = -16000`, ~16 MiB per connection) across a multi-connection server pool would exceed `35 MB` in SQLite page cache alone.
* **Single deterministic deduplication invariant**: Live scrobbles arriving at `/1/submit-listens` must never diverge from `listenlog dedupe` (including Phase 2's `--fuzzy`, `--coalesce-paused-secs`, and `dedupe_overrides`).
* **Browser auth & loopback security**: Non-loopback deployments require authentication, yet browser `<img src>`, `EventSource`, and native streaming downloads cannot send `Authorization: Bearer` headers. Unauthenticated loopback deployments are vulnerable to cross-site `multipart/form-data` CSRF and DNS rebinding if `Host`/`Origin` headers are unchecked.
* **Local-first privacy & S3/R2 durability**: Web-configured sync credentials must never be stored in SQLite, and SQLite WAL files should remain compatible with Litestream replication.

## Decision Drivers

* Keep idle server RSS `< 35 MB` and `#![forbid(unsafe_code)]`.
* Preserve `AGENTS.md` crate boundaries while enabling `listenlog serve` in one binary.
* Avoid maintaining a second incremental deduplication algorithm unless real profiling proves full rebuilds exceed latency tolerances.
* Support both embedded same-origin Web Console and headless / separately hosted frontend deployments (`--no-ui`, `--cors-origin`).
* Support Docker/Kubernetes deployments and external Litestream S3/R2 backup/restore with zero Rust crate bloat.

## Considered Options

* **`listenlog-server` library crate + `ConnectionProfile` + debounced single `run_dedupe` + dual-mode auth + async `listenlog-io` sync (Chosen)** — Wire `listenlog-server` behind a default `server` Cargo feature on `listenlog-cli`; bound SQLite to 1 writer (`-4000`) + 2 read-only connections (`-2000`); run debounced full `run_dedupe` on live scrobbles; accept Bearer or `HttpOnly; SameSite=Strict` session cookie on non-loopback and enforce `Host`/`Origin` guards on loopback; persist web sync credentials in a sibling `0600` `credentials.toml`; refactor `listenlog-io` sync clients to async `reqwest`.
* **Standalone `listenlog-server` binary + causally-closed slice dedupe + `reqwest::blocking` inside `spawn_blocking`** — Duplicates bundled SQLite binary size, breaks `listenlog serve` CLI contract, adds a second dedupe codepath requiring permanent equivalence property tests, and spawns hidden secondary Tokio runtimes inside `reqwest::blocking`.
* **Bearer-only auth on non-loopback (no session cookie)** — Forces `fetch()` + `Blob` workarounds in `web/` for images, SSE, and exports (buffering large exports in browser RAM).

## Decision Outcome

Chosen option: **`listenlog-server` library crate + `ConnectionProfile` + debounced single `run_dedupe` + dual-mode auth + async `listenlog-io` sync**.

Key design elements:
1. **Crate wiring & build contract**: `listenlog-server` is a library crate depended on by `listenlog-cli` behind a default `server` Cargo feature (mirroring `tui`). `rust-embed` is gated behind an opt-in `embed-ui` feature (`default = []`, forwarded by `listenlog-cli`, behaving like `--no-ui` when disabled) so `cargo clippy --workspace` and `cargo test --workspace` pass without a pre-built `web/dist/`.
2. **SQLite `ConnectionProfile` & concurrency**: `listenlog-store-sqlite` exposes `ConnectionProfile::{CliBulk (-16000), ServerWriter (-4000), ServerReader (-2000)}` and `SqliteStore::open_read_only` (`SQLITE_OPEN_READ_ONLY`, `PRAGMA query_only = ON`, verifying `user_version <= CURRENT_SCHEMA_VERSION`). `listenlog-server` opens and migrates the writer connection before opening the 2 persistent read-only connections (1 writer thread with `mpsc` cap `64` returning `503 Retry-After` + 2 readers = `<= 8 MiB` total SQLite page cache).
3. **Debounced single `run_dedupe` for live scrobbling**: `POST /1/submit-listens` (`single`/`import`) inserts into `raw_events` immediately and—when `events_inserted > 0`—schedules the single deterministic `run_dedupe` on the writer actor with `--scrobble-dedupe-debounce-secs` (default `3s`, `15s` max-wait ceiling, flushed on graceful shutdown, orphan recovery on startup, paused during active imports/syncs). `ServerEvent::ScrobbleIngested` is emitted *after* `run_dedupe` commits. Revisit causally-closed slice dedupe if real databases exceed ~500k `raw_events` or if Litestream WAL write amplification (~40–80 MiB/rebuild at 250k listens) becomes significant on high-frequency scrobbling setups. Only the ListenBrainz API (`/1/submit-listens`, `/1/validate-token`) is implemented (Last.fm Audioscrobbler v2 is omitted because major Last.fm clients hardcode `ws.audioscrobbler.com`).
4. **Auth, CSRF, headless & decoupled frontend**:
   * Whenever `LISTENLOG_API_TOKEN` is set (and mandatory on non-loopback binds unless `--unsafe-no-auth`), `/api/v1/*` requires `Authorization: Bearer <token>` OR the `listenlog_session` cookie (`Path=/api/v1; HttpOnly`, value = keyed BLAKE3 digest of `LISTENLOG_API_TOKEN`, `SameSite=Strict` by default, `Secure` when `--trust-proxy` sees `X-Forwarded-Proto: https`). When `--cors-origin <ORIGIN>` is a cross-site `https://` origin, the cookie uses `SameSite=None; Secure` with strict `Origin == <cors-origin>` validation on mutating `/api/v1/*` routes. `GET /api/v1/health` is unauthenticated and returns minimal `{ status, user_version }` when unauthenticated for Docker/K8s probes.
   * Unauthenticated loopback binds validate `Host` via `http::uri::Authority` (`localhost`, `127.0.0.1`, `[::1]`) and fail closed (`403`) on mutating `/api/v1/*` requests missing valid `Origin` / `Sec-Fetch-Site: same-origin` (never blocking `/1/*` scrobbler routes).
   * `--no-ui` disables the embedded SPA for headless deployments; `--cors-origin <ORIGIN>` (default disabled) enables explicit cross-origin credentials for a separately hosted frontend.
5. **Upload, export & SSE bounds**: Multipart uploads and Aurral/Spotify ZIP exports spool to ephemeral `tempfile::NamedTempFile` (`--max-upload-mb` default `256 MiB`, zip-bomb cap `512 MiB` decompressed / `1,000` entries, max `1` concurrent import job → `409 Conflict`). Both streaming JSONL/CSV/JSON exports and spooled ZIP exports read in 5k-row keyset-paginated transactions; `GET /api/v1/exports` (query params) supports native `<a download>` browser streaming alongside `POST /api/v1/exports`. A bounded 32-job in-memory ring buffer emits an immediate snapshot/terminal event on `GET /api/v1/jobs/:id/events` connect plus 15s keep-alive comments; `GET /api/v1/events` pushes active `NowPlayingState` on connect, live scrobble arrivals, and Phase 3b enrichment completions.
6. **Async `listenlog-io` sync & sibling `0600` credentials**: Refactor `listenlog-io` sync clients to async `reqwest` in Phase 3a (with unconditional `tokio` current-thread runtime in `listenlog-cli` for `sync`/`auth`). Web-configured sync credentials persist in `<db_dir>/credentials.toml` via atomic `0o600`-at-creation temp file + `sync_all` + `rename` behind an in-process mutex (write-only via API, never in SQLite), with env/`.env` vars taking precedence. `base_url` is restricted strictly to `koito` in `credentials.toml`/env (never accepted on `POST /api/v1/sync/:source`).
7. **Litestream S3/R2 compatibility**: `listenlog-server` never runs live `VACUUM` or forced `PRAGMA wal_checkpoint(TRUNCATE)`, and keeps `media/` outside SQLite, allowing an external Litestream sidecar/entrypoint wrapper (`litestream restore -if-replica-exists` + `litestream replicate -exec "listenlog serve ..."`) to replicate `listenlog.sqlite` to S3/R2 with zero Rust dependencies.

### Consequences

* Good, because idle RSS stays `< 35 MB`, single-binary deployment is preserved, and live scrobbling never diverges from `listenlog dedupe`.
* Good, because browser `<img>`, `EventSource`, and native `GET /api/v1/exports` streaming downloads work over non-loopback HTTPS without leaking tokens in URLs or buffering ZIPs in browser RAM.
* Good, because Litestream S3/R2 replication and headless/decoupled deployments work cleanly without complicating the Rust binary.
* Bad, because full-rebuild `run_dedupe` on live scrobbles incurs a `3s` debounce + ~1s rebuild window and writes ~40–80 MiB of WAL pages per scrobble at 250k listens under Litestream (mitigated by skipping dedupe on duplicate scrobbles, configurable `--scrobble-dedupe-debounce-secs`, and revisiting causally-closed slice dedupe if WAL volume or >500k-row latency warrants it).
* Bad, because refactoring `listenlog-io` sync to async `reqwest` increases Phase 3a scope slightly (mitigated by reusing existing async features already present in `lastfm-api` and `listenbrainz-api`).

### Confirmation

* Spec contracts are recorded in [SPEC-ARCHITECTURE.md](../SPEC-ARCHITECTURE.md) (§1, §2, §5, §6), [SPEC-API.md](../SPEC-API.md) (§1–§3), [DESIGN.md](../../DESIGN.md) (§3), [ROADMAP.md](../ROADMAP.md) (Phase 3a), and [AGENTS.md](../../AGENTS.md) (§2–§3).
* Phase 3a tests will verify: `ConnectionProfile` pragma application, non-loopback fail-closed auth & cookie exchange, loopback `Host`/`Origin` rejection, upload/zip-bomb caps, SSE late-subscriber snapshot delivery, `0600` credential persistence, and debounced scrobble dedupe.
