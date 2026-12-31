import { fmtNum } from "../api/client";
import type { DeltaBucket } from "../generated/DeltaBucket";
import type { MatchReason } from "../generated/MatchReason";
import type { ReasonCount } from "../generated/ReasonCount";

function reasonLabel(r: MatchReason): string {
  switch (r) {
    case "interval_window":
      return "Interval Window";
    case "exact_window":
      return "Exact Window";
    case "fuzzy_window":
      return "Fuzzy Match";
    case "manual":
      return "Manual";
    case "primary":
      return "Primary";
  }
}

function reasonColor(r: MatchReason): string {
  switch (r) {
    case "interval_window":
      return "var(--ll-ok)";
    case "exact_window":
      return "var(--ll-accent)";
    case "fuzzy_window":
      return "var(--ll-warn)";
    case "manual":
      return "var(--ll-src-koito)";
    case "primary":
      return "var(--ll-muted)";
  }
}

export function DedupeDiagnostics({
  reasonCounts,
  deltaHistogram,
}: {
  reasonCounts: ReasonCount[];
  deltaHistogram: DeltaBucket[];
}) {
  const totalReasons = reasonCounts.reduce((acc, r) => acc + r.count, 0) || 1;
  const maxBucket = deltaHistogram.reduce((acc, b) => Math.max(acc, b.count), 1);

  return (
    <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
      <div className="p-3.5 bg-bg border border-border flex flex-col gap-2.5">
        <div className="section-label">Match Reason Breakdown</div>
        {reasonCounts.length === 0 ? (
          <div className="text-xs text-muted">No merged duplicates.</div>
        ) : (
          <>
            <div className="h-3 w-full flex overflow-hidden border border-border-subtle">
              {reasonCounts.map((r) => (
                <div
                  key={r.reason}
                  style={{
                    width: `${(r.count / totalReasons) * 100}%`,
                    backgroundColor: reasonColor(r.reason),
                  }}
                />
              ))}
            </div>
            <div className="flex flex-wrap gap-3 text-xs tabular">
              {reasonCounts.map((r) => (
                <span key={r.reason} className="inline-flex items-center gap-1.5 text-muted">
                  <span
                    className="w-2.5 h-2.5 inline-block"
                    style={{ backgroundColor: reasonColor(r.reason) }}
                  />
                  <span className="text-ink">{reasonLabel(r.reason)}</span>
                  <span>
                    {fmtNum(r.count)} ({((r.count / totalReasons) * 100).toFixed(1)}%)
                  </span>
                </span>
              ))}
            </div>
          </>
        )}
      </div>

      <div className="p-3.5 bg-bg border border-border flex flex-col gap-2.5">
        <div className="section-label">Timestamp Offset Distribution (|Δs|)</div>
        {deltaHistogram.every((b) => b.count === 0) ? (
          <div className="text-xs text-muted">No offset pairs to display.</div>
        ) : (
          <div className="grid grid-cols-7 gap-1.5 items-end h-20 pt-2">
            {deltaHistogram.map((b) => {
              const hPct = b.count === 0 ? 4 : Math.max(10, (b.count / maxBucket) * 100);
              return (
                <div key={b.label} className="flex flex-col items-center gap-1 h-full justify-end">
                  <span className="tabular text-xs text-muted">
                    {b.count > 0 ? fmtNum(b.count) : ""}
                  </span>
                  <div
                    className={`w-full ${b.count > 0 ? "bg-accent" : "bg-border-subtle"}`}
                    style={{ height: `${hPct}%` }}
                  />
                  <span className="tabular text-xs text-muted whitespace-nowrap">{b.label}</span>
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}
