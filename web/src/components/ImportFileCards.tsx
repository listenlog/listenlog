import { fmtNum } from "../api/client";

export type FileImportPhase =
  | "queued"
  | "uploading"
  | "parsing"
  | "syncing"
  | "saving"
  | "done"
  | "error";

export interface FileImportCardState {
  id?: string;
  jobId?: string;
  name: string;
  sizeBytes?: number;
  subtitle?: string;
  phase: FileImportPhase;
  current: number;
  total: number | null;
  summary: string;
  details: string[];
}

function fmtSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function phaseBadge(phase: FileImportPhase): { label: string; cls: string } {
  switch (phase) {
    case "queued":
      return { label: "Queued", cls: "border-border text-muted" };
    case "uploading":
      return { label: "Uploading", cls: "border-accent text-accent" };
    case "parsing":
      return { label: "Processing", cls: "border-accent text-accent" };
    case "syncing":
      return { label: "Syncing", cls: "border-accent text-accent" };
    case "saving":
      return { label: "Saving", cls: "border-warn text-warn" };
    case "done":
      return { label: "Done", cls: "border-ok text-ok" };
    case "error":
      return { label: "Error", cls: "border-err text-err" };
  }
}

export function ImportFileCards({
  cards,
  dedupeStatus,
  onDismiss,
  onClearFinished,
  onCancel,
}: {
  cards: FileImportCardState[];
  dedupeStatus: string | null;
  onDismiss?: (key: string) => void;
  onClearFinished?: () => void;
  onCancel?: (jobId: string, cardKey: string) => void;
}) {
  if (cards.length === 0 && !dedupeStatus) return null;
  const hasFinished = cards.some((c) => c.phase === "done" || c.phase === "error");

  return (
    <div className="flex flex-col gap-2.5">
      {hasFinished && onClearFinished && (
        <div className="flex justify-end">
          <button
            type="button"
            className="text-xs text-muted hover:text-ink underline cursor-pointer"
            onClick={onClearFinished}
          >
            Clear finished
          </button>
        </div>
      )}
      {cards.map((card) => {
        const key = card.id ?? card.name;
        const badge = phaseBadge(card.phase);
        const hasDeterminateTotal = card.total !== null && card.total > 0;
        const indeterminate =
          card.phase === "parsing" ||
          ((card.phase === "syncing" || card.phase === "uploading") && !hasDeterminateTotal);
        const pct =
          card.phase === "done"
            ? 100
            : (card.phase === "uploading" || card.phase === "saving" || card.phase === "syncing") &&
                hasDeterminateTotal
              ? Math.min(99, Math.round((card.current / (card.total ?? 1)) * 100))
              : indeterminate
                ? 35
                : 0;
        const meta =
          card.subtitle ?? (card.sizeBytes !== undefined ? fmtSize(card.sizeBytes) : null);
        const canDismiss = (card.phase === "done" || card.phase === "error") && onDismiss;

        return (
          <div
            key={key}
            className="p-3 bg-bg border border-border flex flex-col gap-2 text-sm"
          >
            <div className="flex items-center justify-between gap-2">
              <div className="flex items-center gap-2 min-w-0">
                <span className="font-medium truncate">{card.name}</span>
                {meta && (
                  <span className="tabular text-xs text-muted shrink-0">{meta}</span>
                )}
              </div>
              <div className="flex items-center gap-1.5 shrink-0">
                <span className={`px-2 py-0.5 text-xs border ${badge.cls}`}>
                  {badge.label}
                </span>
                {card.phase === "syncing" && card.jobId && onCancel && (
                  <button
                    type="button"
                    aria-label={`Stop ${card.name}`}
                    className="px-2 py-0.5 text-xs border border-err text-err hover:bg-err-soft cursor-pointer"
                    onClick={() => onCancel(card.jobId!, key)}
                  >
                    Stop
                  </button>
                )}
                {canDismiss && (
                  <button
                    type="button"
                    aria-label={`Dismiss ${card.name}`}
                    className="px-1.5 py-0.5 text-xs border border-border text-muted hover:text-ink hover:border-accent cursor-pointer"
                    onClick={() => onDismiss(key)}
                  >
                    ×
                  </button>
                )}
              </div>
            </div>

            <div className="h-2 w-full bg-surface border border-border overflow-hidden">
              <div
                className={`h-full transition-all duration-200 ${
                  card.phase === "error"
                    ? "bg-err"
                    : card.phase === "done"
                      ? "bg-ok"
                      : indeterminate
                        ? "bg-accent animate-pulse"
                        : "bg-accent"
                }`}
                style={{ width: `${pct}%` }}
              />
            </div>

            <div className="flex items-center justify-between gap-2 text-xs text-muted">
              <span>{card.summary}</span>
              {card.phase === "uploading" && hasDeterminateTotal ? (
                <span className="tabular shrink-0">{pct}%</span>
              ) : (card.phase === "saving" || card.phase === "syncing") &&
                (hasDeterminateTotal ? (
                  <span className="tabular shrink-0">
                    {fmtNum(card.current)} / {fmtNum(card.total ?? 0)} ({pct}%)
                  </span>
                ) : card.current > 0 ? (
                  <span className="tabular shrink-0">{fmtNum(card.current)} plays</span>
                ) : null)}
            </div>

            {card.details.length > 0 && (
              <details className="text-xs text-muted">
                <summary className="cursor-pointer hover:text-ink select-none">
                  Details ({card.details.length})
                </summary>
                <div className="mt-1.5 p-2.5 bg-surface border border-border tabular flex flex-col gap-1 max-h-36 overflow-auto">
                  {card.details.map((line, i) => (
                    <div key={i}>{line}</div>
                  ))}
                </div>
              </details>
            )}
          </div>
        );
      })}

      {dedupeStatus && (
        <div className="p-2.5 bg-bg border border-accent-border text-sm flex items-center justify-between">
          <span>{dedupeStatus}</span>
          <span className="tabular text-xs text-accent uppercase">Deduplicating</span>
        </div>
      )}
    </div>
  );
}
