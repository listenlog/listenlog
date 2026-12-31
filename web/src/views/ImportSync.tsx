import { useEffect, useRef, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { api } from "../api/client";
import { ConnectedServicesSection } from "../components/ConnectedServicesSection";
import { ImportFileCards } from "../components/ImportFileCards";
import { RecentImportsCards } from "../components/RecentImportsCards";
import { SkeletonCards } from "../components/Skeleton";
import { SyncConfigDialog, type SyncDialogMode } from "../components/SyncConfigDialog";
import {
  clearFinishedFileCards,
  clearUploadErr,
  dismissFileCard,
  reattachRunningJobs,
  startFileImport,
  useJobStore,
} from "../state/jobStore";

const SUPPORTED_TAGS = [
  "Spotify ZIP",
  "YT Music Takeout",
  "Last.fm CSV/JSON",
  "ListenBrainz",
  "Koito",
  "ListenLog CSV/JSON",
];

export function ImportSync() {
  const qc = useQueryClient();
  const fileRef = useRef<HTMLInputElement>(null);
  const [sourceHint, setSourceHint] = useState("auto");
  const [dragging, setDragging] = useState(false);
  const [dialogMode, setDialogMode] = useState<SyncDialogMode | null>(null);
  const { fileCards, dedupeStatus, uploadErr } = useJobStore();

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
            <div>
              <h2 className="section-label m-0">Import Local Archives</h2>
              <p className="text-xs text-muted m-0 mt-0.5">
                Idempotent ingest — re-importing files never duplicates plays.
              </p>
            </div>
            <select
              aria-label="Format hint"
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
              <option value="listenlog-csv">ListenLog CSV</option>
              <option value="listenlog-json">ListenLog JSON</option>
            </select>
          </div>

          <div
            className={`border border-dashed p-6 text-center cursor-pointer transition-colors flex flex-col items-center gap-2 ${
              dragging
                ? "border-accent bg-accent-soft text-ink"
                : "border-border bg-bg hover:border-accent-border hover:bg-accent-subtle text-muted"
            }`}
            onClick={() => fileRef.current?.click()}
            onDragOver={(e) => {
              e.preventDefault();
              setDragging(true);
            }}
            onDragLeave={() => setDragging(false)}
            onDrop={(e) => {
              e.preventDefault();
              setDragging(false);
              handleFiles(e.dataTransfer.files);
            }}
          >
            <svg
              viewBox="0 0 24 24"
              className="w-6 h-6 text-accent"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.75"
              aria-hidden="true"
            >
              <path d="M12 16V4m0 0-4 4m4-4 4 4" strokeLinecap="square" />
              <path d="M4 17v3h16v-3" strokeLinecap="square" />
            </svg>
            <div className="text-sm text-ink font-medium">
              {dragging ? "Release to start parallel import" : "Drop export files here or browse"}
            </div>
            <div className="flex flex-wrap justify-center gap-1.5 mt-1">
              {SUPPORTED_TAGS.map((tag) => (
                <span
                  key={tag}
                  className="px-2 py-0.5 text-xs border border-border-subtle bg-surface text-muted"
                >
                  {tag}
                </span>
              ))}
            </div>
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
            <div className="p-2.5 bg-bg border border-err text-xs text-err flex items-center justify-between gap-2">
              <span>Error: {uploadErr}</span>
              <button
                type="button"
                aria-label="Dismiss error"
                className="px-1.5 py-0.5 border border-err text-err cursor-pointer"
                onClick={clearUploadErr}
              >
                ×
              </button>
            </div>
          )}
        </section>

        <ConnectedServicesSection
          connections={syncStatus.data ?? []}
          isLoading={syncStatus.isLoading}
          onOpenDialog={setDialogMode}
        />
      </div>

      <section className="p-4 panel flex flex-col gap-3">
        <div>
          <h2 className="section-label m-0">Library Sources &amp; Import Ledger</h2>
          <p className="text-xs text-muted m-0 mt-0.5">
            Download originals, export raw service syncs, reversibly disable batches, or purge data.
          </p>
        </div>
        {batches.isLoading ? (
          <SkeletonCards count={3} />
        ) : (
          <RecentImportsCards
            batches={batches.data ?? []}
            downloadableFiles={importFiles.data ?? []}
          />
        )}
      </section>

      <SyncConfigDialog mode={dialogMode} onClose={() => setDialogMode(null)} />
    </div>
  );
}
