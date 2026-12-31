import { useMemo, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { api, downloadFromUrl, exportArtifactDownloadUrl, fmtNum } from "../api/client";
import type { ImportBatchReport } from "../generated/ImportBatchReport";
import { startExport, triggerDirectDownload } from "../state/exportStore";
import { BatchDeleteDialog, type DeleteGroupTarget } from "./BatchDeleteDialog";
import { ImportGroupCard } from "./ImportGroupCard";
import { groupImportBatches, serviceExportSpec } from "./importGrouping";
import { sourceLabel } from "./SourceBadge";

type GroupFilter = "all" | "file" | "service" | "disabled";

export function RecentImportsCards({
  batches,
  downloadableFiles,
}: {
  batches: ImportBatchReport[];
  downloadableFiles: string[];
}) {
  const qc = useQueryClient();
  const [filter, setFilter] = useState<GroupFilter>("all");
  const [dlState, setDlState] = useState<
    Record<string, { busy: boolean; bytes: number; error: string | null }>
  >({});
  const [mutatingKey, setMutatingKey] = useState<string | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<DeleteGroupTarget | null>(null);
  const artifacts = useQuery({ queryKey: ["export-artifacts"], queryFn: api.exportArtifacts });

  async function refreshAfterMutation() {
    await Promise.all([
      qc.invalidateQueries({ queryKey: ["imports"] }),
      qc.invalidateQueries({ queryKey: ["import-files"] }),
      qc.invalidateQueries({ queryKey: ["sync-status"] }),
      qc.invalidateQueries({ queryKey: ["stats"] }),
      qc.invalidateQueries({ queryKey: ["insights"] }),
      qc.invalidateQueries({ queryKey: ["listens"] }),
      qc.invalidateQueries({ queryKey: ["export-artifacts"] }),
    ]);
  }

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
        [key]: { busy: false, bytes: 0, error: err instanceof Error ? err.message : "Download failed" },
      }));
    }
  }

  const groups = useMemo(
    () => groupImportBatches(batches, downloadableFiles),
    [batches, downloadableFiles],
  );

  const visibleGroups = useMemo(
    () =>
      groups.filter((g) => {
        if (filter === "file") return g.kind === "file";
        if (filter === "service") return g.kind === "service";
        if (filter === "disabled") return !g.enabled;
        return true;
      }),
    [groups, filter],
  );

  if (groups.length === 0) {
    return (
      <div className="p-6 text-center text-sm text-muted border border-border-subtle bg-bg">
        No imports yet. Drop an export archive above or connect a service to sync.
      </div>
    );
  }

  const totalRaw = groups.reduce((a, g) => a + g.totalInserted, 0);
  const disabledCount = groups.filter((g) => !g.enabled).length;

  return (
    <div className="flex flex-col gap-3">
      <div className="flex items-center justify-between gap-3 flex-wrap">
        <div className="inline-flex">
          {(
            [
              ["all", `All (${groups.length})`],
              ["file", "Files"],
              ["service", "Services"],
              ...(disabledCount > 0 ? [["disabled", `Disabled (${disabledCount})`]] : []),
            ] as Array<[GroupFilter, string]>
          ).map(([id, label], idx) => (
            <button
              key={id}
              type="button"
              onClick={() => setFilter(id)}
              className={`px-2.5 py-1 text-xs border cursor-pointer ${idx > 0 ? "-ml-px" : ""} ${
                filter === id
                  ? "border-accent bg-accent-soft text-accent z-10 font-medium"
                  : "border-border bg-bg text-muted hover:text-ink"
              }`}
            >
              {label}
            </button>
          ))}
        </div>
        <span className="tabular text-xs text-muted">
          {fmtNum(totalRaw)} total raw events across {groups.length} sources
        </span>
      </div>

      <div className="flex flex-col gap-2.5">
        {visibleGroups.map((g) => {
          const svc = g.kind === "service" ? serviceExportSpec(g.source) : null;
          const freshArt = svc
            ? (artifacts.data ?? []).find(
                (a) => a.fresh && a.format === svc.format && a.filename === svc.filename,
              )
            : undefined;
          return (
            <ImportGroupCard
              key={g.key}
              group={g}
              dl={dlState[g.key]}
              svcSpec={svc}
              hasFreshExport={Boolean(freshArt)}
              mutating={mutatingKey !== null}
              isMutatingThis={mutatingKey === g.key}
              onDownloadFile={() =>
                g.downloadName &&
                void triggerDownload(
                  g.key,
                  `/api/v1/imports/files/${encodeURIComponent(g.downloadName)}`,
                  g.downloadName,
                )
              }
              onExportService={async () => {
                if (!svc) return;
                if (freshArt) {
                  triggerDirectDownload(exportArtifactDownloadUrl(freshArt.id), freshArt.filename);
                  return;
                }
                setDlState((p) => ({ ...p, [g.key]: { busy: true, bytes: 0, error: null } }));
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
              onToggle={async () => {
                setMutatingKey(g.key);
                try {
                  await api.toggleImportBatches({ batch_ids: g.batchIds, enabled: !g.enabled });
                  await refreshAfterMutation();
                } finally {
                  setMutatingKey(null);
                }
              }}
              onRequestDelete={() =>
                setDeleteTarget({
                  title: g.title,
                  kind: g.kind,
                  source: g.source,
                  downloadName: g.downloadName,
                  batchIds: g.batchIds,
                  totalInserted: g.totalInserted,
                })
              }
            />
          );
        })}
      </div>

      <BatchDeleteDialog
        target={deleteTarget}
        busy={mutatingKey !== null}
        onClose={() => setDeleteTarget(null)}
        onConfirm={async ({ resetSync }) => {
          if (!deleteTarget) return;
          setMutatingKey(deleteTarget.title);
          try {
            await api.deleteImportBatches({
              batch_ids: deleteTarget.batchIds,
              reset_sync_source:
                resetSync && deleteTarget.kind === "service" ? deleteTarget.source : null,
              delete_upload_filename: deleteTarget.downloadName,
            });
            setDeleteTarget(null);
            await refreshAfterMutation();
          } finally {
            setMutatingKey(null);
          }
        }}
      />
    </div>
  );
}
