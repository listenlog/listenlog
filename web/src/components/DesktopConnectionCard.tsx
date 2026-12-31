import { useEffect, useState } from "react";

interface DesktopStatus {
  mode: "local" | "remote";
  db_path: string;
  remote_url: string | null;
  local_url: string;
}

interface TauriInternals {
  invoke: <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
}

function tauriInvoke(): TauriInternals["invoke"] | null {
  const w = window as unknown as { __TAURI_INTERNALS__?: TauriInternals };
  return typeof w.__TAURI_INTERNALS__?.invoke === "function"
    ? w.__TAURI_INTERNALS__.invoke
    : null;
}

export function DesktopConnectionCard() {
  const invoke = tauriInvoke();
  const [status, setStatus] = useState<DesktopStatus | null>(null);
  const [remoteInput, setRemoteInput] = useState("");
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!invoke) return;
    invoke<DesktopStatus>("desktop_get_status")
      .then((s) => {
        setStatus(s);
        setRemoteInput(s.remote_url ?? "");
      })
      .catch(() => {});
  }, [invoke]);

  if (!invoke || !status) return null;

  async function switchToLocal() {
    if (!invoke) return;
    setBusy(true);
    setErr(null);
    try {
      await invoke("desktop_set_local", { dbPath: null });
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e));
      setBusy(false);
    }
  }

  async function switchToRemote(e: React.FormEvent) {
    e.preventDefault();
    if (!invoke || !remoteInput.trim()) return;
    setBusy(true);
    setErr(null);
    try {
      await invoke("desktop_set_remote", { remoteUrl: remoteInput.trim() });
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e));
      setBusy(false);
    }
  }

  return (
    <section className="p-5 panel flex flex-col gap-3">
      <div className="flex items-center justify-between gap-2 flex-wrap">
        <div>
          <h2 className="section-label m-0">Desktop Connection Mode</h2>
          <p className="text-xs text-muted m-0 mt-1">
            Explore your local SQLite library or connect directly to a self-hosted / remote
            ListenLog server.
          </p>
        </div>
        <span
          className={`text-xs px-2 py-0.5 border ${
            status.mode === "local"
              ? "border-ok-border bg-ok-soft text-ok"
              : "border-accent-border bg-accent-soft text-accent"
          }`}
        >
          {status.mode === "local" ? "Local Library" : "Remote Server"}
        </span>
      </div>

      <div className="p-3 bg-bg border border-border-subtle text-xs tabular text-muted">
        {status.mode === "local" ? (
          <span>Local database: {status.db_path}</span>
        ) : (
          <span>Connected to: {status.remote_url}</span>
        )}
      </div>

      <form className="flex flex-wrap gap-2 items-center" onSubmit={switchToRemote}>
        <input
          className="flex-1 min-w-[240px] px-3 py-1.5 bg-bg border border-border text-ink tabular text-xs focus:outline-none focus:border-accent"
          placeholder="https://listenlog.example.com"
          value={remoteInput}
          onChange={(e) => setRemoteInput(e.target.value)}
        />
        <button
          type="submit"
          disabled={busy || !remoteInput.trim()}
          className="px-3 py-1.5 text-xs font-medium border border-accent text-accent bg-accent-soft hover:bg-accent-hover disabled:opacity-50 cursor-pointer"
        >
          Connect to Remote
        </button>
        {status.mode === "remote" && (
          <button
            type="button"
            disabled={busy}
            onClick={() => void switchToLocal()}
            className="px-3 py-1.5 text-xs border border-border bg-surface-alt text-ink hover:border-accent cursor-pointer"
          >
            Switch to Local
          </button>
        )}
      </form>
      {err && <div className="text-xs text-err">{err}</div>}
    </section>
  );
}
