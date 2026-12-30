# DESIGN.md — CAD / Flight Instrument UI & CLI Ergonomics

## 1. Aesthetic Direction: CAD & Flight Instrument

ListenLog’s visual language across the **CLI**, **TUI**, and **Web Console** follows a **precision instrument / avionics / CAD** aesthetic:
- **High-density, zero-fluff telemetry**: Data is presented like a flight recorder readout — crisp hairline borders (`1px`), monospace numerals (`tabular-nums`), explicit units (`ms`, `UTC`, `events/s`, `Δs`), and status annunciators (`OK`, `MERGED`, `SKIPPED`, `SYNCING`).
- **Dark-first instrument panel** (with optional high-contrast blueprint light mode):
  - Matte graphite/charcoal chassis (`#0C0E11` / `#12151A`)
  - Crisp hairline grid/reticle dividers (`#232832`)
  - Instrument phosphor accents:
    - Amber (`#F59E0B`) — active sync, warnings, fuzzy dedupe matches
    - Cyan/Teal (`#22D3EE`) — primary selection, cursor, active route
    - Signal Green (`#10B981`) — verified/imported/deduped OK
    - Signal Red (`#EF4444`) — parse errors, failed batches
- **Typography**: Technical geometric sans for labels (`Inter` / `IBM Plex Sans`) paired with strict monospace (`JetBrains Mono` / `IBM Plex Mono`) for timestamps, durations, hashes, and counters.

---

## 2. CLI (`indicatif`) & TUI (`ratatui`) Ergonomics

### CLI (`Phase 1`)
- Every long-running operation (`import`, `sync`, `dedupe`, `export`) renders a clean `indicatif` instrument bar:
  ```text
  [IMPORT] spotify_2024_1.zip  ██████████████░░░░░░  72%  142,810 / 198,340  (68.4k/s)
  [DEDUPE] window=180s         ████████████████████ 100%  merged 41,209 overlaps in 1.14s
  ```
- `--json` mode suppresses all ANSI/progress output and prints a single structured JSON report to `stdout` for scripting.
- Errors always include the source file/ZIP entry, byte/line offset (or API page), and actionable remediation.

### TUI (`Phase 2` — `ratatui`)
- **Cockpit tabs**:
  1. `LOG` — Virtualized scrollable listen table with instant filter (`/`) and provenance side-pane (`Enter`).
  2. `DEDUPE` — Side-by-side comparison of merged/fuzzy pairs with timestamp delta (`Δs`) and source tags.
  3. `SOURCES` — Per-source counts, date coverage timeline bar, and sync cursor status.

---

## 3. Web Console (`Phase 3`)

### Stack
- **Build & Language**: `Vite` + `TypeScript 7.1` (`tsgo`)
- **Data & Routing**: `TanStack Table` + `TanStack Virtual` + `TanStack Query` + `TanStack Router`
- **Primitives**: `Base UI` (`@base-ui/react`) — unstyled accessible primitives themed with CAD/instrument CSS tokens.
- **Types**: Generated directly from `listenlog-core` via `ts-rs` (`web/src/generated/`).

### Core Views
1. **Instrument Deck (Overview)**:
   - KPI strip: Total Raw Events, Canonical Listens, Dedupe Ratio (`%`), Date Span, Active Sources.
   - Multi-source coverage timeline (shows gaps/overlaps between Spotify, YT Music, Last.fm, Koito by month).
2. **Flight Log (Virtualized History Table)**:
   - `TanStack Table` + `TanStack Virtual` handling 250k+ rows via cursor pagination with zero jank.
   - Columns: `UTC TIMESTAMP`, `TRACK`, `ARTIST`, `ALBUM`, `DURATION`, `SOURCES` (compact badges), `Δ`.
   - Clicking a row opens the **Provenance Inspector** drawer showing all linked `raw_events` and external IDs.
3. **Ingest & Sync Bay**:
   - Multi-ZIP drag-and-drop dropzone with live SSE progress telemetry.
   - Source sync status cards (Last.fm, ListenBrainz, Koito) with cursor timestamps and "Sync Now" triggers.
4. **Dedupe Workbench**:
   - Live sliders/inputs for `window_secs` and `fuzzy` toggle with instant dry-run preview before applying.
5. **Export Bay**:
   - Preset cards (**Aurral Single ZIP**, **ListenBrainz / Koito JSONL**, **CSV**, **JSON**) with date-range, source filter, and `min_ms`/`default_ms` controls.
6. **Artist & Album Detail Views + Rich Context Drawers *(Phase 3b)***:
   - **Restrained list density**: Flight Log rows and Overview KPI cards stay instrument-dense, showing only subtle square cover/portrait thumbnails (`24px`–`32px`, `1px` hairline frame).
   - **Rich detail surfaces**: Dedicated Artist & Album pages and the Provenance Inspector drawer display full locally cached cover art / artist portraits, release year, genre/tag chips, concise artist bio, external link badges (MusicBrainz, Wikipedia, Spotify, Last.fm), and similar artists / related releases.
   - **Degraded & offline states**: Loading, unmatched, or `--offline` entities render a deterministic CAD geometric/monogram placeholder tile (hairline reticle + hash-derived pattern/initials, zero layout shift) and collapsible context panels with a subtle `FETCH` / `OFFLINE` annunciator.
   - **Manual match correction**: Detail headers expose an unobtrusive override action (paste MBID/URL, custom image URL, or force refresh) so wrong automated matches can be fixed inline.
