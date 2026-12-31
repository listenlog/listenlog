import { useEffect, useRef, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { api, fmtTime } from "../api/client";
import { ImportFileCards } from "../components/ImportFileCards";
import { RecentImportsCards } from "../components/RecentImportsCards";
import { SkeletonCards, SkeletonRows } from "../components/Skeleton";
import { SourceBadge } from "../components/SourceBadge";
import { SyncConfigDialog } from "../components/SyncConfigDialog";
import type { SyncStatusEntry } from "../generated/SyncStatusEntry";
import {
  cancelRunningJob,
  clearFinishedFileCards,
  clearFinishedSyncCards,
  clearUploadErr,
  dismissFileCard,
  dismissSyncCard,
  reattachRunningJobs,
  startFileImport,
  startRemoteSync,
  useJobStore,
} from "../state/jobStore";
import { usePrefs } from "../state/prefs";

export function ImportSync() {
  const qc = useQueryClient();
  const { timeMode } = usePrefs();
  const fileRef = useRef<HTMLInputElement>(null);
  const [sourceHint, setSourceHint] = useState("auto");
  const [configTarget, setConfigTarget] = useState<SyncStatusEntry | null>(null);
  const { fileCards, syncCards, dedupeStatus, syncDedupeStatus, uploadErr, syncingSources } =
    useJobStore();

  const batches = useQuery({ queryKey: ["imports"], queryFn: api.imports });
  const importFiles = useQuery({ queryKey: ["import-files"], queryFn: api.importFiles });
  const syncStatus = useQuery({ queryKey: ["sync-status"], queryFn: api.syncStatus });

  useEffect(() => {
    void reattachRunningJobs(qc);
  }, [qc]);

  function handleFiles(fileList: FileList | null) {
    if (!fileList || fileList.length === 0) return;
    void startFileImport(Array.from(fileList), sourceHint, qc);
  }

  return (
    <div className="flex flex-col gap-4">
      <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
        <section className="p-4 panel flex flex-col gap-3">
          <div className="flex justify-between items-center gap-2">
            <h2 className="section-label m-0">Import Files</h2>
            <select
              className="px-2.5 py-1 bg-bg border border-border text-ink text-xs focus:outline-none focus:border-accent"
              value={sourceHint}
              onChange={(e) => setSourceHint(e.target.value)}
            >
              <option value="auto">Auto-detect</option>
              <option value="spotify-extended">Spotify (Extended)</option>
              <option value="spotify-standard">Spotify (Standard)</option>
              <option value="yt-music">YouTube Music</option>
              <option value="lastfm-csv">Last.fm CSV</option>
              <option value="listenbrainz">ListenBrainz</option>
              <option value="koito">Koito</option>
            </select>
          </div>
          <div
            className="border border-dashed border-accent/70 p-6 text-center bg-accent/5 hover:bg-accent/10 cursor-pointer text-sm text-muted transition-colors"
            onClick={() => fileRef.current?.click()}
            onDragOver={(e) => e.preventDefault()}
            onDrop={(e) => {
              e.preventDefault();
              handleFiles(e.dataTransfer.files);
            }}
          >
            Drop <code className="tabular text-ink">.zip</code>,{" "}
            <code className="tabular text-ink">.json</code>,{" "}
            <code className="tabular text-ink">.jsonl</code>, or{" "}
            <code className="tabular text-ink">.csv</code> files here, or click to browse
            <input
              ref={fileRef}
              type="file"
              multiple
              className="hidden"
              onChange={(e) => handleFiles(e.target.files)}
            />
          </div>

          <ImportFileCards
            cards={fileCards}
            dedupeStatus={dedupeStatus}
            onDismiss={dismissFileCard}
            onClearFinished={clearFinishedFileCards}
          />

          {uploadErr && (
            <div className="p-2.5 bg-bg border border-err text-sm text-err flex items-center justify-between gap-2">
              <span>Error: {uploadErr}</span>
              <button
                type="button"
                aria-label="Dismiss error"
                className="px-1.5 py-0.5 text-xs border border-err text-err cursor-pointer"
                onClick={clearUploadErr}
              >
                ×
              </button>
            </div>
          )}
        </section>

        <section className="p-4 panel flex flex-col gap-3">
          <h2 className="section-label m-0">Remote Sync</h2>
          {syncStatus.isLoading ? (
            <SkeletonRows rows={3} cols={4} />
          ) : (
            <table className="w-full border-collapse text-sm tabular">
              <thead>
                <tr className="border-b border-border text-muted text-xs text-left">
                  <th className="py-2 px-2">Service</th>
                  <th className="py-2 px-2">Account</th>
                  <th className="py-2 px-2">Last Synced</th>
                  <th className="py-2 px-2 text-right">Actions</th>
                </tr>
              </thead>
              <tbody>
                {(syncStatus.data ?? []).map((s) => (
                  <tr key={s.source} className="border-b border-border-subtle">
                    <td className="py-2.5 px-2">
                      <SourceBadge source={s.source} mode="detail" />
                    </td>
                    <td className="py-2.5 px-2 text-ink">{s.account ?? "Not set"}</td>
                    <td className="py-2.5 px-2 text-xs text-muted">
                      {fmtTime(s.forward_cursor_ts_utc, timeMode)}
                    </td>
                    <td className="py-2.5 px-2 text-right whitespace-nowrap">
                      <div className="inline-flex items-center gap-1.5">
                        <button
                          type="button"
                          className="px-2.5 py-1 text-xs border border-border bg-surface-alt text-muted hover:text-ink hover:border-accent cursor-pointer"
                          onClick={() => setConfigTarget(s)}
                        >
                          Configure
                        </button>
                        <button
                          type="button"
                          className="px-2.5 py-1 text-xs font-medium border border-accent text-accent bg-accent/10 hover:bg-accent/20 disabled:opacity-40 cursor-pointer"
                          disabled={!s.configured || syncingSources.includes(s.source)}
                          onClick={() => void startRemoteSync(s.source, s.account ?? null, qc)}
                        >
                          {syncingSources.includes(s.source) ? "Syncing..." : "Sync Now"}
                        </button>
                      </div>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}

          <ImportFileCards
            cards={syncCards}
            dedupeStatus={syncDedupeStatus}
            onDismiss={dismissSyncCard}
            onClearFinished={clearFinishedSyncCards}
            onCancel={(jobId, cardKey) => void cancelRunningJob(jobId, cardKey)}
          />
        </section>
      </div>

      <section className="p-4 panel flex flex-col gap-3">
        <h2 className="section-label m-0">Recent Imports</h2>
        {batches.isLoading ? (
          <SkeletonCards count={3} />
        ) : (
          <RecentImportsCards
            batches={batches.data ?? []}
            downloadableFiles={importFiles.data ?? []}
          />
        )}
      </section>

      <SyncConfigDialog target={configTarget} onClose={() => setConfigTarget(null)} />
    </div>
  );
}
