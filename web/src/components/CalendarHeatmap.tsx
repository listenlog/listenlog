import { useMemo, useState } from "react";
import { fmtDurationHours, fmtNum } from "../api/client";
import type { DailyActivity } from "../generated/DailyActivity";

export function CalendarHeatmap({
  days,
  onSelectDay,
}: {
  days: DailyActivity[];
  onSelectDay?: (date: string) => void;
}) {
  const [hovered, setHovered] = useState<DailyActivity | null>(null);

  const { weeks, maxCount } = useMemo(() => {
    if (days.length === 0) return { weeks: [] as Array<Array<DailyActivity | null>>, maxCount: 1 };
    const map = new Map<string, DailyActivity>();
    let max = 1;
    for (const d of days) {
      map.set(d.date, d);
      if (d.count > max) max = d.count;
    }

    const lastDate = new Date(`${days[days.length - 1]!.date}T00:00:00Z`);
    const end = new Date(lastDate);
    const start = new Date(end.getTime() - 364 * 86_400_000);
    // Align start backward to Monday (0 = Mon .. 6 = Sun).
    const startDow = (start.getUTCDay() + 6) % 7;
    start.setUTCDate(start.getUTCDate() - startDow);

    const cols: Array<Array<DailyActivity | null>> = [];
    const cur = new Date(start);
    while (cur <= end) {
      const col: Array<DailyActivity | null> = [];
      for (let i = 0; i < 7; i++) {
        const iso = cur.toISOString().slice(0, 10);
        if (cur <= end) {
          col.push(map.get(iso) ?? { date: iso, count: 0, ms_played: 0 });
        } else {
          col.push(null);
        }
        cur.setUTCDate(cur.getUTCDate() + 1);
      }
      cols.push(col);
    }
    return { weeks: cols, maxCount: max };
  }, [days]);

  if (weeks.length === 0) {
    return <div className="text-sm text-muted py-4">No daily activity in this range.</div>;
  }

  return (
    <div className="flex flex-col gap-2.5">
      <div className="flex items-center justify-between gap-2 min-h-5">
        <h2 className="section-label m-0">365-Day Activity Calendar</h2>
        <span className="tabular text-xs text-muted">
          {hovered
            ? `${hovered.date}: ${fmtNum(hovered.count)} plays (${fmtDurationHours(hovered.ms_played)})`
            : "Click any day to open in History"}
        </span>
      </div>

      <div className="overflow-x-auto pb-1">
        <div className="inline-flex gap-1">
          {weeks.map((col, wIdx) => (
            <div key={wIdx} className="flex flex-col gap-1">
              {col.map((cell, dIdx) => {
                if (!cell) return <div key={dIdx} className="w-3 h-3" />;
                const intensity = cell.count === 0 ? 0 : Math.max(0.22, cell.count / maxCount);
                return (
                  <button
                    key={cell.date}
                    type="button"
                    aria-label={`${cell.date}: ${cell.count} plays`}
                    onMouseEnter={() => setHovered(cell)}
                    onMouseLeave={() => setHovered(null)}
                    onClick={() => cell.count > 0 && onSelectDay?.(cell.date)}
                    className={`w-3 h-3 border border-border-subtle ${
                      cell.count > 0 ? "cursor-pointer" : "cursor-default"
                    }`}
                    style={{
                      backgroundColor:
                        cell.count === 0
                          ? "var(--ll-bg)"
                          : `color-mix(in srgb, var(--ll-ok) ${Math.round(intensity * 100)}%, var(--ll-bg))`,
                    }}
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
