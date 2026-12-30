---
status: accepted
date: 2026-12-29
decision-makers: Colin Wolff (owner)
---

# Timestamp-bounded resumable cursors for remote API sync

## Context and Problem Statement

Last.fm's `user.getRecentTracks` returns reverse-chronological pages, while ListenBrainz and Koito paginate via `max_ts`/`min_ts`. Storing a `backfill_page` integer breaks whenever new scrobbles arrive mid-backfill (shifting every page boundary and causing silent skipped plays), and Last.fm reports rate-limit/transient failures (`error: 8, 16, 29`) inside HTTP 200 JSON responses.

## Decision Drivers

* Resumable historical backfill that never skips tracks if the user is actively listening or presses `Ctrl+C`.
* Unified `sync_state` schema across Last.fm, ListenBrainz, and Koito.
* Resilient handling of Last.fm HTTP 200 JSON errors and ListenBrainz `X-RateLimit-*` headers.

## Considered Options

* Unified timestamp-bounded cursors (`backfill_to_ts_utc`, `forward_cursor_ts_utc`, `backfill_complete`) with 1s overlap + `source_event_hash` dedupe
* Page-number checkpointing (`backfill_page`) for Last.fm and separate cursor columns for ListenBrainz

## Decision Outcome

Chosen option: "Unified timestamp-bounded cursors", because querying `to = backfill_to_ts_utc` (`page = 1`) on Last.fm and `max_ts = backfill_to_ts_utc` on ListenBrainz/Koito is immune to live-listening page drift and uses one clean state machine across all remote sources.

### Consequences

* Good, because `Ctrl+C` at any point resumes cleanly on the next run with zero skipped tracks.
* Good, because Last.fm HTTP 200 JSON error codes (`8`, `16`, `29`) route through the same exponential backoff logic as HTTP `429`/`5xx`.
* Neutral, because a 1-second timestamp overlap re-fetches boundary plays, which `UNIQUE(source, source_event_hash)` discards cheaply.

### Confirmation

Mock-HTTP tests in `listenlog-io` verify resumable backfill across simulated interruptions, 1s boundary overlap idempotency, Last.fm HTTP 200 `error: 29` backoff, and ListenBrainz `X-RateLimit-Reset-In` throttling.
