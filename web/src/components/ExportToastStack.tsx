import { Link, useRouterState } from "@tanstack/react-router";
import { exportArtifactDownloadUrl, fmtEta, fmtNum } from "../api/client";
import {
  dismissExportToast,
  triggerDirectDownload,
  useExportStore,
} from "../state/exportStore";

export function ExportToastStack() {
  const { cards } = useExportStore();
  const pathname = useRouterState({ select: (s) => s.location.pathname });
  const onExportPage = pathname === "/export";

  const visible = cards.filter((c) => {
    if (c.toastDismissed) return false;
    if (c.phase === "running") return !onExportPage || c.showToast;
    return c.showToast && !onExportPage;
  });

  if (visible.length === 0) return null;

  return (
    <div
      className="fixed bottom-4 right-4 z-40 flex flex-col gap-2 w-80 max-w-[calc(100vw-2rem)]"
      aria-live="polite"
    >
      {visible.map((card) => {
        const pct =
          card.phase === "done"
            ? 100
            : card.total && card.total > 0
              ? Math.min(99, Math.round((card.current / card.total) * 100))
              : 30;
        const eta = card.phase === "running" ? fmtEta(card.etaSecs) : null;

        return (
          <div key={card.jobId} className="panel p-3.5 shadow-lg flex flex-col gap-2 text-xs">
            <div className="flex items-center justify-between gap-2">
              <span className="font-medium text-ink truncate">{card.label}</span>
              <button
                type="button"
                aria-label="Dismiss notification"
                className="px-1.5 py-0.5 border border-border text-muted hover:text-ink cursor-pointer"
                onClick={() => dismissExportToast(card.jobId)}
              >
                ×
              </button>
            </div>

            <div className="h-1.5 w-full bg-bg border border-border-subtle overflow-hidden">
              <div
                className={`h-full transition-all duration-200 ${
                  card.phase === "error"
                    ? "bg-err"
                    : card.phase === "done"
                      ? "bg-ok"
                      : "bg-accent"
                }`}
                style={{ width: `${pct}%` }}
              />
            </div>

            <div className="flex items-center justify-between gap-2 tabular text-muted">
              <span className="truncate">
                {card.phase === "done"
                  ? "Download started"
                  : card.phase === "error"
                    ? card.summary
                    : card.total
                      ? `${fmtNum(card.current)} / ${fmtNum(card.total)} (${pct}%)`
                      : card.summary}
              </span>
              {eta && <span className="text-accent shrink-0">{eta}</span>}
            </div>

            <div className="flex items-center justify-between gap-2 pt-0.5">
              {!onExportPage ? (
                <Link
                  to="/export"
                  className="text-accent hover:underline font-medium"
                  onClick={() => dismissExportToast(card.jobId)}
                >
                  View in Export →
                </Link>
              ) : (
                <span />
              )}
              {card.phase === "done" && card.artifactId && card.filename && (
                <button
                  type="button"
                  className="px-2 py-0.5 border border-accent text-accent bg-accent-soft hover:bg-accent-hover cursor-pointer"
                  onClick={() =>
                    triggerDirectDownload(
                      exportArtifactDownloadUrl(card.artifactId!),
                      card.filename!,
                    )
                  }
                >
                  Download again
                </button>
              )}
            </div>
          </div>
        );
      })}
    </div>
  );
}
