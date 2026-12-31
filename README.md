<div align="center">

# ListenLog

**Your local-first canonical listening history hub — Desktop App, Web Console, Self-Hosted Server, TUI & CLI written in Rust.**

[![Release](https://img.shields.io/github/v/release/listenlog/listenlog?style=flat-square&color=2563eb)](https://github.com/listenlog/listenlog/releases)
[![Rust](https://img.shields.io/badge/rust-1.90%2B-orange?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![Docker](https://img.shields.io/badge/docker-amd64%20%7C%20arm64-2496ed?style=flat-square&logo=docker&logoColor=white)](#2-docker--self-hosted-server)
[![Safety](https://img.shields.io/badge/unsafe-forbidden-16a34a?style=flat-square)](#architecture)
[![License](https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-blue?style=flat-square)](#license)

[Desktop App](#1-desktop-app-macos--windows--linux) · [Docker & Self-Hosting](#2-docker--self-hosted-server) · [CLI & TUI](#3-cli--terminal-ui) · [Supported Formats](#supported-sources--export-formats) · [Architecture](#architecture)

<br />

<picture>
  <source media="(prefers-color-scheme: light)" srcset="./docs/screenshots/overview-light.png" />
  <source media="(prefers-color-scheme: dark)" srcset="./docs/screenshots/overview.png" />
  <img alt="ListenLog Overview — 5-column KPI ribbon, 60-month activity by source, and top artists & tracks" src="./docs/screenshots/overview.png" width="100%" />
</picture>

<sub>Automatically adapts to your GitHub theme — ListenLog ships with WCAG 2 AA-verified <b>Dark</b> and <b>Drafting-Paper Light</b> themes.</sub>

</div>

---

Listening history gets fragmented across incompatible exports and scrobblers: multi-part Spotify ZIPs, Google Takeout archives, Last.fm accounts, ListenBrainz, and self-hosted scrobblers like Koito. **ListenLog** unifies all of them into a single local SQLite database, preserves every raw source event immutably, deduplicates overlapping plays deterministically, and gives you a fast visual console, native desktop app, and clean re-exports for **Aurral**, **ListenBrainz**, **Koito**, or personal data science.

### Highlights

- **Local-First, Zero Telemetry**: One SQLite WAL file you own forever. Bundled `rusqlite`—no external database server required.
- **Desktop App + Embedded Web Console**: Run the native Tauri v2 desktop app (pointing at a local library *or* your self-hosted server), or serve the embedded React console straight from a single Rust binary or Docker container.
- **Immutable Provenance & Reversible Imports**: Every imported play lands in an append-only `raw_events` ledger keyed by versioned BLAKE3 hashes. Re-importing is idempotent; batches can be **reversibly disabled**, re-enabled, or permanently purged with automatic dedupe rebuilds.
- **Multi-Account API Sync & In-App Last.fm Auth**: Connect multiple accounts per service (e.g., an archived 2009 Last.fm account + your current account, or multiple Koito instances) with resumable timestamp checkpoints and built-in Last.fm browser authorization for private profiles.
- **Behavioral Analytics**: Explore your 7×24 Circadian Listening Matrix, interactive 365-day & per-year Activity Calendar, Discovery vs. Repeat rate, session & skip telemetry, and Top Artist Trajectories—with custom date ranges across views.
- **Multi-ZIP → Single Clean Export**: Live row & size previews, async background export jobs, raw pre-dedupe service exports, and single-ZIP **Aurral** exports (with `COALESCE` duration flooring so durationless YouTube Music and Last.fm plays aren't dropped by Aurral's 30-second skip filter).

---

## Visual Tour

### Behavioral Insights & Heatmaps
Explore listening habits in your local timezone with a 7×24 Circadian Listening Matrix, a full-width Activity Calendar with `365d` and per-year switching, Discovery vs. Repeat rate, and Top Artist Trajectories.

<img alt="ListenLog Insights — Circadian Matrix, Activity Calendar, Discovery Rate, and Top Artist Trajectories" src="./docs/screenshots/insights.png" width="100%" />

### Drag-and-Drop Import, Multi-Account Sync & Reversible Ledger
Drop multi-part ZIPs, JSON, JSONL, or CSV files for parallel ingest, connect multiple Last.fm / ListenBrainz / Koito accounts (with in-app Last.fm browser login), and inspect, disable, or purge any batch.

<img alt="ListenLog Import & Sync — Drag-and-drop archives, Connected Services, and Reversible Import Ledger" src="./docs/screenshots/import-sync.png" width="100%" />

### Live Export Preview & Artifact Builder
Filter by date range, source, duration, or skipped status with instant play-count and size estimates before generating Aurral, Spotify Extended, ListenBrainz/Koito, or canonical CSV/JSON archives.

<img alt="ListenLog Export — Scope filters and one-click export presets" src="./docs/screenshots/export.png" width="100%" />

<details>
<summary><b>Preview Drafting-Paper Light Theme</b></summary>
<br />
<img alt="ListenLog Overview in Drafting-Paper Light Theme" src="./docs/screenshots/overview-light.png" width="100%" />
</details>

---

## Quickstart

### 1. Desktop App (macOS / Windows / Linux)

ListenLog Desktop (Tauri v2) runs in two modes—switchable anytime from **Settings → General**:
- **Local Library** *(default)*: Starts an embedded local `listenlog-server` automatically and stores your SQLite library in your OS app data directory.
- **Remote Server**: Connects to a self-hosted ListenLog instance running on Docker, Kubernetes, or a home server.

Download a prebuilt installer from [GitHub Releases](https://github.com/listenlog/listenlog/releases), or build from source:

```bash
cd web && bun install && bun run build
cd ../crates/listenlog-desktop && cargo tauri build
```

### 2. Docker & Self-Hosted Server

Multi-arch images (`linux/amd64`, `linux/arm64`) are published to GHCR on every release:

```bash
docker run -d \
  --name listenlog \
  -p 8787:8787 \
  -v listenlog_data:/data \
  -e LISTENLOG_API_TOKEN="change-me-to-a-long-random-token" \
  ghcr.io/listenlog/listenlog:latest
```

Open `http://localhost:8787` and unlock with `LISTENLOG_API_TOKEN`.

<details>
<summary><b>Docker Compose with Optional Live Scrobbler Endpoint</b></summary>

```yaml
services:
  listenlog:
    image: ghcr.io/listenlog/listenlog:latest
    container_name: listenlog
    restart: unless-stopped
    ports:
      - "8787:8787"
    volumes:
      - ./data:/data
    environment:
      LISTENLOG_API_TOKEN: "replace-with-strong-api-token"
      # Optional: enable ListenBrainz-compatible /1/submit-listens ingestion
      LISTENLOG_SCROBBLE_TOKEN: "replace-with-scrobbler-token"
    command:
      - "--db"
      - "/data/listenlog.sqlite"
      - "serve"
      - "--bind"
      - "0.0.0.0:8787"
      - "--enable-scrobble-api"
```

> Non-loopback binds fail closed at startup unless `LISTENLOG_API_TOKEN` is set (or `--unsafe-no-auth` is explicitly passed).

</details>

### 3. CLI & Terminal UI

Requires Rust `1.90+` (edition `2024`), or download a prebuilt binary from [GitHub Releases](https://github.com/listenlog/listenlog/releases).

```bash
# Install from crates.io
cargo install listenlog-cli

# Or build with the embedded Web Console from source
cd web && bun install && bun run build && cd ..
cargo build --release -p listenlog-cli --features embed-ui
```

Run the embedded Web Console locally, or stay entirely in the terminal:

```bash
# Launch the local Web Console on http://127.0.0.1:8787
listenlog serve

# Import any mix of Spotify ZIPs, YT Music Takeout, Last.fm CSV/JSON, ListenBrainz/Koito JSONL
listenlog import ./imports/

# Explore interactively in the terminal (Plays, Tracks, Artists, Overview, [d] Dedupe)
listenlog tui

# Export a single merged ZIP ready for Aurral, or JSONL/CSV/JSON
listenlog export --format aurral -o ./exports/aurral.zip
listenlog export --format listenbrainz -o ./exports/listens.jsonl
listenlog export --format csv --from 2025-01-01 -o ./exports/2025.csv
```

<details>
<summary><b>More CLI Commands (Sync, Query, Dedupe Tuning & Diagnostics)</b></summary>

```bash
# Remote API sync (resumable on Ctrl+C; incremental on subsequent runs)
listenlog auth lastfm                                   # One-time CLI browser auth (writes 0600 .env)
listenlog sync lastfm --user yourname
listenlog sync listenbrainz --user yourname
listenlog sync koito --user yourname --base-url https://koito.example.com

# Fast SQLite queries & library health
listenlog stats                                         # Library summary, source breakdown, top artists/tracks
listenlog query plays --artist 'radiohead' --limit 10   # Chronological play log with (m:ss) durations
listenlog query tracks --artist 'bonobo' --limit 10     # Top unique tracks with play counts & listening time
listenlog query artists --limit 10                      # Top artists with track counts & listening time
listenlog query sources 42                              # Inspect raw source records merged into play #42
listenlog doctor                                        # PRAGMA integrity_check, WAL size, orphan & batch audit

# Deduplication tuning & durable manual overrides
listenlog dedupe --dry-run --show-samples 10
listenlog dedupe --window-secs 180 --save-defaults
listenlog dedupe --fuzzy --fuzzy-threshold 0.88 --dry-run
listenlog dedupe --coalesce-paused-secs 300 --save-defaults
listenlog dedupe override split 101 102
```

**CLI Output Modes:** Default (clean summary + transient progress bar) · `-v` / `--verbose` (technical counters & `info` diagnostics) · `--json` (single JSON object on `stdout`) · `-q` / `--quiet`.

</details>

---

## Supported Sources & Export Formats

| Service / Format | File Import | API Sync | Export | Notes |
| --- | :---: | :---: | :---: | --- |
| **Spotify Extended History** | Multi-ZIP / JSON | — | Single ZIP | `Streaming_History_Audio_*.json`; preserves `ms_played`, `spotify_track_uri`, `skipped` |
| **Spotify Standard Account Data** | Multi-ZIP / JSON | — | — | `StreamingHistory_music_*.json`; disambiguates same-minute plays cleanly |
| **Aurral** | — | — | Single ZIP | Merged Spotify Extended JSON (100k chunks, `ms_played >= 30s` floor with `180s` fallback for durationless sources) |
| **YouTube Music (Takeout)** | ZIP / JSON | — | — | Select **JSON** (not HTML) for *History* in Google Takeout; imports `YouTube Music` only |
| **Last.fm** | CSV / JSON | Multi-account API | Raw Sync Export | Supports private profiles via in-app **Authorize with Last.fm** or `listenlog auth lastfm`. *(Last.fm API requires a Last.fm Pro / API-enabled account; CSV/JSON import works for all accounts)* |
| **ListenBrainz** | JSONL / ZIP | Multi-account API | JSONL / ZIP | Dynamic `X-RateLimit-*` throttling; auto-wraps `.zip` when output ends in `.zip`; also supported as a live scrobble receiver (`/1/submit-listens`) |
| **Koito** | JSONL | Multi-instance API | JSONL / ZIP | Connect multiple Koito servers with independent URLs, tokens, and sync cursors |
| **ListenLog Canonical CSV / JSON** | CSV / JSON | — | CSV / JSON | Full-fidelity lossless round-trip export for spreadsheets, DuckDB, Pandas, or backups |

---

## Privacy & Security Model

- **Zero telemetry**: ListenLog never phones home or sends analytics.
- **Secrets stay off SQLite**: API keys, shared secrets, session keys, and tokens are stored in `0600` sibling `credentials.toml` (or `.env` / environment variables), never written into `listenlog.sqlite`, never logged, and never echoed back over HTTP.
- **Fail-closed networking**: Binding `listenlog serve` to a non-loopback address requires `LISTENLOG_API_TOKEN` (constant-time Bearer check + `HttpOnly; SameSite=Strict` session cookie). Loopback mode enforces RFC 3986 `Host` + `Origin`/`Sec-Fetch-Site` CSRF validation. Koito `base_url` validation blocks link-local and cloud metadata IPs (`169.254.0.0/16`, `fe80::/10`, `fd00:ec2::254`).

---

## Architecture

ListenLog is a 7-crate Rust 2024 workspace (plus the Tauri v2 desktop wrapper and React/Vite/Tailwind Web Console) with `#![forbid(unsafe_code)]`, zero `.unwrap()`/`.expect()` in production code, and strict unidirectional dependency edges:

```text
listenlog-core         (pure domain, BLAKE3 hashing, v1 normalizer, dedupe engine, streaming codecs, ts-rs DTOs)
       ▲
       ├──────────────────────────┐
       │                          │        lastfm-api / listenbrainz-api
listenlog-store-sqlite     listenlog-io ◄─ (standalone publishable async + blocking API crates)
(rusqlite bundled, WAL,    (multi-ZIP discovery, auto-detect,
 BEGIN IMMEDIATE, dedupe)   atomic ZIP/file writers, multi-account sync)
       ▲                          ▲
       └───────────┬──────────────┘
                   │
            listenlog-server  ◄──  web/ (React 19, Vite, Tailwind v4, TanStack, Base UI — rust-embed)
         (Axum REST/SSE, live scrobbler, async job runner)
                   ▲
       ┌───────────┴───────────┐
       │                       │
 listenlog-cli          listenlog-desktop
(clap, indicatif,     (Tauri v2 — Local Library
 ratatui TUI, serve)    or Remote Server mode)
```

### Standalone Reusable Crates

- [`lastfm-api`](./crates/lastfm-api/README.md) — Typed `async` + `blocking` Last.fm API v2 client with Error `8`/`16`/`29` backoff, elapsed-aware pacing, and desktop session auth.
- [`listenbrainz-api`](./crates/listenbrainz-api/README.md) — Typed `async` + `blocking` ListenBrainz & Koito client with dynamic `X-RateLimit-*` throttling, `get_listens`, `validate_token`, and `submit_listens`.

### Documentation

| Document | Purpose |
| --- | --- |
| [`PROJECT.md`](./PROJECT.md) | Vision, engineering budgets, and supported formats |
| [`docs/SPEC-ARCHITECTURE.md`](./docs/SPEC-ARCHITECTURE.md) | Crate topology, SQLite schema, and deduplication algorithm |
| [`docs/SPEC-API.md`](./docs/SPEC-API.md) | CLI commands, exit codes, `ts-rs` contracts, and HTTP/SSE/scrobbler API |
| [`DESIGN.md`](./DESIGN.md) | Visual language, WCAG AA palettes, and component tokens |
| [`docs/ROADMAP.md`](./docs/ROADMAP.md) | Phased delivery milestones (`v0.1.0` → `v1.0.0`) |
| [`docs/decisions/README.md`](./docs/decisions/README.md) | MADR 4.0 Architecture Decision Records (`0001`–`0008`) |
| [`CHANGELOG.md`](./CHANGELOG.md) | Release history |
| [`CONTRIBUTING.md`](./CONTRIBUTING.md) | Toolchain setup and verification workflow |
| [`AGENTS.md`](./AGENTS.md) | Engineering guardrails and verification gates |

---

## License

Dual-licensed under either of:

- **MIT License** ([`LICENSE-MIT`](./LICENSE-MIT))
- **Apache License, Version 2.0** ([`LICENSE-APACHE`](./LICENSE-APACHE))

at your option.
