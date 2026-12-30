# ListenLog

A Rust-based **canonical listening history hub, normalizer, and converter** backed by SQLite (`rusqlite`).

Ingest listening history from multiple Spotify ZIPs (Standard & Extended), YouTube Music (Google Takeout), Last.fm (CSV/JSON or API), ListenBrainz, and Koito — deduplicate overlaps deterministically while preserving raw provenance — and export a single clean archive for **Aurral**, **ListenBrainz**, **Koito**, or personal analytics.

> **Status:** `v0.2.0` (Phase 1a & 1b complete — offline multi-ZIP import, deterministic deduplication, Aurral/ListenBrainz/Koito/CSV/JSON export, resumable Last.fm & ListenBrainz/Koito API sync, `query`, and `doctor`). See [`PROJECT.md`](./PROJECT.md) and [`docs/ROADMAP.md`](./docs/ROADMAP.md).

## Quickstart

```bash
# Build release binary
cargo build --release -p listenlog-cli

# 1. Import multiple Spotify ZIPs and a YouTube Music Takeout archive (auto-dedupes)
listenlog import my_spotify_data_1.zip my_spotify_data_2.zip takeout-ytm.zip

# 2. Optional: Sync Last.fm (supports private profiles via one-time auth) or ListenBrainz/Koito
cp .env.example .env          # add LASTFM_API_KEY (+ LASTFM_API_SECRET for private profiles)
listenlog auth lastfm         # populates LASTFM_SESSION_KEY in .env automatically
listenlog sync lastfm --user yourname

# 3. Inspect library stats, query plays, or run DB integrity checks
listenlog stats
listenlog query --artist "pink floyd" --limit 10
listenlog doctor

# 4. Preview or tune deduplication thresholds
listenlog dedupe --dry-run --show-samples 10
listenlog dedupe --window-secs 180 --save-defaults

# 5. Export a single merged ZIP ready for Aurral (or listenbrainz/koito/csv/json)
listenlog export --format aurral -o aurral-merged.zip
```

Pass `-v` / `--verbose` for full technical counters and throughput (`events/s`), or `--json` for single-object machine-readable output.

## Documentation

| Document | Purpose |
| --- | --- |
| [`PROJECT.md`](./PROJECT.md) | Vision, engineering budgets, and supported formats |
| [`docs/SPEC-ARCHITECTURE.md`](./docs/SPEC-ARCHITECTURE.md) | Crate topology, SQLite schema, and deduplication algorithm |
| [`docs/SPEC-API.md`](./docs/SPEC-API.md) | CLI commands, `ts-rs` type contracts, and Phase 3 HTTP/scrobble API |
| [`DESIGN.md`](./DESIGN.md) | CAD / Flight Instrument visual language for CLI, TUI, and Web UI |
| [`docs/ROADMAP.md`](./docs/ROADMAP.md) | Phased delivery milestones |
| [`docs/decisions/README.md`](./docs/decisions/README.md) | MADR 4.0 Architecture Decision Records (`0001`–`0006`) |
| [`AGENTS.md`](./AGENTS.md) | Engineering guardrails and verification gates |

## License

Dual-licensed under `MIT OR Apache-2.0`.
