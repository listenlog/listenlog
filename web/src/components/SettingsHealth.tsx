import { useQuery } from "@tanstack/react-query";
import { api, fmtBytes, fmtNum } from "../api/client";
import { SkeletonLine } from "./Skeleton";

export function SettingsHealth() {
  const health = useQuery({ queryKey: ["health"], queryFn: api.health });
  const doctor = useQuery({ queryKey: ["doctor"], queryFn: api.doctor });

  return (
    <section className="p-5 panel flex flex-col gap-4">
      <div className="flex items-center justify-between gap-3 flex-wrap">
        <div>
          <h2 className="section-label m-0">Database Health &amp; Diagnostics</h2>
          <p className="text-xs text-muted m-0 mt-1">
            Live SQLite integrity check, WAL footprint, schema version, and scrobbler status.
          </p>
        </div>
        <button
          type="button"
          disabled={doctor.isFetching}
          onClick={() => {
            void doctor.refetch();
            void health.refetch();
          }}
          className="px-3 py-1.5 text-xs font-medium border border-accent text-accent bg-accent-soft hover:bg-accent-hover disabled:opacity-50 cursor-pointer"
        >
          {doctor.isFetching ? "Checking..." : "Run Health Check"}
        </button>
      </div>

      {doctor.isLoading ? (
        <div className="grid grid-cols-2 sm:grid-cols-3 gap-3">
          {Array.from({ length: 6 }).map((_, i) => (
            <div key={i} className="p-3 bg-bg border border-border">
              <SkeletonLine className="h-3.5 w-24" />
              <SkeletonLine className="h-6 w-20 mt-2" />
            </div>
          ))}
        </div>
      ) : doctor.error || !doctor.data ? (
        <div className="p-3 bg-bg border border-err text-xs text-err">
          {doctor.error instanceof Error ? doctor.error.message : "Failed to run doctor check"}
        </div>
      ) : (
        <>
          <div className="grid grid-cols-2 sm:grid-cols-3 gap-3">
            <div className="p-3 bg-bg border border-border">
              <div className="text-xs text-muted">Integrity Check</div>
              <div
                className={`tabular text-lg font-semibold mt-1 ${
                  doctor.data.ok ? "text-ok" : "text-err"
                }`}
              >
                {doctor.data.ok ? "OK" : "Issues Found"}
              </div>
            </div>
            <div className="p-3 bg-bg border border-border">
              <div className="text-xs text-muted">Schema Version</div>
              <div className="tabular text-lg font-semibold mt-1">
                v{doctor.data.schema_version}
              </div>
            </div>
            <div className="p-3 bg-bg border border-border">
              <div className="text-xs text-muted">WAL Journal Size</div>
              <div className="tabular text-lg font-semibold mt-1">
                {fmtBytes(doctor.data.wal_bytes)}
              </div>
            </div>
            <div className="p-3 bg-bg border border-border">
              <div className="text-xs text-muted">Raw / Canonical</div>
              <div className="tabular text-lg font-semibold mt-1">
                {health.data?.raw_count != null && health.data?.listen_count != null
                  ? `${fmtNum(health.data.raw_count)} / ${fmtNum(health.data.listen_count)}`
                  : "—"}
              </div>
            </div>
            <div className="p-3 bg-bg border border-border">
              <div className="text-xs text-muted">Orphaned Raw Events</div>
              <div
                className={`tabular text-lg font-semibold mt-1 ${
                  doctor.data.orphaned_raw_events > 0 ? "text-warn" : "text-ink"
                }`}
              >
                {fmtNum(doctor.data.orphaned_raw_events)}
              </div>
            </div>
            <div className="p-3 bg-bg border border-border">
              <div className="text-xs text-muted">Live Scrobble API</div>
              <div className="tabular text-lg font-semibold mt-1">
                {health.data?.scrobble_api_enabled ? (
                  <span className="text-ok">Enabled</span>
                ) : (
                  <span className="text-muted">Disabled</span>
                )}
              </div>
            </div>
          </div>

          {doctor.data.integrity_messages.length > 0 && (
            <div className="p-3 bg-bg border border-border-subtle text-xs tabular text-muted">
              <div className="font-medium text-ink mb-1">PRAGMA integrity_check output</div>
              {doctor.data.integrity_messages.map((m, i) => (
                <div key={i}>{m}</div>
              ))}
            </div>
          )}
        </>
      )}
    </section>
  );
}
