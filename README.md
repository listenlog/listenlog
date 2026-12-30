<div align="center">

# ListenLog

**A fast, local-first canonical listening history hub, normalizer, and converter written in Rust.**

[![Release](https://img.shields.io/github/v/release/listenlog/listenlog?style=flat-square&color=2563eb)](https://github.com/listenlog/listenlog/releases)
[![Rust](https://img.shields.io/badge/rust-1.90%2B-orange?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![License](https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-blue?style=flat-square)](#-license)
[![Safety](https://img.shields.io/badge/unsafe-forbidden-16a34a?style=flat-square)](#architecture)

</div>

---

Listening history gets trapped across incompatible exports and scrobblers: multi-part Spotify ZIPs, Google Takeout archives, Last.fm, ListenBrainz, and self-hosted scrobblers like Koito. **ListenLog** ingests all of them into a single local SQLite database, preserves every raw source record immutably, deduplicates overlapping plays deterministically, and exports clean single-file archives for **Aurral**, **ListenBrainz**, **Koito**, or personal analytics.

### Why ListenLog?

- **Multi-ZIP → Single Archive**: Drop multiple Spotify Extended/Standard ZIPs and YouTube Music Takeout archives into one command and export a single, clean **Aurral-ready ZIP** (with `COALESCE` duration flooring so durationless YouTube Music and Last.fm plays aren't dropped by Aurral's 30-second skip filter).
- **Non-Destructive Provenance**: Every imported play lands in an immutable `raw_events` ledger keyed by versioned BLAKE3 hashes. Re-importing is a no-op, and tuning deduplication rules never requires re-importing source files.
- **Resumable API Sync & Private Profiles**: Pull full history from Last.fm, ListenBrainz, or Koito with timestamp-bounded cursors that survive `Ctrl+C` without skipping plays—including full support for private Last.fm profiles via signed session keys.

---

## Supported Sources & Export Formats

| Service / Format | File Import | API Sync | Export | Notes |
| --- | :---: | :---: | :---: | --- |
| **Spotify Extended History** | Multi-ZIP / JSON | — | Single ZIP | `Streaming_History_Audio_*.json`; preserves `ms_played`, `spotify_track_uri`, `skipped` |
| **Spotify Standard Account Data** | Multi-ZIP / JSON | — | — | `StreamingHistory_music_*.json`; disambiguates same-minute plays cleanly |
| **Aurral** | — | — | Single ZIP | Merged Spotify Extended JSON (100k chunks, `ms_played >= 30s` floor with `180s` fallback for durationless sources) |
| **YouTube Music (Takeout)** | ZIP / JSON | — | — | Select **JSON** (not HTML) for *History* in Google Takeout; imports `YouTube Music` only (skips regular YouTube videos) |
| **Last.fm** | CSV / JSON | `user.getRecentTracks` | — | **API sync requires a Last.fm Pro / API-enabled account** (supports private profiles via `listenlog auth lastfm`). CSV/JSON import works for all accounts |
| **ListenBrainz** | JSONL / ZIP | Resumable API | JSONL / ZIP | Dynamic `X-RateLimit-*` throttling; auto-wraps `.zip` when `-o` ends in `.zip` |
| **Koito** | JSONL | ListenBrainz-compat API | JSONL / ZIP | Pass `--base-url https://your-koito-instance` |
| **CSV / JSON** | — | — | CSV / JSON | Flat canonical export for spreadsheets, DuckDB, or scripts |

---

## Installation

Requires Rust `1.90+` (edition `2024`). SQLite is bundled—no external database or system SQLite required.

```bash
# Install from crates.io
cargo install listenlog-cli

# Or build from source
git clone https://github.com/listenlog/listenlog.git
cd listenlog
cargo build --release -p listenlog-cli
# Binary is at ./target/release/listenlog
```

---

## Quickstart

### 1. Import Local Exports (Spotify + YouTube Music)

Drop any combination of `.zip`, `.json`, `.jsonl`, `.csv` files or folders into `import`. ListenLog auto-detects formats, skips non-music ZIP noise (`ReadMeFirst.pdf`, video/podcast files), and deduplicates automatically:

```bash
# Preview without creating or modifying the database
listenlog import --dry-run ./imports/

# Import and deduplicate into your local SQLite library
listenlog import ./imports/
```

### 2. Sync Remote Services (Last.fm / ListenBrainz / Koito)

> **Last.fm Note:** Last.fm API access requires an API-enabled (**Last.fm Pro**) account as of late 2026. If you are on a free Last.fm account, export your scrobbles as CSV or JSON and use `listenlog import` instead.

Copy `.env.example` to `.env` (loaded automatically from the working directory; shell env vars and CLI flags always take precedence):

```bash
cp .env.example .env
```

**Last.fm (including private profiles with *"Hide recent listening information"* enabled):**
```bash
# Add LASTFM_API_KEY and LASTFM_API_SECRET to .env, then run one-time browser auth:
listenlog auth lastfm
# Saves LASTFM_SESSION_KEY directly to .env (0600 permissions; never printed to console)

# Pull full history (resumable on Ctrl+C; incremental on subsequent runs)
listenlog sync lastfm --user yourname
```

**ListenBrainz & Koito:**
```bash
listenlog sync listenbrainz --user yourname
listenlog sync koito --user yourname --base-url https://koito.example.com
```

### 3. Explore, Query, and Verify

```bash
listenlog tui                                           # Interactive terminal UI (Plays, Tracks, Artists, Overview, [d] Dedupe)
listenlog stats                                         # Library summary, source breakdown, top artists/tracks
listenlog query plays --artist 'pink floyd' --limit 10  # Chronological play log with (m:ss) durations
listenlog query tracks --artist 'coldplay' --limit 10   # Top unique songs with play counts & listening time
listenlog query artists --limit 10                      # Top unique artists with track counts & listening time
listenlog query sources 42                              # Inspect the raw source records merged into play #42
listenlog doctor                                        # PRAGMA integrity_check, WAL size, orphan & batch audit
```

### 4. Tune Deduplication & Manual Overrides (Optional)

```bash
listenlog dedupe --dry-run --show-samples 10                   # Preview merged pairs without mutating listens
listenlog dedupe --window-secs 180 --save-defaults             # Apply and persist thresholds to db_meta
listenlog dedupe --fuzzy --fuzzy-threshold 0.88 --dry-run      # Opt-in Jaro-Winkler fuzzy track matching
listenlog dedupe --coalesce-paused-secs 300 --save-defaults    # Coalesce consecutive same-source split plays
listenlog dedupe override split 101 102                        # Persist a manual force_split (or merge/list/remove)
```

### 5. Export a Clean Archive

```bash
# Single merged ZIP ready for Aurral's "Bring your own history" importer
listenlog export --format aurral -o ./exports/aurral.zip

# ListenBrainz / Koito (auto-wraps in ZIP if output ends with .zip)
listenlog export --format listenbrainz -o ./exports/listens.jsonl

# Analytics CSV or JSON (supports --from, --to, --source, --min-ms, --exclude-skipped)
listenlog export --format csv --from 2024-01-01 -o ./exports/2024.csv
```

### Output Modes

- **Default**: Clean, comma-formatted summaries with a 2-line transient progress indicator that clears on completion.
- **`-v` / `--verbose`**: Full technical counters (`read`, `inserted`, `skipped`, `warnings`, `events/s`, chunk counts) and `info`-level diagnostics on `stderr`.
- **`--json`**: Emits exactly one structured JSON object to `stdout` (disables progress bars; routes errors to `stderr`) for scripting.
- **`-q` / `--quiet`**: Suppresses progress bars and informational output.

---

## Privacy & Operational Hygiene

- **Local-first, zero telemetry**: ListenLog never phones home.
- **Secrets protection**: API keys, shared secrets, and session keys are never logged, never stored in SQLite, and never echoed to the terminal when `.env` is present.
- **Operational logs**: Daily rolling logs (7-day retention) are written to your OS data directory (`listenlog/logs/listenlog.log.*`, configurable via `RUST_LOG`) and record operational timings/counts/errors only—never track titles or secrets.

---

## Architecture

ListenLog is organized as a 6-crate Cargo workspace (4 ListenLog crates + 2 standalone reusable API client crates) with `#![forbid(unsafe_code)]`, zero `.unwrap()`/`.expect()` in production code, and strict unidirectional dependency edges:

```text
listenlog-core         (pure domain, BLAKE3 hashing, v1 normalizer, dedupe engine, Read/Write codecs, ts-rs DTOs)
       ▲
       ├──────────────────────────┐
       │                          │        lastfm-api / listenbrainz-api
listenlog-store-sqlite     listenlog-io ◄─ (standalone publishable async + blocking API crates)
(rusqlite bundled, WAL,    (multi-ZIP discovery, auto-detect,
 BEGIN IMMEDIATE, dedupe)   atomic ZIP/file writers, sync orchestration)
       ▲                          ▲
       └───────────┬──────────────┘
                   │
             listenlog-cli
     (clap, indicatif, ratatui TUI, tracing)
```

### Standalone Reusable Crates

- [`lastfm-api`](./crates/lastfm-api/README.md) — Typed `async` + `blocking` Last.fm API v2 client with Error `8`/`16`/`29` backoff, elapsed-aware pacing, and desktop session auth.
- [`listenbrainz-api`](./crates/listenbrainz-api/README.md) — Typed `async` + `blocking` ListenBrainz & Koito client with dynamic `X-RateLimit-*` throttling, `get_listens`, `validate_token`, and `submit_listens`.

### Documentation

| Document | Purpose |
| --- | --- |
| [`PROJECT.md`](./PROJECT.md) | Vision, engineering budgets, and supported formats |
| [`docs/SPEC-ARCHITECTURE.md`](./docs/SPEC-ARCHITECTURE.md) | Crate topology, SQLite schema, and deduplication algorithm |
| [`docs/SPEC-API.md`](./docs/SPEC-API.md) | CLI commands, exit codes, `ts-rs` contracts, and Phase 3 HTTP/scrobble API |
| [`DESIGN.md`](./DESIGN.md) | CAD / Flight Instrument visual language for CLI, TUI, and Web UI |
| [`docs/ROADMAP.md`](./docs/ROADMAP.md) | Phased delivery milestones (`v0.2.0` → `v1.0.0`) |
| [`docs/decisions/README.md`](./docs/decisions/README.md) | MADR 4.0 Architecture Decision Records (`0001`–`0006`) |
| [`CHANGELOG.md`](./CHANGELOG.md) | Release history |
| [`CONTRIBUTING.md`](./CONTRIBUTING.md) | Toolchain setup and verification workflow |
| [`AGENTS.md`](./AGENTS.md) | Engineering guardrails and verification gates |

---

## License

Dual-licensed under either of:

- **MIT License** ([`LICENSE-MIT`](./LICENSE-MIT))
- **Apache License, Version 2.0** ([`LICENSE-APACHE`](./LICENSE-APACHE))

at your option.
