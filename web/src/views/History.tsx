import { useEffect, useRef, useState } from "react";
import { useInfiniteQuery } from "@tanstack/react-query";
import { useSearch } from "@tanstack/react-router";
import { useVirtualizer } from "@tanstack/react-virtual";
import { api, fmtMs, fmtNum, fmtTime, fmtUtc } from "../api/client";
import { ProvenanceDrawer } from "../components/ProvenanceDrawer";
import { SkeletonRows } from "../components/Skeleton";
import { SourceBadge, sourceLabel } from "../components/SourceBadge";
import type { SourceKind } from "../generated/SourceKind";
import { usePrefs } from "../state/prefs";

const SOURCES: Array<SourceKind | ""> = [
  "",
  "spotify_extended",
  "spotify_standard",
  "yt_music",
  "lastfm",
  "listenbrainz",
  "koito",
  "scrobble_api",
];

export interface HistorySearchParams {
  q?: string;
  source?: SourceKind;
  from?: string;
  to?: string;
}

export function History() {
  const { timeMode } = usePrefs();
  const urlSearch = useSearch({ strict: false }) as HistorySearchParams;

  const [qInput, setQInput] = useState(urlSearch.q ?? "");
  const [debouncedQ, setDebouncedQ] = useState(urlSearch.q ?? "");
  const [source, setSource] = useState<SourceKind | "">(urlSearch.source ?? "");
  const [from, setFrom] = useState(urlSearch.from ?? "");
  const [to, setTo] = useState(urlSearch.to ?? "");
  const [sort, setSort] = useState<"started_at_desc" | "started_at_asc">("started_at_desc");
  const [selectedId, setSelectedId] = useState<number | null>(null);

  useEffect(() => {
    setQInput(urlSearch.q ?? "");
    setDebouncedQ(urlSearch.q ?? "");
    setSource(urlSearch.source ?? "");
    setFrom(urlSearch.from ?? "");
    setTo(urlSearch.to ?? "");
  }, [urlSearch.q, urlSearch.source, urlSearch.from, urlSearch.to]);

  const searchRef = useRef<HTMLInputElement>(null);
  const parentRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const t = setTimeout(() => setDebouncedQ(qInput.trim()), 200);
    return () => clearTimeout(t);
  }, [qInput]);

  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      if (e.key === "/" && !e.metaKey && !e.ctrlKey && !e.altKey) {
        const tag = (e.target as HTMLElement | null)?.tagName;
        if (tag !== "INPUT" && tag !== "TEXTAREA" && tag !== "SELECT") {
          e.preventDefault();
          searchRef.current?.focus();
        }
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const query = useInfiniteQuery({
    queryKey: ["listens", debouncedQ, source, from, to, sort],
    initialPageParam: undefined as string | undefined,
    queryFn: ({ pageParam }) =>
      api.listens({
        cursor: pageParam,
        limit: 100,
        sort,
        q: debouncedQ || undefined,
        source,
        from: from || undefined,
        to: to || undefined,
      }),
    getNextPageParam: (last) => (last.has_more ? (last.next_cursor ?? undefined) : undefined),
  });

  const rows = query.data?.pages.flatMap((p) => p.items) ?? [];

  const virtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => parentRef.current,
    estimateSize: () => 40,
    overscan: 16,
  });

  const virtualItems = virtualizer.getVirtualItems();
  const lastIndex = virtualItems[virtualItems.length - 1]?.index ?? -1;

  useEffect(() => {
    if (lastIndex >= rows.length - 20 && query.hasNextPage && !query.isFetchingNextPage) {
      void query.fetchNextPage();
    }
  }, [lastIndex, rows.length, query]);

  const hasFilters = Boolean(qInput || source || from || to);

  return (
    <div className="flex flex-col gap-3 flex-1 min-h-0">
      <div className="p-3 panel flex items-center gap-2 flex-wrap shrink-0">
        <input
          ref={searchRef}
          className="px-3 py-1.5 bg-bg border border-border text-ink text-sm min-w-[240px] flex-1 max-w-sm focus:outline-none focus:border-accent"
          placeholder="Search artist, track, or album... (/)"
          value={qInput}
          onChange={(e) => setQInput(e.target.value)}
        />
        <select
          className="px-2.5 py-1.5 bg-bg border border-border text-ink text-sm focus:outline-none focus:border-accent"
          value={source}
          onChange={(e) => setSource(e.target.value as SourceKind | "")}
        >
          {SOURCES.map((s) => (
            <option key={s || "all"} value={s}>
              {s ? sourceLabel(s, "detail") : "All sources"}
            </option>
          ))}
        </select>
        <input
          type="date"
          aria-label="From date"
          className="px-2.5 py-1.5 bg-bg border border-border text-ink tabular text-xs focus:outline-none focus:border-accent"
          value={from}
          onChange={(e) => setFrom(e.target.value)}
        />
        <input
          type="date"
          aria-label="To date"
          className="px-2.5 py-1.5 bg-bg border border-border text-ink tabular text-xs focus:outline-none focus:border-accent"
          value={to}
          onChange={(e) => setTo(e.target.value)}
        />
        <button
          type="button"
          className="px-2.5 py-1.5 text-xs border border-border bg-surface-alt text-muted hover:text-ink hover:border-accent cursor-pointer"
          onClick={() =>
            setSort((s) => (s === "started_at_desc" ? "started_at_asc" : "started_at_desc"))
          }
        >
          {sort === "started_at_desc" ? "Newest ↓" : "Oldest ↑"}
        </button>
        {hasFilters && (
          <button
            type="button"
            className="px-2.5 py-1.5 text-xs border border-border text-muted hover:text-ink hover:border-accent cursor-pointer"
            onClick={() => {
              setQInput("");
              setDebouncedQ("");
              setSource("");
              setFrom("");
              setTo("");
            }}
          >
            Clear
          </button>
        )}
        <div className="flex-1" />
        <span className="tabular text-xs text-muted">
          {fmtNum(rows.length)} loaded{query.isFetchingNextPage ? " · loading..." : ""}
        </span>
      </div>

      <div ref={parentRef} className="flex-1 min-h-0 overflow-auto panel">
        <div className="sticky top-0 z-10 grid grid-cols-[160px_1.4fr_1.1fr_1fr_72px_200px] items-center px-3 h-9 bg-surface-alt border-b border-border text-xs font-medium text-muted">
          <span>Played ({timeMode.toUpperCase()})</span>
          <span>Track</span>
          <span>Artist</span>
          <span>Album</span>
          <span>Length</span>
          <span>Source</span>
        </div>
        {query.isLoading ? (
          <div className="p-3">
            <SkeletonRows rows={12} cols={6} />
          </div>
        ) : rows.length === 0 ? (
          <div className="p-8 text-center text-sm text-muted">
            No plays match the current filters.
          </div>
        ) : (
          <div style={{ height: virtualizer.getTotalSize(), position: "relative" }}>
            {virtualItems.map((vi) => {
              const item = rows[vi.index];
              if (!item) return null;
              const l = item.listen;
              return (
                <div
                  key={l.id}
                  className="grid grid-cols-[160px_1.4fr_1.1fr_1fr_72px_200px] items-center px-3 border-b border-border-subtle text-sm hover:bg-accent-soft cursor-pointer"
                  style={{
                    position: "absolute",
                    top: 0,
                    left: 0,
                    width: "100%",
                    height: vi.size,
                    transform: `translateY(${vi.start}px)`,
                  }}
                  onClick={() => setSelectedId(l.id)}
                >
                  <span
                    className="tabular text-xs truncate pr-2 text-muted"
                    title={fmtUtc(l.started_at_utc)}
                  >
                    {fmtTime(l.started_at_utc, timeMode)}
                  </span>
                  <span className="truncate pr-2 font-medium">{l.track}</span>
                  <span className="truncate pr-2 text-muted">{l.artist}</span>
                  <span className="truncate pr-2 text-muted">{l.album ?? "—"}</span>
                  <span className="tabular text-xs text-muted">{fmtMs(l.ms_played)}</span>
                  <span className="flex items-center gap-1.5 min-w-0">
                    <SourceBadge source={l.primary_source} mode="detail" />
                    {l.source_count > 1 && (
                      <span className="px-1.5 py-0.5 text-xs border border-ok-border text-ok tabular shrink-0">
                        +{l.source_count - 1}
                      </span>
                    )}
                  </span>
                </div>
              );
            })}
          </div>
        )}
      </div>

      <ProvenanceDrawer selectedId={selectedId} onClose={() => setSelectedId(null)} />
    </div>
  );
}
