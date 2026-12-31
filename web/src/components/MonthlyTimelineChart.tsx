import { useMemo, useState } from "react";
import { fmtNum } from "../api/client";
import type { MonthlySourceBucket } from "../generated/MonthlySourceBucket";
import type { SourceKind } from "../generated/SourceKind";
import { sourceColorVar, sourceLabel } from "./SourceBadge";

interface MonthColumn {
  month: string;
  total: number;
  segments: Array<{ source: SourceKind; count: number }>;
}

function rollSource(s: SourceKind): SourceKind {
  return s === "spotify_standard" ? "spotify_extended" : s;
}

export function MonthlyTimelineChart({
  buckets,
  onSelectMonth,
}: {
  buckets: MonthlySourceBucket[];
  onSelectMonth?: (month: string) => void;
}) {
  const [hovered, setHovered] = useState<string | null>(null);

  const { columns, maxTotal, activeSources } = useMemo(() => {
    const byMonth = new Map<string, Map<SourceKind, number>>();
    const sourceTotals = new Map<SourceKind, number>();

    for (const b of buckets) {
      const src = rollSource(b.source);
      let m = byMonth.get(b.month);
      if (!m) {
        m = new Map();
        byMonth.set(b.month, m);
      }
      m.set(src, (m.get(src) ?? 0) + b.count);
      sourceTotals.set(src, (sourceTotals.get(src) ?? 0) + b.count);
    }

    const orderedSources = Array.from(sourceTotals.entries())
      .sort((a, b) => b[1] - a[1])
      .map(([s]) => s);

    const cols: MonthColumn[] = Array.from(byMonth.entries())
      .sort(([a], [b]) => a.localeCompare(b))
      .map(([month, map]) => {
        const segments = orderedSources
          .map((source) => ({ source, count: map.get(source) ?? 0 }))
          .filter((seg) => seg.count > 0);
        const total = segments.reduce((acc, s) => acc + s.count, 0);
        return { month, total, segments };
      });

    const max = cols.reduce((acc, c) => Math.max(acc, c.total), 1);
    return { columns: cols, maxTotal: max, activeSources: orderedSources };
  }, [buckets]);

  const activeCol = useMemo(
    () => (hovered ? columns.find((c) => c.month === hovered) ?? null : null),
    [columns, hovered],
  );

  if (columns.length === 0) {
    return (
      <div className="text-muted text-sm py-6 text-center">
        No listens yet. Import files or run a sync in Import &amp; Sync.
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-3">
      <div className="flex items-center justify-between gap-3 flex-wrap min-h-6">
        <div className="flex items-center gap-3 flex-wrap text-xs">
          {activeSources.map((src) => (
            <span key={src} className="inline-flex items-center gap-1.5 text-muted">
              <span
                className="w-2.5 h-2.5 inline-block shrink-0"
                style={{ backgroundColor: sourceColorVar(src) }}
              />
              {sourceLabel(src, "overview")}
            </span>
          ))}
        </div>

        <div className="tabular text-xs text-muted">
          {activeCol ? (
            <span className="text-ink">
              {activeCol.month}: <strong>{fmtNum(activeCol.total)}</strong> plays
              {activeCol.segments.length > 1
                ? ` (${activeCol.segments.map((s) => `${sourceLabel(s.source, "overview")} ${fmtNum(s.count)}`).join(" · ")})`
                : ""}
            </span>
          ) : (
            <span>
              {columns[0]?.month} → {columns[columns.length - 1]?.month} ({columns.length} mo) ·
              click a bar to filter history
            </span>
          )}
        </div>
      </div>

      <div className="relative h-44 bg-bg border border-border-subtle px-2 pt-3 pb-1 flex items-end gap-px overflow-x-auto">
        {columns.map((col) => {
          const heightPct = Math.max(2, (col.total / maxTotal) * 100);
          const isHov = hovered === col.month;
          return (
            <button
              key={col.month}
              type="button"
              onMouseEnter={() => setHovered(col.month)}
              onMouseLeave={() => setHovered(null)}
              onClick={() => onSelectMonth?.(col.month)}
              aria-label={`${col.month}: ${col.total} listens`}
              className={`flex-1 min-w-[6px] h-full flex flex-col justify-end cursor-pointer transition-opacity ${
                hovered && !isHov ? "opacity-55" : "opacity-100"
              }`}
            >
              <div
                className="w-full flex flex-col-reverse overflow-hidden"
                style={{ height: `${heightPct}%` }}
              >
                {col.segments.map((seg) => (
                  <div
                    key={seg.source}
                    style={{
                      height: `${(seg.count / col.total) * 100}%`,
                      backgroundColor: sourceColorVar(seg.source),
                    }}
                  />
                ))}
              </div>
            </button>
          );
        })}
      </div>

      <div className="flex justify-between tabular text-xs text-muted px-1">
        <span>{columns[0]?.month}</span>
        {columns.length > 2 && <span>{columns[Math.floor(columns.length / 2)]?.month}</span>}
        <span>{columns[columns.length - 1]?.month}</span>
      </div>
    </div>
  );
}
