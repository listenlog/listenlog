import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { api, fmtBytes, fmtNum } from "../api/client";
import type { ExportFormat } from "../generated/ExportFormat";
import type { SourceKind } from "../generated/SourceKind";
import { startExport } from "../state/exportStore";
import { sourceLabel } from "./SourceBadge";

export interface ExportPreset {
  format: ExportFormat;
  title: string;
  ext: string;
  badge: string;
  desc: string;
  spec: string;
}

export const EXPORT_PRESETS: ExportPreset[] = [
  {
    format: "aurral",
    title: "Aurral Single ZIP",
    ext: ".zip",
    badge: "Recommended",
    desc: "Single merged Spotify Extended archive ready for Aurral's importer.",
    spec: "30s play floor · 180s fallback for durationless plays · 100k chunks",
  },
  {
    format: "spotify-extended",
    title: "Spotify Extended ZIP",
    ext: ".zip",
    badge: "Full Fidelity",
    desc: "Standard Spotify Extended streaming history archive preserving exact durations.",
    spec: "Streaming_History_Audio_*.json · exact ms_played & spotify_uri",
  },
  {
    format: "listenbrainz",
    title: "ListenBrainz / Koito JSONL",
    ext: ".jsonl",
    badge: "Open Scrobbler",
    desc: "Line-delimited JSON sorted ascending by timestamp with MusicBrainz IDs.",
    spec: "NDJSON · listened_at + track_metadata · re-importable",
  },
  {
    format: "csv",
    title: "Canonical CSV",
    ext: ".csv",
    badge: "DuckDB / Pandas",
    desc: "Flat 10-column UTF-8 table for spreadsheets, SQL, and data notebooks.",
    spec: "RFC 4180 UTF-8 · ISO timestamps + primary_source · re-importable",
  },
  {
    format: "json",
    title: "Canonical JSON",
    ext: ".json",
    badge: "Lossless Backup",
    desc: "Complete JSON array of canonical listens including all external IDs.",
    spec: "Preserves skipped, yt_video_id, spotify_uri & MBIDs · re-importable",
  },
];

export function ExportPresetCard({
  preset,
  from,
  to,
  source,
  minMs,
  defaultMs,
  excludeSkipped,
}: {
  preset: ExportPreset;
  from: string;
  to: string;
  source: SourceKind | "";
  minMs: string;
  defaultMs: string;
  excludeSkipped: boolean;
}) {
  const qc = useQueryClient();
  const [busy, setBusy] = useState(false);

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

  async function handleExport() {
    setBusy(true);
    try {
      await startExport(
        {
          format: preset.format,
          from: from || null,
          to: to || null,
          sources: source ? [source] : null,
          min_ms: minMs ? Number(minMs) : null,
          default_ms: defaultMs ? Number(defaultMs) : null,
          exclude_skipped: excludeSkipped ? true : null,
          raw_only: null,
        },
        source ? `${sourceLabel(source, "overview")} · ${preset.title}` : preset.title,
        qc,
        { autoDownload: true, showToast: false },
      );
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="p-4 panel flex flex-col gap-2.5 justify-between">
      <div className="flex flex-col gap-2">
        <div className="flex justify-between items-start gap-2">
          <div className="flex items-center gap-2 flex-wrap">
            <span className="font-semibold text-sm text-ink">{preset.title}</span>
            <span className="tabular text-xs px-1.5 py-0.5 border border-border bg-surface-alt text-muted">
              {preset.ext}
            </span>
          </div>
          <span className="text-xs px-2 py-0.5 border border-accent-border bg-accent-soft text-accent shrink-0">
            {preset.badge}
          </span>
        </div>
        <p className="text-xs text-muted m-0">{preset.desc}</p>
        <div className="tabular text-xs text-muted bg-bg border border-border-subtle px-2.5 py-1.5">
          {preset.spec}
        </div>
      </div>

      <div className="pt-2.5 border-t border-border-subtle flex items-center justify-between gap-2">
        <span className="tabular text-xs text-muted">
          {preview.data ? (
            <>
              <strong className="text-ink font-medium">{fmtNum(preview.data.listens_count)}</strong>{" "}
              listens · ~{fmtBytes(preview.data.estimated_bytes)}
            </>
          ) : (
            "Estimating..."
          )}
        </span>
        <button
          type="button"
          disabled={busy || preview.data?.listens_count === 0}
          onClick={() => void handleExport()}
          className="px-3.5 py-1.5 text-xs font-medium border border-accent text-accent bg-accent-soft hover:bg-accent-hover disabled:opacity-50 cursor-pointer tabular"
        >
          {busy ? "Starting..." : "Build & Download"}
        </button>
      </div>
    </section>
  );
}
