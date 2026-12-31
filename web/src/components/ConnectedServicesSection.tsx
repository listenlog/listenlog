import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { api, fmtTime } from "../api/client";
import type { SyncStatusEntry } from "../generated/SyncStatusEntry";
import {
  cancelRunningJob,
  clearFinishedSyncCards,
  dismissSyncCard,
  startRemoteSync,
  syncCardKey,
  useJobStore,
} from "../state/jobStore";
import { usePrefs } from "../state/prefs";
import { ImportFileCards } from "./ImportFileCards";
import { SkeletonRows } from "./Skeleton";
import { SourceBadge, sourceColorVar, sourceLabel } from "./SourceBadge";
import type { SyncDialogMode } from "./SyncConfigDialog";

const QUICK_SERVICES: Array<"lastfm" | "listenbrainz" | "koito"> = [
  "lastfm",
  "listenbrainz",
  "koito",
];

function shortHost(url: string | null | undefined): string | null {
  if (!url) return null;
  return url.replace(/^https?:\/\//i, "").replace(/\/.*$/, "");
}

export function ConnectedServicesSection({
  connections,
  isLoading,
  onOpenDialog,
}: {
  connections: SyncStatusEntry[];
  isLoading: boolean;
  onOpenDialog: (mode: SyncDialogMode) => void;
}) {
  const qc = useQueryClient();
  const { timeMode } = usePrefs();
  const { syncCards, syncDedupeStatus, syncingKeys } = useJobStore();
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [deleteErr, setDeleteErr] = useState<string | null>(null);

  async function handleDelete(id: string) {
    setDeleteErr(null);
    try {
      await api.deleteSyncConnection(id);
      setConfirmDeleteId(null);
      await qc.invalidateQueries({ queryKey: ["sync-status"] });
    } catch (err) {
      setDeleteErr(err instanceof Error ? err.message : "Could not remove connection");
    }
  }

  return (
    <section className="p-4 panel flex flex-col gap-3">
      <div className="flex items-start justify-between gap-2">
        <div>
          <h2 className="section-label m-0">Connected Services</h2>
          <p className="text-xs text-muted m-0 mt-0.5">
            Connect one or multiple accounts per service for resumable API sync.
          </p>
        </div>
        <button
          type="button"
          className="px-2.5 py-1 text-xs font-medium border border-accent text-accent bg-accent-soft hover:bg-accent-hover cursor-pointer shrink-0"
          onClick={() => onOpenDialog({ kind: "add" })}
        >
          + Add Connection
        </button>
      </div>

      {isLoading ? (
        <SkeletonRows rows={3} cols={3} />
      ) : connections.length === 0 ? (
        <div className="border border-dashed border-border bg-bg p-5 text-center flex flex-col items-center gap-3">
          <div className="flex flex-col gap-1">
            <div className="text-sm font-medium text-ink">No services connected yet</div>
            <p className="text-xs text-muted m-0">
              Add a Last.fm, ListenBrainz, or Koito account to pull plays directly via API.
            </p>
          </div>
          <div className="flex flex-wrap justify-center gap-2">
            {QUICK_SERVICES.map((svc) => (
              <button
                key={svc}
                type="button"
                className="px-3 py-1.5 text-xs border border-border bg-surface-alt text-ink hover:border-accent hover:bg-accent-soft cursor-pointer"
                onClick={() => onOpenDialog({ kind: "add", initialSource: svc })}
              >
                + {sourceLabel(svc, "detail")}
              </button>
            ))}
          </div>
        </div>
      ) : (
        <div className="flex flex-col gap-2">
          {connections.map((s) => {
            const key = syncCardKey(s.source, s.account ?? null, s.id);
            const isSyncing = syncingKeys.includes(key);
            const host = shortHost(s.base_url);
            return (
              <div
                key={s.id}
                className="p-3 bg-bg border border-border flex items-center justify-between gap-3 flex-wrap"
                style={{ borderLeftWidth: "3px", borderLeftColor: sourceColorVar(s.source) }}
              >
                <div className="flex flex-col gap-1 min-w-0">
                  <div className="flex items-center gap-2 flex-wrap">
                    <SourceBadge source={s.source} mode="detail" />
                    {s.label && <span className="text-xs font-semibold text-ink">{s.label}</span>}
                    <span className="inline-flex items-center gap-1.5 text-xs text-muted">
                      <span
                        className={`w-1.5 h-1.5 rounded-full ${
                          s.configured ? "bg-ok" : "bg-warn"
                        }`}
                      />
                      {s.account ?? "Missing username"}
                      {host ? ` @ ${host}` : ""}
                    </span>
                  </div>
                  <div className="tabular text-xs text-muted">
                    {s.forward_cursor_ts_utc
                      ? `Last synced ${fmtTime(s.forward_cursor_ts_utc, timeMode)}${
                          s.backfill_complete ? " · Full history" : " · Partial backfill"
                        }`
                      : "Never synced"}
                  </div>
                </div>

                <div className="flex items-center gap-1.5 shrink-0">
                  {confirmDeleteId === s.id ? (
                    <>
                      <button
                        type="button"
                        className="px-2 py-1 text-xs font-medium border border-err text-err bg-err-soft hover:bg-err-hover cursor-pointer"
                        onClick={() => void handleDelete(s.id)}
                      >
                        Confirm
                      </button>
                      <button
                        type="button"
                        className="px-2 py-1 text-xs border border-border bg-surface-alt text-muted hover:text-ink cursor-pointer"
                        onClick={() => setConfirmDeleteId(null)}
                      >
                        Cancel
                      </button>
                    </>
                  ) : (
                    <>
                      <button
                        type="button"
                        className="px-2.5 py-1 text-xs border border-border bg-surface-alt text-muted hover:text-ink hover:border-accent cursor-pointer"
                        onClick={() => onOpenDialog({ kind: "edit", entry: s })}
                      >
                        Configure
                      </button>
                      <button
                        type="button"
                        className="px-2 py-1 text-xs border border-border bg-surface-alt text-muted hover:text-err hover:border-err cursor-pointer"
                        title="Remove saved credentials (keeps imported plays)"
                        onClick={() => setConfirmDeleteId(s.id)}
                      >
                        Remove
                      </button>
                      <button
                        type="button"
                        className="px-2.5 py-1 text-xs font-medium border border-accent text-accent bg-accent-soft hover:bg-accent-hover disabled:opacity-40 cursor-pointer"
                        disabled={!s.configured || isSyncing}
                        onClick={() => void startRemoteSync(s.id, s.source, s.account ?? null, qc)}
                      >
                        {isSyncing ? "Syncing..." : "Sync Now"}
                      </button>
                    </>
                  )}
                </div>
              </div>
            );
          })}
        </div>
      )}

      {deleteErr && <div className="text-xs text-err">{deleteErr}</div>}

      <ImportFileCards
        cards={syncCards}
        dedupeStatus={syncDedupeStatus}
        onDismiss={dismissSyncCard}
        onClearFinished={clearFinishedSyncCards}
        onCancel={(jobId, cardKey) => void cancelRunningJob(jobId, cardKey)}
      />
    </section>
  );
}
