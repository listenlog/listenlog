import type { ApiError } from "../generated/ApiError";
import type { DedupeConfig } from "../generated/DedupeConfig";
import type { DedupeOverrideEntry } from "../generated/DedupeOverrideEntry";
import type { DedupeOverrideRequest } from "../generated/DedupeOverrideRequest";
import type { DedupeReport } from "../generated/DedupeReport";
import type { DedupeRequest } from "../generated/DedupeRequest";
import type { DoctorReport } from "../generated/DoctorReport";
import type { ExportArtifact } from "../generated/ExportArtifact";
import type { ExportFormat } from "../generated/ExportFormat";
import type { ExportJobResponse } from "../generated/ExportJobResponse";
import type { ExportPreview } from "../generated/ExportPreview";
import type { ExportRequest } from "../generated/ExportRequest";
import type { HealthResponse } from "../generated/HealthResponse";
import type { ImportBatchDeleteRequest } from "../generated/ImportBatchDeleteRequest";
import type { ImportBatchReport } from "../generated/ImportBatchReport";
import type { ImportBatchToggleRequest } from "../generated/ImportBatchToggleRequest";
import type { JobAccepted } from "../generated/JobAccepted";
import type { JobStatusResponse } from "../generated/JobStatusResponse";
import type { LastfmAuthFinishRequest } from "../generated/LastfmAuthFinishRequest";
import type { LastfmAuthFinishResponse } from "../generated/LastfmAuthFinishResponse";
import type { LastfmAuthStartRequest } from "../generated/LastfmAuthStartRequest";
import type { LastfmAuthStartResponse } from "../generated/LastfmAuthStartResponse";
import type { LibraryInsights } from "../generated/LibraryInsights";
import type { LibraryStats } from "../generated/LibraryStats";
import type { ListenProvenance } from "../generated/ListenProvenance";
import type { ListensPage } from "../generated/ListensPage";
import type { SourceKind } from "../generated/SourceKind";
import type { SyncCredentialsUpdate } from "../generated/SyncCredentialsUpdate";
import type { SyncStatusEntry } from "../generated/SyncStatusEntry";
import type { SyncTriggerRequest } from "../generated/SyncTriggerRequest";

type AuthListener = () => void;
const authListeners = new Set<AuthListener>();

export function onAuthRequired(fn: AuthListener): () => void {
  authListeners.add(fn);
  return () => authListeners.delete(fn);
}

async function apiFetch<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(path, {
    credentials: "include",
    ...init,
    headers: {
      ...(init?.body && !(init.body instanceof FormData)
        ? { "Content-Type": "application/json" }
        : {}),
      ...(init?.headers ?? {}),
    },
  });
  if (res.status === 401) {
    authListeners.forEach((fn) => fn());
  }
  if (!res.ok) {
    let msg = `HTTP ${res.status}`;
    try {
      const err = (await res.json()) as ApiError;
      if (err?.message) msg = err.message;
    } catch {
      // ignore non-json error body
    }
    throw new Error(msg);
  }
  if (res.status === 204) return undefined as T;
  return (await res.json()) as T;
}

export const api = {
  health: () => apiFetch<HealthResponse>("/api/v1/health"),
  doctor: () => apiFetch<DoctorReport>("/api/v1/doctor"),
  dedupeConfig: () => apiFetch<DedupeConfig>("/api/v1/dedupe/config"),
  stats: (params?: { from?: string; to?: string; top?: number }) => {
    const sp = new URLSearchParams();
    if (params?.from) sp.set("from", params.from);
    if (params?.to) sp.set("to", params.to);
    if (params?.top) sp.set("top", String(params.top));
    const q = sp.toString();
    return apiFetch<LibraryStats>(`/api/v1/stats${q ? `?${q}` : ""}`);
  },
  insights: (params?: { from?: string; to?: string; tzOffsetMins?: number }) => {
    const sp = new URLSearchParams();
    if (params?.from) sp.set("from", params.from);
    if (params?.to) sp.set("to", params.to);
    if (params?.tzOffsetMins !== undefined) sp.set("tz_offset_mins", String(params.tzOffsetMins));
    const q = sp.toString();
    return apiFetch<LibraryInsights>(`/api/v1/insights${q ? `?${q}` : ""}`);
  },
  exportPreview: (opts: {
    format: ExportFormat;
    from?: string;
    to?: string;
    source?: SourceKind | "";
    minMs?: string;
    defaultMs?: string;
    excludeSkipped?: boolean;
  }) => {
    const sp = new URLSearchParams({ format: opts.format });
    if (opts.from) sp.set("from", opts.from);
    if (opts.to) sp.set("to", opts.to);
    if (opts.source) sp.append("source", opts.source);
    if (opts.minMs) sp.set("min_ms", opts.minMs);
    if (opts.defaultMs) sp.set("default_ms", opts.defaultMs);
    if (opts.excludeSkipped) sp.set("exclude_skipped", "true");
    return apiFetch<ExportPreview>(`/api/v1/exports/preview?${sp.toString()}`);
  },
  startExportJob: (body: ExportRequest) =>
    apiFetch<ExportJobResponse>("/api/v1/exports/jobs", {
      method: "POST",
      body: JSON.stringify(body),
    }),
  exportArtifacts: () => apiFetch<ExportArtifact[]>("/api/v1/exports/artifacts"),
  deleteExportArtifact: (id: string) =>
    apiFetch<void>(`/api/v1/exports/artifacts/${encodeURIComponent(id)}`, { method: "DELETE" }),
  listens: (params: {
    cursor?: string;
    limit?: number;
    sort?: "started_at_desc" | "started_at_asc";
    q?: string;
    source?: SourceKind | "";
    from?: string;
    to?: string;
  }) => {
    const sp = new URLSearchParams();
    if (params.cursor) sp.set("cursor", params.cursor);
    if (params.limit) sp.set("limit", String(params.limit));
    if (params.sort) sp.set("sort", params.sort);
    if (params.q) sp.set("q", params.q);
    if (params.source) sp.append("source", params.source);
    if (params.from) sp.set("from", params.from);
    if (params.to) sp.set("to", params.to);
    return apiFetch<ListensPage>(`/api/v1/listens?${sp.toString()}`);
  },
  listenSources: (id: number) => apiFetch<ListenProvenance>(`/api/v1/listens/${id}/sources`),
  imports: () => apiFetch<ImportBatchReport[]>("/api/v1/imports"),
  importFiles: () => apiFetch<string[]>("/api/v1/imports/files"),
  toggleImportBatches: (body: ImportBatchToggleRequest) =>
    apiFetch<DedupeReport>("/api/v1/imports/batches/toggle", {
      method: "PUT",
      body: JSON.stringify(body),
    }),
  deleteImportBatches: (body: ImportBatchDeleteRequest) =>
    apiFetch<DedupeReport>("/api/v1/imports/batches/delete", {
      method: "POST",
      body: JSON.stringify(body),
    }),
  uploadImports: (
    files: File[],
    source: string,
    noDedupe: boolean,
    onProgress?: (loaded: number, total: number) => void,
  ) =>
    new Promise<JobAccepted>((resolve, reject) => {
      const form = new FormData();
      files.forEach((f) => form.append("files[]", f));
      if (source && source !== "auto") form.append("source", source);
      if (noDedupe) form.append("no_dedupe", "true");

      const xhr = new XMLHttpRequest();
      xhr.open("POST", "/api/v1/imports");
      xhr.withCredentials = true;
      xhr.upload.onprogress = (ev) => {
        if (onProgress && ev.lengthComputable) {
          onProgress(ev.loaded, ev.total);
        }
      };
      xhr.onload = () => {
        if (xhr.status === 401) {
          authListeners.forEach((fn) => fn());
        }
        if (xhr.status >= 200 && xhr.status < 300) {
          try {
            resolve(JSON.parse(xhr.responseText) as JobAccepted);
          } catch {
            reject(new Error("Invalid server response"));
          }
          return;
        }
        let msg = `HTTP ${xhr.status}`;
        try {
          const err = JSON.parse(xhr.responseText) as ApiError;
          if (err?.message) msg = err.message;
        } catch {
          // ignore non-json error body
        }
        reject(new Error(msg));
      };
      xhr.onerror = () => reject(new Error("Network error during upload"));
      xhr.send(form);
    }),
  syncStatus: () => apiFetch<SyncStatusEntry[]>("/api/v1/sync/status"),
  saveSyncCredentials: (body: SyncCredentialsUpdate) =>
    apiFetch<void>("/api/v1/sync/credentials", { method: "PUT", body: JSON.stringify(body) }),
  deleteSyncConnection: (id: string) =>
    apiFetch<void>(`/api/v1/sync/connections/${encodeURIComponent(id)}`, { method: "DELETE" }),
  startLastfmAuth: (body: LastfmAuthStartRequest) =>
    apiFetch<LastfmAuthStartResponse>("/api/v1/sync/lastfm/auth/start", {
      method: "POST",
      body: JSON.stringify(body),
    }),
  finishLastfmAuth: (body: LastfmAuthFinishRequest) =>
    apiFetch<LastfmAuthFinishResponse>("/api/v1/sync/lastfm/auth/finish", {
      method: "POST",
      body: JSON.stringify(body),
    }),
  triggerSync: (source: SourceKind, body?: SyncTriggerRequest) =>
    apiFetch<JobAccepted>(`/api/v1/sync/${source}`, {
      method: "POST",
      body: JSON.stringify(body ?? {}),
    }),
  jobs: () => apiFetch<JobStatusResponse[]>("/api/v1/jobs"),
  jobStatus: (jobId: string) => apiFetch<JobStatusResponse>(`/api/v1/jobs/${jobId}`),
  cancelJob: (jobId: string) =>
    apiFetch<JobStatusResponse>(`/api/v1/jobs/${jobId}/cancel`, { method: "POST" }),
  dedupePreview: (body: DedupeRequest) =>
    apiFetch<DedupeReport>("/api/v1/dedupe/preview", { method: "POST", body: JSON.stringify(body) }),
  dedupeApply: (body: DedupeRequest) =>
    apiFetch<DedupeReport>("/api/v1/dedupe/apply", { method: "POST", body: JSON.stringify(body) }),
  dedupeOverrides: () => apiFetch<DedupeOverrideEntry[]>("/api/v1/dedupe/overrides"),
  createOverride: (body: DedupeOverrideRequest) =>
    apiFetch<DedupeOverrideEntry>("/api/v1/dedupe/overrides", {
      method: "POST",
      body: JSON.stringify(body),
    }),
  deleteOverride: (a: number, b: number) =>
    apiFetch<void>(`/api/v1/dedupe/overrides/${a}/${b}`, { method: "DELETE" }),
  createSession: (token: string) =>
    apiFetch<void>("/api/v1/auth/session", { method: "POST", body: JSON.stringify({ token }) }),
};

export function buildExportUrl(opts: {
  format: ExportFormat;
  from?: string;
  to?: string;
  source?: SourceKind | "";
  minMs?: string;
  defaultMs?: string;
  excludeSkipped?: boolean;
}): string {
  const sp = new URLSearchParams({ format: opts.format });
  if (opts.from) sp.set("from", opts.from);
  if (opts.to) sp.set("to", opts.to);
  if (opts.source) sp.append("source", opts.source);
  if (opts.minMs) sp.set("min_ms", opts.minMs);
  if (opts.defaultMs) sp.set("default_ms", opts.defaultMs);
  if (opts.excludeSkipped) sp.set("exclude_skipped", "true");
  return `/api/v1/exports?${sp.toString()}`;
}

export function fmtUtc(ts: number | null | undefined): string {
  if (ts === null || ts === undefined) return "—";
  return new Date(ts * 1000).toISOString().replace("T", " ").slice(0, 19) + "Z";
}

export function fmtTime(ts: number | null | undefined, mode: "local" | "utc"): string {
  if (ts === null || ts === undefined) return "—";
  if (mode === "utc") return fmtUtc(ts);
  const d = new Date(ts * 1000);
  const diffSecs = Math.floor((Date.now() - d.getTime()) / 1000);
  if (diffSecs >= 0 && diffSecs < 60) return "just now";
  if (diffSecs >= 60 && diffSecs < 3600) return `${Math.floor(diffSecs / 60)}m ago`;
  if (diffSecs >= 3600 && diffSecs < 86400) return `${Math.floor(diffSecs / 3600)}h ago`;
  const y = d.getFullYear();
  const mon = d.toLocaleString("en-US", { month: "short" });
  const day = String(d.getDate()).padStart(2, "0");
  const hh = String(d.getHours()).padStart(2, "0");
  const mm = String(d.getMinutes()).padStart(2, "0");
  const sameYear = y === new Date().getFullYear();
  return sameYear ? `${mon} ${day} · ${hh}:${mm}` : `${y}-${String(d.getMonth() + 1).padStart(2, "0")}-${day} ${hh}:${mm}`;
}

export function fmtDurationHours(ms: number): string {
  if (ms <= 0) return "0m";
  const totalMins = Math.round(ms / 60_000);
  if (totalMins < 60) return `${totalMins}m`;
  const hrs = totalMins / 60;
  if (hrs < 100) return `${hrs.toFixed(1)}h`;
  return `${Math.round(hrs).toLocaleString("en-US")}h`;
}

export function fmtMs(ms: number | null): string {
  if (ms === null) return "—";
  const secs = Math.floor(ms / 1000);
  const m = Math.floor(secs / 60);
  const s = secs % 60;
  return `${m}:${String(s).padStart(2, "0")}`;
}

export function fmtNum(n: number): string {
  return n.toLocaleString("en-US");
}

export function exportArtifactDownloadUrl(id: string): string {
  return `/api/v1/exports/artifacts/${encodeURIComponent(id)}/download`;
}

export function fmtEta(secs: number | null): string | null {
  if (secs === null || !Number.isFinite(secs) || secs < 0) return null;
  if (secs < 2) return "< 2s left";
  if (secs < 60) return `~${Math.ceil(secs)}s left`;
  const m = Math.floor(secs / 60);
  const s = Math.ceil(secs % 60);
  return `~${m}m ${s}s left`;
}

export function fmtBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export async function downloadFromUrl(
  url: string,
  fallbackFilename: string,
  onBytes?: (received: number) => void,
): Promise<void> {
  const res = await fetch(url, { credentials: "include" });
  if (res.status === 401) {
    authListeners.forEach((fn) => fn());
  }
  if (!res.ok) {
    let msg = `HTTP ${res.status}`;
    try {
      const err = (await res.json()) as ApiError;
      if (err?.message) msg = err.message;
    } catch {
      // ignore non-json error body
    }
    throw new Error(msg);
  }

  const cd = res.headers.get("content-disposition") ?? "";
  const match = cd.match(/filename="([^"]+)"/i);
  const filename = match?.[1] ?? fallbackFilename;

  let blob: Blob;
  if (res.body && onBytes) {
    const reader = res.body.getReader();
    const chunks: BlobPart[] = [];
    let received = 0;
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      if (value) {
        chunks.push(value);
        received += value.byteLength;
        onBytes(received);
      }
    }
    blob = new Blob(chunks, {
      type: res.headers.get("content-type") ?? "application/octet-stream",
    });
  } else {
    blob = await res.blob();
  }

  const blobUrl = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = blobUrl;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(blobUrl), 5_000);
}
