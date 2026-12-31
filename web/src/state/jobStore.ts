import { useSyncExternalStore } from "react";
import type { QueryClient } from "@tanstack/react-query";
import { api, fmtNum } from "../api/client";
import type { FileImportCardState } from "../components/ImportFileCards";
import { sourceLabel } from "../components/SourceBadge";
import type { ProgressEvent } from "../generated/ProgressEvent";
import type { SourceKind } from "../generated/SourceKind";

export interface JobStoreSnapshot {
  fileCards: FileImportCardState[];
  syncCards: FileImportCardState[];
  dedupeStatus: string | null;
  syncDedupeStatus: string | null;
  uploadErr: string | null;
  syncingSources: SourceKind[];
}

const hmrData = import.meta.hot?.data as { state?: JobStoreSnapshot } | undefined;
let state: JobStoreSnapshot = hmrData?.state ?? {
  fileCards: [],
  syncCards: [],
  dedupeStatus: null,
  syncDedupeStatus: null,
  uploadErr: null,
  syncingSources: [],
};

if (import.meta.hot) {
  import.meta.hot.dispose((data) => {
    data.state = state;
  });
}

const listeners = new Set<() => void>();
const activeStreams = new Set<string>();

function setState(updater: (prev: JobStoreSnapshot) => JobStoreSnapshot) {
  state = updater(state);
  listeners.forEach((fn) => fn());
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

function getSnapshot(): JobStoreSnapshot {
  return state;
}

export function useJobStore(): JobStoreSnapshot {
  return useSyncExternalStore(subscribe, getSnapshot, getSnapshot);
}

export function dismissFileCard(key: string) {
  setState((s) => ({ ...s, fileCards: s.fileCards.filter((c) => (c.id ?? c.name) !== key) }));
}

export function clearFinishedFileCards() {
  setState((s) => ({
    ...s,
    fileCards: s.fileCards.filter((c) => c.phase !== "done" && c.phase !== "error"),
  }));
}

export function dismissSyncCard(key: string) {
  setState((s) => ({ ...s, syncCards: s.syncCards.filter((c) => (c.id ?? c.name) !== key) }));
}

export function clearFinishedSyncCards() {
  setState((s) => ({
    ...s,
    syncCards: s.syncCards.filter((c) => c.phase !== "done" && c.phase !== "error"),
  }));
}

export function clearUploadErr() {
  setState((s) => ({ ...s, uploadErr: null }));
}

export async function cancelRunningJob(jobId: string, cardKey: string) {
  setState((s) => ({
    ...s,
    syncCards: s.syncCards.map((c) =>
      (c.id ?? c.name) === cardKey
        ? {
            ...c,
            summary: "Stopping after current page...",
            details: [...c.details, "Cancellation requested"],
          }
        : c,
    ),
  }));
  try {
    await api.cancelJob(jobId);
  } catch {
    // job may have already finished
  }
}

function refreshImportsNow(qc: QueryClient) {
  void qc.refetchQueries({ queryKey: ["imports"] });
  void qc.refetchQueries({ queryKey: ["import-files"] });
  void qc.refetchQueries({ queryKey: ["sync-status"] });
}

function refreshAllAfterJob(qc: QueryClient) {
  refreshImportsNow(qc);
  void qc.invalidateQueries({ queryKey: ["stats"] });
  void qc.invalidateQueries({ queryKey: ["listens"] });
  void qc.invalidateQueries({ queryKey: ["health"] });
}

function upsertFileCard(name: string, updater: (c: FileImportCardState) => FileImportCardState) {
  setState((s) => {
    const exists = s.fileCards.some((c) => c.name === name);
    if (exists) {
      return {
        ...s,
        fileCards: s.fileCards.map((c) => (c.name === name ? updater(c) : c)),
      };
    }
    const base: FileImportCardState = {
      name,
      phase: "parsing",
      current: 0,
      total: null,
      summary: "Importing...",
      details: [],
    };
    return { ...s, fileCards: [...s.fileCards, updater(base)] };
  });
}

function upsertSyncCard(
  source: SourceKind,
  account: string | null,
  updater: (c: FileImportCardState) => FileImportCardState,
) {
  const id = `sync:${source}`;
  setState((s) => {
    const exists = s.syncCards.some((c) => c.id === id);
    if (exists) {
      return {
        ...s,
        syncCards: s.syncCards.map((c) => (c.id === id ? updater(c) : c)),
      };
    }
    const label = sourceLabel(source, "detail");
    const base: FileImportCardState = {
      id,
      name: account ? `${label} — ${account}` : label,
      subtitle: "remote sync",
      phase: "syncing",
      current: 0,
      total: null,
      summary: `Syncing ${label}...`,
      details: [],
    };
    return { ...s, syncCards: [...s.syncCards, updater(base)] };
  });
}

function parseSyncStage(stage: string): { source: SourceKind; account: string | null } | null {
  if (!stage.startsWith("sync:")) return null;
  const parts = stage.slice("sync:".length).split(":");
  const src = parts[0] as SourceKind;
  if (src !== "lastfm" && src !== "listenbrainz" && src !== "koito") return null;
  return { source: src, account: parts[1] || null };
}

function watchImportJob(jobId: string, qc: QueryClient) {
  if (activeStreams.has(jobId)) return;
  activeStreams.add(jobId);
  let closed = false;
  const es = new EventSource(`/api/v1/jobs/${jobId}/events`, { withCredentials: true });
  const closeStream = () => {
    closed = true;
    activeStreams.delete(jobId);
    es.close();
  };

  const handleEvent = (ev: MessageEvent) => {
    try {
      const parsed = JSON.parse(ev.data) as ProgressEvent;
      if (parsed.kind === "stage_started") {
        if (parsed.stage.startsWith("parse:")) {
          const name = parsed.stage.slice("parse:".length);
          upsertFileCard(name, (c) => ({
            ...c,
            phase: "parsing",
            summary: "Reading listening history...",
            details: [...c.details, "Started parsing file"],
          }));
        } else if (parsed.stage.startsWith("import:")) {
          const name = parsed.stage.slice("import:".length);
          upsertFileCard(name, (c) => ({
            ...c,
            phase: "saving",
            total: parsed.total,
            summary: `Saving ${fmtNum(parsed.total ?? 0)} plays to library...`,
            details: [...c.details, `Parsed ${fmtNum(parsed.total ?? 0)} plays; writing to SQLite`],
          }));
        } else if (parsed.stage === "dedupe") {
          setState((s) => ({ ...s, dedupeStatus: "Matching overlapping plays across sources..." }));
          refreshImportsNow(qc);
        }
      } else if (parsed.kind === "progress" && parsed.stage.startsWith("import:")) {
        const name = parsed.stage.slice("import:".length);
        upsertFileCard(name, (c) => ({
          ...c,
          phase: "saving",
          current: parsed.current,
          total: parsed.total ?? c.total,
          summary: parsed.message ?? `Saving plays (${fmtNum(parsed.current)})...`,
          details: [
            ...c.details,
            `Committed ${fmtNum(parsed.current)}${parsed.message ? ` — ${parsed.message}` : ""}`,
          ],
        }));
      } else if (parsed.kind === "stage_finished") {
        if (parsed.stage.startsWith("import:")) {
          const name = parsed.stage.slice("import:".length);
          upsertFileCard(name, (c) => ({
            ...c,
            phase: "done",
            summary: `Done — ${fmtNum(parsed.processed)} new plays added`,
            details: [...c.details, `Finished: ${fmtNum(parsed.processed)} new plays inserted`],
          }));
          refreshImportsNow(qc);
        } else if (parsed.stage === "dedupe") {
          setState((s) => ({ ...s, dedupeStatus: null }));
        }
      } else if (parsed.kind === "warning") {
        upsertFileCard(parsed.origin, (c) => ({
          ...c,
          phase: "error",
          summary: parsed.message,
          details: [...c.details, `Error: ${parsed.message}`],
        }));
      } else if (parsed.kind === "job_completed") {
        setState((s) => ({ ...s, dedupeStatus: null }));
        closeStream();
        refreshAllAfterJob(qc);
      } else if (parsed.kind === "job_failed") {
        setState((s) => ({ ...s, dedupeStatus: null, uploadErr: parsed.error }));
        closeStream();
        refreshImportsNow(qc);
      }
    } catch {
      // ignore malformed event
    }
  };

  es.addEventListener("progress", handleEvent);
  es.addEventListener("completed", handleEvent);
  es.addEventListener("failed", handleEvent);
  es.onerror = () => {
    if (closed) return;
    void api
      .jobStatus(jobId)
      .then((snap) => {
        if (snap.status === "completed") {
          setState((s) => ({ ...s, dedupeStatus: null }));
          closeStream();
          refreshAllAfterJob(qc);
        } else if (snap.status === "failed") {
          setState((s) => ({
            ...s,
            dedupeStatus: null,
            uploadErr: snap.error ?? "Import failed",
          }));
          closeStream();
          refreshImportsNow(qc);
        }
      })
      .catch(() => {
        // EventSource will automatically retry while server is reachable
      });
  };
}

function watchSyncJob(
  jobId: string,
  initialSource: SourceKind | null,
  initialAccount: string | null,
  qc: QueryClient,
) {
  if (activeStreams.has(jobId)) return;
  activeStreams.add(jobId);
  let trackedSource: SourceKind | null = initialSource;
  let trackedAccount: string | null = initialAccount;
  let closed = false;
  const es = new EventSource(`/api/v1/jobs/${jobId}/events`, { withCredentials: true });
  const finish = () => {
    closed = true;
    activeStreams.delete(jobId);
    setState((s) => ({
      ...s,
      syncingSources: trackedSource
        ? s.syncingSources.filter((src) => src !== trackedSource)
        : s.syncingSources,
      syncDedupeStatus: null,
    }));
    es.close();
  };

  const ensureSource = (stage: string): SourceKind | null => {
    const info = parseSyncStage(stage);
    if (info) {
      trackedSource = info.source;
      if (info.account) trackedAccount = info.account;
      setState((s) => ({
        ...s,
        syncingSources: s.syncingSources.includes(info.source)
          ? s.syncingSources
          : [...s.syncingSources, info.source],
      }));
    }
    return trackedSource;
  };

  const handleEvent = (ev: MessageEvent) => {
    try {
      const parsed = JSON.parse(ev.data) as ProgressEvent;
      if (parsed.kind === "stage_started") {
        if (parsed.stage.startsWith("sync:")) {
          const src = ensureSource(parsed.stage);
          if (src) {
            const label = sourceLabel(src, "detail");
            upsertSyncCard(src, trackedAccount, (c) => ({
              ...c,
              jobId,
              phase: "syncing",
              summary: `Fetching history from ${label}...`,
              details: [...c.details, `Connected to ${label}; requesting first page`],
            }));
          }
        } else if (parsed.stage === "dedupe") {
          setState((s) => ({
            ...s,
            syncDedupeStatus: "Matching overlapping plays across sources...",
          }));
          refreshImportsNow(qc);
        }
      } else if (parsed.kind === "progress" && parsed.stage.startsWith("sync:")) {
        const src = ensureSource(parsed.stage);
        if (src) {
          upsertSyncCard(src, trackedAccount, (c) => ({
            ...c,
            jobId,
            phase: "syncing",
            current: parsed.current,
            total: parsed.total ?? c.total,
            summary: parsed.message ?? `Synced ${fmtNum(parsed.current)} plays...`,
            details: [...c.details, parsed.message ?? `Synced ${fmtNum(parsed.current)} plays`],
          }));
        }
      } else if (parsed.kind === "stage_finished") {
        if (parsed.stage.startsWith("sync:")) {
          const src = ensureSource(parsed.stage);
          if (src) {
            upsertSyncCard(src, trackedAccount, (c) => ({
              ...c,
              current: parsed.processed,
              total: c.total ?? parsed.processed,
              summary: `Fetched ${fmtNum(parsed.processed)} plays; finalizing...`,
              details: [...c.details, `Fetched ${fmtNum(parsed.processed)} plays total`],
            }));
          }
        } else if (parsed.stage === "dedupe") {
          setState((s) => ({ ...s, syncDedupeStatus: null }));
        }
      } else if (parsed.kind === "job_completed") {
        if (trackedSource) {
          upsertSyncCard(trackedSource, trackedAccount, (c) => ({
            ...c,
            phase: "done",
            summary: parsed.summary,
            details: [...c.details, parsed.summary],
          }));
        }
        finish();
        refreshAllAfterJob(qc);
      } else if (parsed.kind === "job_failed") {
        if (trackedSource) {
          upsertSyncCard(trackedSource, trackedAccount, (c) => ({
            ...c,
            phase: "error",
            summary: parsed.error,
            details: [...c.details, `Error: ${parsed.error}`],
          }));
        }
        finish();
        refreshImportsNow(qc);
      }
    } catch {
      // ignore malformed event
    }
  };

  es.addEventListener("progress", handleEvent);
  es.addEventListener("completed", handleEvent);
  es.addEventListener("failed", handleEvent);
  es.onerror = () => {
    if (closed) return;
    void api
      .jobStatus(jobId)
      .then((snap) => {
        if (snap.status === "completed") {
          if (trackedSource) {
            upsertSyncCard(trackedSource, trackedAccount, (c) => ({
              ...c,
              phase: "done",
              summary: "Sync completed",
            }));
          }
          finish();
          refreshAllAfterJob(qc);
        } else if (snap.status === "failed") {
          if (trackedSource) {
            upsertSyncCard(trackedSource, trackedAccount, (c) => ({
              ...c,
              phase: "error",
              summary: snap.error ?? "Sync failed",
            }));
          }
          finish();
          refreshImportsNow(qc);
        }
      })
      .catch(() => {
        // EventSource will automatically retry while server is reachable
      });
  };
}

export async function reattachRunningJobs(qc: QueryClient) {
  try {
    const jobs = await api.jobs();
    for (const job of jobs) {
      if (job.status !== "running" || activeStreams.has(job.job_id)) continue;
      if (job.kind === "sync") {
        const prog = job.progress;
        const stage =
          prog && "stage" in prog && typeof prog.stage === "string" ? prog.stage : "";
        const info = parseSyncStage(stage);
        if (info) {
          setState((s) => ({
            ...s,
            syncingSources: s.syncingSources.includes(info.source)
              ? s.syncingSources
              : [...s.syncingSources, info.source],
          }));
          upsertSyncCard(info.source, info.account, (c) => {
            if (prog?.kind === "progress") {
              return {
                ...c,
                jobId: job.job_id,
                phase: "syncing",
                current: prog.current,
                total: prog.total ?? c.total,
                summary: prog.message ?? `Synced ${fmtNum(prog.current)} plays...`,
              };
            }
            return { ...c, jobId: job.job_id };
          });
        } else if (stage === "dedupe") {
          setState((s) => ({
            ...s,
            syncDedupeStatus: "Matching overlapping plays across sources...",
          }));
        }
        watchSyncJob(job.job_id, info?.source ?? null, info?.account ?? null, qc);
      } else if (job.kind === "import") {
        const prog = job.progress;
        if (prog && "stage" in prog && typeof prog.stage === "string") {
          if (prog.stage.startsWith("parse:")) {
            const name = prog.stage.slice("parse:".length);
            upsertFileCard(name, (c) => ({
              ...c,
              phase: "parsing",
              summary: "Processing listening history...",
            }));
          } else if (prog.stage.startsWith("import:")) {
            const name = prog.stage.slice("import:".length);
            upsertFileCard(name, (c) => {
              if (prog.kind === "progress") {
                return {
                  ...c,
                  phase: "saving",
                  current: prog.current,
                  total: prog.total ?? c.total,
                  summary: prog.message ?? `Saving plays (${fmtNum(prog.current)})...`,
                };
              }
              return {
                ...c,
                phase: "saving",
                total: prog.kind === "stage_started" ? prog.total : c.total,
                summary: "Saving plays to library...",
              };
            });
          } else if (prog.stage === "dedupe") {
            setState((s) => ({
              ...s,
              dedupeStatus: "Matching overlapping plays across sources...",
            }));
          }
        }
        watchImportJob(job.job_id, qc);
      }
    }
  } catch {
    // ignore if unauthenticated or offline
  }
}

export async function startFileImport(files: File[], sourceHint: string, qc: QueryClient) {
  const totalBytes = files.reduce((sum, f) => sum + f.size, 0);
  const droppedNames = new Set(files.map((f) => f.name));
  setState((s) => ({
    ...s,
    uploadErr: null,
    fileCards: files.map((f) => ({
      name: f.name,
      sizeBytes: f.size,
      phase: "uploading",
      current: 0,
      total: totalBytes > 0 ? totalBytes : null,
      summary: "Uploading file...",
      details: ["Uploading to server..."],
    })),
  }));
  try {
    const { job_id } = await api.uploadImports(files, sourceHint, false, (loaded, total) => {
      const pct = total > 0 ? Math.min(100, Math.round((loaded / total) * 100)) : 0;
      setState((s) => ({
        ...s,
        fileCards: s.fileCards.map((c) =>
          droppedNames.has(c.name) && c.phase === "uploading"
            ? {
                ...c,
                current: loaded,
                total,
                summary: pct >= 100 ? "Validating upload..." : `Uploading (${pct}%)...`,
              }
            : c,
        ),
      }));
    });
    setState((s) => ({
      ...s,
      fileCards: s.fileCards.map((c) =>
        droppedNames.has(c.name) && c.phase === "uploading"
          ? {
              ...c,
              phase: "parsing",
              current: 0,
              total: null,
              summary: "Uploaded — processing listening history...",
              details: [...c.details, "Upload complete; queued for processing"],
            }
          : c,
      ),
    }));
    watchImportJob(job_id, qc);
  } catch (err) {
    const msg = err instanceof Error ? err.message : "Upload failed";
    setState((s) => ({
      ...s,
      uploadErr: msg,
      fileCards: s.fileCards.map((c) =>
        droppedNames.has(c.name) && c.phase === "uploading"
          ? { ...c, phase: "error", summary: msg, details: [...c.details, `Error: ${msg}`] }
          : c,
      ),
    }));
  }
}

export async function startRemoteSync(source: SourceKind, acct: string | null, qc: QueryClient) {
  const id = `sync:${source}`;
  const label = sourceLabel(source, "detail");
  const card: FileImportCardState = {
    id,
    name: acct ? `${label} — ${acct}` : label,
    subtitle: "remote sync",
    phase: "queued",
    current: 0,
    total: null,
    summary: "Starting sync...",
    details: [],
  };
  setState((s) => ({
    ...s,
    syncCards: [...s.syncCards.filter((c) => c.id !== id), card],
    syncingSources: s.syncingSources.includes(source)
      ? s.syncingSources
      : [...s.syncingSources, source],
  }));
  try {
    const { job_id } = await api.triggerSync(source, {
      account: acct,
      full: null,
      no_dedupe: null,
    });
    upsertSyncCard(source, acct, (c) => ({ ...c, jobId: job_id }));
    watchSyncJob(job_id, source, acct, qc);
  } catch (err) {
    const msg = err instanceof Error ? err.message : "Sync failed";
    upsertSyncCard(source, acct, (c) => ({
      ...c,
      phase: "error",
      summary: msg,
      details: [...c.details, `Error: ${msg}`],
    }));
    setState((s) => ({
      ...s,
      syncingSources: s.syncingSources.filter((src) => src !== source),
    }));
  }
}
