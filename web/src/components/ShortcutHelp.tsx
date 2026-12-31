import { Dialog } from "@base-ui/react/dialog";

const SHORTCUTS: Array<{ keys: string[]; label: string }> = [
  { keys: ["1"], label: "Overview" },
  { keys: ["2"], label: "History" },
  { keys: ["3"], label: "Insights" },
  { keys: ["4"], label: "Import & Sync" },
  { keys: ["5"], label: "Deduplicate" },
  { keys: ["6"], label: "Export" },
  { keys: ["/"], label: "Focus History search" },
  { keys: ["Esc"], label: "Close drawer or dialog" },
  { keys: ["?"], label: "Toggle this shortcuts panel" },
];

export function ShortcutHelp({
  open,
  onOpenChange,
}: {
  open: boolean;
  onOpenChange: (next: boolean) => void;
}) {
  return (
    <Dialog.Root open={open} onOpenChange={onOpenChange}>
      <Dialog.Portal>
        <Dialog.Backdrop className="fixed inset-0 bg-black/65 z-50" />
        <Dialog.Popup className="fixed left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 w-full max-w-md panel p-5 z-50 flex flex-col gap-3">
          <div className="flex items-center justify-between border-b border-border-subtle pb-2.5">
            <Dialog.Title className="section-label m-0">Keyboard Shortcuts</Dialog.Title>
            <Dialog.Close className="px-2 py-0.5 text-xs border border-border bg-surface-alt text-muted hover:text-ink hover:border-accent cursor-pointer">
              Esc
            </Dialog.Close>
          </div>
          <div className="flex flex-col divide-y divide-border-subtle text-sm">
            {SHORTCUTS.map((s) => (
              <div key={s.label} className="flex items-center justify-between py-2">
                <span className="text-ink">{s.label}</span>
                <span className="flex items-center gap-1">
                  {s.keys.map((k) => (
                    <kbd key={k} className="kbd">
                      {k}
                    </kbd>
                  ))}
                </span>
              </div>
            ))}
          </div>
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
