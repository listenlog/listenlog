import { useMemo, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  api,
  downloadFromUrl,
  exportArtifactDownloadUrl,
  fmtBytes,
  fmtNum,
  fmtUtc,
} from "../api/client";
import type { ExportFormat } from "../generated/ExportFormat";
import type { ImportBatchReport } from "../generated/ImportBatchReport";
import type { SourceKind } from "../generated/SourceKind";
import { startExport, triggerDirectDownload } from "../state/exportStore";
import { SourceBadge, sourceLabel } from "./SourceBadge";

function serviceExportSpec(
  source: SourceKind | null,
): { format: ExportFormat; extLabel: string; filename: string; source: SourceKind } | null {
  if (!source) return null;
  switch (source) {
    case "lastfm":
      return { format: "csv", extLabel: "CSV", filename: "listenlog-lastfm-raw.csv", source };
    case "listenbrainz":
      return {
        format: "listenbrainz",
        extLabel: "JSONL",
        filename: "listenlog-listenbrainz-raw.jsonl",
        source,
      };
    case "koito":
      return { format: "koito", extLabel: "JSONL", filename: "listenlog-koito-raw.jsonl", source };
    case "scrobble_api":
      return {
        format: "listenbrainz",
        extLabel: "JSONL",
        filename: "listenlog-scrobble_api-raw.jsonl",
        source,
      };
    default:
      return null;
  }
}

interface ImportGroup {
  key: string;
  title: string;
  kind: "file" | "service";
  source: SourceKind | null;
  downloadName: string | null;
  totalRead: number;
  totalInserted: number;
  totalSkipped: number;
  totalWarnings: number;
  earliestUtc: number | null;
  latestUtc: number | null;
  hasRunning: boolean;
  hasFailed: boolean;
  batches: ImportBatchReport[];
}

function fmtDateRange(earliest: number | null | undefined, latest: number | null | undefined): string | null {
  if (earliest == null || latest == null) return null;
  const a = fmtUtc(earliest).slice(0, 10);
  const b = fmtUtc(latest).slice(0, 10);
  return a === b ? a : `${a} → ${b}`;
}

function classifyOrigin(
  origin: string,
  source: SourceKind | null,
): { key: string; title: string; kind: "file" | "service"; fileBasename: string | null } {
  if (origin.startsWith("sync:")) {
    const rest = origin.slice("sync:".length);
    const [svc, acct] = rest.split(":", 2);
    const svcName = source ? sourceLabel(source, "detail") : svc;
    return {
      key: `sync:${rest}`,
      title: acct ? `${svcName} — ${acct}` : svcName,
      kind: "service",
      fileBasename: null,
    };
  }
  if (origin === "scrobble_api") {
    return { key: "scrobble_api", title: "Live Scrobbler", kind: "service", fileBasename: null };
  }
  const outer = origin.split("::")[0] ?? origin;
  const basename = outer.split(/[\\/]/).pop() ?? outer;
  return {
    key: `file:${basename}`,
    title: basename,
    kind: "file",
    fileBasename: basename,
  };
}

export function RecentImportsCards({
  batches,
  downloadableFiles,
}: {
  batches: ImportBatchReport[];
  downloadableFiles: string[];
}) {
  const qc = useQueryClient();
  const [expandedAll, setExpandedAll] = useState<Record<string, boolean>>({});
  const [dlState, setDlState] = useState<
    Record<string, { busy: boolean; bytes: number; error: string | null }>
  >({});
  const artifacts = useQuery({
    queryKey: ["export-artifacts"],
    queryFn: api.exportArtifacts,
  });

  async function triggerDownload(key: string, href: string, filename: string) {
    setDlState((prev) => ({ ...prev, [key]: { busy: true, bytes: 0, error: null } }));
    try {
      await downloadFromUrl(href, filename, (bytes) => {
        setDlState((prev) => ({ ...prev, [key]: { busy: true, bytes, error: null } }));
      });
      setDlState((prev) => {
        const next = { ...prev };
        delete next[key];
        return next;
      });
    } catch (err) {
      setDlState((prev) => ({
        ...prev,
        [key]: {
          busy: false,
          bytes: 0,
          error: err instanceof Error ? err.message : "Download failed",
        },
      }));
    }
  }

  const groups = useMemo(() => {
    const downloadableSet = new Set(downloadableFiles);
    const map = new Map<string, ImportGroup>();

    for (const b of batches) {
      if (b.status === "running") continue;
      const info = classifyOrigin(b.origin, b.source);
      let g = map.get(info.key);
      if (!g) {
        g = {
          key: info.key,
          title: info.title,
          kind: info.kind,
          source: b.source,
          downloadName:
            info.fileBasename && downloadableSet.has(info.fileBasename) ? info.fileBasename : null,
          totalRead: 0,
          totalInserted: 0,
          totalSkipped: 0,
          totalWarnings: 0,
          earliestUtc: null,
          latestUtc: null,
          hasRunning: false,
          hasFailed: false,
          batches: [],
        };
        map.set(info.key, g);
      }
      g.totalRead += b.events_read;
      g.totalInserted += b.events_inserted;
      g.totalSkipped += b.events_skipped;
      g.totalWarnings += b.warning_count;
      if (b.earliest_utc != null) {
        g.earliestUtc =
          g.earliestUtc === null ? b.earliest_utc : Math.min(g.earliestUtc, b.earliest_utc);
      }
      if (b.latest_utc != null) {
        g.latestUtc = g.latestUtc === null ? b.latest_utc : Math.max(g.latestUtc, b.latest_utc);
      }
      if (b.status === "running") {
        g.hasRunning = true;
      } else if (b.status !== "completed") {
        g.hasFailed = true;
      }
      g.batches.push(b);
    }

    return Array.from(map.values());
  }, [batches, downloadableFiles]);

  if (groups.length === 0) {
    return <div className="text-sm text-muted">No imports yet.</div>;
  }

  return (
    <div className="flex flex-col gap-2.5">
      {groups.map((g) => {
        const showAll = Boolean(expandedAll[g.key]);
        const visibleBatches = showAll ? g.batches : g.batches.slice(0, 50);

        return (
          <div key={g.key} className="p-3.5 bg-bg border border-border flex flex-col gap-2.5 text-sm">
            <div className="flex items-center justify-between gap-3 flex-wrap">
              <div className="flex items-center gap-2 min-w-0 flex-wrap">
                <span className="font-medium text-ink truncate">{g.title}</span>
                {g.source && <SourceBadge source={g.source} mode="detail" />}
                <span className="tabular text-xs text-muted shrink-0">
                  {g.batches.length} {g.batches.length === 1 ? "batch" : "batches"}
                </span>
                {fmtDateRange(g.earliestUtc, g.latestUtc) && (
                  <span className="tabular text-xs text-muted shrink-0">
                    · {fmtDateRange(g.earliestUtc, g.latestUtc)}
                  </span>
                )}
              </div>

              <div className="flex items-center gap-2.5 shrink-0">
                <span className="tabular text-xs text-muted">
                  +{fmtNum(g.totalInserted)} new · {fmtNum(g.totalRead)} read
                  {g.totalWarnings > 0 ? ` · ${fmtNum(g.totalWarnings)} warnings` : ""}
                </span>
                <span
                  className={`px-2 py-0.5 text-xs border ${
                    g.hasRunning
                      ? "border-accent text-accent"
                      : g.hasFailed
                        ? "border-err text-err"
                        : "border-ok text-ok"
                  }`}
                >
                  {g.hasRunning ? "Syncing" : g.hasFailed ? "Issues" : "Completed"}
                </span>
                {(() => {
                  const dl = dlState[g.key];
                  if (g.downloadName) {
                    const href = `/api/v1/imports/files/${encodeURIComponent(g.downloadName)}`;
                    return (
                      <button
                        type="button"
                        disabled={dl?.busy}
                        onClick={() => void triggerDownload(g.key, href, g.downloadName!)}
                        className="px-2.5 py-1 text-xs border border-border bg-surface-alt hover:border-accent hover:text-accent disabled:opacity-60 text-ink cursor-pointer tabular"
                      >
                        {dl?.busy
                          ? dl.bytes > 0
                            ? `Downloading (${fmtBytes(dl.bytes)})...`
                            : "Preparing..."
                          : "Download"}
                      </button>
                    );
                  }
                  const svc = g.kind === "service" ? serviceExportSpec(g.source) : null;
                  if (!svc) return null;
                  const freshArt = (artifacts.data ?? []).find(
                    (a) => a.fresh && a.format === svc.format && a.filename === svc.filename,
                  );
                  return (
                    <button
                      type="button"
                      disabled={dl?.busy}
                      onClick={async () => {
                        if (freshArt) {
                          triggerDirectDownload(
                            exportArtifactDownloadUrl(freshArt.id),
                            freshArt.filename,
                          );
                          return;
                        }
                        setDlState((p) => ({
                          ...p,
                          [g.key]: { busy: true, bytes: 0, error: null },
                        }));
                        await startExport(
                          {
                            format: svc.format,
                            from: null,
                            to: null,
                            sources: [svc.source],
                            min_ms: null,
                            default_ms: null,
                            exclude_skipped: null,
                            raw_only: true,
                          },
                          `${sourceLabel(svc.source, "detail")} (Raw) · ${svc.extLabel}`,
                          qc,
                          { autoDownload: true, showToast: true },
                        );
                        setDlState((p) => {
                          const next = { ...p };
                          delete next[g.key];
                          return next;
                        });
                      }}
                      className={`px-2.5 py-1 text-xs border cursor-pointer tabular ${
                        freshArt
                          ? "border-ok/60 bg-ok/10 text-ok hover:bg-ok/20"
                          : "border-border bg-surface-alt hover:border-accent hover:text-accent text-ink"
                      }`}
                    >
                      {dl?.busy
                        ? "Queueing..."
                        : freshArt
                          ? `Download ${svc.extLabel}`
                          : `Export ${svc.extLabel}`}
                    </button>
                  );
                })()}
              </div>
            </div>
            {dlState[g.key]?.error && (
              <div className="text-xs text-err">Download error: {dlState[g.key].error}</div>
            )}

            <details className="text-xs text-muted">
              <summary className="cursor-pointer hover:text-ink select-none">
                Show batch details ({g.batches.length})
              </summary>
              <div className="mt-2 overflow-auto border border-border bg-surface">
                <table className="w-full border-collapse text-sm tabular">
                  <thead>
                    <tr className="border-b border-border text-muted text-xs text-left">
                      <th className="py-2 px-2.5">Batch</th>
                      <th className="py-2 px-2.5">Entry / Origin</th>
                      <th className="py-2 px-2.5">Date Range</th>
                      <th className="py-2 px-2.5 text-right">Read</th>
                      <th className="py-2 px-2.5 text-right">Inserted</th>
                      <th className="py-2 px-2.5 text-right">Warnings</th>
                      <th className="py-2 px-2.5">Status</th>
                    </tr>
                  </thead>
                  <tbody>
                    {visibleBatches.map((b) => {
                      const inner = b.origin.includes("::")
                        ? b.origin.split("::").slice(1).join("::")
                        : b.origin;
                      return (
                        <tr key={b.batch_id ?? b.origin} className="border-b border-border">
                          <td className="py-1.5 px-2.5">#{b.batch_id}</td>
                          <td className="py-1.5 px-2.5 text-ink truncate max-w-xs" title={b.origin}>
                            {inner}
                          </td>
                          <td className="py-1.5 px-2.5 text-muted whitespace-nowrap">
                            {fmtDateRange(b.earliest_utc, b.latest_utc) ?? "—"}
                          </td>
                          <td className="py-1.5 px-2.5 text-right">{fmtNum(b.events_read)}</td>
                          <td className="py-1.5 px-2.5 text-right">{fmtNum(b.events_inserted)}</td>
                          <td className="py-1.5 px-2.5 text-right">{fmtNum(b.warning_count)}</td>
                          <td className="py-1.5 px-2.5">
                            <span
                              className={`px-2 py-0.5 text-xs border ${
                                b.status === "completed"
                                  ? "border-ok text-ok"
                                  : b.status === "running"
                                    ? "border-accent text-accent"
                                    : "border-err text-err"
                              }`}
                            >
                              {b.status}
                            </span>
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
                {g.batches.length > 50 && !showAll && (
                  <div className="p-2 text-center border-t border-border">
                    <button
                      type="button"
                      className="text-xs text-accent hover:underline cursor-pointer"
                      onClick={() => setExpandedAll((prev) => ({ ...prev, [g.key]: true }))}
                    >
                      Show all {fmtNum(g.batches.length)} batches
                    </button>
                  </div>
                )}
              </div>
            </details>
          </div>
        );
      })}
    </div>
  );
}
