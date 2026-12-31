import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  api,
  exportArtifactDownloadUrl,
  fmtBytes,
  fmtEta,
  fmtNum,
  fmtTime,
} from "../api/client";
import {
  cancelExportJob,
  clearExportError,
  dismissExportCard,
  triggerDirectDownload,
  useExportStore,
} from "../state/exportStore";
import { usePrefs } from "../state/prefs";

const MAX_BYTES = 500 * 1024 * 1024;

export function ExportActivitySection() {
  const qc = useQueryClient();
  const { timeMode } = usePrefs();
  const { cards, error } = useExportStore();
  const artifacts = useQuery({
    queryKey: ["export-artifacts"],
    queryFn: api.exportArtifacts,
  });

  const activeCards = cards.filter((c) => c.phase === "running" || c.phase === "error");
  const saved = artifacts.data ?? [];

  if (activeCards.length === 0 && saved.length === 0 && !error) return null;

  const totalBytes = saved.reduce((acc, a) => acc + a.byte_size, 0);
  const quotaPct = Math.min(100, (totalBytes / MAX_BYTES) * 100);

  async function handleDelete(id: string) {
    await api.deleteExportArtifact(id);
    await qc.invalidateQueries({ queryKey: ["export-artifacts"] });
  }

  return (
    <section className="p-4 panel flex flex-col gap-3.5">
      <div className="flex items-center justify-between gap-3 flex-wrap">
        <div>
          <h2 className="section-label m-0">Active &amp; Cached Exports</h2>
          <p className="text-xs text-muted m-0 mt-0.5">
            Generated archives are cached locally and automatically marked outdated when your
            library changes.
          </p>
        </div>

        <div className="flex items-center gap-2.5 tabular text-xs text-muted shrink-0">
          <span>
            {fmtBytes(totalBytes)} / 500 MB · {saved.length}/10 slots
          </span>
          <div className="w-20 h-1.5 bg-bg border border-border-subtle overflow-hidden">
            <div className="h-full bg-accent" style={{ width: `${Math.max(2, quotaPct)}%` }} />
          </div>
        </div>
      </div>

      {error && (
        <div className="p-2.5 bg-bg border border-err text-xs text-err flex items-center justify-between gap-2">
          <span>{error}</span>
          <button
            type="button"
            onClick={clearExportError}
            className="px-1.5 py-0.5 border border-err cursor-pointer"
          >
            ×
          </button>
        </div>
      )}

      {activeCards.length > 0 && (
        <div className="flex flex-col gap-2">
          {activeCards.map((card) => {
            const pct =
              card.total && card.total > 0
                ? Math.min(99, Math.round((card.current / card.total) * 100))
                : 30;
            const eta = card.phase === "running" ? fmtEta(card.etaSecs) : null;
            return (
              <div
                key={card.jobId}
                className="p-3 bg-bg border border-accent-border flex flex-col gap-2 text-xs"
              >
                <div className="flex items-center justify-between gap-2">
                  <div className="flex items-center gap-2 min-w-0">
                    <span
                      className={`w-2 h-2 rounded-full shrink-0 ${
                        card.phase === "error" ? "bg-err" : "bg-accent animate-pulse"
                      }`}
                    />
                    <span className="font-medium text-sm text-ink truncate">{card.label}</span>
                  </div>
                  <div className="flex items-center gap-1.5 shrink-0">
                    {card.phase === "running" ? (
                      <button
                        type="button"
                        className="px-2 py-0.5 border border-err text-err hover:bg-err-soft cursor-pointer"
                        onClick={() => void cancelExportJob(card.jobId)}
                      >
                        Cancel
                      </button>
                    ) : (
                      <button
                        type="button"
                        className="px-1.5 py-0.5 border border-border text-muted hover:text-ink cursor-pointer"
                        onClick={() => dismissExportCard(card.jobId)}
                      >
                        ×
                      </button>
                    )}
                  </div>
                </div>

                <div className="h-2 w-full bg-surface border border-border-subtle overflow-hidden">
                  <div
                    className={`h-full transition-all duration-200 ${
                      card.phase === "error" ? "bg-err" : "bg-accent"
                    }`}
                    style={{ width: `${pct}%` }}
                  />
                </div>

                <div className="flex items-center justify-between gap-2 tabular text-muted">
                  <span>{card.summary}</span>
                  <span className="flex items-center gap-2.5 shrink-0">
                    {card.ratePerSec ? (
                      <span>{fmtNum(Math.round(card.ratePerSec))}/s</span>
                    ) : null}
                    {card.total ? (
                      <span>
                        {fmtNum(card.current)} / {fmtNum(card.total)} ({pct}%)
                      </span>
                    ) : null}
                    {eta && <span className="text-accent font-medium">{eta}</span>}
                  </span>
                </div>
              </div>
            );
          })}
        </div>
      )}

      {saved.length > 0 && (
        <div className="flex flex-col divide-y divide-border-subtle border border-border bg-bg">
          {saved.map((art) => (
            <div
              key={art.id}
              className="px-3.5 py-2.5 flex items-center justify-between gap-3 flex-wrap text-xs"
            >
              <div className="flex flex-col gap-1 min-w-0">
                <div className="flex items-center gap-2 flex-wrap">
                  <span className="font-medium text-sm text-ink truncate">{art.filename}</span>
                  <span className="tabular px-1.5 py-0.5 border border-border bg-surface-alt text-muted">
                    {art.label}
                  </span>
                  <span
                    className={`px-1.5 py-0.5 border ${
                      art.fresh
                        ? "border-ok-border bg-ok-soft text-ok"
                        : "border-warn-border bg-warn-soft text-warn"
                    }`}
                  >
                    {art.fresh ? "Ready" : "Outdated"}
                  </span>
                </div>
                <div className="tabular text-muted">
                  {fmtNum(art.listens_count)} listens · {fmtBytes(art.byte_size)} · built{" "}
                  {fmtTime(art.created_at_utc, timeMode)}
                </div>
              </div>

              <div className="flex items-center gap-1.5 shrink-0">
                <button
                  type="button"
                  onClick={() =>
                    triggerDirectDownload(exportArtifactDownloadUrl(art.id), art.filename)
                  }
                  className="px-2.5 py-1 border border-accent text-accent bg-accent-soft hover:bg-accent-hover cursor-pointer font-medium"
                >
                  Download
                </button>
                <button
                  type="button"
                  onClick={() => void handleDelete(art.id)}
                  className="px-2 py-1 border border-border bg-surface-alt text-muted hover:text-err hover:border-err cursor-pointer"
                >
                  Delete
                </button>
              </div>
            </div>
          ))}
        </div>
      )}
    </section>
  );
}
