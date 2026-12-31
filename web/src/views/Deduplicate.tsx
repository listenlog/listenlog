import { useEffect, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { api, fmtNum, fmtTime } from "../api/client";
import { DedupeDiagnostics } from "../components/DedupeDiagnostics";
import {
  DedupeProfileCards,
  type DedupeFormState,
} from "../components/DedupeProfileCards";
import { ManualOverridesPanel } from "../components/ManualOverridesPanel";
import { SourceBadge } from "../components/SourceBadge";
import type { DedupeReport } from "../generated/DedupeReport";
import { usePrefs } from "../state/prefs";

export function Deduplicate() {
  const qc = useQueryClient();
  const { timeMode } = usePrefs();
  const [form, setForm] = useState<DedupeFormState>({
    windowSecs: 180,
    graceSecs: 60,
    sameSourceSecs: 5,
    coalesceSecs: 0,
    fuzzy: false,
    fuzzyThreshold: 0.88,
  });
  const [hydrated, setHydrated] = useState(false);
  const [saveDefaults, setSaveDefaults] = useState(true);
  const [report, setReport] = useState<DedupeReport | null>(null);
  const [busy, setBusy] = useState(false);
  const [errMsg, setErrMsg] = useState<string | null>(null);
  const [splitNotice, setSplitNotice] = useState<string | null>(null);

  const savedCfg = useQuery({ queryKey: ["dedupe-config"], queryFn: api.dedupeConfig });
  const health = useQuery({ queryKey: ["health"], queryFn: api.health });

  useEffect(() => {
    if (savedCfg.data && !hydrated) {
      setForm({
        windowSecs: savedCfg.data.window_secs,
        graceSecs: savedCfg.data.grace_secs,
        sameSourceSecs: savedCfg.data.same_source_secs,
        coalesceSecs: savedCfg.data.coalesce_paused_secs,
        fuzzy: savedCfg.data.fuzzy_enabled,
        fuzzyThreshold: savedCfg.data.fuzzy_threshold,
      });
      setHydrated(true);
    }
  }, [savedCfg.data, hydrated]);

  async function run(apply: boolean) {
    setBusy(true);
    setErrMsg(null);
    setSplitNotice(null);
    const payload = {
      window_secs: form.windowSecs,
      grace_secs: form.graceSecs,
      same_source_secs: form.sameSourceSecs,
      coalesce_paused_secs: form.coalesceSecs,
      fuzzy: form.fuzzy,
      fuzzy_threshold: form.fuzzyThreshold,
      save_defaults: saveDefaults,
    };
    try {
      const res = apply ? await api.dedupeApply(payload) : await api.dedupePreview(payload);
      setReport(res);
      if (apply) {
        await Promise.all([
          qc.invalidateQueries({ queryKey: ["dedupe-config"] }),
          qc.invalidateQueries({ queryKey: ["health"] }),
          qc.invalidateQueries({ queryKey: ["stats"] }),
          qc.invalidateQueries({ queryKey: ["insights"] }),
          qc.invalidateQueries({ queryKey: ["listens"] }),
        ]);
      }
    } catch (err) {
      setErrMsg(err instanceof Error ? err.message : "Deduplication failed");
    } finally {
      setBusy(false);
    }
  }

  async function handleQuickSplit(aRaw: number, bRaw: number) {
    if (!aRaw || !bRaw || aRaw === bRaw) return;
    const [a, b] = aRaw < bRaw ? [aRaw, bRaw] : [bRaw, aRaw];
    await api.createOverride({ raw_event_id_a: a, raw_event_id_b: b, action: "force_split" });
    await qc.invalidateQueries({ queryKey: ["overrides"] });
    setSplitNotice(`Saved "Keep Separate" rule (#${a}, #${b}). Click Preview or Apply to refresh.`);
  }

  const currentListens = health.data?.listen_count ?? null;
  const deltaListens =
    report && currentListens !== null ? report.canonical_listens - currentListens : null;

  return (
    <div className="flex flex-col gap-4">
      <section className="p-5 panel flex flex-col gap-4">
        <div>
          <h2 className="section-label m-0">Deduplication &amp; Merge Rules</h2>
          <p className="text-xs text-muted m-0 mt-1">
            Raw source records are never modified or deleted. Preview any profile safely before
            rebuilding your canonical listening history.
          </p>
        </div>

        <DedupeProfileCards state={form} onChange={setForm} />

        <div className="flex flex-wrap items-center gap-3 pt-2 border-t border-border-subtle">
          <label className="flex items-center gap-2 text-xs text-ink cursor-pointer">
            <input
              type="checkbox"
              checked={saveDefaults}
              onChange={(e) => setSaveDefaults(e.target.checked)}
            />
            <span>Remember these rules for future imports &amp; syncs</span>
          </label>
          <div className="flex-1" />
          <button
            type="button"
            className="px-3.5 py-1.5 text-xs font-medium border border-accent text-accent bg-accent-soft hover:bg-accent-hover disabled:opacity-40 cursor-pointer"
            disabled={busy}
            onClick={() => void run(false)}
          >
            {busy ? "Calculating..." : "Preview Impact"}
          </button>
          <button
            type="button"
            className="px-3.5 py-1.5 text-xs font-medium border border-warn text-warn bg-warn-soft hover:bg-warn-hover disabled:opacity-40 cursor-pointer"
            disabled={busy}
            onClick={() => void run(true)}
          >
            Apply &amp; Rebuild
          </button>
        </div>
        {errMsg && <div className="text-xs text-err">{errMsg}</div>}
      </section>

      {report && (
        <section className="p-5 panel flex flex-col gap-4">
          <div className="p-3.5 bg-bg border border-border flex items-center justify-between gap-3 flex-wrap">
            <div className="flex flex-col gap-0.5">
              <span className="section-label">
                {report.dry_run ? "Dry-Run Preview (Not Yet Applied)" : "Rebuild Applied"}
              </span>
              <span className="tabular text-sm text-ink">
                <strong>{fmtNum(report.raw_events_scanned)}</strong> raw events →{" "}
                <strong>{fmtNum(report.canonical_listens)}</strong> unique listens (
                <span className="text-ok">{fmtNum(report.duplicates_merged)} merged</span>)
              </span>
            </div>
            {report.dry_run && deltaListens !== null && (
              <span
                className={`tabular text-xs px-2.5 py-1 border ${
                  deltaListens === 0
                    ? "border-border text-muted"
                    : deltaListens < 0
                      ? "border-ok text-ok bg-ok-soft"
                      : "border-warn text-warn bg-warn-soft"
                }`}
              >
                {deltaListens === 0
                  ? "No change vs. current library"
                  : `${deltaListens > 0 ? "+" : ""}${fmtNum(deltaListens)} listens vs. current`}
              </span>
            )}
          </div>

          <DedupeDiagnostics
            reasonCounts={report.reason_counts}
            deltaHistogram={report.delta_histogram}
          />

          {splitNotice && (
            <div className="p-2.5 bg-bg border border-ok text-ok text-xs">{splitNotice}</div>
          )}

          {report.samples.length > 0 && (
            <div className="flex flex-col gap-2">
              <div className="section-label">Sample Merged Pairs ({report.samples.length})</div>
              <div className="flex flex-col divide-y divide-border-subtle border border-border bg-bg">
                {report.samples.map((s, i) => (
                  <div
                    key={i}
                    className="px-3 py-2.5 flex items-center justify-between gap-3 flex-wrap text-xs"
                  >
                    <div className="flex flex-col gap-1 min-w-0">
                      <div className="text-sm text-ink font-medium truncate">
                        {s.track} <span className="text-muted font-normal">— {s.artist}</span>
                      </div>
                      <div className="flex items-center gap-2 flex-wrap tabular text-muted">
                        <SourceBadge source={s.primary_source} mode="detail" />
                        <span>{fmtTime(s.primary_started_at_utc, timeMode)}</span>
                        <span>↔</span>
                        <SourceBadge source={s.merged_source} mode="detail" />
                        <span>{fmtTime(s.merged_started_at_utc, timeMode)}</span>
                        <span className="text-accent">
                          Δ {s.delta_secs >= 0 ? `+${s.delta_secs}` : s.delta_secs}s ·{" "}
                          {s.match_reason}
                        </span>
                      </div>
                    </div>
                    {s.primary_raw_id > 0 && s.merged_raw_id > 0 && (
                      <button
                        type="button"
                        className="px-2.5 py-1 text-xs border border-warn text-warn hover:bg-warn-soft cursor-pointer shrink-0"
                        onClick={() => void handleQuickSplit(s.primary_raw_id, s.merged_raw_id)}
                      >
                        Keep Separate
                      </button>
                    )}
                  </div>
                ))}
              </div>
            </div>
          )}
        </section>
      )}

      <ManualOverridesPanel />
    </div>
  );
}
