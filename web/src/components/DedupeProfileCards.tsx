export interface DedupeFormState {
  windowSecs: number;
  graceSecs: number;
  sameSourceSecs: number;
  coalesceSecs: number;
  fuzzy: boolean;
  fuzzyThreshold: number;
}

export type DedupePresetId = "strict" | "balanced" | "aggressive";

export const DEDUPE_PROFILES: Array<{
  id: DedupePresetId;
  title: string;
  badge: string;
  summary: string;
  values: DedupeFormState;
}> = [
  {
    id: "strict",
    title: "Strict",
    badge: "Conservative",
    summary:
      "Only merges plays within 60s with identical normalized titles. Best when you want zero risk of accidental merges.",
    values: {
      windowSecs: 60,
      graceSecs: 30,
      sameSourceSecs: 5,
      coalesceSecs: 0,
      fuzzy: false,
      fuzzyThreshold: 0.92,
    },
  },
  {
    id: "balanced",
    title: "Balanced",
    badge: "Recommended",
    summary:
      "Bridges Spotify end-time vs. Last.fm / ListenBrainz start-time offsets (up to 3 min + track length). Ideal for most libraries.",
    values: {
      windowSecs: 180,
      graceSecs: 60,
      sameSourceSecs: 5,
      coalesceSecs: 0,
      fuzzy: false,
      fuzzyThreshold: 0.88,
    },
  },
  {
    id: "aggressive",
    title: "Aggressive + Fuzzy",
    badge: "Max Cleanup",
    summary:
      "Merges near-identical track titles (e.g. remaster/typo variants) and joins paused playback splits up to 5 minutes apart.",
    values: {
      windowSecs: 240,
      graceSecs: 90,
      sameSourceSecs: 5,
      coalesceSecs: 300,
      fuzzy: true,
      fuzzyThreshold: 0.88,
    },
  },
];

function matchesProfile(cur: DedupeFormState, target: DedupeFormState): boolean {
  return (
    cur.windowSecs === target.windowSecs &&
    cur.graceSecs === target.graceSecs &&
    cur.sameSourceSecs === target.sameSourceSecs &&
    cur.coalesceSecs === target.coalesceSecs &&
    cur.fuzzy === target.fuzzy &&
    (!cur.fuzzy || Math.abs(cur.fuzzyThreshold - target.fuzzyThreshold) < 0.005)
  );
}

export function DedupeProfileCards({
  state,
  onChange,
}: {
  state: DedupeFormState;
  onChange: (next: DedupeFormState) => void;
}) {
  const activeId = DEDUPE_PROFILES.find((p) => matchesProfile(state, p.values))?.id ?? null;

  return (
    <div className="flex flex-col gap-4">
      <div className="grid grid-cols-1 lg:grid-cols-3 gap-3">
        {DEDUPE_PROFILES.map((p) => {
          const active = activeId === p.id;
          return (
            <button
              key={p.id}
              type="button"
              onClick={() => onChange(p.values)}
              className={`p-3.5 text-left border transition-colors cursor-pointer flex flex-col gap-1.5 ${
                active
                  ? "border-accent bg-accent-soft"
                  : "border-border bg-bg hover:border-accent-border"
              }`}
            >
              <div className="flex items-center justify-between gap-2">
                <span className="font-semibold text-sm text-ink">{p.title}</span>
                <span
                  className={`text-xs px-2 py-0.5 border ${
                    active
                      ? "border-accent text-accent bg-accent-soft"
                      : "border-border bg-surface-alt text-muted"
                  }`}
                >
                  {p.badge}
                </span>
              </div>
              <p className="text-xs text-muted m-0">{p.summary}</p>
            </button>
          );
        })}
      </div>

      <details className="border border-border bg-bg p-3.5">
        <summary className="cursor-pointer text-xs font-medium text-ink select-none">
          Fine-tune matching rules {activeId === null ? "(Custom settings active)" : "(Optional)"}
        </summary>
        <div className="grid grid-cols-1 md:grid-cols-2 gap-3 mt-3 text-xs">
          <label className="flex flex-col gap-1.5 p-3 bg-surface border border-border-subtle">
            <div className="flex justify-between">
              <span className="font-medium text-ink">Cross-service match window</span>
              <span className="tabular text-accent font-medium">{state.windowSecs}s</span>
            </div>
            <span className="text-muted">
              Max gap between two services for the same song. Spotify logs end time while Last.fm
              logs start time, so 180s covers most tracks.
            </span>
            <input
              type="range"
              min={15}
              max={600}
              step={15}
              value={state.windowSecs}
              onChange={(e) => onChange({ ...state, windowSecs: Number(e.target.value) })}
            />
          </label>

          <label className="flex flex-col gap-1.5 p-3 bg-surface border border-border-subtle">
            <div className="flex justify-between">
              <span className="font-medium text-ink">Track-length grace margin</span>
              <span className="tabular text-accent font-medium">{state.graceSecs}s</span>
            </div>
            <span className="text-muted">
              Extra buffer around a play's known [start, end] interval when matching against a
              timestamp-only scrobble (e.g. Last.fm or YouTube Music).
            </span>
            <input
              type="range"
              min={0}
              max={180}
              step={5}
              value={state.graceSecs}
              onChange={(e) => onChange({ ...state, graceSecs: Number(e.target.value) })}
            />
          </label>

          <label className="flex flex-col gap-1.5 p-3 bg-surface border border-border-subtle">
            <div className="flex justify-between">
              <span className="font-medium text-ink">Same-source double-scrobble guard</span>
              <span className="tabular text-accent font-medium">{state.sameSourceSecs}s</span>
            </div>
            <span className="text-muted">
              Merges accidental duplicate scrobbles from the same service within this many seconds
              while preserving intentional back-to-back replays.
            </span>
            <input
              type="range"
              min={0}
              max={60}
              step={1}
              value={state.sameSourceSecs}
              onChange={(e) => onChange({ ...state, sameSourceSecs: Number(e.target.value) })}
            />
          </label>

          <label className="flex flex-col gap-1.5 p-3 bg-surface border border-border-subtle">
            <div className="flex justify-between">
              <span className="font-medium text-ink">Join paused playback splits</span>
              <span className="tabular text-accent font-medium">
                {state.coalesceSecs === 0 ? "Off" : `${state.coalesceSecs}s`}
              </span>
            </div>
            <span className="text-muted">
              Combines consecutive same-source segments of one song separated by a pause (sums their
              listening durations when no other song played in between).
            </span>
            <input
              type="range"
              min={0}
              max={600}
              step={30}
              value={state.coalesceSecs}
              onChange={(e) => onChange({ ...state, coalesceSecs: Number(e.target.value) })}
            />
          </label>
        </div>

        <div className="flex flex-wrap items-center gap-4 mt-3 pt-3 border-t border-border-subtle text-xs">
          <label className="flex items-center gap-2 text-ink cursor-pointer">
            <input
              type="checkbox"
              checked={state.fuzzy}
              onChange={(e) => onChange({ ...state, fuzzy: e.target.checked })}
            />
            <span>Enable fuzzy track title matching (Jaro-Winkler similarity)</span>
          </label>
          {state.fuzzy && (
            <label className="flex items-center gap-2 text-muted">
              Minimum similarity
              <input
                type="number"
                step="0.01"
                min="0.5"
                max="1"
                className="px-2 py-1 bg-surface border border-border text-ink tabular text-xs w-20"
                value={state.fuzzyThreshold}
                onChange={(e) => onChange({ ...state, fuzzyThreshold: Number(e.target.value) })}
              />
            </label>
          )}
        </div>
      </details>
    </div>
  );
}
