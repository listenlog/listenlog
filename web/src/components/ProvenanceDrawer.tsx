import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Dialog } from "@base-ui/react/dialog";
import { api, fmtMs, fmtTime, fmtUtc } from "../api/client";
import { usePrefs } from "../state/prefs";
import { SkeletonRows } from "./Skeleton";
import { SourceBadge } from "./SourceBadge";

export function ProvenanceDrawer({
  selectedId,
  onClose,
}: {
  selectedId: number | null;
  onClose: () => void;
}) {
  const qc = useQueryClient();
  const { timeMode } = usePrefs();
  const [splitMsg, setSplitMsg] = useState<string | null>(null);

  const provenance = useQuery({
    queryKey: ["provenance", selectedId],
    queryFn: () => api.listenSources(selectedId!),
    enabled: selectedId !== null,
  });

  async function handleSplit(primaryId: number, mergedId: number) {
    setSplitMsg(null);
    const [a, b] = primaryId < mergedId ? [primaryId, mergedId] : [mergedId, primaryId];
    await api.createOverride({ raw_event_id_a: a, raw_event_id_b: b, action: "force_split" });
    await qc.invalidateQueries({ queryKey: ["overrides"] });
    setSplitMsg(`Saved split rule (#${a}, #${b}). Apply in Deduplicate to rebuild.`);
  }

  return (
    <Dialog.Root
      open={selectedId !== null}
      onOpenChange={(open) => {
        if (!open) {
          setSplitMsg(null);
          onClose();
        }
      }}
    >
      <Dialog.Portal>
        <Dialog.Backdrop className="fixed inset-0 bg-backdrop z-50" />
        <Dialog.Popup className="fixed right-0 top-0 bottom-0 w-full max-w-lg bg-surface border-l border-border p-5 overflow-auto flex flex-col gap-4 z-50">
          <div className="flex justify-between items-center border-b border-border-subtle pb-3">
            <Dialog.Title className="section-label m-0">Play Provenance #{selectedId}</Dialog.Title>
            <Dialog.Close className="px-2.5 py-1 text-xs border border-border bg-surface-alt text-muted hover:text-ink hover:border-accent cursor-pointer">
              Close (Esc)
            </Dialog.Close>
          </div>
          {provenance.isLoading && <SkeletonRows rows={4} cols={3} />}
          {provenance.data && (
            <>
              <div className="p-3.5 bg-bg border border-border flex flex-col gap-1">
                <div className="font-semibold text-base">{provenance.data.listen.track}</div>
                <div className="text-muted text-sm">
                  {provenance.data.listen.artist} — {provenance.data.listen.album ?? "No album"}
                </div>
                <div className="tabular text-xs text-muted mt-1">
                  {fmtTime(provenance.data.listen.started_at_utc, timeMode)} (
                  {fmtUtc(provenance.data.listen.started_at_utc)}) ·{" "}
                  {fmtMs(provenance.data.listen.ms_played)}
                </div>
              </div>
              {splitMsg && (
                <div className="p-2.5 bg-bg border border-ok text-ok text-xs">{splitMsg}</div>
              )}
              <table className="w-full border-collapse text-xs tabular">
                <thead>
                  <tr className="border-b border-border text-muted text-left">
                    <th className="py-2 px-2">Raw ID</th>
                    <th className="py-2 px-2">Source</th>
                    <th className="py-2 px-2">Match</th>
                    <th className="py-2 px-2 text-right">Offset</th>
                    <th className="py-2 px-2 text-right" />
                  </tr>
                </thead>
                <tbody>
                  {provenance.data.sources.map((s) => {
                    const primaryRaw = provenance.data.sources[0];
                    const canSplit = primaryRaw && s.id !== primaryRaw.id;
                    return (
                      <tr key={s.id} className="border-b border-border-subtle">
                        <td className="py-2 px-2">#{s.id}</td>
                        <td className="py-2 px-2">
                          <SourceBadge source={s.source} mode="detail" />
                        </td>
                        <td className="py-2 px-2 text-muted">{s.match_reason}</td>
                        <td className="py-2 px-2 text-right">{s.delta_secs}s</td>
                        <td className="py-2 px-2 text-right">
                          {canSplit && (
                            <button
                              type="button"
                              className="px-2 py-0.5 text-xs border border-warn text-warn hover:bg-warn-soft cursor-pointer"
                              onClick={() => void handleSplit(primaryRaw.id, s.id)}
                            >
                              Split
                            </button>
                          )}
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </>
          )}
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
