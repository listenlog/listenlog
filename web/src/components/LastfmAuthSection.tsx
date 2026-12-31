import { useState } from "react";
import { api } from "../api/client";

interface LastfmAuthSectionProps {
  connectionId: string;
  label: string;
  apiKey: string;
  apiSecret: string;
  sessionKey: string;
  onApiKeyChange: (val: string) => void;
  onApiSecretChange: (val: string) => void;
  onSessionKeyChange: (val: string) => void;
  onAuthorized: (connectionId: string, username: string) => void;
  inputCls: string;
}

export function LastfmAuthSection({
  connectionId,
  label,
  apiKey,
  apiSecret,
  sessionKey,
  onApiKeyChange,
  onApiSecretChange,
  onSessionKeyChange,
  onAuthorized,
  inputCls,
}: LastfmAuthSectionProps) {
  const [pendingToken, setPendingToken] = useState<string | null>(null);
  const [activeConnId, setActiveConnId] = useState<string>(connectionId);
  const [authorizeUrl, setAuthorizeUrl] = useState<string | null>(null);
  const [busy, setBusy] = useState<"start" | "finish" | null>(null);
  const [copied, setCopied] = useState(false);
  const [authError, setAuthError] = useState<string | null>(null);
  const [authorizedAccount, setAuthorizedAccount] = useState<string | null>(null);

  async function handleStartAuth() {
    setAuthError(null);
    setAuthorizedAccount(null);
    setBusy("start");
    try {
      const res = await api.startLastfmAuth({
        connection_id: connectionId,
        label: label.trim() || null,
        api_key: apiKey.trim() || null,
        api_secret: apiSecret.trim() || null,
      });
      setActiveConnId(res.connection_id);
      setPendingToken(res.token);
      setAuthorizeUrl(res.authorize_url);
      window.open(res.authorize_url, "_blank", "noopener,noreferrer");
    } catch (err) {
      setAuthError(err instanceof Error ? err.message : "Could not start Last.fm authorization");
    } finally {
      setBusy(null);
    }
  }

  async function handleFinishAuth() {
    if (!pendingToken) return;
    setAuthError(null);
    setBusy("finish");
    try {
      const res = await api.finishLastfmAuth({
        connection_id: activeConnId,
        token: pendingToken,
      });
      setPendingToken(null);
      setAuthorizeUrl(null);
      setAuthorizedAccount(res.username);
      onAuthorized(res.connection_id, res.username);
    } catch (err) {
      setAuthError(err instanceof Error ? err.message : "Authorization not completed yet");
    } finally {
      setBusy(null);
    }
  }

  async function handleCopyUrl() {
    if (!authorizeUrl) return;
    try {
      await navigator.clipboard.writeText(authorizeUrl);
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    } catch {
      // Clipboard API may be unavailable in non-secure contexts
    }
  }

  return (
    <div className="flex flex-col gap-3">
      <label className="flex flex-col gap-1 text-xs text-muted">
        API Key (leave blank to keep existing / .env)
        <input
          type="password"
          className={inputCls}
          placeholder="LASTFM_API_KEY"
          value={apiKey}
          onChange={(e) => onApiKeyChange(e.target.value)}
        />
      </label>
      <label className="flex flex-col gap-1 text-xs text-muted">
        API Secret (required for private profiles &amp; browser login)
        <input
          type="password"
          className={inputCls}
          placeholder="LASTFM_API_SECRET"
          value={apiSecret}
          onChange={(e) => onApiSecretChange(e.target.value)}
        />
      </label>

      <div className="border border-border-subtle bg-surface-soft p-3 flex flex-col gap-2">
        <div className="flex items-center justify-between gap-2">
          <span className="text-xs font-medium text-ink">Last.fm Browser Authorization</span>
          {!pendingToken && (
            <button
              type="button"
              disabled={busy !== null}
              onClick={handleStartAuth}
              className="px-2.5 py-1 text-xs font-medium border border-accent text-accent bg-accent-soft hover:bg-accent-hover disabled:opacity-50 cursor-pointer"
            >
              {busy === "start" ? "Starting…" : "Authorize with Last.fm →"}
            </button>
          )}
        </div>
        <p className="text-xs text-muted m-0">
          Required for private listening histories. Saves your API Key, Secret, and Session Key
          directly to this connection.
        </p>

        {pendingToken && authorizeUrl && (
          <div className="flex flex-col gap-2 pt-1 border-t border-border-subtle">
            <p className="text-xs text-ink m-0">
              1. Approve ListenLog in the Last.fm browser tab, then click{" "}
              <strong className="font-medium">Complete Authorization</strong>.
            </p>
            <div className="flex flex-wrap items-center gap-2">
              <a
                href={authorizeUrl}
                target="_blank"
                rel="noopener noreferrer"
                className="text-xs text-accent underline underline-offset-2 hover:opacity-80"
              >
                Open Last.fm authorization page ↗
              </a>
              <button
                type="button"
                onClick={handleCopyUrl}
                className="px-2 py-0.5 text-xs border border-border bg-bg text-muted hover:text-ink cursor-pointer"
              >
                {copied ? "Copied" : "Copy link"}
              </button>
            </div>
            <div className="flex items-center gap-2 pt-1">
              <button
                type="button"
                disabled={busy !== null}
                onClick={handleFinishAuth}
                className="px-3 py-1.5 text-xs font-medium border border-accent text-accent bg-accent-soft hover:bg-accent-hover disabled:opacity-50 cursor-pointer"
              >
                {busy === "finish" ? "Completing…" : "Complete Authorization"}
              </button>
              <button
                type="button"
                disabled={busy !== null}
                onClick={() => {
                  setPendingToken(null);
                  setAuthorizeUrl(null);
                  setAuthError(null);
                }}
                className="px-2.5 py-1.5 text-xs border border-border bg-bg text-muted hover:text-ink cursor-pointer"
              >
                Reset
              </button>
            </div>
          </div>
        )}

        {authorizedAccount && (
          <div className="text-xs text-ok font-medium">
            Authorized as {authorizedAccount} — session key saved.
          </div>
        )}
        {authError && <div className="text-xs text-err">{authError}</div>}
      </div>

      <details className="text-xs text-muted">
        <summary className="cursor-pointer hover:text-ink select-none">
          Advanced: paste Session Key manually
        </summary>
        <div className="pt-2">
          <input
            type="password"
            className={inputCls}
            placeholder="LASTFM_SESSION_KEY"
            value={sessionKey}
            onChange={(e) => onSessionKeyChange(e.target.value)}
          />
        </div>
      </details>
    </div>
  );
}
