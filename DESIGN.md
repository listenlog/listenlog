# DESIGN.md — Precision Instrument UI & CLI Ergonomics

## 1. Aesthetic Direction: Precision Instrument

ListenLog’s visual language across the **CLI**, **TUI**, and **Web Console** follows a **precision instrument** aesthetic (high-density, calm, zero-fluff telemetry) using **plain-English product lexicon** everywhere in UI copy, routes, and code:
- **High-density, zero-fluff telemetry**: Crisp 3-tier hairline hierarchy (structural frames, subtle internal dividers, inner highlights), monospace numerals (`tabular-nums`), explicit units (`ms`, `UTC`/`LOCAL`, `events/s`, `Δs`), and status indicators (`Connected`, `Merged`, `Skipped`, `Syncing`).
- **Dark-first chassis + Drafting-Paper light mode** (persisted in `localStorage`, honoring `prefers-color-scheme`):
  - Dark chassis (`#0C0E11` / `#12151A` / `#181C24`) with subtle structural borders (`#28303D`)
  - Drafting-paper light mode (`#F4F3EF` / `#FCFBF8` / `#ECEAE3`) with crisp ink (`#111318`) and blueprint cobalt (`#0F52BA`)
  - Per-source WCAG-verified muted signal colors (Spotify, YouTube Music, Last.fm, ListenBrainz, Koito, Live Scrobbler)
  - Semantic status accents: Amber (active sync / warnings / fuzzy matches), Cyan/Cobalt (selection / active route), Signal Green (OK / verified), Signal Red (errors / failed batches)
- **Typography**: Self-hosted / bundled `IBM Plex Sans` for UI labels paired with `IBM Plex Mono` (`tabular-nums`) for timestamps, durations, hashes, and counters.

---

## 2. CLI (`indicatif`) & TUI (`ratatui`) Ergonomics

### CLI (`Phase 1`)
- Every long-running operation (`import`, `sync`, `dedupe`, `export`) renders a clean `indicatif` progress bar:
  ```text
  [IMPORT] spotify_2024_1.zip  ██████████████░░░░░░  72%  142,810 / 198,340  (68.4k/s)
  [DEDUPE] window=180s         ████████████████████ 100%  merged 41,209 overlaps in 1.14s
  ```
- `--json` mode suppresses all ANSI/progress output and prints a single structured JSON report to `stdout` for scripting.
- Errors always include the source file/ZIP entry, byte/line offset (or API page), and actionable remediation.

### TUI (`Phase 2` — `ratatui`)
- **Tabs**:
  1. `Plays` — Virtualized scrollable listen table with instant filter (`/`) and provenance side-pane (`Enter`).
  2. `Tracks` / `Artists` — Ranked aggregates with listening time and play counts.
  3. `Overview` / `[d] Dedupe` — Library summary, source coverage, and interactive dedupe controls.

---

## 3. Web Console *(Phase 3a & 3b)*

### Stack
- **Package Manager, Build & Language**: `bun` + latest `React` + latest `Vite` + `TypeScript 7.1` (`tsc`) + `Tailwind CSS v4` (`@tailwindcss/vite`)
- **Data & Routing**: `TanStack Table` + `TanStack Virtual` + `TanStack Query` + `TanStack Router`
- **Primitives**: `Base UI` (`@base-ui/react`) — unstyled accessible primitives (Dialog, Select, Switch, Slider, Tabs, Tooltip) themed with Tailwind CSS v4 tokens.
- **Types**: Generated directly from `listenlog-core` via `ts-rs` (`web/src/generated/`).
- **Shell & Navigation *(Phase 3a)***:
  - Top bar includes a custom brand mark, 5 primary views (`Overview`, `Insights`, `History`, `Import & Sync`, `Export`), a **Settings** gear button (`/settings`, housing General preferences, Deduplication, Database Health, About, and Notices), keyboard shortcuts (`1`–`6`, `/`, `?`), `LOCAL / UTC` timestamp toggle, `Light / Dark` theme toggle, connection status LED, and live `Now Playing` indicator fed by `GET /api/v1/events` SSE.
  - On non-loopback authenticated deployments, unauthenticated `401` responses present a Base UI token unlock dialog calling `POST /api/v1/auth/session` to set the `HttpOnly; SameSite=Strict` session cookie.

### Core Views *(Phase 3a)*
1. **Overview (`Overview.tsx`, `/`)**:
   - Interactive time-range bar (`All`, `1Y`, `90D`, `30D`, plus clickable year pills).
   - KPI strip: Unique Listens, Total Listening Time, Unique Artists & Tracks, Duplicates Merged (`%`), Active Sources & Date Span.
   - Multi-source stacked monthly coverage timeline across the full library span with interactive tooltips and source legend.
   - Clickable By-Source breakdown, Top Artists, and Top Tracks (with rank, proportional bar, play duration, and click-through to filtered History).
2. **History (`History.tsx`, `/history`)**:
   - Flex-height virtualized table (`TanStack Virtual`) with automatic infinite scroll, debounced search (`200ms`), source filter, date range filter, and sort toggle.
   - Columns: `Played` (local or UTC), `Track`, `Artist`, `Album`, `Length`, `Sources` (color-coded badges + merge count).
   - Clicking a row opens the **Play Details & Provenance** drawer with Escape-to-close, showing all linked `raw_events`, external IDs, and one-click **`Split`** override actions.
3. **Insights (`Insights.tsx`, `/insights`)**:
   - Behavioral listening telemetry over the selected timeframe (`GET /api/v1/insights`):
     - **Circadian Matrix** (`7 days × 24 hours` heatmap in local timezone)
     - **365-Day Activity Calendar** + streak metrics (current streak, longest streak, peak day, active days)
     - **Discovery vs. Repeat Rate** (monthly first-time vs. returning artists/tracks)
     - **Listening Sessions & Skip Telemetry** (session count, average/longest session, skip rate)
     - **Catalog Concentration & Artist Sparklines** (Top 10 / Top 50 play share + 12-month trajectories)
4. **Import & Sync (`ImportSync.tsx`, `/import`)**:
   - Multi-ZIP drag-and-drop dropzone with live SSE job progress (`GET /api/v1/jobs/:id/events`) and grouped recent imports history (`GET /api/v1/imports`).
   - Source sync status table (Last.fm, ListenBrainz, Koito) with per-service **Configure** modal (`PUT /api/v1/sync/credentials`) and **Sync Now** triggers (`POST /api/v1/sync/:source`).
5. **Deduplicate (`Deduplicate.tsx`, `/deduplicate`)**:
   - One-click presets (`Strict`, `Balanced`, `Aggressive + Fuzzy`), sliders/inputs for tuning parameters, live preview (`POST /api/v1/dedupe/preview`), apply (`POST /api/v1/dedupe/apply`), **Match Reason Breakdown** bar, **Timestamp Offset (`Δs`) Histogram**, one-click **`Split`** on sample pairs, and durable `dedupe_overrides` management.
6. **Export (`Export.tsx`, `/export`)**:
   - Preset cards (**Aurral Single ZIP**, **Spotify Extended ZIP**, **ListenBrainz / Koito JSONL**, **CSV**, **JSON**) with date-range & source filters, human-readable duration rules (`30s` / `3m`), and live pre-download listen count & size estimate (`GET /api/v1/exports/preview`).
   - **Active & Recent Exports** section displaying live async export job cards (progress bar, `rows/s`, smoothed ETA, cancel) and retained cached artifacts (`Ready` / `Outdated`, instant `Download`, `Regenerate`, `Delete`), backed by `<db_dir>/exports/` and global bottom-right Toast notifications across all tabs.

### Artist & Album Detail Views + Entity Metadata Drawers *(Phase 3b)*
7. **Artwork & Entity Metadata**:
   - **Fixed-density thumbnails**: History rows display `24px × 24px` square cover/portrait thumbnails (`1px` hairline frame); Overview cards display `32px × 32px` thumbnails.
   - **Detail surfaces**: Dedicated Artist & Album pages and the Provenance drawer display locally cached cover art / artist portraits (`/api/v1/media/:hash`), release year, genre/tag chips, artist bio (clamped to 3 lines / ~240 chars with an expand toggle), and external link badges (MusicBrainz, Wikidata/Wikipedia, Last.fm).
   - **Degraded & offline states**: Pending, unmatched, errored, or `--offline` entities render a deterministic geometric/monogram placeholder tile (hairline reticle + hash-derived pattern/initials, fixed dimensions to prevent layout shift) and collapsible metadata panels with explicit status indicators (`FETCH`, `OFFLINE`, `UNMATCHED`, `ERR`).
   - **Manual match correction**: Detail headers expose an override dialog supporting: (a) pasting a MusicBrainz UUID (or MusicBrainz URL, extracting the UUID into `pinned_mbid`), (b) uploading a local JPEG/PNG/WebP artwork file (`<= 2 MiB`, `PUT /api/v1/entities/image`, functional in `--offline` mode), (c) clearing overrides, or (d) forcing a cache refresh.
