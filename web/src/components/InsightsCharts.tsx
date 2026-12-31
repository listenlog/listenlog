import { useMemo, useState } from "react";
import { fmtNum } from "../api/client";
import type { ArtistSparkline } from "../generated/ArtistSparkline";
import type { CircadianCell } from "../generated/CircadianCell";
import type { DiscoveryMonth } from "../generated/DiscoveryMonth";

const DAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const HOURS = Array.from({ length: 24 }, (_, i) => i);
const HEAT_STEPS = ["var(--ll-heat-0)", "var(--ll-heat-1)", "var(--ll-heat-2)", "var(--ll-heat-3)", "var(--ll-heat-4)"] as const;

function heatLevel(count: number, max: number): number {
  if (count <= 0 || max <= 0) return 0;
  const r = count / max;
  return r <= 0.25 ? 1 : r <= 0.5 ? 2 : r <= 0.75 ? 3 : 4;
}

export function CircadianMatrix({ cells }: { cells: CircadianCell[] }) {
  const [hover, setHover] = useState<CircadianCell | null>(null);

  const { grid, maxCount } = useMemo(() => {
    const g: number[][] = Array.from({ length: 7 }, () => Array(24).fill(0));
    let max = 1;
    for (const c of cells) {
      if (c.day_of_week < 7 && c.hour < 24) {
        g[c.day_of_week][c.hour] = c.count;
        if (c.count > max) max = c.count;
      }
    }
    return { grid: g, maxCount: max };
  }, [cells]);

  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-center justify-between gap-2 flex-wrap min-h-5">
        <h2 className="section-label m-0">Circadian Listening Matrix (Local Time)</h2>
        <div className="flex items-center gap-3">
          <span className="tabular text-xs text-muted">
            {hover
              ? `${DAYS[hover.day_of_week]} ${String(hover.hour).padStart(2, "0")}:00 — ${fmtNum(hover.count)} plays`
              : "Hover any cell for exact count"}
          </span>
          <div className="hidden sm:inline-flex items-center gap-1 text-xs text-muted">
            <span>Less</span>
            {HEAT_STEPS.map((bg, i) => (
              <span
                key={i}
                className="w-2.5 h-2.5 border border-border-subtle inline-block"
                style={{ backgroundColor: bg }}
              />
            ))}
            <span>More</span>
          </div>
        </div>
      </div>

      <div className="overflow-x-auto">
        <div className="min-w-[540px] flex flex-col gap-1">
          <div className="grid grid-cols-[40px_repeat(24,1fr)] gap-1 tabular text-xs text-muted">
            <span />
            {HOURS.map((h) => (
              <span key={h} className="text-center">
                {h % 3 === 0 ? String(h).padStart(2, "0") : ""}
              </span>
            ))}
          </div>

          {DAYS.map((day, dow) => (
            <div key={day} className="grid grid-cols-[40px_repeat(24,1fr)] gap-1 items-center">
              <span className="tabular text-xs text-muted">{day}</span>
              {HOURS.map((hour) => {
                const count = grid[dow]?.[hour] ?? 0;
                const level = heatLevel(count, maxCount);
                return (
                  <div
                    key={hour}
                    onMouseEnter={() => setHover({ day_of_week: dow, hour, count })}
                    onMouseLeave={() => setHover(null)}
                    className="h-5 border border-border-subtle transition-transform hover:scale-110"
                    style={{ backgroundColor: HEAT_STEPS[level] }}
                  />
                );
              })}
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}

export function DiscoveryChart({ months }: { months: DiscoveryMonth[] }) {
  const [mode, setMode] = useState<"artists" | "tracks">("artists");
  const [hovered, setHovered] = useState<DiscoveryMonth | null>(null);

  const recent = useMemo(() => months.slice(-24), [months]);
  const maxTotal = useMemo(() => {
    let m = 1;
    for (const d of recent) {
      const tot = mode === "artists" ? d.new_artists + d.repeat_artists : d.new_tracks + d.repeat_tracks;
      if (tot > m) m = tot;
    }
    return m;
  }, [recent, mode]);

  return (
    <div className="flex flex-col gap-2.5">
      <div className="flex items-center justify-between gap-2 flex-wrap">
        <div className="flex items-center gap-3">
          <h2 className="section-label m-0">Discovery vs. Repeat Rate</h2>
          <div className="inline-flex">
            {(["artists", "tracks"] as const).map((m, idx) => (
              <button
                key={m}
                type="button"
                onClick={() => setMode(m)}
                className={`px-2 py-0.5 text-xs border cursor-pointer capitalize ${
                  idx > 0 ? "-ml-px" : ""
                } ${
                  mode === m
                    ? "border-accent bg-accent-soft text-accent z-10"
                    : "border-border bg-bg text-muted hover:text-ink"
                }`}
              >
                {m}
              </button>
            ))}
          </div>
        </div>
        <div className="flex items-center gap-3 text-xs tabular text-muted">
          {hovered ? (
            <span className="text-ink">
              {hovered.month}:{" "}
              <span className="text-ok">
                {fmtNum(mode === "artists" ? hovered.new_artists : hovered.new_tracks)} new
              </span>{" "}
              ·{" "}
              <span>
                {fmtNum(mode === "artists" ? hovered.repeat_artists : hovered.repeat_tracks)} repeat
              </span>
            </span>
          ) : (
            <>
              <span className="inline-flex items-center gap-1.5">
                <span className="w-2.5 h-2.5 bg-ok inline-block" /> First-time
              </span>
              <span className="inline-flex items-center gap-1.5">
                <span className="w-2.5 h-2.5 bg-border inline-block" /> Returning
              </span>
            </>
          )}
        </div>
      </div>

      {recent.length === 0 ? (
        <div className="text-sm text-muted py-4">Not enough data yet.</div>
      ) : (
        <div className="flex flex-col gap-1">
          <div className="h-36 bg-bg border border-border-subtle px-2 pt-3 pb-1 flex items-end gap-1">
            {recent.map((d) => {
              const fresh = mode === "artists" ? d.new_artists : d.new_tracks;
              const rep = mode === "artists" ? d.repeat_artists : d.repeat_tracks;
              const total = fresh + rep;
              const hPct = total === 0 ? 0 : Math.max(3, (total / maxTotal) * 100);
              const newPct = total === 0 ? 0 : (fresh / total) * 100;
              return (
                <div
                  key={d.month}
                  onMouseEnter={() => setHovered(d)}
                  onMouseLeave={() => setHovered(null)}
                  className="flex-1 h-full flex flex-col justify-end"
                >
                  <div className="w-full flex flex-col-reverse" style={{ height: `${hPct}%` }}>
                    <div className="w-full bg-ok" style={{ height: `${newPct}%` }} />
                    <div className="w-full bg-border" style={{ height: `${100 - newPct}%` }} />
                  </div>
                </div>
              );
            })}
          </div>
          <div className="flex justify-between tabular text-xs text-muted px-0.5">
            <span>{recent[0]?.month}</span>
            <span>{recent[recent.length - 1]?.month}</span>
          </div>
        </div>
      )}
    </div>
  );
}

export function ArtistSparklines({
  items,
  months,
  onSelectArtist,
}: {
  items: ArtistSparkline[];
  months: string[];
  onSelectArtist: (artist: string) => void;
}) {
  if (items.length === 0) return <div className="text-sm text-muted">No artist history yet.</div>;

  return (
    <div className="flex flex-col divide-y divide-border-subtle">
      {items.map((item, idx) => {
        const max = Math.max(1, ...item.monthly);
        const w = 140;
        const h = 24;
        const pts = item.monthly
          .map((v, i) => {
            const x = item.monthly.length <= 1 ? w : (i / (item.monthly.length - 1)) * w;
            const y = h - 2 - (v / max) * (h - 4);
            return `${x.toFixed(1)},${y.toFixed(1)}`;
          })
          .join(" ");

        return (
          <button
            key={item.artist}
            type="button"
            onClick={() => onSelectArtist(item.artist)}
            className="py-1.5 px-1.5 flex items-center gap-3 text-left hover:bg-surface-alt cursor-pointer"
          >
            <span className="tabular text-xs text-muted w-5 shrink-0">
              {String(idx + 1).padStart(2, "0")}
            </span>
            <span className="truncate flex-1 text-sm font-medium">{item.artist}</span>
            <svg
              viewBox={`0 0 ${w} ${h}`}
              className="w-36 h-6 shrink-0 text-accent"
              aria-label={`${item.artist} ${months.length}-month trend`}
            >
              <polyline
                fill="none"
                stroke="currentColor"
                strokeWidth="1.75"
                strokeLinejoin="round"
                points={pts}
              />
            </svg>
            <span className="tabular text-xs text-ink w-12 text-right shrink-0">
              {fmtNum(item.total_plays)}
            </span>
          </button>
        );
      })}
    </div>
  );
}
