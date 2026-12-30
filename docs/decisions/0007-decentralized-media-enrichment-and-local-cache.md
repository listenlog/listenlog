---
status: accepted
date: 2026-12-29
decision-makers: Colin Wolff (owner)
---

# Decentralized media enrichment and local `media/` cache

## Context and Problem Statement

Music history applications are much more engaging and navigable when they display album cover art, artist portraits, genres/tags, release years, artist bios, external links, and similar artists / related releases. However, ListenLog is a single-user local or self-hosted application (`PROJECT.md`) with strict constraints:

* **No central ListenLog backend**: We do not want to run a hosted metadata/image repository that stores, matches, and distributes media back to individual instances.
* **Local-first privacy**: The browser must not leak a user's listening history to third-party image CDNs via direct remote `<img>` loads.
* **Tight resource and safety budgets**: Idle server RSS `< 35 MB`, `#![forbid(unsafe_code)]`, and lean SQLite backups/WAL checkpoints.
* **CAD / Flight Instrument UI**: Media must enhance lists, drawers, and detail views without turning the console into a cluttered streaming storefront.

## Decision Drivers

* Zero centralized ListenLog infrastructure; every instance resolves and caches media independently.
* Full rich context (album art, artist portraits, tags/genres/years, bios/links, similar artists/related releases) in the Web Console only (not TUI).
* Browser only loads media from the local `listenlog-server` (with an `--offline` / config kill-switch to disable all outbound lookups).
* Keep `listenlog.sqlite` small and keep `raw_events` strictly immutable and `listens` fully rebuildable.
* Avoid heavy Rust image transcoding dependencies and transient decode memory spikes.
* Reuse existing workspace crates (`listenlog-io`) rather than adding a new crate.

## Considered Options

* **Decentralized open-first provider cascade + local `listenlog-server` proxy & content-addressed `media/` cache (Phase 3b)** — Resolve entities in `listenlog_io::media` via MusicBrainz / Cover Art Archive / ListenBrainz / Wikidata+Wikipedia first, falling back to zero-key endpoints (Spotify oEmbed, YouTube thumbnails, Deezer) and optional BYOK keys (`LASTFM_API_KEY`, `FANARTTV_API_KEY`). Fetch lazily on-demand (plus optional bounded prefetch and `listenlog enrich`), store validated upstream pre-sized image bytes in a sibling `media/` directory with an LRU disk cap, and index metadata/overrides in SQLite.
* **Strictly open/CC0 APIs only (no zero-key commercial fallbacks)** — Avoids unofficial/TOS-bound endpoints, but leaves poor artist portrait coverage for niche/indie artists because Cover Art Archive does not host artist portraits.
* **Direct browser remote URLs (no local cache)** — Simplest implementation, but leaks listening history to third-party CDNs, breaks offline viewing, and suffers from link rot.
* **Store image blobs in SQLite and transcode locally in Rust** — Single-file portability, but bloats `listenlog.sqlite` / WAL, risks RSS spikes above `35 MB`, and introduces heavy codec dependencies.

## Decision Outcome

Chosen option: **Decentralized open-first provider cascade + local `listenlog-server` proxy & content-addressed `media/` cache**, scheduled as **Phase 3b** (second increment of Phase 3, after Phase 3a ships the core server and CAD Web Console MVP).

Key design elements:
1. **Provider cascade (`listenlog_io::media`)**:
   * *Tier 1 (Open/CC0, zero-key)*: MusicBrainz, Cover Art Archive (`front-250` / `front-500`), ListenBrainz Metadata / MBID Mapper / Similar Artists, Wikidata / Wikipedia / Wikimedia Commons.
   * *Tier 2 (Pragmatic zero-key fallbacks)*: Spotify oEmbed (using existing `spotify_uri`), YouTube thumbnails (using existing `yt_video_id`), Deezer public search API.
   * *Tier 3 (Optional BYOK)*: `LASTFM_API_KEY` (already configured by many users for `listenlog sync`) and optional `FANARTTV_API_KEY`.
2. **Fetch cadence**: Enabled by default in the Web Console with an `--offline` kill-switch. Requests are coalesced and rate-limited per provider in a background queue, triggered lazily on view, with optional bounded prefetch for top/recent entities and a `listenlog enrich` CLI command.
3. **Storage & validation**: Content-addressed files (BLAKE3 digest) in a sibling `media/` directory alongside `listenlog.sqlite`, bounded by a configurable LRU disk cap (default `500 MB`). Upstream pre-sized image variants are requested directly and validated by magic bytes (`image/jpeg`, `image/png`, `image/webp`) under a strict per-file size cap without Rust transcoding.
4. **Entity keying & overrides**: SQLite enrichment tables (`media_assets`, `entity_enrichment`, `entity_overrides`) key off normalized identity (`artist_norm`, `(artist_norm, album_norm)`) plus unioned external IDs (`artist_mbid`, `release_mbid`, `spotify_uri`), with negative-cache TTLs for misses and Web Console manual overrides (paste MBID/URL, custom image URL, or refresh/clear).
5. **CAD Web Console presentation**: Subtle thumbnails in lists/cards; full artwork and rich context in drawers and dedicated Artist/Album views; deterministic CAD geometric/monogram placeholder tiles and collapsible context panels with `FETCH` / `OFFLINE` status badges when unavailable.

### Consequences

* Good, because ListenLog delivers rich artwork and context with zero centralized server costs, zero browser CDN tracking, and clean offline degradation.
* Good, because keeping image bytes in a deletable sibling `media/` directory and skipping Rust image transcoding preserves lean SQLite backups, `< 35 MB` idle RSS, and `#![forbid(unsafe_code)]`.
* Good, because `raw_events` immutability and deterministic `listens` rebuilds are completely unaffected.
* Bad, because Tier 2 fallback endpoints (Deezer, Spotify oEmbed) are unofficial/external and may change or rate-limit over time (mitigated by strict per-provider rate limiting, negative caching, and Tier 1 open-first priority).
* Bad, because cold views of obscure artists/albums incur a brief async fetch before artwork appears (mitigated by deterministic CAD placeholders and optional `listenlog enrich` / bounded prefetch).

### Confirmation

* Spec contracts are recorded in `docs/SPEC-ARCHITECTURE.md` (§1, §7), `docs/SPEC-API.md` (§1–§3), `DESIGN.md` (§3), and `docs/ROADMAP.md` (Phase 3b).
* Phase 3b tests will verify: magic-byte validation & size-cap rejection, LRU eviction under disk budget, negative-cache TTL suppression, `--offline` zero-egress guarantee, and `entity_overrides` survival across full `listens` dedupe rebuilds.
