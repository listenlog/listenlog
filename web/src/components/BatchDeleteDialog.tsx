import { useState } from "react";
import { Dialog } from "@base-ui/react/dialog";
import { fmtNum } from "../api/client";
import type { SourceKind } from "../generated/SourceKind";

export interface DeleteGroupTarget {
  title: string;
  kind: "file" | "service";
  source: SourceKind | null;
  downloadName: string | null;
  batchIds: number[];
  totalInserted: number;
}

export function BatchDeleteDialog({
  target,
  busy,
  onClose,
  onConfirm,
}: {
  target: DeleteGroupTarget | null;
  busy: boolean;
  onClose: () => void;
  onConfirm: (opts: { resetSync: boolean }) => Promise<void>;
}) {
  const [resetSync, setResetSync] = useState(true);

  return (
    <Dialog.Root open={target !== null} onOpenChange={(open) => !open && !busy && onClose()}>
      <Dialog.Portal>
        <Dialog.Backdrop className="fixed inset-0 bg-backdrop z-50" />
        <Dialog.Popup className="fixed left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 w-full max-w-md panel border-err p-5 z-50 flex flex-col gap-3.5">
          {target && (
            <>
              <div className="flex items-center justify-between border-b border-border-subtle pb-2.5">
                <Dialog.Title className="section-label text-err m-0">
                  Permanently Delete Import
                </Dialog.Title>
                <Dialog.Close
                  disabled={busy}
                  className="px-2 py-0.5 text-xs border border-border bg-surface-alt text-muted hover:text-ink cursor-pointer"
                >
                  Esc
                </Dialog.Close>
              </div>

              <p className="text-sm text-ink m-0">
                Delete <strong>{target.title}</strong> ({target.batchIds.length}{" "}
                {target.batchIds.length === 1 ? "batch" : "batches"},{" "}
                <span className="tabular">{fmtNum(target.totalInserted)}</span> raw events)?
              </p>

              <p className="text-xs text-muted m-0">
                Your canonical listening history will be rebuilt automatically. Plays that also
                exist in another source will remain intact. To test removing this import reversibly
                instead, use <strong>Disable</strong>.
              </p>

              {target.kind === "service" && target.source && (
                <label className="flex items-center gap-2 text-xs text-ink cursor-pointer pt-1">
                  <input
                    type="checkbox"
                    checked={resetSync}
                    onChange={(e) => setResetSync(e.target.checked)}
                  />
                  <span>Reset sync cursor so a future sync can re-pull full history</span>
                </label>
              )}

              <div className="flex justify-end gap-2 pt-2">
                <Dialog.Close
                  disabled={busy}
                  className="px-3 py-1.5 text-xs border border-border bg-surface-alt text-muted hover:text-ink cursor-pointer"
                >
                  Cancel
                </Dialog.Close>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void onConfirm({ resetSync })}
                  className="px-3.5 py-1.5 text-xs font-medium border border-err text-err bg-err-soft hover:bg-err-hover disabled:opacity-50 cursor-pointer"
                >
                  {busy ? "Deleting & Rebuilding..." : "Delete Permanently"}
                </button>
              </div>
            </>
          )}
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
