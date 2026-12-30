---
status: accepted
date: 2026-12-29
decision-makers: Colin Wolff (owner)
---

# Aurral single-ZIP export with `COALESCE` duration floor

## Context and Problem Statement

Aurral's "Bring your own history" importer accepts a single Spotify Extended Streaming History `.zip` and automatically filters out entries with `ms_played < 30_000` or null track names. YouTube Music and Last.fm plays do not include play duration (`ms_played IS NULL`), so a naive `WHERE ms_played >= 30000` SQL filter or omitting `ms_played` would silently drop every non-Spotify listen.

## Decision Drivers

* Every merged canonical listen (Spotify, YouTube Music, Last.fm, ListenBrainz, Koito) must import cleanly into Aurral via a single `.zip`.
* Strict downstream Spotify Extended parsers must not fail on missing keys.
* Real short Spotify skips (`ms_played < 30_000`) should still be filterable.

## Considered Options

* Evaluate `COALESCE(ms_played, default_ms) >= min_ms` (defaulting to `default_ms = 180_000`, `min_ms = 30_000` for `--format aurral`) and emit the full Spotify Extended JSON keyset inside a single ZIP (chunked at 100k entries per JSON file)
* Emit only minimal Spotify keys and leave `ms_played: 0` for durationless plays

## Decision Outcome

Chosen option: "Evaluate `COALESCE(ms_played, default_ms) >= min_ms` and emit the full Spotify Extended JSON keyset", because it guarantees durationless plays survive Aurral's 30s skip filter while still filtering genuine short Spotify skips, and keeps browser-side ZIP parsing memory bounded via 100k-entry JSON chunks inside one archive.

### Consequences

* Good, because Aurral ingests unified multi-service history in a single ZIP upload without losing YT Music or Last.fm plays.
* Bad, because synthesizing `default_ms = 180_000` for durationless plays estimates total listening hours rather than reflecting exact durations (configurable via `--default-ms`).

### Confirmation

Exporter tests verify that a mixed DB containing a 12s Spotify skip, a 210s Spotify play, and a `NULL`-duration YT Music play emits exactly 2 plays in `--format aurral` (the 210s Spotify play and the YT Music play with `ms_played = 180000`), inside a valid single `.zip` with full Spotify Extended JSON keys.
