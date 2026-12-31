---
status: accepted
date: 2026-12-29
decision-makers: Colin Wolff (owner)
---

# Decentralized media enrichment and local `media/` cache

## Context and Problem Statement

Music history applications are easier to navigate when they display album cover art, artist portraits, genres/tags, release years, artist bios, and external links. However, ListenLog is a single-user local or self-hosted application ([PROJECT.md](../../PROJECT.md)) with strict constraints:

* **No central ListenLog backend**: We do not want to run a hosted metadata/image repository that stores, matches, and distributes media back to individual instances.
* **Local-first privacy**: The browser must not leak a user's listening history to third-party image CDNs via direct remote `<img>` loads.
* **Tight resource and safety budgets**: Idle server RSS `< 35 MB`, `#![forbid(unsafe_code)]`, and lean SQLite backups/WAL checkpoints (including Litestream S3/R2 replication).
* **Non-Goal boundary**: ListenLog is not a recommendation engine ([PROJECT.md](../../PROJECT.md)), so similar-artist/recommendation feeds are out of scope.
* **CAD / Flight Instrument UI**: Media must enhance lists, drawers, and detail views without turning the console into a cluttered streaming storefront.

## Decision Drivers

* Zero centralized ListenLog infrastructure; every instance resolves and caches media independently.
* Focused metadata (album art, artist portraits, tags/genres, release year, artist bio, external links) in the Web Console only (not TUI).
* Browser only loads media from the local `listenlog-server` (with an `--offline` / config kill-switch to disable all outbound lookups).
* Zero SSRF surface from user-supplied artwork overrides.
* Keep `listenlog.sqlite` small, `raw_events` immutable, and `listens` fully rebuildable.
* Avoid heavy Rust image transcoding dependencies and transient decode memory spikes.
* Reuse existing workspace crates (`listenlog-io`, `listenbrainz-api`, `lastfm-api`) behind a clean `MediaProvider` trait.

## Considered Options

* **Medium-MVP decentralized open-first provider cascade + local `listenlog-server` proxy & FIFO content-addressed `media/` cache (Phase 3b — Chosen)** — Resolve entities in `listenlog_io::media` via Tier 1 (`listenbrainz-api` MBID Mapper/Metadata, Cover Art Archive, Wikidata/Wikimedia Commons), Tier 2 (Deezer public API fallback for portraits/covers), and Tier 3 (optional `lastfm-api` BYOK for bios/tags) behind a `MediaProvider` trait. Fetch lazily on-demand plus `listenlog enrich` CLI pre-warming; store validated upstream pre-sized image bytes in a sibling `media/` directory with FIFO eviction under a disk cap; support manual UUID `pinned_mbid` and local image upload overrides (eliminating SSRF).
* **9-provider 3-tier cascade including Spotify oEmbed, YouTube thumbnails, Fanart.tv, and `related_json` similar artists** — High maintenance surface across fragile endpoints, threatens `< 35 MB` RSS and 250-line modularity, and `related_json` violates `PROJECT.md`'s non-recommendation non-goal.
* **Strictly open/CC0 APIs only (no zero-key portrait fallback)** — Avoids unofficial endpoints, but leaves gaps in portrait coverage for niche/indie artists without Wikimedia Commons entries.
* **Direct browser remote URLs or SQLite BLOB storage + local Rust transcoding** — Direct URLs leak history to CDNs and break offline; SQLite BLOBs bloat WAL/Litestream backups and risk RSS spikes above `35 MB`.

## Decision Outcome

Chosen option: **Medium-MVP decentralized open-first provider cascade + local `listenlog-server` proxy & FIFO content-addressed `media/` cache**, scheduled as **Phase 3b** (after Phase 3a ships the core server and CAD Web Console MVP).

Key design elements:
1. **Provider cascade (`listenlog_io::media`, behind `MediaProvider` trait)**:
   * *Tier 1 (Open/CC0, zero-key)*: `listenbrainz-api` (MBID Mapper + Metadata), Cover Art Archive (`front-250` / `front-500`), and Wikidata / Wikimedia Commons (artist portraits, biographies, and external links).
   * *Tier 2 (Zero-key fallback)*: Deezer public API (`medium` / `big` variants) for artist portraits and album covers absent from Tier 1.
   * *Tier 3 (Optional BYOK)*: `lastfm-api` (`LASTFM_API_KEY`, reusing the sync key) for artist bios and top tags/genres.
   * *(Deferred/excluded)*: `related_json` similar-artist recommendations (out of scope per `PROJECT.md`), Spotify oEmbed, YouTube thumbnails, and Fanart.tv.
2. **Fetch cadence & completion push**: Enabled by default in `listenlog serve` with an `--offline` (`LISTENLOG_OFFLINE=1`) kill-switch. Requests are coalesced in a single bounded background queue (`256` entries) with per-provider rate limiting (`1 req/s` for MusicBrainz/CAA with contact `User-Agent`, `2 req/s` for Wikidata/Deezer/Last.fm). Completion events are broadcast on the existing `GET /api/v1/events` SSE stream. `listenlog enrich` provides explicit CLI batch pre-warming.
3. **Storage, validation & FIFO eviction**: Content-addressed files (64-char lowercase BLAKE3 digest) in `<db_dir>/media/<2-char-prefix>/<blake3>.<ext>`, written atomically via `.tmp` + rename. Upstream pre-sized image variants are validated by magic bytes (`image/jpeg`, `image/png`, `image/webp`) under a `2 MiB` per-file cap without Rust transcoding. Eviction deletes oldest **non-pinned** `fetched_at_utc` rows (FIFO, excluding `entity_overrides.pinned_image_hash`) when non-pinned `byte_size` exceeds `--media-cache-max-mb` (default `500 MiB`), deleting the `media_assets` row before unlinking the file. `GET /api/v1/media/:hash` is a pure zero-write read path (`Cache-Control: private, max-age=31536000, immutable`, `X-Content-Type-Options: nosniff`).
4. **Entity keying & zero-SSRF overrides**: Phase 3b migration (`v2 -> v3`) adds `album_norm TEXT NOT NULL DEFAULT ''` to `listens` (backfilled in Rust via `normalize_album_key` inside the migration transaction) and creates `media_assets`, `entity_enrichment`, and `entity_overrides`. Overrides accept a strictly UUID-validated `pinned_mbid` or a direct local image upload (`PUT /api/v1/entities/image?kind=...&artist=...[&album=...]`, max `2 MiB`, magic-byte validated)—removing `pinned_image_url` to eliminate SSRF by construction and keep overrides working under `--offline`. Negative-cache TTLs are concrete (`ok: 30d`, `not_found: 7d`, `error: 1h`).
5. **CAD Web Console presentation**: `24px` thumbnails in Flight Log rows, `32px` thumbnails in Overview cards; full artwork and metadata in drawers and dedicated Artist/Album views; deterministic CAD geometric/monogram placeholder tiles and status annunciators (`FETCH`, `OFFLINE`, `UNMATCHED`, `ERR`) when unavailable.

### Consequences

* Good, because ListenLog delivers artwork and entity metadata with zero centralized server costs, zero browser CDN tracking, zero SSRF risk, and clean offline degradation.
* Good, because keeping image bytes in a deletable sibling `media/` directory with FIFO eviction and zero per-GET SQLite writes preserves lean WAL/Litestream backups, `< 35 MB` idle RSS, and `#![forbid(unsafe_code)]`.
* Good, because `raw_events` immutability and deterministic `listens` rebuilds are completely unaffected.
* Bad, because Deezer's public API is external and unofficial and may rate-limit or change (mitigated by Tier 1 open-first priority, `2 req/s` spacing, and negative caching).
* Bad, because cold views of uncached entities wait on rate-limited async resolution (mitigated by deterministic CAD placeholders, SSE push updates, and `listenlog enrich`).

### Confirmation

* Spec contracts are recorded in [SPEC-ARCHITECTURE.md](../SPEC-ARCHITECTURE.md) (§1, §5, §7), [SPEC-API.md](../SPEC-API.md) (§1–§3), [DESIGN.md](../../DESIGN.md) (§3), and [ROADMAP.md](../ROADMAP.md) (Phase 3b).
* Phase 3b tests will verify: magic-byte validation & `2 MiB` size-cap rejection, FIFO eviction under disk budget, `ENOENT` self-healing when `media/` is deleted, negative-cache TTL suppression, `--offline` zero-egress guarantee, `normalize_album_key` determinism, and `entity_overrides` survival across full `listens` dedupe rebuilds.
