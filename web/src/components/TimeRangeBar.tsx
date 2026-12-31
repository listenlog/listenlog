export type TimePreset = "all" | "1y" | "90d" | "30d" | `year:${number}`;

export function resolveTimeRange(preset: TimePreset): { from?: string; to?: string } {
  if (preset === "all") return {};
  if (preset.startsWith("year:")) {
    const y = Number(preset.slice(5));
    return { from: `${y}-01-01`, to: `${y}-12-31` };
  }
  const now = new Date();
  const days = preset === "1y" ? 365 : preset === "90d" ? 90 : 30;
  const start = new Date(now.getTime() - days * 86_400_000);
  return { from: start.toISOString().slice(0, 10) };
}

export function TimeRangeBar({
  value,
  onChange,
  years = [],
}: {
  value: TimePreset;
  onChange: (next: TimePreset) => void;
  years?: number[];
}) {
  const presets: Array<{ id: TimePreset; label: string }> = [
    { id: "all", label: "All Time" },
    { id: "1y", label: "1Y" },
    { id: "90d", label: "90D" },
    { id: "30d", label: "30D" },
  ];

  const btnBase =
    "px-2.5 py-1 text-xs tabular border transition-colors cursor-pointer whitespace-nowrap";

  return (
    <div className="flex items-center gap-1.5 flex-wrap" role="group" aria-label="Time range">
      <div className="inline-flex">
        {presets.map((p, idx) => {
          const active = value === p.id;
          return (
            <button
              key={p.id}
              type="button"
              onClick={() => onChange(p.id)}
              className={`${btnBase} ${idx > 0 ? "-ml-px" : ""} ${
                active
                  ? "border-accent bg-accent-soft text-accent z-10 font-medium"
                  : "border-border bg-surface text-muted hover:text-ink"
              }`}
            >
              {p.label}
            </button>
          );
        })}
      </div>

      {years.length > 0 && (
        <div className="inline-flex items-center gap-1 flex-wrap ml-1">
          {years.slice(0, 6).map((y) => {
            const id: TimePreset = `year:${y}`;
            const active = value === id;
            return (
              <button
                key={y}
                type="button"
                onClick={() => onChange(id)}
                className={`${btnBase} ${
                  active
                    ? "border-accent bg-accent-soft text-accent font-medium"
                    : "border-border bg-surface text-muted hover:text-ink"
                }`}
              >
                {y}
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}
