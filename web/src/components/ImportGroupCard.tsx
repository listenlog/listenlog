import { useState } from "react";
import { fmtBytes, fmtNum, fmtUtc } from "../api/client";
import type { ExportFormat } from "../generated/ExportFormat";
import type { ImportBatchReport } from "../generated/ImportBatchReport";
import type { SourceKind } from "../generated/SourceKind";
import { SourceBadge, sourceColorVar } from "./SourceBadge";

export interface ImportGroup {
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
  enabled: boolean;
  batchIds: number[];
  batches: ImportBatchReport[];
}

export interface ServiceExportSpec {
  format: ExportFormat;
  extLabel: string;
  filename: string;
  source: SourceKind;
}

export function fmtDateRange(
  earliest: number | null | undefined,
  latest: number | null | undefined,
): string | null {
  if (earliest == null || latest == null) return null;
  const a = fmtUtc(earliest).slice(0, 10);
  const b = fmtUtc(latest).slice(0, 10);
  return a === b ? a : `${a} → ${b}`;
}

export function ImportGroupCard({
  group: g,
  dl,
  svcSpec,
  hasFreshExport,
  mutating,
  isMutatingThis,
  onDownloadFile,
  onExportService,
  onToggle,
  onRequestDelete,
}: {
  group: ImportGroup;
  dl?: { busy: boolean; bytes: number; error: string | null };
  svcSpec: ServiceExportSpec | null;
  hasFreshExport: boolean;
  mutating: boolean;
  isMutatingThis: boolean;
  onDownloadFile: () => void;
  onExportService: () => void;
  onToggle: () => void;
  onRequestDelete: () => void;
}) {
  const [showAll, setShowAll] = useState(false);
  const visibleBatches = showAll ? g.batches : g.batches.slice(0, 50);
  const dateSpan = fmtDateRange(g.earliestUtc, g.latestUtc);
  const accentColor = g.source ? sourceColorVar(g.source) : "var(--ll-border)";

  return (
    <div
      className={`bg-bg border border-border flex flex-col text-sm transition-opacity ${
        !g.enabled ? "opacity-80" : ""
      }`}
      style={{ borderLeftWidth: "3px", borderLeftColor: accentColor }}
    >
      <div className="px-3.5 py-3 flex items-center justify-between gap-3 flex-wrap">
        <div className="flex items-center gap-2 min-w-0 flex-wrap">
          <span className="font-medium text-ink truncate">{g.title}</span>
          {g.source && <SourceBadge source={g.source} mode="detail" />}
          <span
            className={`px-2 py-0.5 text-xs border ${
              !g.enabled
                ? "border-warn text-warn bg-warn-soft"
                : g.hasRunning
                  ? "border-accent text-accent bg-accent-soft"
                  : g.hasFailed
                    ? "border-err text-err bg-err-soft"
                    : "border-ok-border text-ok bg-ok-soft"
            }`}
          >
            {!g.enabled ? "Disabled" : g.hasRunning ? "Syncing" : g.hasFailed ? "Issues" : "Active"}
          </span>
        </div>

        <div className="flex items-center gap-1.5 shrink-0 flex-wrap">
          {g.downloadName && (
            <button
              type="button"
              disabled={dl?.busy}
              onClick={onDownloadFile}
              className="px-2.5 py-1 text-xs border border-border bg-surface-alt hover:border-accent hover:text-accent disabled:opacity-60 text-ink cursor-pointer tabular"
            >
              {dl?.busy
                ? dl.bytes > 0
                  ? `Downloading (${fmtBytes(dl.bytes)})...`
                  : "Preparing..."
                : "Download Original"}
            </button>
          )}
          {!g.downloadName && svcSpec && (
            <button
              type="button"
              disabled={dl?.busy}
              onClick={onExportService}
              className={`px-2.5 py-1 text-xs border cursor-pointer tabular ${
                hasFreshExport
                  ? "border-ok-border bg-ok-soft text-ok hover:bg-ok-hover"
                  : "border-border bg-surface-alt hover:border-accent hover:text-accent text-ink"
              }`}
            >
              {dl?.busy
                ? "Queueing..."
                : hasFreshExport
                  ? `Download Raw ${svcSpec.extLabel}`
                  : `Export Raw ${svcSpec.extLabel}`}
            </button>
          )}
          {g.batchIds.length > 0 && (
            <>
              <button
                type="button"
                disabled={mutating}
                onClick={onToggle}
                className={`px-2.5 py-1 text-xs border cursor-pointer disabled:opacity-50 ${
                  g.enabled
                    ? "border-border bg-surface-alt text-muted hover:text-warn hover:border-warn"
                    : "border-ok-border bg-ok-soft text-ok hover:bg-ok-hover"
                }`}
              >
                {isMutatingThis ? "Rebuilding..." : g.enabled ? "Disable" : "Enable"}
              </button>
              <button
                type="button"
                disabled={mutating}
                onClick={onRequestDelete}
                className="px-2 py-1 text-xs border border-border bg-surface-alt text-muted hover:text-err hover:border-err disabled:opacity-50 cursor-pointer"
              >
                Delete
              </button>
            </>
          )}
        </div>
      </div>

      <div className="px-3.5 py-2 border-t border-border-subtle bg-surface-soft flex items-center justify-between gap-3 flex-wrap text-xs tabular text-muted">
        <div className="flex items-center gap-3 flex-wrap">
          <span>
            <strong className="text-ink font-medium">+{fmtNum(g.totalInserted)}</strong> inserted
          </span>
          <span>{fmtNum(g.totalRead)} read</span>
          {g.totalSkipped > 0 && <span>{fmtNum(g.totalSkipped)} skipped</span>}
          {g.totalWarnings > 0 && (
            <span className="text-warn">{fmtNum(g.totalWarnings)} warnings</span>
          )}
          <span>
            {g.batches.length} {g.batches.length === 1 ? "batch" : "batches"}
          </span>
        </div>
        {dateSpan && <span>{dateSpan}</span>}
      </div>

      {dl?.error && (
        <div className="px-3.5 py-1.5 text-xs text-err border-t border-border-subtle">
          Download error: {dl.error}
        </div>
      )}

      <details className="px-3.5 py-2 border-t border-border-subtle text-xs text-muted">
        <summary className="cursor-pointer hover:text-ink select-none">
          Inspect {g.batches.length} {g.batches.length === 1 ? "batch" : "batches"}
        </summary>
        <div className="mt-2 overflow-auto border border-border bg-surface">
          <table className="w-full border-collapse text-xs tabular">
            <thead>
              <tr className="border-b border-border text-muted text-left">
                <th className="py-1.5 px-2">Batch</th>
                <th className="py-1.5 px-2">Entry / Origin</th>
                <th className="py-1.5 px-2">Date Range</th>
                <th className="py-1.5 px-2 text-right">Read</th>
                <th className="py-1.5 px-2 text-right">Inserted</th>
                <th className="py-1.5 px-2 text-right">Warnings</th>
                <th className="py-1.5 px-2">Status</th>
              </tr>
            </thead>
            <tbody>
              {visibleBatches.map((b) => {
                const inner = b.origin.includes("::")
                  ? b.origin.split("::").slice(1).join("::")
                  : b.origin;
                return (
                  <tr key={b.batch_id ?? b.origin} className="border-b border-border-subtle">
                    <td className="py-1.5 px-2">#{b.batch_id}</td>
                    <td className="py-1.5 px-2 text-ink truncate max-w-xs" title={b.origin}>
                      {inner}
                    </td>
                    <td className="py-1.5 px-2 whitespace-nowrap">
                      {fmtDateRange(b.earliest_utc, b.latest_utc) ?? "—"}
                    </td>
                    <td className="py-1.5 px-2 text-right">{fmtNum(b.events_read)}</td>
                    <td className="py-1.5 px-2 text-right">{fmtNum(b.events_inserted)}</td>
                    <td className="py-1.5 px-2 text-right">{fmtNum(b.warning_count)}</td>
                    <td className="py-1.5 px-2">
                      <span
                        className={`px-1.5 py-0.5 border ${
                          !b.enabled
                            ? "border-warn text-warn"
                            : b.status === "completed"
                              ? "border-ok text-ok"
                              : b.status === "running"
                                ? "border-accent text-accent"
                                : "border-err text-err"
                        }`}
                      >
                        {!b.enabled ? "disabled" : b.status}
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
                onClick={() => setShowAll(true)}
              >
                Show all {fmtNum(g.batches.length)} batches
              </button>
            </div>
          )}
        </div>
      </details>
    </div>
  );
}
