import { useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { api, fmtNum } from "../api/client";
import { CalendarHeatmap } from "../components/CalendarHeatmap";
import {
  ArtistSparklines,
  CircadianMatrix,
  DiscoveryChart,
} from "../components/InsightsCharts";
import { SkeletonLine } from "../components/Skeleton";
import { TimeRangeBar, resolveTimeRange, type TimePreset } from "../components/TimeRangeBar";
import { asTimePreset, usePrefs } from "../state/prefs";

export function Insights() {
  const navigate = useNavigate();
  const { defaultRange } = usePrefs();
  const [preset, setPreset] = useState<TimePreset>(() => asTimePreset(defaultRange));
  const range = useMemo(() => resolveTimeRange(preset), [preset]);
  const tzOffsetMins = useMemo(() => -new Date().getTimezoneOffset(), []);

  const allStats = useQuery({
    queryKey: ["stats", "bounds"],
    queryFn: () => api.stats({ top: 1 }),
  });

  const { data, isLoading, error } = useQuery({
    queryKey: ["insights", range.from ?? "", range.to ?? "", tzOffsetMins],
    queryFn: () => api.insights({ from: range.from, to: range.to, tzOffsetMins }),
  });

  const availableYears = useMemo(() => {
    const earliest = allStats.data?.earliest_utc;
    const latest = allStats.data?.latest_utc;
    if (!earliest || !latest) return [];
    const y0 = new Date(earliest * 1000).getUTCFullYear();
    const y1 = new Date(latest * 1000).getUTCFullYear();
    const out: number[] = [];
    for (let y = y1; y >= y0; y--) out.push(y);
    return out;
  }, [allStats.data]);

  if (isLoading) {
    return (
      <div className="flex flex-col gap-4" role="status" aria-label="Loading listening insights">
        <div className="grid grid-cols-2 lg:grid-cols-5 gap-3">
          {Array.from({ length: 5 }).map((_, i) => (
            <div key={i} className="p-3.5 panel flex flex-col gap-2">
              <SkeletonLine className="h-3.5 w-24" />
              <SkeletonLine className="h-7 w-28" />
            </div>
          ))}
        </div>
        <div className="p-4 panel">
          <SkeletonLine className="h-44 w-full" />
        </div>
      </div>
    );
  }

  if (error || !data) {
    return (
      <div className="p-4 panel border-err text-err text-sm">
        {error instanceof Error ? error.message : "Failed to load insights"}
      </div>
    );
  }

  const { streaks, sessions, concentration } = data;

  return (
    <div className="flex flex-col gap-4">
      <div className="flex items-center justify-between gap-3 flex-wrap">
        <TimeRangeBar value={preset} onChange={setPreset} years={availableYears} />
        <span className="tabular text-xs text-muted">
          Local TZ offset: {tzOffsetMins >= 0 ? "+" : ""}
          {(tzOffsetMins / 60).toFixed(1)}h · 30m session gap
        </span>
      </div>

      <div className="panel grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-5 divide-y sm:divide-y-0 sm:divide-x divide-border-subtle">
        <div className="px-3.5 py-2.5">
          <div className="section-label">Longest Streak</div>
          <div className="tabular text-xl font-semibold mt-0.5 leading-tight">
            {fmtNum(streaks.longest_days)}d
          </div>
          <div className="tabular text-xs text-muted">
            {fmtNum(streaks.active_days)} active · {streaks.avg_per_active_day.toFixed(1)}/d
          </div>
        </div>
        <div className="px-3.5 py-2.5">
          <div className="section-label">Peak Single Day</div>
          <div className="tabular text-xl font-semibold mt-0.5 leading-tight">
            {fmtNum(streaks.peak_day_count)}
          </div>
          <div className="tabular text-xs text-muted">{streaks.peak_day ?? "—"}</div>
        </div>
        <div className="px-3.5 py-2.5">
          <div className="section-label">Listening Sessions</div>
          <div className="tabular text-xl font-semibold mt-0.5 leading-tight">
            {fmtNum(sessions.session_count)}
          </div>
          <div className="tabular text-xs text-muted">
            avg {sessions.avg_session_mins.toFixed(0)}m ({sessions.avg_listens_per_session.toFixed(1)} plays)
          </div>
        </div>
        <div className="px-3.5 py-2.5">
          <div className="section-label">Longest Session</div>
          <div className="tabular text-xl font-semibold mt-0.5 leading-tight">
            {(sessions.longest_session_mins / 60).toFixed(1)}h
          </div>
          <div className="tabular text-xs text-muted">
            {fmtNum(sessions.longest_session_listens)} consecutive plays
          </div>
        </div>
        <div className="px-3.5 py-2.5">
          <div className="section-label">Skip Rate</div>
          <div className="tabular text-xl font-semibold mt-0.5 leading-tight">
            {sessions.skip_rate !== null ? `${(sessions.skip_rate * 100).toFixed(1)}%` : "—"}
          </div>
          <div className="tabular text-xs text-muted">
            {sessions.known_skip_total > 0
              ? `${fmtNum(sessions.skipped_count)} / ${fmtNum(sessions.known_skip_total)} flagged`
              : "No skip telemetry"}
          </div>
        </div>
      </div>

      <section className="p-4 panel">
        <CircadianMatrix cells={data.circadian} />
      </section>

      <section className="p-4 panel">
        <CalendarHeatmap
          days={data.daily_calendar}
          defaultYear={preset.startsWith("year:") ? Number(preset.slice(5)) : null}
          onSelectDay={(date) => void navigate({ to: "/history", search: { from: date, to: date } })}
        />
      </section>

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
        <section className="p-4 panel flex flex-col gap-4">
          <DiscoveryChart months={data.discovery_monthly} />
          <div className="grid grid-cols-3 gap-2 pt-3 border-t border-border-subtle">
            <div>
              <div className="section-label">Top 10 Artists</div>
              <div className="tabular text-lg font-semibold mt-0.5">
                {(concentration.top10_artist_share * 100).toFixed(1)}%
              </div>
              <div className="text-xs text-muted">of all plays</div>
            </div>
            <div>
              <div className="section-label">Top 50 Artists</div>
              <div className="tabular text-lg font-semibold mt-0.5">
                {(concentration.top50_artist_share * 100).toFixed(1)}%
              </div>
              <div className="text-xs text-muted">of all plays</div>
            </div>
            <div>
              <div className="section-label">Top 10 Tracks</div>
              <div className="tabular text-lg font-semibold mt-0.5">
                {(concentration.top10_track_share * 100).toFixed(1)}%
              </div>
              <div className="text-xs text-muted">of all plays</div>
            </div>
          </div>
        </section>

        <section className="p-4 panel flex flex-col gap-3">
          <div className="flex items-center justify-between">
            <h2 className="section-label m-0">Top Artist Trajectories</h2>
            <span className="tabular text-xs text-muted">
              Last {concentration.sparkline_months.length} mo
            </span>
          </div>
          <ArtistSparklines
            items={concentration.artist_sparklines}
            months={concentration.sparkline_months}
            onSelectArtist={(artist) => void navigate({ to: "/history", search: { q: artist } })}
          />
        </section>
      </div>
    </div>
  );
}
