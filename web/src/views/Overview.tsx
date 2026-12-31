import { useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { api, fmtDurationHours, fmtNum, fmtUtc } from "../api/client";
import { MonthlyTimelineChart } from "../components/MonthlyTimelineChart";
import { SkeletonLine } from "../components/Skeleton";
import { SourceBadge, sourceColorVar } from "../components/SourceBadge";
import { TimeRangeBar, resolveTimeRange, type TimePreset } from "../components/TimeRangeBar";
import type { SourceKind } from "../generated/SourceKind";
import { asTimePreset, usePrefs } from "../state/prefs";

interface RolledSource {
  key: string;
  iconSource: SourceKind;
  raw_events: number;
  primary_listens: number;
}

export function Overview() {
  const navigate = useNavigate();
  const { defaultRange } = usePrefs();
  const [preset, setPreset] = useState<TimePreset>(() => asTimePreset(defaultRange));
  const range = useMemo(() => resolveTimeRange(preset), [preset]);

  const allStats = useQuery({
    queryKey: ["stats", "bounds"],
    queryFn: () => api.stats({ top: 1 }),
  });

  const { data, isLoading, error } = useQuery({
    queryKey: ["stats", range.from ?? "", range.to ?? ""],
    queryFn: () => api.stats({ from: range.from, to: range.to, top: 10 }),
  });
  const availableYears = useMemo(() => {
    const earliest = allStats.data?.earliest_utc;
    const latest = allStats.data?.latest_utc;
    if (!earliest || !latest) return [];
    const out: number[] = [];
    for (let y = new Date(latest * 1000).getUTCFullYear(); y >= new Date(earliest * 1000).getUTCFullYear(); y--) out.push(y);
    return out;
  }, [allStats.data]);

  const rolledSources = useMemo<RolledSource[]>(() => {
    if (!data) return [];
    const map = new Map<string, RolledSource>();
    for (const s of data.sources) {
      const key =
        s.source === "spotify_extended" || s.source === "spotify_standard" ? "spotify" : s.source;
      const existing = map.get(key);
      if (existing) {
        existing.raw_events += s.raw_events;
        existing.primary_listens += s.primary_listens;
      } else {
        map.set(key, {
          key,
          iconSource: key === "spotify" ? "spotify_extended" : s.source,
          raw_events: s.raw_events,
          primary_listens: s.primary_listens,
        });
      }
    }
    return Array.from(map.values()).sort((a, b) => b.primary_listens - a.primary_listens);
  }, [data]);

  function openHistory(search: { q?: string; source?: SourceKind; from?: string; to?: string }) {
    void navigate({ to: "/history", search });
  }

  if (isLoading) {
    return (
      <div className="flex flex-col gap-4" role="status" aria-label="Loading library overview">
        <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-5 gap-3">
          {Array.from({ length: 5 }).map((_, i) => (
            <div key={i} className="p-3.5 panel flex flex-col gap-2">
              <SkeletonLine className="h-3.5 w-24" />
              <SkeletonLine className="h-7 w-28" />
            </div>
          ))}
        </div>
        <div className="panel p-4 flex flex-col gap-3">
          <SkeletonLine className="h-4 w-44" />
          <SkeletonLine className="h-44 w-full" />
        </div>
      </div>
    );
  }

  if (error || !data) {
    return (
      <div className="p-4 panel border-err text-err text-sm">
        {error instanceof Error ? error.message : "Failed to load stats"}
      </div>
    );
  }

  const maxArtistPlays = data.top_artists[0]?.play_count ?? 1;
  const maxTrackPlays = data.top_tracks[0]?.play_count ?? 1;
  const totalPrimary = rolledSources.reduce((acc, s) => acc + s.primary_listens, 0) || 1;
  const mergedCount = Math.max(0, data.raw_events - data.canonical_listens);
  const daysTotal = data.total_ms_played / 86_400_000;

  return (
    <div className="flex flex-col gap-4">
      <div className="flex items-center justify-between gap-3 flex-wrap">
        <TimeRangeBar value={preset} onChange={setPreset} years={availableYears} />
        <span className="tabular text-xs text-muted">
          {fmtUtc(data.earliest_utc).slice(0, 10)} → {fmtUtc(data.latest_utc).slice(0, 10)}
        </span>
      </div>

      <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-5 gap-3">
        <div className="p-3.5 panel">
          <div className="section-label">Unique Listens</div>
          <div className="tabular text-2xl font-semibold mt-1">{fmtNum(data.canonical_listens)}</div>
          <div className="tabular text-xs text-muted mt-0.5">{fmtNum(data.raw_events)} raw events</div>
        </div>
        <div className="p-3.5 panel">
          <div className="section-label">Listening Time</div>
          <div className="tabular text-2xl font-semibold mt-1">
            {fmtDurationHours(data.total_ms_played)}
          </div>
          <div className="tabular text-xs text-muted mt-0.5">{daysTotal.toFixed(1)} full days</div>
        </div>
        <div className="p-3.5 panel">
          <div className="section-label">Unique Artists</div>
          <div className="tabular text-2xl font-semibold mt-1">{fmtNum(data.unique_artists)}</div>
          <div className="tabular text-xs text-muted mt-0.5">
            {fmtNum(data.unique_tracks)} unique tracks
          </div>
        </div>
        <div className="p-3.5 panel">
          <div className="section-label">Duplicates Merged</div>
          <div className="tabular text-2xl font-semibold mt-1">
            {(data.dedupe_ratio * 100).toFixed(1)}%
          </div>
          <div className="tabular text-xs text-muted mt-0.5">{fmtNum(mergedCount)} overlaps</div>
        </div>
        <div className="p-3.5 panel">
          <div className="section-label">Active Sources</div>
          <div className="tabular text-2xl font-semibold mt-1">{rolledSources.length}</div>
          <div className="tabular text-xs text-muted mt-0.5">
            {data.sources.length} raw streams
          </div>
        </div>
      </div>

      <section className="p-4 panel">
        <h2 className="section-label mb-3 mt-0">Monthly Activity by Source</h2>
        <MonthlyTimelineChart
          buckets={data.monthly_coverage}
          onSelectMonth={(month) => openHistory({ from: `${month}-01`, to: `${month}-31` })}
        />
      </section>

      <div className="grid grid-cols-1 lg:grid-cols-3 gap-4">
        <section className="p-4 panel">
          <h2 className="section-label mb-3 mt-0">By Source</h2>
          <div className="flex flex-col divide-y divide-border-subtle">
            {rolledSources.map((s) => {
              const share = (s.primary_listens / totalPrimary) * 100;
              return (
                <button
                  key={s.key}
                  type="button"
                  onClick={() => openHistory({ source: s.iconSource })}
                  className="py-2.5 px-1.5 flex flex-col gap-1.5 text-left hover:bg-surface-alt cursor-pointer transition-colors"
                >
                  <div className="flex items-center justify-between gap-2">
                    <SourceBadge source={s.iconSource} mode="overview" />
                    <span className="tabular text-xs text-ink font-medium">
                      {fmtNum(s.primary_listens)}{" "}
                      <span className="text-muted">({share.toFixed(0)}%)</span>
                    </span>
                  </div>
                  <div className="h-1.5 bg-bg overflow-hidden">
                    <div
                      className="h-full"
                      style={{
                        width: `${Math.max(2, share)}%`,
                        backgroundColor: sourceColorVar(s.iconSource),
                      }}
                    />
                  </div>
                </button>
              );
            })}
          </div>
        </section>

        <section className="p-4 panel">
          <h2 className="section-label mb-3 mt-0">Top Artists</h2>
          <div className="flex flex-col divide-y divide-border-subtle text-sm">
            {data.top_artists.map((a, idx) => (
              <button
                key={a.label}
                type="button"
                onClick={() => openHistory({ q: a.label })}
                className="relative py-2 px-2 flex items-center gap-2.5 text-left hover:bg-surface-alt cursor-pointer overflow-hidden"
              >
                <div
                  className="absolute inset-y-0 left-0 bg-accent-soft pointer-events-none"
                  style={{ width: `${(a.play_count / maxArtistPlays) * 100}%` }}
                />
                <span className="tabular text-xs text-muted w-5 shrink-0 relative">
                  {String(idx + 1).padStart(2, "0")}
                </span>
                <span className="truncate flex-1 font-medium relative">{a.label}</span>
                <span className="tabular text-xs text-muted shrink-0 relative">
                  {fmtDurationHours(a.total_ms)}
                </span>
                <span className="tabular text-xs text-ink font-medium w-12 text-right shrink-0 relative">
                  {fmtNum(a.play_count)}
                </span>
              </button>
            ))}
          </div>
        </section>

        <section className="p-4 panel">
          <h2 className="section-label mb-3 mt-0">Top Tracks</h2>
          <div className="flex flex-col divide-y divide-border-subtle text-sm">
            {data.top_tracks.map((t, idx) => (
              <button
                key={`${t.label}-${t.secondary ?? ""}`}
                type="button"
                onClick={() => openHistory({ q: t.label })}
                className="relative py-2 px-2 flex items-center gap-2.5 text-left hover:bg-surface-alt cursor-pointer overflow-hidden"
              >
                <div
                  className="absolute inset-y-0 left-0 bg-accent-soft pointer-events-none"
                  style={{ width: `${(t.play_count / maxTrackPlays) * 100}%` }}
                />
                <span className="tabular text-xs text-muted w-5 shrink-0 relative">
                  {String(idx + 1).padStart(2, "0")}
                </span>
                <div className="min-w-0 flex-1 relative">
                  <div className="truncate font-medium">{t.label}</div>
                  <div className="truncate text-xs text-muted">{t.secondary ?? "—"}</div>
                </div>
                <span className="tabular text-xs text-ink font-medium w-10 text-right shrink-0 relative">
                  {fmtNum(t.play_count)}
                </span>
              </button>
            ))}
          </div>
        </section>
      </div>
    </div>
  );
}
