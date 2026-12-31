import type { SourceKind } from "../generated/SourceKind";

export type SourceDisplayMode = "overview" | "detail";

export function sourceLabel(source: SourceKind, mode: SourceDisplayMode = "detail"): string {
  switch (source) {
    case "spotify_extended":
      return mode === "overview" ? "Spotify" : "Spotify (Extended)";
    case "spotify_standard":
      return mode === "overview" ? "Spotify" : "Spotify (Standard)";
    case "yt_music":
      return "YouTube Music";
    case "lastfm":
      return "Last.fm";
    case "listenbrainz":
      return "ListenBrainz";
    case "koito":
      return "Koito";
    case "scrobble_api":
      return "Live Scrobbler";
  }
}

export function sourceColorVar(source: SourceKind): string {
  switch (source) {
    case "spotify_extended":
    case "spotify_standard":
      return "var(--ll-src-spotify)";
    case "yt_music":
      return "var(--ll-src-yt)";
    case "lastfm":
      return "var(--ll-src-lastfm)";
    case "listenbrainz":
      return "var(--ll-src-lb)";
    case "koito":
      return "var(--ll-src-koito)";
    case "scrobble_api":
      return "var(--ll-src-scrobble)";
  }
}

export function SourceIcon({
  source,
  className = "w-3.5 h-3.5 shrink-0",
}: {
  source: SourceKind;
  className?: string;
}) {
  switch (source) {
    case "spotify_extended":
    case "spotify_standard":
      return (
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" className={className} aria-hidden="true">
          <circle cx="12" cy="12" r="10" />
          <path d="M7.5 10.2c2.8-.9 6.3-.7 9 .6" strokeLinecap="round" />
          <path d="M8.5 13.3c2.3-.7 5-.5 7.2.5" strokeLinecap="round" />
          <path d="M9.6 16.2c1.7-.4 3.6-.3 5.2.4" strokeLinecap="round" />
        </svg>
      );
    case "yt_music":
      return (
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" className={className} aria-hidden="true">
          <circle cx="12" cy="12" r="10" />
          <polygon points="10,8.5 16.5,12 10,15.5" fill="currentColor" stroke="none" />
        </svg>
      );
    case "lastfm":
      return (
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" className={className} aria-hidden="true">
          <path d="M4 15v-3a4 4 0 0 1 8 0v4a4 4 0 0 0 8 0v-2" strokeLinecap="round" />
          <path d="M16 9h4" strokeLinecap="round" />
        </svg>
      );
    case "listenbrainz":
      return (
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" className={className} aria-hidden="true">
          <path d="M4 13a8 8 0 0 1 16 0" strokeLinecap="round" />
          <rect x="3" y="13" width="4" height="6" rx="1.5" />
          <rect x="17" y="13" width="4" height="6" rx="1.5" />
        </svg>
      );
    case "koito":
      return (
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" className={className} aria-hidden="true">
          <circle cx="12" cy="12" r="9" />
          <circle cx="12" cy="12" r="2.5" />
        </svg>
      );
    case "scrobble_api":
      return (
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" className={className} aria-hidden="true">
          <circle cx="12" cy="12" r="2" fill="currentColor" />
          <path d="M8.5 8.5a5 5 0 0 0 0 7" strokeLinecap="round" />
          <path d="M15.5 8.5a5 5 0 0 1 0 7" strokeLinecap="round" />
          <path d="M5.5 5.5a9.2 9.2 0 0 0 0 13" strokeLinecap="round" />
          <path d="M18.5 5.5a9.2 9.2 0 0 1 0 13" strokeLinecap="round" />
        </svg>
      );
  }
}

export function SourceBadge({
  source,
  mode = "detail",
}: {
  source: SourceKind;
  mode?: SourceDisplayMode;
}) {
  const color = sourceColorVar(source);
  return (
    <span className="inline-flex items-center gap-1.5 px-2 py-0.5 text-xs border border-border bg-surface-alt text-ink shrink-0">
      <span style={{ color }} className="inline-flex items-center">
        <SourceIcon source={source} />
      </span>
      <span>{sourceLabel(source, mode)}</span>
    </span>
  );
}
