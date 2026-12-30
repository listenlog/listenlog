# SPEC-ARCHITECTURE.md — ListenLog System Architecture

## 1. Workspace & Crate Topology

ListenLog is a 4-crate Cargo workspace from Day 1 (with `listenlog-server` added in Phase 3) with strict unidirectional dependency edges:

```text
listenlog-core   (pure domain, normalization, dedupe, streaming codecs, ProgressSink, ts-rs DTOs)
       ▲
       ├──────────────────────────┐
       │                          │
listenlog-store-sqlite     listenlog-io
(rusqlite, migrations,     (multi-ZIP reader/writer, fs discovery,
 queries, dedupe runner)    Last.fm & ListenBrainz/Koito HTTP sync,
                            Phase 3b decentralized media enrichment)
       ▲                          ▲
       └───────────┬──────────────┘
                   │
       ┌───────────┴───────────┐
       │                       │
 listenlog-cli          listenlog-server  (Phase 3)
 (clap, indicatif,      (axum REST/SSE, /1/submit-listens,
  optional ratatui)      single writer actor, rust-embed Vite bundle)
```

### Purity & Boundary Rules
1. **`listenlog-core`** MUST NOT depend on `rusqlite`, `tokio`, `reqwest`, `axum`, `zip`, `clap`, `indicatif`, or `std::fs` / `std::net`.
   - All parsers operate on `std::io::Read` or byte slices; all serializers operate on `std::io::Write` (emitting JSON/JSONL/CSV streams — `listenlog-io` wraps JSON chunks into `.zip` archives).
   - `trait ProgressSink` and `ProgressEvent` live in `listenlog-core` so both `listenlog-store-sqlite` (dedupe progress) and `listenlog-io` (import/sync/export progress) emit uniform progress telemetry.
2. **`listenlog-store-sqlite`** owns all SQLite pragmas, embedded forward-only migrations (`PRAGMA user_version`), bulk inserts, queries, and materialized deduplication transactions using synchronous `rusqlite` (`bundled` feature).
3. **`listenlog-io`** owns multi-ZIP traversal, file discovery, ZIP creation, and orchestration over the standalone vendor HTTP client crates (`lastfm-api` and `listenbrainz-api`, which have zero workspace dependencies and are independently publishable to crates.io).
4. **`listenlog-cli`** is the primary binary (`listenlog`).
5. **`listenlog-server`** *(Phase 3)* enforces a **single dedicated SQLite writer thread/actor** (bounded `mpsc` channel, `BEGIN IMMEDIATE`, 5k–10k row chunked commits) plus a separate `SQLITE_OPEN_READ_ONLY` (`PRAGMA query_only = ON`) pool. Streaming exports use short-lived keyset-paginated read queries (e.g., 5k rows/chunk) so HTTP downloads never pin WAL snapshots.

---

## 2. Canonical Data Model (SQLite)

### Connection Pragmas & Migrations
Applied on every connection open:
- `PRAGMA journal_mode = WAL;`
- `PRAGMA synchronous = NORMAL;`
- `PRAGMA foreign_keys = ON;`
- `PRAGMA busy_timeout = 15000;` (15s for CLI/server coexistence)
- `PRAGMA temp_store = FILE;`
- `PRAGMA cache_size = -16000;` (~16 MiB page cache)
- All write transactions MUST use `TransactionBehavior::Immediate` (`BEGIN IMMEDIATE`) to avoid `BEGIN DEFERRED` read-to-write upgrade deadlocks.

**Schema Versioning**: Managed via `PRAGMA user_version` (starting at `1`) using embedded forward-only SQL migrations (`migrations/0001_init.sql`, …) applied inside an `IMMEDIATE` transaction on open. Opening a database with `user_version > CURRENT_SCHEMA_VERSION` fails immediately with a clear upgrade error.

### Core Tables

DDL ordering respects `PRAGMA foreign_keys = ON` (`db_meta` → `import_batches` → `import_warnings` → `raw_events` → `listens` → `listen_sources` → `dedupe_overrides` → `sync_state`). No table uses `AUTOINCREMENT` (SQLite `INTEGER PRIMARY KEY` already auto-assigns rowids without `sqlite_sequence` overhead).

#### `db_meta` (Configuration & Normalization Version)
```sql
CREATE TABLE db_meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
-- Seeded keys: 'normalization_version' ('1'), 'dedupe_window_secs' ('180'),
--              'dedupe_grace_secs' ('60'), 'dedupe_same_source_secs' ('5'),
--              'dedupe_coalesce_paused_secs' ('0'), 'dedupe_fuzzy_enabled' ('0'),
--              'dedupe_fuzzy_threshold' ('0.88')
```

#### `import_batches` (Provenance Audit)
```sql
CREATE TABLE import_batches (
    id              INTEGER PRIMARY KEY,
    source          TEXT    NOT NULL,
    origin          TEXT    NOT NULL, -- file path, zip entry, or API account
    started_at_utc  INTEGER NOT NULL,
    finished_at_utc INTEGER,
    events_read     INTEGER NOT NULL DEFAULT 0,
    events_inserted INTEGER NOT NULL DEFAULT 0,
    events_skipped  INTEGER NOT NULL DEFAULT 0,
    warning_count   INTEGER NOT NULL DEFAULT 0,
    status          TEXT    NOT NULL CHECK (status IN ('running', 'completed', 'failed'))
);
```

#### `import_warnings` (Structured Row-Level Parse Warnings)
Captures non-fatal malformed rows skipped during import (capped at `1,000` stored rows per batch while `import_batches.warning_count` records the exact total). If a non-empty file yields `0` valid events and `> 0` parse warnings, the batch fails outright.
```sql
CREATE TABLE import_warnings (
    id              INTEGER PRIMARY KEY,
    import_batch_id INTEGER NOT NULL REFERENCES import_batches(id) ON DELETE CASCADE,
    origin          TEXT    NOT NULL, -- file path or zip entry
    record_index    INTEGER,          -- 1-based line or JSON array index when known
    reason          TEXT    NOT NULL
);

CREATE INDEX idx_import_warnings_batch ON import_warnings(import_batch_id);
```

#### `raw_events` (Immutable Source Ledger)
Every imported play or live scrobble lands here first. Re-importing the same source event is a no-op via `UNIQUE(source, source_event_hash)`.

```sql
CREATE TABLE raw_events (
    id                  INTEGER PRIMARY KEY,
    source              TEXT    NOT NULL CHECK (source IN (
                            'spotify_extended', 'spotify_standard', 'yt_music',
                            'lastfm', 'listenbrainz', 'koito', 'scrobble_api'
                        )),
    source_event_hash   TEXT    NOT NULL, -- lowercase 64-char BLAKE3 hex (see §3)
    import_batch_id     INTEGER NOT NULL REFERENCES import_batches(id),

    -- Timing (normalized to UTC Unix seconds)
    started_at_utc      INTEGER NOT NULL, -- exact start time or derived (ended_at - ms_played/1000)
    ended_at_utc        INTEGER,          -- non-NULL for end-timestamped sources (Spotify)
    ms_played           INTEGER,          -- NULL when source omits duration (YT Music, Last.fm)
    skipped             INTEGER,          -- NULL | 0 | 1

    -- Raw metadata as received (immutable)
    artist_raw          TEXT    NOT NULL,
    album_raw           TEXT,
    track_raw           TEXT    NOT NULL,

    -- Normalized keys recomputed from *_raw when normalization_version bumps
    artist_norm         TEXT    NOT NULL,
    track_norm          TEXT    NOT NULL,

    -- External identifiers
    spotify_uri         TEXT,
    yt_video_id         TEXT,
    recording_mbid      TEXT,
    release_mbid        TEXT,
    artist_mbid         TEXT,

    UNIQUE(source, source_event_hash)
);

CREATE INDEX idx_raw_events_started_at ON raw_events(started_at_utc);
```

#### `listens` (Canonical Deduplicated Plays)
Materialized from `raw_events` by the deduplication engine. Can be completely rebuilt from `raw_events` at any time without re-importing source files.

```sql
CREATE TABLE listens (
    id                  INTEGER PRIMARY KEY,
    started_at_utc      INTEGER NOT NULL,
    ms_played           INTEGER,
    skipped             INTEGER,          -- NULL | 0 | 1 (from highest-priority source that knows)
    artist              TEXT    NOT NULL,
    album               TEXT,
    track               TEXT    NOT NULL,
    artist_norm         TEXT    NOT NULL,
    track_norm          TEXT    NOT NULL,
    primary_source      TEXT    NOT NULL,
    source_count        INTEGER NOT NULL DEFAULT 1,
    spotify_uri         TEXT,
    yt_video_id         TEXT,
    recording_mbid      TEXT,
    release_mbid        TEXT,
    artist_mbid         TEXT
);

CREATE INDEX idx_listens_started_at ON listens(started_at_utc DESC);
```
*(Additional query indexes such as `(artist_norm, started_at_utc)` are added via migration only when Phase 2/3 query profiles require them.)*

#### `listen_sources` (Provenance Join)
```sql
CREATE TABLE listen_sources (
    listen_id       INTEGER NOT NULL REFERENCES listens(id) ON DELETE CASCADE,
    raw_event_id    INTEGER NOT NULL REFERENCES raw_events(id) ON DELETE CASCADE,
    match_reason    TEXT    NOT NULL CHECK (match_reason IN ('primary', 'interval_window', 'exact_window', 'fuzzy_window', 'manual')),
    delta_secs      INTEGER NOT NULL DEFAULT 0, -- signed: raw_event.started_at_utc - listen.started_at_utc
    PRIMARY KEY (listen_id, raw_event_id)
);

CREATE UNIQUE INDEX idx_listen_sources_raw ON listen_sources(raw_event_id);
```

#### `dedupe_overrides` (Durable Manual Overrides — Phase 2/3)
Survives full `listens` rebuilds (`ON DELETE CASCADE` on `listens` never wipes user decisions):
```sql
CREATE TABLE dedupe_overrides (
    raw_event_id_a  INTEGER NOT NULL REFERENCES raw_events(id) ON DELETE CASCADE,
    raw_event_id_b  INTEGER NOT NULL REFERENCES raw_events(id) ON DELETE CASCADE,
    action          TEXT    NOT NULL CHECK (action IN ('force_merge', 'force_split')),
    created_at_utc  INTEGER NOT NULL,
    PRIMARY KEY (raw_event_id_a, raw_event_id_b),
    CHECK (raw_event_id_a < raw_event_id_b)
);
```

#### `sync_state` (Timestamp-Bounded API Cursors — Phase 1b)
```sql
CREATE TABLE sync_state (
    source                TEXT    NOT NULL,
    account               TEXT    NOT NULL, -- e.g. 'username' or 'username@host' for custom base_url
    forward_cursor_ts_utc INTEGER,          -- highest fetched timestamp (for incremental forward sync)
    backfill_to_ts_utc    INTEGER,          -- upper-bound UTC ts for reverse-chronological backfill
    backfill_complete     INTEGER NOT NULL DEFAULT 0 CHECK (backfill_complete IN (0, 1)),
    updated_at_utc        INTEGER NOT NULL,
    PRIMARY KEY (source, account)
);
```

---

## 3. Content Hash Specification (`source_event_hash`)

To guarantee idempotency across re-imports and format variants (e.g., Last.fm CSV vs. API) without being invalidated by normalization fixes:
- **Encoding**: Lowercase 64-character BLAKE3 hex digest.
- **Preimage framing**: `"v1\0" || field_1 || "\0" || field_2 || ...` (UTF-8; `NULL`/absent fields encoded as `""`).
- **Rule**: Hash **only raw, immutable source fields** — never `artist_norm`, `track_norm`, or optional enrichment fields (like MBIDs that appear in API responses but not CSV exports).

| `SourceKind` (`source`) | Canonical Hash Tuple |
| --- | --- |
| `spotify_extended` | `(ended_at_utc, ms_played, track_raw, artist_raw, album_raw, spotify_uri)` |
| `spotify_standard` | `(ended_at_utc, ms_played, track_raw, artist_raw, intra_minute_seq)` *(handles minute-precision collisions)* |
| `yt_music` | `(started_at_utc, track_raw, artist_raw, yt_video_id)` |
| `lastfm` | `(started_at_utc, track_raw, artist_raw)` *(converges across CSV, JSON, and API)* |
| `listenbrainz` | `(started_at_utc, track_raw, artist_raw, album_raw)` |
| `koito` | `(started_at_utc, track_raw, artist_raw, album_raw)` |
| `scrobble_api` | `(started_at_utc, track_raw, artist_raw, album_raw)` |

---

## 4. Source Parsing Contracts & Auto-Detection

### CLI `--source` to DB `SourceKind` Mapping
- `spotify-extended` → `spotify_extended`
- `spotify-standard` → `spotify_standard`
- `yt-music` → `yt_music`
- `lastfm-csv` / `lastfm-json` / `sync lastfm` → `lastfm`
- `listenbrainz` → `listenbrainz`
- `koito` → `koito`

### Per-Source Field Rules
| Source | Timestamps | Metadata & Filtering |
| --- | --- | --- |
| **Spotify Extended** | `ts` (RFC 3339 UTC, truncated to whole secs) → `ended_at_utc`; `started_at_utc = ended_at_utc - (ms_played / 1000)` | Music-only by default: require non-null `master_metadata_track_name` & `master_metadata_album_artist_name`. Extract `master_metadata_album_album_name`, `spotify_track_uri`, `skipped`. *(Podcasts/audiobooks skipped unless `--include-podcasts` is added later.)* |
| **Spotify Standard** | `endTime` (`YYYY-MM-DD HH:MM` UTC) → `ended_at_utc`; `started_at_utc = ended_at_utc - (msPlayed / 1000)` | Extract `artistName`, `trackName`, `msPlayed`. Assign deterministic `intra_minute_seq` (0, 1, …) for identical `(endTime, msPlayed, artistName, trackName)` within a file. |
| **YouTube Music** | `time` (RFC 3339 UTC, truncated to whole secs) → `started_at_utc`; `ended_at_utc = NULL` | Keep only entries with `header == "YouTube Music"` and non-empty `subtitles[0].name`. Strip leading `"Watched "` from `title` and trailing `" - Topic"` from `subtitles[0].name`. Extract `yt_video_id` from `titleUrl` query param `v=...`. |
| **Last.fm (CSV / JSON / API)** | `date.uts` (API/JSON) or `DD Mon YYYY HH:MM` UTC (CSV) → `started_at_utc`; `ended_at_utc = NULL` | Skip `@attr.nowplaying == "true"`. CSV supports standard 4-column `artist,album,track,date` (with or without header row). JSON supports raw `recenttracks.track[]` and array-of-tracks dumps. |
| **ListenBrainz / Koito** | `listened_at` (UTC Unix secs) → `started_at_utc`; `ended_at_utc = NULL` | Deserialize leniently (`#[serde(default)]`). Duration: `additional_info.duration_ms` falling back to `additional_info.duration * 1000`. MBIDs: prefer `additional_info.*_mbid`, fall back to `mbid_mapping.*_mbid` (`artist_mbids.first()`). Support `listens/YYYY/M.listens` inside ListenBrainz ZIP archives. |

### `--source auto` Detection Heuristics
1. **Filename match** inside ZIPs/directories:
   - `Streaming_History_Audio_*.json` → `spotify_extended`
   - `StreamingHistory_music_*.json` → `spotify_standard`
   - `watch-history.json` → `yt_music`
   - `*.listens` or `*.jsonl` → sniff ListenBrainz/Koito JSONL
2. **Content sniff** (for standalone `.json`/`.csv`/`.jsonl` files): inspect top-level JSON keys (`master_metadata_track_name`, `endTime`+`msPlayed`, `header`+`titleUrl`, `listened_at`+`track_metadata`, `recenttracks`) or CSV 4-column shape.
3. **ZIP noise handling**: Unrelated entries inside ZIPs (`ReadMeFirst.pdf`, `Streaming_History_Video_*.json`, `archive_browser.html`, images) are silently skipped and counted in `events_skipped`. An unrecognized standalone file returns an error.

### Remote API Sync Protocol *(Phase 1b)*
- **Two-phase timestamp cursor** (no page-number state):
  1. **Backfill** (`backfill_complete == 0`): Query reverse-chronologically using upper bound `to = backfill_to_ts_utc` (Last.fm, `page = 1`, `limit = 200`) or `max_ts = backfill_to_ts_utc` (ListenBrainz/Koito, `count = 100`). Commit each page + updated `backfill_to_ts_utc = min_ts_in_page` (using `<=` overlap of 1s so same-second plays aren't missed; `source_event_hash` deduplicates overlap) in one `BEGIN IMMEDIATE` transaction. When empty, set `backfill_complete = 1`.
  2. **Incremental forward sync**: Query with `from = forward_cursor_ts_utc` (Last.fm) or `min_ts = forward_cursor_ts_utc` (ListenBrainz/Koito), advancing `forward_cursor_ts_utc` on each committed batch.
- **Rate Limits & Error Handling**:
  - Send `User-Agent: listenlog/<version>`.
  - **Last.fm**: Parse HTTP 200 JSON `{"error": N, "message": "..."}` — treat `error` `8` (operation failed), `16` (temporary error), and `29` (rate limit exceeded) identically to HTTP `429`/`5xx` with exponential backoff + jitter; cap baseline throughput at ≤ 5 req/s.
  - **ListenBrainz / Koito**: Honor `X-RateLimit-Remaining`, `X-RateLimit-Reset-In`, and `Retry-After` headers dynamically. Default ListenBrainz `base_url`: `https://api.listenbrainz.org`.

---

## 5. Normalization & Deduplication Engine

### Text Normalization (`normalize_key`, `normalization_version = 1`)
Applied to produce `artist_norm` and `track_norm` (display strings remain untouched):
1. Unicode NFKC normalization + lowercase.
2. Normalize typography (`’`/`‘` → `'`, `–`/`—` → `-`).
3. Strip YouTube Music artifacts (` - topic`, `[official video]`, `(official audio)`, `(lyric video)`, `(official music video)`).
4. Strip common edition suffixes in parentheses/brackets: `remaster(ed)?`, `\d{4} remaster(ed)?`, `deluxe( edition)?`, `bonus track`, `radio edit`, `mono`, `stereo`, `explicit`, `clean`.
5. Strip explicit featured-artist clauses (`(feat. ...)`, `[ft. ...]`, ` feat. ...`, ` featuring ...`) from `track_norm` and `artist_norm`.
   - **Invariant**: NEVER split or truncate `artist_norm` on `&`, `,`, or `;` (preserves `"Simon & Garfunkel"`, `"Tyler, The Creator"`, `"Earth, Wind & Fire"`).
6. Collapse remaining punctuation and whitespace to single ASCII spaces, trimmed.

When `db_meta.normalization_version` is bumped in a future release, `listenlog dedupe` recomputes `artist_norm`/`track_norm` from `artist_raw`/`track_raw` before materializing `listens`.

### Single Deterministic Deduplication Path
Phase 1 implements **one** deterministic full-rebuild deduplication function (running inside a single `BEGIN IMMEDIATE` transaction; ~1s for 250k events). Both `import` (unless `--no-dedupe`) and `dedupe` execute this exact function, eliminating incremental-vs-rebuild divergence.

#### Source Metadata Priority (Highest Wins for Canonical Display Fields)
`spotify_extended` > `listenbrainz` > `koito` > `scrobble_api` > `lastfm` > `spotify_standard` > `yt_music`
*(External IDs — `spotify_uri`, `yt_video_id`, `recording_mbid`, `release_mbid`, `artist_mbid` — are unioned across all merged `raw_events` in priority order.)*

#### Clustering Rules
Partition `raw_events` by `(artist_norm, track_norm)` and sweep in `(started_at_utc ASC, source_priority ASC, id ASC)` order:

1. **Candidate Match Conditions** between an incoming event `e` and an open cluster `C`:
   - **Same-source guard**: If `C` already contains an event `x` with `x.source == e.source`, `e` may only join `C` if `|e.started_at_utc - x.started_at_utc| <= same_source_secs` (default `5s`, catches double-scrobble glitches without erasing genuine back-to-back repeats).
   - **Interval vs. point match** (`match_reason = 'interval_window'`): If one side has `ended_at_utc` (e.g., Spotify) and the other is a point timestamp (`ended_at_utc IS NULL`, e.g., Last.fm/YT Music/ListenBrainz), match if the point falls within `[started_at_utc - grace_secs, ended_at_utc + grace_secs]` (default `grace_secs = 60`). Handles paused tracks and long songs accurately. When a cluster already contains an interval event, subsequent incoming point events are checked against that interval envelope (still enforcing the same-source guard).
   - **Point vs. point (or interval vs. interval) match** (`match_reason = 'exact_window'`): Complete-linkage bound — `max(started_at_utc in C ∪ {e}) - min(started_at_utc in C ∪ {e}) <= window_secs` (default `180`).
2. **Nearest-Cluster Assignment**: If multiple open clusters qualify, assign `e` to the cluster with minimum `|e.started_at_utc - C.anchor_started_at_utc|`.
3. **Canonical Row Selection**:
   - The highest-priority `raw_event` in `C` sets `primary_source`, `started_at_utc`, `artist`, `album` (falling back to next highest-priority non-null `album`), `track`, `ms_played` (falling back to next non-null `ms_played`), and `skipped`.
   - That winning `raw_event` gets `match_reason = 'primary'` in `listen_sources`; all others record their match reason and signed `delta_secs = raw_event.started_at_utc - listen.started_at_utc`.
4. **Durable Overrides**: Any `dedupe_overrides` rows (`force_merge` / `force_split`) are applied deterministically during clustering.
5. **Opt-in Paused-Segment Coalescing (Phase 2)**: When `coalesce_paused_secs > 0`, consecutive same-source plays of the same `(artist_norm, track_norm)` separated by `<= coalesce_paused_secs` with **no intervening plays of any other track** from that source are merged into one canonical listen with summed `ms_played` (`match_reason = 'interval_window'`), preserving both raw events in `listen_sources`.
6. **Opt-in Fuzzy Track Matching (Phase 2)**: When `fuzzy_enabled = true`, remaining unmerged cross-source clusters sharing the same `artist_norm` within the time window whose `track_norm` Jaro-Winkler similarity is `>= fuzzy_threshold` (default `0.88`) are merged with `match_reason = 'fuzzy_window'` and confidence reported in `DedupeMatchSample`.

---

## 6. Export Specifications

### Filter & Evaluation Order
1. Date bounds: `--from YYYY-MM-DD` expands to `00:00:00Z` inclusive; `--to YYYY-MM-DD` expands to `23:59:59Z` inclusive (RFC 3339 timestamps are used verbatim).
2. Source filter (`--source`): matches any canonical listen that has **at least one** provenance row in `listen_sources` → `raw_events` with that `source`.
3. Duration filter: Substitute `--default-ms` for `NULL` **before** applying `--min-ms`:
   `COALESCE(ms_played, :default_ms) >= :min_ms`
   *(Ensures durationless YT Music and Last.fm plays are not silently dropped by Aurral's 30s floor.)*
4. Atomic output: Write to `<output>.tmp` in the target directory and atomically rename on completion. Fail if `-o <PATH>` already exists unless `--force` is passed.

### Aurral / Spotify Extended Single-ZIP Format (`--format aurral` / `--format spotify-extended`)
- Single `.zip` containing `Spotify Extended Streaming History/Streaming_History_Audio_0.json` (chunked at `100_000` entries per JSON file inside the same ZIP).
- Emits the full Spotify Extended JSON keyset per entry (with `null`/`false` defaults for unavailable fields like `episode_name`, `reason_start`, `reason_end`, `shuffle`, `offline`, `incognito_mode`) so strict downstream parsers succeed:
  - `ts`: ISO-8601 UTC end timestamp (`started_at_utc + (effective_ms_played / 1000)` formatted `YYYY-MM-DDTHH:MM:SSZ`).
  - `ms_played`: `COALESCE(listen.ms_played, default_ms)`.
  - `master_metadata_track_name`: `listen.track`
  - `master_metadata_album_artist_name`: `listen.artist`
  - `master_metadata_album_album_name`: `listen.album` (nullable)
  - `spotify_track_uri`: `listen.spotify_uri` (nullable)
  - `skipped`: `listen.skipped == Some(1)` (defaults to `false`)
- Defaults: `--format aurral` sets `--min-ms 30000 --default-ms 180000`; `--format spotify-extended` sets `--min-ms 0` and preserves `0`/actual `ms_played`.
- Sorted chronologically ascending by exported `ts`.

### ListenBrainz / Koito JSONL (`--format listenbrainz` / `--format koito`)
- One JSON object per line (`listened_at`, `track_metadata: { artist_name, track_name, release_name, additional_info: { duration_ms, recording_mbid, release_mbid, artist_mbids } }`), sorted ascending by `listened_at`.
- When `-o <PATH>` ends with `.zip`, automatically wraps the JSONL output inside a `.zip` archive (`listens.jsonl`); otherwise writes raw `.jsonl`.

### CSV / JSON (`--format csv` / `--format json`)
- **CSV**: UTF-8 with header row `started_at_utc,started_at_iso,ms_played,artist,album,track,primary_source,source_count,spotify_uri,recording_mbid`.
- **JSON**: JSON array of `CanonicalListen` DTOs.

---

## 7. Decentralized Media & Rich Context Enrichment *(Phase 3b)*

ListenLog provides rich artwork and musical context in the Web Console **without** any centralized ListenLog server (see [ADR 0007](decisions/0007-decentralized-media-enrichment-and-local-cache.md)). All resolution, rate limiting, and caching run locally inside `listenlog_io::media`, shared by `listenlog-server` and `listenlog-cli`.

### Privacy & Local Proxy Boundary
- **Zero browser CDN leakage**: The Web Console never loads external image URLs directly. All artwork is fetched server-side by `listenlog-server`, validated, cached locally, and served from `/api/v1/media/:hash` with immutable `ETag` / `Cache-Control` headers.
- **Offline kill-switch**: Enabled by default in `listenlog serve`, with `--offline` (or `LISTENLOG_OFFLINE=1`) suppressing all outbound enrichment requests while continuing to serve already-cached assets.

### Open-First Provider Cascade
Entities are resolved through an ordered, per-provider rate-limited cascade using unioned external IDs (`artist_mbid`, `release_mbid`, `spotify_uri`, `yt_video_id`) before falling back to normalized text search:
1. **Tier 1 — Open / CC0 (zero-key)**:
   - **MusicBrainz + Cover Art Archive**: MBID resolution, release dates, official/Wikipedia/Wikidata URL relations, tags, and pre-sized cover art (`front-250`, `front-500`).
   - **ListenBrainz Metadata / MBID Mapper / Labs**: Fast text-to-MBID lookup, release metadata, and similar-artist recommendations.
   - **Wikidata / Wikipedia / Wikimedia Commons**: Artist biographies, external links, and pre-sized portrait thumbnails.
2. **Tier 2 — Pragmatic Zero-Key Fallbacks** (used when Tier 1 lacks cover art or an artist portrait):
   - **Spotify oEmbed** (when `spotify_uri` is present) for track/album thumbnails.
   - **YouTube thumbnails** (when `yt_video_id` is present).
   - **Deezer public API** for high-coverage artist portraits and album covers (`medium` / `big` variants).
3. **Tier 3 — Optional BYOK** (activated only when user configures keys in `.env` / env):
   - **Last.fm** (`LASTFM_API_KEY`, reusing the sync key): Artist bios, top tags/genres, and similar artists.
   - **Fanart.tv** (`FANARTTV_API_KEY`): High-resolution artist portraits and thumbnails.

### Fetch Cadence & Image Cache
- **Lazy on-demand + bounded prefetch**: Web Console entity requests enqueue coalesced lookups on a single rate-limited background worker. Optional bounded prefetch warms top/recent entities, and `listenlog enrich` supports explicit CLI batch pre-warming.
- **Content-addressed sibling `media/` directory**: Cached image bytes live in `<db_dir>/media/<blake3_prefix>/<blake3>.<ext>` alongside `listenlog.sqlite` (keeping the main DB and WAL lean).
- **No Rust image transcoding**: Upstream pre-sized variants are requested directly, verified by magic bytes (`image/jpeg`, `image/png`, `image/webp`) under a strict per-file size cap (default `2 MiB`), and evicted via LRU when the directory exceeds the configurable disk budget (default `500 MB`). This preserves `< 35 MB` idle RSS and `#![forbid(unsafe_code)]`.

### SQLite Enrichment Tables *(Added via forward-only migration in Phase 3b)*
Completely decoupled from `raw_events` and `listens` so full deduplication rebuilds never wipe cached media or user overrides:

```sql
CREATE TABLE media_assets (
    sha_blake3      TEXT    PRIMARY KEY, -- lowercase 64-char BLAKE3 of image bytes
    mime_type       TEXT    NOT NULL CHECK (mime_type IN ('image/jpeg', 'image/png', 'image/webp')),
    byte_size       INTEGER NOT NULL,
    source_provider TEXT    NOT NULL,
    source_url      TEXT,
    fetched_at_utc  INTEGER NOT NULL,
    last_accessed_utc INTEGER NOT NULL
);

CREATE TABLE entity_enrichment (
    entity_kind     TEXT    NOT NULL CHECK (entity_kind IN ('artist', 'album')),
    artist_norm     TEXT    NOT NULL,
    album_norm      TEXT    NOT NULL DEFAULT '', -- '' for artist rows
    status          TEXT    NOT NULL CHECK (status IN ('ok', 'not_found', 'error')),
    image_hash      TEXT    REFERENCES media_assets(sha_blake3) ON DELETE SET NULL,
    mbid            TEXT,
    release_year    INTEGER,
    bio_summary     TEXT,
    tags_json       TEXT,   -- JSON array of strings
    links_json      TEXT,   -- JSON array of { label, url }
    related_json    TEXT,   -- JSON array of similar artists or related releases
    source_provider TEXT,
    fetched_at_utc  INTEGER NOT NULL,
    expires_at_utc  INTEGER NOT NULL, -- shorter negative-cache TTL for 'not_found'/'error'
    PRIMARY KEY (entity_kind, artist_norm, album_norm)
);

CREATE TABLE entity_overrides (
    entity_kind      TEXT    NOT NULL CHECK (entity_kind IN ('artist', 'album')),
    artist_norm      TEXT    NOT NULL,
    album_norm       TEXT    NOT NULL DEFAULT '',
    pinned_mbid      TEXT,
    pinned_image_url TEXT,
    updated_at_utc   INTEGER NOT NULL,
    PRIMARY KEY (entity_kind, artist_norm, album_norm)
);
```
