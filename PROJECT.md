# PROJECT.md — ListenLog

## 1. Executive Summary & Purpose

**ListenLog** (`listenlog`) is a Rust-based **canonical listening history hub, normalizer, and converter** (`MIT OR Apache-2.0`) backed by SQLite (`rusqlite`), with a progress-instrumented CLI (`clap` + `indicatif`), optional TUI (`ratatui`), and an embedded TypeScript web console (`Vite` + `TS 7.1` + `TanStack` + `Base UI`).

> ListenLog ingests raw listening events from every service you have ever used, preserves their provenance immutably, deduplicates overlaps deterministically, and emits clean archives for any downstream tool — whether you run it once to merge exports or leave it running as your personal scrobble hub.

### The Problem
Listening history is fragmented across incompatible exports and scrobblers:
- **Multi-part exports**: Spotify delivers Extended Streaming History across multiple `.zip` archives (`my_spotify_data_1.zip`, `my_spotify_data_2.zip`), while downstream tools like **Aurral** only accept a single ZIP import.
- **Cross-service fragmentation**: Years of plays are split across Spotify (Standard & Extended), YouTube Music (Google Takeout), Last.fm, ListenBrainz, and self-hosted scrobblers like Koito.
- **Overlapping scrobbles & dirty metadata**: A single play often exists in Spotify's export *and* Last.fm/Koito with shifted timestamps (Spotify logs *end* time; Last.fm/ListenBrainz log *start* time), missing play durations (YouTube Music / Last.fm), and noisy strings (`"Watched "`, `" - Topic"`, `"(Remastered 2011)"`).

### Three Deployment Modes, One Engine
1. **One-time / infrequent CLI converter**: Drop multiple Spotify ZIPs, YouTube Music Takeout, and pull Last.fm via API → deduplicate → export a single Aurral-ready ZIP or ListenBrainz JSONL archive.
2. **Centralized personal history hub**: Maintain a single local SQLite database with incremental API sync (`Last.fm`, `ListenBrainz`, `Koito`), auditable deduplication, and fast analytical tables.
3. **Self-hosted scrobbler** *(Phase 3)*: Expose a ListenBrainz-compatible `/1/submit-listens` endpoint so players and bridges (Multi-Scrobbler, Navidrome, Pano Scrobbler) scrobble directly into the same canonical pipeline.

### Non-Goals
- Not a music player, streaming client, or media file organizer (e.g., not Beets, Navidrome, or Jellyfin).
- Not a social network or recommendation engine (ListenLog feeds tools like Aurral and ListenBrainz; it does not replace them).
- Not a multi-tenant cloud SaaS; designed for single-user local or self-hosted operation.

---

## 2. Core Philosophy & Hard Engineering Budgets

| Budget / Law | Target (`0.1.0`–`1.0.0`) | Rationale |
| --- | --- | --- |
| **Core purity** | `listenlog-core` is OS/IO/async/SQLite-free | Pure domain types, normalization, deduplication, and format parsers/serializers over `std` + `serde`. Trivially unit-testable and deterministic. |
| **Storage engine** | `rusqlite` (bundled SQLite, WAL mode) | Single-file database, zero external DB server, fast synchronous bulk inserts wrapped in explicit transactions. |
| **Bulk import speed** | `>= 50,000` raw events/sec into SQLite | Importing a 10-year, 250k-play history across 4 sources should complete in seconds, not minutes. |
| **Idle server RSS** *(Phase 3)* | `< 35 MB` | Coexists easily on a small homelab node or single-board computer. |
| **Idempotency** | Re-importing the same file/API page is a no-op | Content-addressed `source_event_hash` guarantees duplicate imports never inflate play counts. |
| **Non-destructive provenance** | Raw events are immutable | Deduplication materializes `listens` + `listen_sources` from `raw_events`; changing dedupe rules never requires re-importing source files. |
| **Type contract** | `ts-rs` from `listenlog-core` | Single source of truth for Rust structs and TypeScript 7.1 frontend types. |
| **Safety** | `#![forbid(unsafe_code)]` | Enforced across all workspace crates; no `.unwrap()`/`.expect()` in library code. |
| **Privacy** | Zero phone-home; secrets never logged | API keys/tokens live in env vars or OS-permissioned config (`0600`), never in SQLite exports or logs. |
| **License** | `MIT OR Apache-2.0` | Standard permissive dual license. |

---

## 3. Supported Formats Matrix (Target)

| Source / Target | Import (File) | Import (API) | Export | Notes |
| --- | :---: | :---: | :---: | --- |
| **Spotify Extended History** | Multi-ZIP / JSON | — | Single ZIP | `Streaming_History_Audio_*.json`; preserves `ms_played`, `spotify_track_uri` |
| **Spotify Standard Account Data** | Multi-ZIP / JSON | — | — | `StreamingHistory_music_*.json` (last 1 year, `endTime` + `msPlayed`) |
| **Aurral** | — | — | Single ZIP | Synthesizes a valid merged Spotify Extended History ZIP (`ms_played >= 30_000` floor for durationless sources) |
| **YouTube Music (Takeout)** | ZIP / JSON | — | — | `watch-history.json`; filters `header == "YouTube Music"`, strips `"Watched "` & `" - Topic"` |
| **Last.fm** | CSV / JSON | `user.getRecentTracks` | CSV | Resumable timestamp checkpoints (API requires API-enabled account; CSV/JSON import works for all accounts) |
| **ListenBrainz** | JSONL / ZIP | ListenBrainz API | JSONL / ZIP | Standard `listened_at` + `track_metadata` schema |
| **Koito** | JSONL | ListenBrainz-compat API | JSONL | Shares ListenBrainz client & schema |
| **Generic CSV / JSON** | — | — | CSV / JSON | Canonical flat export for spreadsheets/DuckDB/analytics |
