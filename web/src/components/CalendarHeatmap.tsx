import { useEffect, useMemo, useState } from "react";
import { fmtDurationHours, fmtNum } from "../api/client";
import type { DailyActivity } from "../generated/DailyActivity";

const CAL_STEPS = [
  "var(--ll-cal-0)",
  "var(--ll-cal-1)",
  "var(--ll-cal-2)",
  "var(--ll-cal-3)",
  "var(--ll-cal-4)",
] as const;

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const DOW_LABELS = ["Mon", "", "Wed", "", "Fri", "", ""];

function calLevel(count: number, max: number): number {
  if (count <= 0 || max <= 0) return 0;
  const r = count / max;
  return r <= 0.25 ? 1 : r <= 0.5 ? 2 : r <= 0.75 ? 3 : 4;
}

export function CalendarHeatmap({
  days,
  defaultYear,
  onSelectDay,
}: {
  days: DailyActivity[];
  defaultYear?: number | null;
  onSelectDay?: (date: string) => void;
}) {
  const [hovered, setHovered] = useState<DailyActivity | null>(null);

  const years = useMemo(() => {
    const set = new Set<number>();
    for (const d of days) {
      const y = Number(d.date.slice(0, 4));
      if (Number.isFinite(y)) set.add(y);
    }
    return Array.from(set).sort((a, b) => b - a);
  }, [days]);

  const [selectedYear, setSelectedYear] = useState<"365d" | number>(() => defaultYear ?? "365d");

  useEffect(() => {
    if (defaultYear !== undefined && defaultYear !== null) {
      setSelectedYear(defaultYear);
    } else if (selectedYear !== "365d" && !years.includes(selectedYear)) {
      setSelectedYear("365d");
    }
  }, [defaultYear, years]);

  const { weeks, monthAtCol, maxCount, totalInWindow } = useMemo(() => {
    if (days.length === 0) {
      return {
        weeks: [] as Array<Array<DailyActivity | null>>,
        monthAtCol: new Map<number, string>(),
        maxCount: 1,
        totalInWindow: 0,
      };
    }

    const map = new Map<string, DailyActivity>();
    for (const d of days) map.set(d.date, d);

    let start: Date;
    let end: Date;
    if (selectedYear === "365d") {
      end = new Date(`${days[days.length - 1]!.date}T00:00:00Z`);
      start = new Date(end.getTime() - 364 * 86_400_000);
    } else {
      start = new Date(Date.UTC(selectedYear, 0, 1));
      end = new Date(Date.UTC(selectedYear, 11, 31));
    }

    const startBound = new Date(start);
    const startDow = (start.getUTCDay() + 6) % 7;
    start.setUTCDate(start.getUTCDate() - startDow);

    const cols: Array<Array<DailyActivity | null>> = [];
    const rawLabels: Array<{ col: number; label: string }> = [];
    let lastMonth = -1;
    let max = 1;
    let total = 0;

    const cur = new Date(start);
    while (cur <= end) {
      const colIdx = cols.length;
      const col: Array<DailyActivity | null> = [];
      let colMonth: number | null = null;
      for (let i = 0; i < 7; i++) {
        if (cur >= startBound && cur <= end) {
          const iso = cur.toISOString().slice(0, 10);
          const entry = map.get(iso) ?? { date: iso, count: 0, ms_played: 0 };
          if (entry.count > max) max = entry.count;
          total += entry.count;
          if (colMonth === null) colMonth = cur.getUTCMonth();
          col.push(entry);
        } else {
          col.push(null);
        }
        cur.setUTCDate(cur.getUTCDate() + 1);
      }
      if (colMonth !== null && colMonth !== lastMonth) {
        rawLabels.push({ col: colIdx, label: MONTHS[colMonth]! });
        lastMonth = colMonth;
      }
      cols.push(col);
    }

    // Prevent label collisions (e.g., Dec at col 0 next to Jan at col 1).
    const placed = new Map<number, string>();
    for (let i = 0; i < rawLabels.length; i++) {
      const item = rawLabels[i]!;
      const next = rawLabels[i + 1];
      if (next && next.col - item.col < 3) continue;
      placed.set(item.col, item.label);
    }

    return { weeks: cols, monthAtCol: placed, maxCount: max, totalInWindow: total };
  }, [days, selectedYear]);

  if (weeks.length === 0) {
    return <div className="text-sm text-muted py-4">No daily activity in this range.</div>;
  }

  const gridCols = { gridTemplateColumns: `32px repeat(${weeks.length}, minmax(0, 1fr))` };

  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-center justify-between gap-2 flex-wrap min-h-5">
        <div className="flex items-center gap-2.5 flex-wrap">
          <h2 className="section-label m-0">
            {selectedYear === "365d" ? "365-Day Activity Calendar" : `${selectedYear} Activity Calendar`}
          </h2>
          {years.length > 0 && (
            <div className="inline-flex items-center gap-1">
              <button
                type="button"
                onClick={() => setSelectedYear("365d")}
                className={`px-2 py-0.5 text-xs tabular border cursor-pointer ${
                  selectedYear === "365d"
                    ? "border-accent bg-accent-soft text-accent font-medium"
                    : "border-border bg-bg text-muted hover:text-ink"
                }`}
              >
                365d
              </button>
              {years.slice(0, 4).map((y) => (
                <button
                  key={y}
                  type="button"
                  onClick={() => setSelectedYear(y)}
                  className={`px-2 py-0.5 text-xs tabular border cursor-pointer ${
                    selectedYear === y
                      ? "border-accent bg-accent-soft text-accent font-medium"
                      : "border-border bg-bg text-muted hover:text-ink"
                  }`}
                >
                  {y}
                </button>
              ))}
              {years.length > 4 && (
                <select
                  aria-label="Calendar year"
                  className="px-1.5 py-0.5 bg-bg border border-border text-muted hover:text-ink tabular text-xs cursor-pointer"
                  value={
                    typeof selectedYear === "number" && !years.slice(0, 4).includes(selectedYear)
                      ? String(selectedYear)
                      : ""
                  }
                  onChange={(e) => {
                    if (e.target.value) setSelectedYear(Number(e.target.value));
                  }}
                >
                  <option value="">Older…</option>
                  {years.slice(4).map((y) => (
                    <option key={y} value={String(y)}>
                      {y}
                    </option>
                  ))}
                </select>
              )}
            </div>
          )}
        </div>

        <div className="flex items-center gap-3">
          <span className="tabular text-xs text-muted">
            {hovered
              ? `${hovered.date}: ${fmtNum(hovered.count)} plays (${fmtDurationHours(hovered.ms_played)})`
              : `${fmtNum(totalInWindow)} plays · click any day for History`}
          </span>
          <div className="hidden sm:inline-flex items-center gap-1 text-xs text-muted">
            <span>Less</span>
            {CAL_STEPS.map((bg, i) => (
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

      <div className="overflow-x-auto pb-1">
        <div className="min-w-[680px] flex flex-col gap-1">
          <div className="grid gap-1 items-end tabular text-xs text-muted" style={gridCols}>
            <span />
            {weeks.map((_, colIdx) => (
              <span key={colIdx} className="leading-none overflow-visible whitespace-nowrap">
                {monthAtCol.get(colIdx) ?? ""}
              </span>
            ))}
          </div>

          {DOW_LABELS.map((dowLabel, rowIdx) => (
            <div key={rowIdx} className="grid gap-1 items-center" style={gridCols}>
              <span className="tabular text-xs text-muted leading-none">{dowLabel}</span>
              {weeks.map((col, colIdx) => {
                const cell = col[rowIdx];
                if (!cell) return <div key={colIdx} className="w-full aspect-square" />;
                const level = calLevel(cell.count, maxCount);
                return (
                  <button
                    key={cell.date}
                    type="button"
                    aria-label={`${cell.date}: ${cell.count} plays`}
                    onMouseEnter={() => setHovered(cell)}
                    onMouseLeave={() => setHovered(null)}
                    onClick={() => cell.count > 0 && onSelectDay?.(cell.date)}
                    className={`w-full aspect-square border border-border-subtle ${
                      cell.count > 0 ? "cursor-pointer" : "cursor-default"
                    }`}
                    style={{ backgroundColor: CAL_STEPS[level] }}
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
