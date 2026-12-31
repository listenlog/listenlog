import { useEffect, useState } from "react";

export type TimePreset =
  | "all"
  | "1y"
  | "90d"
  | "30d"
  | `year:${number}`
  | `custom:${string}:${string}`;

export function resolveTimeRange(preset: TimePreset): { from?: string; to?: string } {
  if (preset === "all") return {};
  if (preset.startsWith("year:")) {
    const y = Number(preset.slice(5));
    return { from: `${y}-01-01`, to: `${y}-12-31` };
  }
  if (preset.startsWith("custom:")) {
    const rest = preset.slice("custom:".length);
    const sep = rest.indexOf(":");
    const from = sep >= 0 ? rest.slice(0, sep) : rest;
    const to = sep >= 0 ? rest.slice(sep + 1) : "";
    return { from: from || undefined, to: to || undefined };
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
  const isCustom = value.startsWith("custom:");
  const resolved = resolveTimeRange(value);
  const [customFrom, setCustomFrom] = useState(resolved.from ?? "");
  const [customTo, setCustomTo] = useState(resolved.to ?? "");

  useEffect(() => {
    if (isCustom) {
      setCustomFrom(resolved.from ?? "");
      setCustomTo(resolved.to ?? "");
    }
  }, [isCustom, resolved.from, resolved.to]);

  const presets: Array<{ id: TimePreset; label: string }> = [
    { id: "all", label: "All Time" },
    { id: "1y", label: "1Y" },
    { id: "90d", label: "90D" },
    { id: "30d", label: "30D" },
  ];

  const btnBase =
    "px-2.5 py-1 text-xs tabular border transition-colors cursor-pointer whitespace-nowrap";

  function openCustom() {
    const today = new Date().toISOString().slice(0, 10);
    const defaultFrom = resolved.from ?? new Date(Date.now() - 90 * 86_400_000).toISOString().slice(0, 10);
    const defaultTo = resolved.to ?? today;
    setCustomFrom(defaultFrom);
    setCustomTo(defaultTo);
    onChange(`custom:${defaultFrom}:${defaultTo}`);
  }

  function updateCustom(nextFrom: string, nextTo: string) {
    setCustomFrom(nextFrom);
    setCustomTo(nextTo);
    onChange(`custom:${nextFrom}:${nextTo}`);
  }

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
        <button
          type="button"
          onClick={openCustom}
          className={`${btnBase} -ml-px ${
            isCustom
              ? "border-accent bg-accent-soft text-accent z-10 font-medium"
              : "border-border bg-surface text-muted hover:text-ink"
          }`}
        >
          Custom
        </button>
      </div>

      {isCustom && (
        <div className="inline-flex items-center gap-1.5 ml-0.5">
          <input
            type="date"
            aria-label="Start date"
            className="px-2 py-0.5 bg-surface border border-border text-ink tabular text-xs focus:outline-none focus:border-accent"
            value={customFrom}
            onChange={(e) => updateCustom(e.target.value, customTo)}
          />
          <span className="text-xs text-muted">→</span>
          <input
            type="date"
            aria-label="End date"
            className="px-2 py-0.5 bg-surface border border-border text-ink tabular text-xs focus:outline-none focus:border-accent"
            value={customTo}
            onChange={(e) => updateCustom(customFrom, e.target.value)}
          />
        </div>
      )}

      {!isCustom && years.length > 0 && (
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
          {years.length > 6 && (
            <select
              aria-label="Older year"
              className="px-2 py-1 bg-surface border border-border text-muted hover:text-ink tabular text-xs focus:outline-none focus:border-accent cursor-pointer"
              value={value.startsWith("year:") && !years.slice(0, 6).includes(Number(value.slice(5))) ? value : ""}
              onChange={(e) => {
                if (e.target.value) onChange(e.target.value as TimePreset);
              }}
            >
              <option value="">More…</option>
              {years.slice(6).map((y) => (
                <option key={y} value={`year:${y}`}>
                  {y}
                </option>
              ))}
            </select>
          )}
        </div>
      )}
    </div>
  );
}
