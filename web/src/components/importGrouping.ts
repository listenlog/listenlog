import type { ImportBatchReport } from "../generated/ImportBatchReport";
import type { SourceKind } from "../generated/SourceKind";
import type { ImportGroup, ServiceExportSpec } from "./ImportGroupCard";
import { sourceLabel } from "./SourceBadge";

export function serviceExportSpec(source: SourceKind | null): ServiceExportSpec | null {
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
  return { key: `file:${basename}`, title: basename, kind: "file", fileBasename: basename };
}

export function groupImportBatches(
  batches: ImportBatchReport[],
  downloadableFiles: string[],
): ImportGroup[] {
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
        enabled: false,
        batchIds: [],
        batches: [],
      };
      map.set(info.key, g);
    }
    if (b.batch_id != null) g.batchIds.push(b.batch_id);
    if (b.enabled) g.enabled = true;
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
    if (b.status !== "completed") g.hasFailed = true;
    g.batches.push(b);
  }
  return Array.from(map.values());
}
