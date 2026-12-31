import { useSyncExternalStore } from "react";
import type { QueryClient } from "@tanstack/react-query";
import { api, exportArtifactDownloadUrl } from "../api/client";
import type { ExportRequest } from "../generated/ExportRequest";
import type { ProgressEvent } from "../generated/ProgressEvent";

export interface ExportJobCardState {
  jobId: string;
  label: string;
  phase: "running" | "done" | "error";
  current: number;
  total: number | null;
  startedAtMs: number;
  ratePerSec: number | null;
  etaSecs: number | null;
  artifactId: string | null;
  filename: string | null;
  summary: string;
  autoDownload: boolean;
  showToast: boolean;
  toastDismissed: boolean;
}

interface ExportStoreSnapshot {
  cards: ExportJobCardState[];
  error: string | null;
}

let state: ExportStoreSnapshot = { cards: [], error: null };
const listeners = new Set<() => void>();
const attachedJobs = new Set<string>();

function setState(updater: (prev: ExportStoreSnapshot) => ExportStoreSnapshot) {
  state = updater(state);
  listeners.forEach((fn) => fn());
}

function makeCard(
  jobId: string,
  label: string,
  opts?: Partial<ExportJobCardState>,
): ExportJobCardState {
  return {
    jobId,
    label,
    phase: "running",
    current: 0,
    total: null,
    startedAtMs: Date.now(),
    ratePerSec: null,
    etaSecs: null,
    artifactId: null,
    filename: null,
    summary: "Starting export...",
    autoDownload: true,
    showToast: false,
    toastDismissed: false,
    ...opts,
  };
}

export function useExportStore(): ExportStoreSnapshot {
  return useSyncExternalStore(
    (fn) => {
      listeners.add(fn);
      return () => listeners.delete(fn);
    },
    () => state,
    () => state,
  );
}

export function triggerDirectDownload(url: string, filename: string) {
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
}

export const dismissExportCard = (jobId: string) =>
  setState((s) => ({ ...s, cards: s.cards.filter((c) => c.jobId !== jobId) }));

export const dismissExportToast = (jobId: string) =>
  setState((s) => ({
    ...s,
    cards: s.cards.map((c) => (c.jobId === jobId ? { ...c, toastDismissed: true } : c)),
  }));

export const clearExportError = () => setState((s) => ({ ...s, error: null }));

export async function cancelExportJob(jobId: string) {
  setState((s) => ({
    ...s,
    cards: s.cards.map((c) => (c.jobId === jobId ? { ...c, summary: "Cancelling export..." } : c)),
  }));
  try {
    await api.cancelJob(jobId);
  } catch {
    // already finished
  }
}

function attachExportSse(jobId: string, qc: QueryClient) {
  if (attachedJobs.has(jobId)) return;
  attachedJobs.add(jobId);
  const es = new EventSource(`/api/v1/jobs/${jobId}/events`, { withCredentials: true });

  const onEvent = (ev: MessageEvent) => {
    let parsed: ProgressEvent;
    try {
      parsed = JSON.parse(ev.data) as ProgressEvent;
    } catch {
      return;
    }
    if (parsed.kind === "stage_started") {
      setState((s) => ({
        ...s,
        cards: s.cards.map((c) =>
          c.jobId === jobId ? { ...c, total: parsed.total ?? c.total, summary: "Preparing export..." } : c,
        ),
      }));
    } else if (parsed.kind === "progress") {
      const now = Date.now();
      setState((s) => ({
        ...s,
        cards: s.cards.map((c) => {
          if (c.jobId !== jobId) return c;
          const elapsed = Math.max(0.25, (now - c.startedAtMs) / 1000);
          const rate = parsed.current > 0 ? parsed.current / elapsed : null;
          const total = parsed.total ?? c.total;
          const eta = rate && total && total > parsed.current ? (total - parsed.current) / rate : null;
          return {
            ...c,
            label: parsed.message ?? c.label,
            current: parsed.current,
            total,
            ratePerSec: rate,
            etaSecs: eta,
            summary: "Writing export archive...",
          };
        }),
      }));
    } else if (parsed.kind === "job_completed") {
      es.close();
      attachedJobs.delete(jobId);
      const rest = parsed.summary.startsWith("export_ready:")
        ? parsed.summary.slice("export_ready:".length)
        : "";
      const sep = rest.indexOf(":");
      const artifactId = sep > 0 ? rest.slice(0, sep) : null;
      const filename = sep > 0 ? rest.slice(sep + 1) : null;
      let auto = false;
      setState((s) => ({
        ...s,
        cards: s.cards.map((c) => {
          if (c.jobId !== jobId) return c;
          auto = c.autoDownload;
          return { ...c, phase: "done", current: c.total ?? c.current, etaSecs: 0, artifactId, filename, summary: "Ready to download" };
        }),
      }));
      void qc.invalidateQueries({ queryKey: ["export-artifacts"] });
      if (auto && artifactId && filename) {
        triggerDirectDownload(exportArtifactDownloadUrl(artifactId), filename);
      }
      setTimeout(() => dismissExportToast(jobId), 6_000);
    } else if (parsed.kind === "job_failed") {
      es.close();
      attachedJobs.delete(jobId);
      setState((s) => ({
        ...s,
        cards: s.cards.map((c) =>
          c.jobId === jobId ? { ...c, phase: "error", etaSecs: null, summary: parsed.error } : c,
        ),
      }));
    }
  };

  es.addEventListener("progress", onEvent);
  es.addEventListener("completed", onEvent);
  es.addEventListener("failed", onEvent);
  es.onerror = () => {
    es.close();
    attachedJobs.delete(jobId);
  };
}

export async function startExport(
  req: ExportRequest,
  label: string,
  qc: QueryClient,
  opts?: { autoDownload?: boolean; showToast?: boolean },
): Promise<"ready" | "running" | "error"> {
  setState((s) => ({ ...s, error: null }));
  try {
    const res = await api.startExportJob(req);
    if (res.status === "ready" && res.artifact) {
      triggerDirectDownload(exportArtifactDownloadUrl(res.artifact.id), res.artifact.filename);
      void qc.invalidateQueries({ queryKey: ["export-artifacts"] });
      return "ready";
    }
    if (res.job_id) {
      const jobId = res.job_id;
      if (!state.cards.some((c) => c.jobId === jobId)) {
        setState((s) => ({
          ...s,
          cards: [makeCard(jobId, label, { autoDownload: opts?.autoDownload ?? true, showToast: opts?.showToast ?? false }), ...s.cards],
        }));
      } else if (opts?.showToast) {
        setState((s) => ({
          ...s,
          cards: s.cards.map((c) => (c.jobId === jobId ? { ...c, showToast: true, toastDismissed: false } : c)),
        }));
      }
      attachExportSse(jobId, qc);
      return "running";
    }
    return "error";
  } catch (err) {
    setState((s) => ({ ...s, error: err instanceof Error ? err.message : "Failed to start export" }));
    return "error";
  }
}

export async function reattachRunningExports(qc: QueryClient) {
  try {
    for (const j of await api.jobs()) {
      if (j.kind !== "export" || j.status !== "running") continue;
      if (!state.cards.some((c) => c.jobId === j.job_id)) {
        const cur = j.progress?.kind === "progress" ? j.progress.current : 0;
        const tot = j.progress?.kind === "progress" || j.progress?.kind === "stage_started" ? j.progress.total : null;
        const msg = j.progress?.kind === "progress" ? j.progress.message : null;
        setState((s) => ({
          ...s,
          cards: [makeCard(j.job_id, msg ?? "Export", { current: cur, total: tot ?? null, summary: "Writing export archive...", autoDownload: false }), ...s.cards],
        }));
      }
      attachExportSse(j.job_id, qc);
    }
  } catch {
    // ignore unauthenticated or offline errors
  }
}
