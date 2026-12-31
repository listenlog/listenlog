import { useEffect, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { Dialog } from "@base-ui/react/dialog";
import { api } from "../api/client";
import type { SourceKind } from "../generated/SourceKind";
import type { SyncStatusEntry } from "../generated/SyncStatusEntry";
import { sourceLabel } from "./SourceBadge";

export function SyncConfigDialog({
  target,
  onClose,
}: {
  target: SyncStatusEntry | null;
  onClose: () => void;
}) {
  const qc = useQueryClient();
  const [account, setAccount] = useState("");
  const [baseUrl, setBaseUrl] = useState("");
  const [token, setToken] = useState("");
  const [apiKey, setApiKey] = useState("");
  const [apiSecret, setApiSecret] = useState("");
  const [sessionKey, setSessionKey] = useState("");
  const [credMsg, setCredMsg] = useState<string | null>(null);

  useEffect(() => {
    if (target) {
      setAccount(target.account ?? "");
      setBaseUrl(target.base_url ?? "");
      setToken("");
      setApiKey("");
      setApiSecret("");
      setSessionKey("");
      setCredMsg(null);
    }
  }, [target]);

  async function handleSave(e: React.FormEvent) {
    e.preventDefault();
    if (!target) return;
    setCredMsg(null);
    const src: SourceKind = target.source;
    try {
      await api.saveSyncCredentials({
        source: src,
        account: account || null,
        base_url: src === "koito" ? baseUrl || null : null,
        api_key: src === "lastfm" ? apiKey || null : null,
        api_secret: src === "lastfm" ? apiSecret || null : null,
        session_key: src === "lastfm" ? sessionKey || null : null,
        token: src !== "lastfm" ? token || null : null,
      });
      await qc.invalidateQueries({ queryKey: ["sync-status"] });
      onClose();
    } catch (err) {
      setCredMsg(err instanceof Error ? err.message : "Save failed");
    }
  }

  const inputCls =
    "w-full px-3 py-2 bg-bg border border-border text-ink tabular text-sm focus:outline-none focus:border-accent";

  return (
    <Dialog.Root open={target !== null} onOpenChange={(open) => !open && onClose()}>
      <Dialog.Portal>
        <Dialog.Backdrop className="fixed inset-0 bg-black/65 z-50" />
        <Dialog.Popup className="fixed left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 w-full max-w-md panel p-5 z-50">
          {target && (
            <form className="flex flex-col gap-3" onSubmit={handleSave}>
              <div className="flex items-center justify-between border-b border-border-subtle pb-2.5">
                <Dialog.Title className="section-label m-0">
                  Configure {sourceLabel(target.source, "detail")}
                </Dialog.Title>
                <Dialog.Close className="px-2 py-0.5 text-xs border border-border bg-surface-alt text-muted hover:text-ink cursor-pointer">
                  Esc
                </Dialog.Close>
              </div>
              <label className="flex flex-col gap-1 text-xs text-muted">
                Username
                <input
                  className={inputCls}
                  placeholder="Account username"
                  value={account}
                  onChange={(e) => setAccount(e.target.value)}
                />
              </label>
              {target.source === "koito" && (
                <label className="flex flex-col gap-1 text-xs text-muted">
                  Koito Instance URL
                  <input
                    className={inputCls}
                    placeholder="https://koito.example.com"
                    value={baseUrl}
                    onChange={(e) => setBaseUrl(e.target.value)}
                  />
                </label>
              )}
              {target.source === "lastfm" ? (
                <>
                  <label className="flex flex-col gap-1 text-xs text-muted">
                    API Key (leave blank to keep existing / .env)
                    <input
                      type="password"
                      className={inputCls}
                      placeholder="LASTFM_API_KEY"
                      value={apiKey}
                      onChange={(e) => setApiKey(e.target.value)}
                    />
                  </label>
                  <label className="flex flex-col gap-1 text-xs text-muted">
                    API Secret (required for private profiles)
                    <input
                      type="password"
                      className={inputCls}
                      placeholder="LASTFM_API_SECRET"
                      value={apiSecret}
                      onChange={(e) => setApiSecret(e.target.value)}
                    />
                  </label>
                  <label className="flex flex-col gap-1 text-xs text-muted">
                    Session Key (required for private profiles — or run `listenlog auth lastfm`)
                    <input
                      type="password"
                      className={inputCls}
                      placeholder="LASTFM_SESSION_KEY"
                      value={sessionKey}
                      onChange={(e) => setSessionKey(e.target.value)}
                    />
                  </label>
                </>
              ) : (
                <label className="flex flex-col gap-1 text-xs text-muted">
                  API Token (leave blank to keep existing)
                  <input
                    type="password"
                    className={inputCls}
                    placeholder="User token"
                    value={token}
                    onChange={(e) => setToken(e.target.value)}
                  />
                </label>
              )}
              {credMsg && <div className="text-xs text-err">{credMsg}</div>}
              <div className="flex justify-end gap-2 pt-1">
                <Dialog.Close className="px-3 py-1.5 text-xs border border-border bg-surface-alt text-muted hover:text-ink cursor-pointer">
                  Cancel
                </Dialog.Close>
                <button
                  type="submit"
                  className="px-3.5 py-1.5 text-xs font-medium border border-accent text-accent bg-accent/10 hover:bg-accent/20 cursor-pointer"
                >
                  Save Credentials
                </button>
              </div>
            </form>
          )}
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
