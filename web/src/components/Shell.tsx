import { useEffect, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Link, Outlet, useNavigate } from "@tanstack/react-router";
import { Button } from "@base-ui/react/button";
import { Dialog } from "@base-ui/react/dialog";
import { api, onAuthRequired } from "../api/client";
import type { NowPlayingState } from "../generated/NowPlayingState";
import { reattachRunningExports } from "../state/exportStore";
import { reattachRunningJobs } from "../state/jobStore";
import { usePrefs } from "../state/prefs";
import { ExportToastStack } from "./ExportToastStack";
import { ShortcutHelp } from "./ShortcutHelp";

const NAV_ITEMS = [
  { to: "/", label: "Overview", key: "1" },
  { to: "/insights", label: "Insights", key: "2" },
  { to: "/history", label: "History", key: "3" },
  { to: "/import", label: "Import & Sync", key: "4" },
  { to: "/export", label: "Export", key: "5" },
] as const;

export function Shell() {
  const qc = useQueryClient();
  const navigate = useNavigate();
  const { theme, toggleTheme, timeMode, toggleTimeMode } = usePrefs();
  const [authOpen, setAuthOpen] = useState(false);
  const [helpOpen, setHelpOpen] = useState(false);
  const [tokenInput, setTokenInput] = useState("");
  const [authErr, setAuthErr] = useState<string | null>(null);
  const [nowPlaying, setNowPlaying] = useState<NowPlayingState | null>(null);

  const health = useQuery({ queryKey: ["health"], queryFn: api.health, refetchInterval: 30_000 });

  useEffect(() => onAuthRequired(() => setAuthOpen(true)), []);

  useEffect(() => {
    void reattachRunningJobs(qc);
    void reattachRunningExports(qc);
  }, [qc]);

  useEffect(() => {
    const es = new EventSource("/api/v1/events", { withCredentials: true });
    es.addEventListener("now_playing", (ev) => {
      try {
        const parsed = JSON.parse((ev as MessageEvent).data) as {
          kind: "now_playing";
        } & NowPlayingState;
        setNowPlaying(parsed);
      } catch {
        // ignore malformed event
      }
    });
    es.addEventListener("scrobble_ingested", () => {
      void qc.invalidateQueries({ queryKey: ["listens"] });
      void qc.invalidateQueries({ queryKey: ["stats"] });
      void qc.invalidateQueries({ queryKey: ["insights"] });
      void qc.invalidateQueries({ queryKey: ["health"] });
    });
    return () => es.close();
  }, [qc]);

  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      if (e.metaKey || e.ctrlKey || e.altKey) return;
      const tag = (e.target as HTMLElement | null)?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
      if (e.key === "?") {
        e.preventDefault();
        setHelpOpen((v) => !v);
        return;
      }
      if (e.key === "6") {
        e.preventDefault();
        void navigate({ to: "/settings" });
        return;
      }
      const match = NAV_ITEMS.find((item) => item.key === e.key);
      if (match) {
        e.preventDefault();
        void navigate({ to: match.to });
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [navigate]);

  async function handleSignIn(e: React.FormEvent) {
    e.preventDefault();
    setAuthErr(null);
    try {
      await api.createSession(tokenInput.trim());
      setTokenInput("");
      setAuthOpen(false);
      await qc.invalidateQueries();
    } catch (err) {
      setAuthErr(err instanceof Error ? err.message : "Sign in failed");
    }
  }

  const navLayout = "px-3 py-1.5 text-sm border-b-2 h-full inline-flex items-center whitespace-nowrap transition-colors";
  const navInactive =
    "font-medium border-transparent text-muted hover:text-ink hover:bg-surface-alt";
  const navActive =
    "font-semibold border-accent text-accent bg-accent-soft";

  return (
    <div className="flex flex-col h-full bg-bg text-ink">
      <header className="flex items-center gap-4 px-4 h-12 bg-surface border-b border-border shrink-0 select-none">
        <Link to="/" className="flex items-center gap-2 text-ink no-underline shrink-0">
          <svg
            viewBox="0 0 24 24"
            className="w-5 h-5 text-accent"
            fill="none"
            stroke="currentColor"
            strokeWidth="2"
            aria-hidden="true"
          >
            <rect x="2.5" y="2.5" width="19" height="19" />
            <path d="M6.5 14v-4M10.5 17V7M14.5 15V9M18 13v-2" strokeLinecap="square" />
          </svg>
          <span className="font-semibold tracking-tight text-sm">ListenLog</span>
        </Link>

        <nav className="flex items-center gap-1 h-full overflow-x-auto" aria-label="Primary">
          {NAV_ITEMS.map((item) => (
            <Link
              key={item.to}
              to={item.to}
              className={navLayout}
              inactiveProps={{ className: navInactive }}
              activeProps={{ className: navActive }}
            >
              {item.label}
            </Link>
          ))}
        </nav>

        <div className="flex-1" />

        {nowPlaying && (
          <div className="hidden xl:flex items-center gap-2 px-2.5 py-1 border border-warn-border bg-warn-soft text-xs">
            <span className="w-2 h-2 rounded-full bg-warn animate-pulse shrink-0" />
            <span className="font-semibold uppercase tracking-wide text-warn">Playing</span>
            <span className="truncate max-w-52 text-ink">
              {nowPlaying.artist} — {nowPlaying.track}
            </span>
          </div>
        )}

        <div className="flex items-center gap-1.5 shrink-0">
          <span
            className={`inline-flex items-center gap-1.5 tabular px-2 py-1 text-xs border ${
              health.isError ? "border-err text-err" : "border-border text-muted"
            }`}
            title={health.isError ? "Server unreachable" : "Connected to ListenLog server"}
          >
            <span
              className={`w-1.5 h-1.5 rounded-full ${health.isError ? "bg-err" : "bg-ok"}`}
            />
            {health.isError ? "Offline" : "Online"}
          </span>

          <Button
            className="tabular px-2 py-1 text-xs border border-border bg-surface-alt text-muted hover:text-ink hover:border-accent cursor-pointer"
            onClick={toggleTimeMode}
            title="Toggle local vs UTC timestamps"
          >
            {timeMode === "local" ? "LOCAL" : "UTC"}
          </Button>

          <Button
            className="px-2 py-1 text-xs border border-border bg-surface-alt text-muted hover:text-ink hover:border-accent cursor-pointer"
            onClick={toggleTheme}
            title="Switch color theme"
          >
            {theme === "dark" ? "Light" : "Dark"}
          </Button>

          <Link
            to="/settings"
            aria-label="Settings"
            title="Settings (6)"
            className="inline-flex items-center justify-center p-1.5 border transition-colors"
            inactiveProps={{
              className:
                "border-border bg-surface-alt text-muted hover:text-ink hover:border-accent",
            }}
            activeProps={{
              className: "border-accent bg-accent-soft text-accent",
            }}
          >
            <svg
              viewBox="0 0 24 24"
              className="w-4 h-4"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.9"
              aria-hidden="true"
            >
              <circle cx="12" cy="12" r="3" />
              <path
                d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33h.08a1.65 1.65 0 0 0 .92-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82v.08a1.65 1.65 0 0 0 1.51.92H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1Z"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            </svg>
          </Link>

          <Button
            className="tabular px-2 py-1 text-xs border border-border bg-surface-alt text-muted hover:text-ink hover:border-accent cursor-pointer"
            onClick={() => setHelpOpen(true)}
            aria-label="Keyboard shortcuts"
            title="Keyboard shortcuts (?)"
          >
            ?
          </Button>
        </div>
      </header>

      <main className="flex-1 min-h-0 overflow-auto p-3.5 flex flex-col gap-3">
        <Outlet />
      </main>

      <ShortcutHelp open={helpOpen} onOpenChange={setHelpOpen} />
      <ExportToastStack />

      <Dialog.Root open={authOpen} onOpenChange={setAuthOpen}>
        <Dialog.Portal>
          <Dialog.Backdrop className="fixed inset-0 bg-backdrop z-50" />
          <Dialog.Popup className="fixed left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 w-full max-w-md panel border-accent p-5 z-50">
            <form className="flex flex-col gap-3" onSubmit={handleSignIn}>
              <div className="flex items-center justify-between">
                <Dialog.Title className="section-label m-0">Sign In</Dialog.Title>
                <span className="tabular text-xs px-2 py-0.5 border border-warn text-warn">
                  401
                </span>
              </div>
              <p className="text-muted text-sm m-0">
                Enter <code className="tabular text-ink">LISTENLOG_API_TOKEN</code> to unlock this
                session.
              </p>
              <input
                type="password"
                className="w-full px-3 py-2 bg-bg border border-border text-ink tabular text-sm focus:outline-none focus:border-accent"
                placeholder="API Token"
                value={tokenInput}
                onChange={(e) => setTokenInput(e.target.value)}
                autoFocus
              />
              {authErr && (
                <div className="text-sm px-2.5 py-1.5 border border-err text-err">{authErr}</div>
              )}
              <div className="flex justify-end">
                <button
                  type="submit"
                  className="px-4 py-2 text-sm font-medium border border-accent text-accent bg-accent-soft hover:bg-accent-hover cursor-pointer"
                >
                  Sign In
                </button>
              </div>
            </form>
          </Dialog.Popup>
        </Dialog.Portal>
      </Dialog.Root>
    </div>
  );
}
