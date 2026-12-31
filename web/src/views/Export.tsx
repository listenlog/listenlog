import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api, buildExportUrl, downloadFromUrl, fmtBytes, fmtNum } from "../api/client";
import { sourceLabel } from "../components/SourceBadge";
import type { ExportFormat } from "../generated/ExportFormat";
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

const PRESETS: Array<{ format: ExportFormat; title: string; desc: string }> = [
  {
    format: "aurral",
    title: "Aurral Single ZIP",
    desc: "Merged Spotify Extended ZIP with a 30s play floor (180s fallback for durationless plays).",
  },
  {
    format: "spotify-extended",
    title: "Spotify Extended ZIP",
    desc: "Full Spotify Extended archive preserving exact play durations.",
  },
  {
    format: "listenbrainz",
    title: "ListenBrainz / Koito JSONL",
    desc: "Line-delimited JSON sorted ascending by timestamp with MusicBrainz IDs.",
  },
  { format: "csv", title: "CSV", desc: "Flat UTF-8 table for spreadsheets, DuckDB, and analytics." },
  { format: "json", title: "JSON", desc: "Standard JSON array of canonical listens." },
];

function PresetCard({
  preset,
  from,
  to,
  source,
  minMs,
  defaultMs,
  excludeSkipped,
}: {
  preset: (typeof PRESETS)[number];
  from: string;
  to: string;
  source: SourceKind | "";
  minMs: string;
  defaultMs: string;
  excludeSkipped: boolean;
}) {
  const [dl, setDl] = useState<{ busy: boolean; bytes: number; error: string | null }>({
    busy: false,
    bytes: 0,
    error: null,
  });

  const preview = useQuery({
    queryKey: ["export-preview", preset.format, from, to, source, minMs, defaultMs, excludeSkipped],
    queryFn: () =>
      api.exportPreview({
        format: preset.format,
        from: from || undefined,
        to: to || undefined,
        source,
        minMs: minMs || undefined,
        defaultMs: defaultMs || undefined,
        excludeSkipped,
      }),
  });

  const href = buildExportUrl({
    format: preset.format,
    from: from || undefined,
    to: to || undefined,
    source,
    minMs: minMs || undefined,
    defaultMs: defaultMs || undefined,
    excludeSkipped,
  });

  async function handleDownload() {
    setDl({ busy: true, bytes: 0, error: null });
    try {
      const ext =
        preset.format === "aurral" || preset.format === "spotify-extended"
          ? "zip"
          : preset.format === "csv"
            ? "csv"
            : preset.format === "json"
              ? "json"
              : "jsonl";
      await downloadFromUrl(href, `listenlog-${preset.format}.${ext}`, (bytes) => {
        setDl({ busy: true, bytes, error: null });
      });
      setDl({ busy: false, bytes: 0, error: null });
    } catch (err) {
      setDl({
        busy: false,
        bytes: 0,
        error: err instanceof Error ? err.message : "Export failed",
      });
    }
  }

  return (
    <section className="p-4 panel flex flex-col gap-2.5">
      <div className="flex justify-between items-center gap-2">
        <span className="font-medium text-sm text-ink">{preset.title}</span>
        <span className="tabular text-xs px-2 py-0.5 border border-border bg-surface-alt text-muted">
          {preset.format}
        </span>
      </div>
      <p className="text-xs text-muted m-0">{preset.desc}</p>
      <div className="mt-1 pt-2.5 border-t border-border-subtle flex items-center justify-between gap-2">
        <span className="tabular text-xs text-muted">
          {preview.data
            ? `${fmtNum(preview.data.listens_count)} listens · ~${fmtBytes(preview.data.estimated_bytes)}`
            : "Calculating..."}
        </span>
        <button
          type="button"
          disabled={dl.busy}
          onClick={() => void handleDownload()}
          className="px-3.5 py-1.5 text-xs font-medium border border-accent text-accent bg-accent/10 hover:bg-accent/20 disabled:opacity-60 cursor-pointer tabular"
        >
          {dl.busy
            ? dl.bytes > 0
              ? `Downloading (${fmtBytes(dl.bytes)})...`
              : "Preparing..."
            : "Download"}
        </button>
      </div>
      {dl.error && <span className="text-xs text-err">{dl.error}</span>}
    </section>
  );
}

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

  const inputCls =
    "px-2.5 py-1.5 bg-bg border border-border text-ink tabular text-xs focus:outline-none focus:border-accent";

  return (
    <div className="flex flex-col gap-4">
      <section className="p-4 panel flex flex-col gap-3">
        <div className="flex flex-wrap gap-3 items-center text-xs">
          <label className="flex items-center gap-1.5 text-muted">
            From
            <input
              type="date"
              className={inputCls}
              value={from}
              onChange={(e) => setFrom(e.target.value)}
            />
          </label>
          <label className="flex items-center gap-1.5 text-muted">
            To
            <input
              type="date"
              className={inputCls}
              value={to}
              onChange={(e) => setTo(e.target.value)}
            />
          </label>
          <select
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
        {PRESETS.map((p) => (
          <PresetCard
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
