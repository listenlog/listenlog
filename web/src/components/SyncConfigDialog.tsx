import { useEffect, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { Dialog } from "@base-ui/react/dialog";
import { api } from "../api/client";
import type { SourceKind } from "../generated/SourceKind";
import type { SyncStatusEntry } from "../generated/SyncStatusEntry";
import { LastfmAuthSection } from "./LastfmAuthSection";
import { sourceLabel } from "./SourceBadge";

export type SyncDialogMode =
  | { kind: "add"; initialSource?: "lastfm" | "listenbrainz" | "koito" }
  | { kind: "edit"; entry: SyncStatusEntry };

const SYNC_SERVICES: Array<"lastfm" | "listenbrainz" | "koito"> = ["lastfm", "listenbrainz", "koito"];
const INPUT_CLS =
  "w-full px-3 py-2 bg-bg border border-border text-ink tabular text-sm focus:outline-none focus:border-accent";

function makeConnectionId(source: SourceKind): string {
  return `${source}-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`;
}

export function SyncConfigDialog({
  mode,
  onClose,
}: {
  mode: SyncDialogMode | null;
  onClose: () => void;
}) {
  const qc = useQueryClient();
  const [source, setSource] = useState<"lastfm" | "listenbrainz" | "koito">("lastfm");
  const [connId, setConnId] = useState("");
  const [label, setLabel] = useState("");
  const [account, setAccount] = useState("");
  const [baseUrl, setBaseUrl] = useState("");
  const [token, setToken] = useState("");
  const [apiKey, setApiKey] = useState("");
  const [apiSecret, setApiSecret] = useState("");
  const [sessionKey, setSessionKey] = useState("");
  const [credMsg, setCredMsg] = useState<string | null>(null);
  const [confirmRemove, setConfirmRemove] = useState(false);

  useEffect(() => {
    if (!mode) return;
    if (mode.kind === "edit") {
      const s = mode.entry.source;
      setSource(s === "listenbrainz" || s === "koito" ? s : "lastfm");
      setConnId(mode.entry.id);
      setLabel(mode.entry.label ?? "");
      setAccount(mode.entry.account ?? "");
      setBaseUrl(mode.entry.base_url ?? "");
    } else {
      const s = mode.initialSource ?? "lastfm";
      setSource(s);
      setConnId(makeConnectionId(s));
      setLabel("");
      setAccount("");
      setBaseUrl("");
    }
    setToken("");
    setApiKey("");
    setApiSecret("");
    setSessionKey("");
    setCredMsg(null);
    setConfirmRemove(false);
  }, [mode]);

  function handleSourceSwitch(next: "lastfm" | "listenbrainz" | "koito") {
    setSource(next);
    setConnId(makeConnectionId(next));
    setCredMsg(null);
  }

  async function handleSave(e: React.FormEvent) {
    e.preventDefault();
    if (!mode) return;
    setCredMsg(null);
    try {
      await api.saveSyncCredentials({
        connection_id: connId,
        source,
        label: label.trim() || (mode.kind === "edit" ? "" : null),
        account: account.trim() || null,
        base_url: source === "koito" ? baseUrl.trim() || null : null,
        api_key: source === "lastfm" ? apiKey.trim() || null : null,
        api_secret: source === "lastfm" ? apiSecret.trim() || null : null,
        session_key: source === "lastfm" ? sessionKey.trim() || null : null,
        token: source !== "lastfm" ? token.trim() || null : null,
      });
      await qc.invalidateQueries({ queryKey: ["sync-status"] });
      onClose();
    } catch (err) {
      setCredMsg(err instanceof Error ? err.message : "Save failed");
    }
  }

  async function handleRemove() {
    if (mode?.kind !== "edit") return;
    setCredMsg(null);
    try {
      await api.deleteSyncConnection(mode.entry.id);
      await qc.invalidateQueries({ queryKey: ["sync-status"] });
      onClose();
    } catch (err) {
      setCredMsg(err instanceof Error ? err.message : "Remove failed");
    }
  }

  return (
    <Dialog.Root open={mode !== null} onOpenChange={(open) => !open && onClose()}>
      <Dialog.Portal>
        <Dialog.Backdrop className="fixed inset-0 bg-backdrop z-50" />
        <Dialog.Popup className="fixed left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 w-full max-w-md max-h-[90vh] overflow-y-auto panel p-5 z-50">
          {mode && (
            <form className="flex flex-col gap-3" onSubmit={handleSave}>
              <div className="flex items-center justify-between border-b border-border-subtle pb-2.5">
                <Dialog.Title className="section-label m-0">
                  {mode.kind === "add"
                    ? "Add Service Connection"
                    : `Configure ${sourceLabel(source, "detail")}`}
                </Dialog.Title>
                <Dialog.Close className="px-2 py-0.5 text-xs border border-border bg-surface-alt text-muted hover:text-ink cursor-pointer">
                  Esc
                </Dialog.Close>
              </div>

              {mode.kind === "add" && (
                <div className="flex flex-col gap-1">
                  <span className="text-xs text-muted">Service</span>
                  <div className="grid grid-cols-3 gap-1.5">
                    {SYNC_SERVICES.map((svc) => (
                      <button
                        key={svc}
                        type="button"
                        onClick={() => handleSourceSwitch(svc)}
                        className={`px-2.5 py-1.5 text-xs border cursor-pointer transition-colors ${
                          source === svc
                            ? "border-accent bg-accent-soft text-accent font-medium"
                            : "border-border bg-bg text-muted hover:text-ink"
                        }`}
                      >
                        {sourceLabel(svc, "detail")}
                      </button>
                    ))}
                  </div>
                </div>
              )}

              <label className="flex flex-col gap-1 text-xs text-muted">
                Label (optional — helpful when syncing multiple accounts)
                <input
                  className={INPUT_CLS}
                  placeholder={source === "koito" ? "e.g. Home Server" : "e.g. Old 2009 Account"}
                  value={label}
                  onChange={(e) => setLabel(e.target.value)}
                />
              </label>

              <label className="flex flex-col gap-1 text-xs text-muted">
                Username
                <input className={INPUT_CLS} placeholder="Account username" value={account} onChange={(e) => setAccount(e.target.value)} />
              </label>

              {source === "koito" && (
                <label className="flex flex-col gap-1 text-xs text-muted">
                  Koito Instance URL
                  <input className={INPUT_CLS} placeholder="https://koito.example.com" value={baseUrl} onChange={(e) => setBaseUrl(e.target.value)} />
                </label>
              )}

              {source === "lastfm" ? (
                <LastfmAuthSection
                  key={connId}
                  connectionId={connId}
                  label={label}
                  apiKey={apiKey}
                  apiSecret={apiSecret}
                  sessionKey={sessionKey}
                  onApiKeyChange={setApiKey}
                  onApiSecretChange={setApiSecret}
                  onSessionKeyChange={setSessionKey}
                  onAuthorized={(id, username) => {
                    setConnId(id);
                    setAccount(username);
                    void qc.invalidateQueries({ queryKey: ["sync-status"] });
                  }}
                  inputCls={INPUT_CLS}
                />
              ) : (
                <label className="flex flex-col gap-1 text-xs text-muted">
                  API Token (leave blank to keep existing)
                  <input type="password" className={INPUT_CLS} placeholder="User token" value={token} onChange={(e) => setToken(e.target.value)} />
                </label>
              )}

              {credMsg && <div className="text-xs text-err">{credMsg}</div>}

              <div className="flex items-center justify-between gap-2 pt-2 border-t border-border-subtle">
                {mode.kind === "edit" ? (
                  confirmRemove ? (
                    <div className="flex items-center gap-1.5">
                      <button type="button" onClick={() => void handleRemove()} className="px-2.5 py-1.5 text-xs font-medium border border-err text-err bg-err-soft hover:bg-err-hover cursor-pointer">
                        Confirm Remove
                      </button>
                      <button type="button" onClick={() => setConfirmRemove(false)} className="px-2 py-1.5 text-xs border border-border bg-bg text-muted hover:text-ink cursor-pointer">
                        Keep
                      </button>
                    </div>
                  ) : (
                    <button type="button" onClick={() => setConfirmRemove(true)} className="px-2.5 py-1.5 text-xs border border-border text-err hover:border-err hover:bg-err-soft cursor-pointer">
                      Remove
                    </button>
                  )
                ) : (
                  <span />
                )}

                <div className="flex items-center gap-2">
                  <Dialog.Close className="px-3 py-1.5 text-xs border border-border bg-surface-alt text-muted hover:text-ink cursor-pointer">
                    Cancel
                  </Dialog.Close>
                  <button type="submit" className="px-3.5 py-1.5 text-xs font-medium border border-accent text-accent bg-accent-soft hover:bg-accent-hover cursor-pointer">
                    {mode.kind === "add" ? "Add Connection" : "Save Credentials"}
                  </button>
                </div>
              </div>
            </form>
          )}
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
