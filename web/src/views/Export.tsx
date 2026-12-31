import { useState } from "react";
import { ExportActivitySection } from "../components/ExportActivitySection";
import { EXPORT_PRESETS, ExportPresetCard } from "../components/ExportPresetCard";
import { sourceLabel } from "../components/SourceBadge";
import type { SourceKind } from "../generated/SourceKind";

const SOURCES: SourceKind[] = [
  "spotify_extended",
  "spotify_standard",
  "yt_music",
  "lastfm",
  "listenbrainz",
  "koito",
  "scrobble_api",
];

export function Export() {
  const [from, setFrom] = useState("");
  const [to, setTo] = useState("");
  const [source, setSource] = useState<SourceKind | "">("");
  const [minSecs, setMinSecs] = useState("");
  const [defaultSecs, setDefaultSecs] = useState("");
  const [excludeSkipped, setExcludeSkipped] = useState(false);

  const minMs = minSecs.trim() !== "" ? String(Math.round(Number(minSecs) * 1000)) : "";
  const defaultMs =
    defaultSecs.trim() !== "" ? String(Math.round(Number(defaultSecs) * 1000)) : "";

  function applyQuickRange(kind: "all" | "year" | "90d") {
    if (kind === "all") {
      setFrom("");
      setTo("");
      return;
    }
    const now = new Date();
    if (kind === "year") {
      setFrom(`${now.getUTCFullYear()}-01-01`);
      setTo("");
    } else {
      setFrom(new Date(now.getTime() - 90 * 86_400_000).toISOString().slice(0, 10));
      setTo("");
    }
  }

  const inputCls =
    "px-2.5 py-1.5 bg-bg border border-border text-ink tabular text-xs focus:outline-none focus:border-accent";

  return (
    <div className="flex flex-col gap-4">
      <ExportActivitySection />

      <section className="p-4 panel flex flex-col gap-3">
        <div className="flex items-center justify-between gap-2 flex-wrap">
          <div>
            <h2 className="section-label m-0">Export Scope &amp; Filters</h2>
            <p className="text-xs text-muted m-0 mt-0.5">
              Slice your canonical deduplicated history before generating an archive.
            </p>
          </div>
          <div className="inline-flex">
            {(
              [
                ["all", "All Time"],
                ["year", "This Year"],
                ["90d", "Last 90D"],
              ] as const
            ).map(([id, label], idx) => (
              <button
                key={id}
                type="button"
                onClick={() => applyQuickRange(id)}
                className={`px-2.5 py-1 text-xs border border-border bg-surface-alt text-muted hover:text-ink hover:border-accent cursor-pointer ${
                  idx > 0 ? "-ml-px" : ""
                }`}
              >
                {label}
              </button>
            ))}
          </div>
        </div>

        <div className="flex flex-wrap gap-3 items-center text-xs">
          <label className="flex items-center gap-1.5 text-muted">
            From
            <input type="date" className={inputCls} value={from} onChange={(e) => setFrom(e.target.value)} />
          </label>
          <label className="flex items-center gap-1.5 text-muted">
            To
            <input type="date" className={inputCls} value={to} onChange={(e) => setTo(e.target.value)} />
          </label>
          <select
            aria-label="Filter by source"
            className={inputCls}
            value={source}
            onChange={(e) => setSource(e.target.value as SourceKind | "")}
          >
            <option value="">All sources</option>
            {SOURCES.map((s) => (
              <option key={s} value={s}>
                {sourceLabel(s, "detail")}
              </option>
            ))}
          </select>
          <label className="flex items-center gap-1.5 text-ink cursor-pointer">
            <input
              type="checkbox"
              checked={excludeSkipped}
              onChange={(e) => setExcludeSkipped(e.target.checked)}
            />
            Exclude skipped
          </label>
        </div>

        <details className="text-xs text-muted">
          <summary className="cursor-pointer hover:text-ink select-none">
            Advanced duration rules (seconds)
          </summary>
          <div className="flex flex-wrap gap-3 items-center mt-2.5">
            <label className="flex items-center gap-1.5">
              Min play length (s)
              <input
                type="number"
                min={0}
                className={`${inputCls} w-24`}
                placeholder="Format default"
                value={minSecs}
                onChange={(e) => setMinSecs(e.target.value)}
              />
            </label>
            <label className="flex items-center gap-1.5">
              Fallback for durationless plays (s)
              <input
                type="number"
                min={0}
                className={`${inputCls} w-24`}
                placeholder="e.g. 180"
                value={defaultSecs}
                onChange={(e) => setDefaultSecs(e.target.value)}
              />
            </label>
          </div>
        </details>
      </section>

      <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
        {EXPORT_PRESETS.map((p) => (
          <ExportPresetCard
            key={p.format}
            preset={p}
            from={from}
            to={to}
            source={source}
            minMs={minMs}
            defaultMs={defaultMs}
            excludeSkipped={excludeSkipped}
          />
        ))}
      </div>
    </div>
  );
}
