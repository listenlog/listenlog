# ListenLog

A Rust-based **canonical listening history hub, normalizer, and converter** backed by SQLite (`rusqlite`).

Ingest listening history from multiple Spotify ZIPs (Standard & Extended), YouTube Music (Google Takeout), Last.fm (CSV/JSON or free-plan API), ListenBrainz, and Koito — deduplicate overlaps deterministically while preserving raw provenance — and export a single clean archive for **Aurral**, **ListenBrainz**, **Koito**, or personal analytics.

> **Status:** Specification & Architecture phase (`v0.1.0` not yet released). See [`PROJECT.md`](./PROJECT.md) and [`docs/ROADMAP.md`](./docs/ROADMAP.md).

## Planned Quickstart

```bash
# 1. Import multiple Spotify ZIPs and a YouTube Music Takeout archive
listenlog import my_spotify_data_1.zip my_spotify_data_2.zip takeout-ytm.zip

# 2. Pull full Last.fm history via the free API (resumable)
LASTFM_API_KEY=... listenlog sync lastfm --user yourname

# 3. Inspect deduplication results (dry run) and apply
listenlog dedupe --dry-run --show-samples 10
listenlog dedupe

# 4. Export a single merged ZIP ready for Aurral
listenlog export --format aurral -o aurral-merged.zip
```

## Documentation

| Document | Purpose |
| --- | --- |
| [`PROJECT.md`](./PROJECT.md) | Vision, engineering budgets, and supported formats |
| [`docs/SPEC-ARCHITECTURE.md`](./docs/SPEC-ARCHITECTURE.md) | Crate topology, SQLite schema, and deduplication algorithm |
| [`docs/SPEC-API.md`](./docs/SPEC-API.md) | CLI commands, `ts-rs` type contracts, and Phase 3 HTTP/scrobble API |
| [`DESIGN.md`](./DESIGN.md) | CAD / Flight Instrument visual language for CLI, TUI, and Web UI |
| [`docs/ROADMAP.md`](./docs/ROADMAP.md) | Phased delivery milestones |
| [`AGENTS.md`](./AGENTS.md) | Engineering guardrails and verification gates |

## License

Dual-licensed under `MIT OR Apache-2.0`.
