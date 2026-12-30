---
status: accepted
date: 2026-12-29
decision-makers: Colin Wolff (owner)
---

# Single deterministic dedupe path with interval-vs-point clustering

## Context and Problem Statement

Spotify logs playback *end* timestamps (`ts` + `ms_played`), while Last.fm, YouTube Music, and ListenBrainz log *start* timestamps. Naive symmetric `±180s` matching misses paused or long tracks, single-linkage windows can chain back-to-back plays, maintaining both incremental and full-rebuild dedupe paths invites divergence, and splitting `artist_norm` on `&`/`,` corrupts band names like `"Simon & Garfunkel"`.

## Decision Drivers

* Zero divergence between post-import dedupe and explicit `listenlog dedupe`.
* Accurate cross-source matching even when a track is paused mid-play or >6 minutes long.
* Deterministic, non-transitive clustering that never merges legitimate back-to-back repeats from the same source.
* Clean artist grouping without corrupting compound band names.

## Considered Options

* Single full-rebuild dedupe path + interval-vs-point (`ended_at_utc` + `grace_secs`) + complete-linkage clustering + intact `&`/`,` in `artist_norm`
* Dual incremental + full-rebuild dedupe algorithms with symmetric `±180s` window
* Fuzzy-first matching by default in `v0.1.0`

## Decision Outcome

Chosen option: "Single full-rebuild dedupe path with interval-vs-point clustering", because a 250k-event full rebuild runs in ~1s inside a single SQLite transaction, storing `ended_at_utc` solves paused/long track drift cleanly, complete-linkage + same-source repeat guards prevent chaining, and keeping `&`/`,` intact preserves canonical artist identity. Opt-in `--fuzzy` is deferred to Phase 2 after measuring exact-normalization residuals on real histories.

### Consequences

* Good, because `import` and `dedupe` always produce bit-identical `listens` tables.
* Good, because `dedupe_overrides` survives full rebuilds once added in Phase 2.
* Neutral, because Phase 3 live scrobbling (`POST /1/submit-listens`) will run the same pure core dedupe function scoped to the affected `(artist_norm, track_norm)` partition.

### Confirmation

Unit tests in `listenlog-core` cover: paused Spotify track vs. Last.fm start scrobble, back-to-back plays of a 2.5-minute song from two sources (no chaining), same-source repeat outside 5s (not merged), and `"Simon & Garfunkel"` / `"Tyler, The Creator"` normalization invariance.
