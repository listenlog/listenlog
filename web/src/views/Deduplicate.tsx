import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { api, fmtNum } from "../api/client";
import { DedupeDiagnostics } from "../components/DedupeDiagnostics";
import { ManualOverridesPanel } from "../components/ManualOverridesPanel";
import { SourceBadge } from "../components/SourceBadge";
import type { DedupeReport } from "../generated/DedupeReport";

type PresetId = "strict" | "balanced" | "aggressive";

const PRESETS: Record<
  PresetId,
  {
    label: string;
    windowSecs: number;
    graceSecs: number;
    sameSourceSecs: number;
    coalesceSecs: number;
    fuzzy: boolean;
    fuzzyThreshold: number;
  }
> = {
  strict: { label: "Strict", windowSecs: 60, graceSecs: 30, sameSourceSecs: 5, coalesceSecs: 0, fuzzy: false, fuzzyThreshold: 0.92 },
  balanced: { label: "Balanced (Default)", windowSecs: 180, graceSecs: 60, sameSourceSecs: 5, coalesceSecs: 0, fuzzy: false, fuzzyThreshold: 0.88 },
  aggressive: { label: "Aggressive + Fuzzy", windowSecs: 240, graceSecs: 90, sameSourceSecs: 5, coalesceSecs: 300, fuzzy: true, fuzzyThreshold: 0.88 },
};

export function Deduplicate() {
  const qc = useQueryClient();
  const [windowSecs, setWindowSecs] = useState(180);
  const [graceSecs, setGraceSecs] = useState(60);
  const [sameSourceSecs, setSameSourceSecs] = useState(5);
  const [coalesceSecs, setCoalesceSecs] = useState(0);
  const [fuzzy, setFuzzy] = useState(false);
  const [fuzzyThreshold, setFuzzyThreshold] = useState(0.88);
  const [saveDefaults, setSaveDefaults] = useState(false);
  const [report, setReport] = useState<DedupeReport | null>(null);
  const [busy, setBusy] = useState(false);
  const [errMsg, setErrMsg] = useState<string | null>(null);
  const [splitNotice, setSplitNotice] = useState<string | null>(null);

  function applyPreset(id: PresetId) {
    const p = PRESETS[id];
    setWindowSecs(p.windowSecs);
    setGraceSecs(p.graceSecs);
    setSameSourceSecs(p.sameSourceSecs);
    setCoalesceSecs(p.coalesceSecs);
    setFuzzy(p.fuzzy);
    setFuzzyThreshold(p.fuzzyThreshold);
  }

  async function run(apply: boolean) {
    setBusy(true);
    setErrMsg(null);
    setSplitNotice(null);
    const payload = {
      window_secs: windowSecs,
      grace_secs: graceSecs,
      same_source_secs: sameSourceSecs,
      coalesce_paused_secs: coalesceSecs,
      fuzzy,
      fuzzy_threshold: fuzzyThreshold,
      save_defaults: saveDefaults,
    };
    try {
      const res = apply ? await api.dedupeApply(payload) : await api.dedupePreview(payload);
      setReport(res);
      if (apply) {
        await qc.invalidateQueries({ queryKey: ["stats"] });
        await qc.invalidateQueries({ queryKey: ["insights"] });
        await qc.invalidateQueries({ queryKey: ["listens"] });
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
    setSplitNotice(`Added force_split rule (#${a}, #${b}). Re-run Preview or Apply to update.`);
  }

  return (
    <div className="flex flex-col gap-4">
      <section className="p-4 panel flex flex-col gap-4">
        <div className="flex items-center justify-between gap-3 flex-wrap">
          <h2 className="section-label m-0">Deduplication Parameters</h2>
          <div className="inline-flex">
            {(Object.keys(PRESETS) as PresetId[]).map((id, idx) => (
              <button
                key={id}
                type="button"
                onClick={() => applyPreset(id)}
                className={`px-2.5 py-1 text-xs border border-border bg-surface-alt text-muted hover:text-ink hover:border-accent cursor-pointer ${
                  idx > 0 ? "-ml-px" : ""
                }`}
              >
                {PRESETS[id].label}
              </button>
            ))}
          </div>
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-3 text-xs">
          <label className="flex flex-col gap-1.5 p-2.5 bg-bg border border-border-subtle">
            <div className="flex justify-between">
              <span className="text-muted">Match Window</span>
              <span className="tabular text-ink font-medium">{windowSecs}s</span>
            </div>
            <input type="range" min={15} max={600} step={15} value={windowSecs} onChange={(e) => setWindowSecs(Number(e.target.value))} />
          </label>
          <label className="flex flex-col gap-1.5 p-2.5 bg-bg border border-border-subtle">
            <div className="flex justify-between">
              <span className="text-muted">Interval Grace</span>
              <span className="tabular text-ink font-medium">{graceSecs}s</span>
            </div>
            <input type="range" min={0} max={180} step={5} value={graceSecs} onChange={(e) => setGraceSecs(Number(e.target.value))} />
          </label>
          <label className="flex flex-col gap-1.5 p-2.5 bg-bg border border-border-subtle">
            <div className="flex justify-between">
              <span className="text-muted">Same-Source Guard</span>
              <span className="tabular text-ink font-medium">{sameSourceSecs}s</span>
            </div>
            <input type="range" min={0} max={60} step={1} value={sameSourceSecs} onChange={(e) => setSameSourceSecs(Number(e.target.value))} />
          </label>
          <label className="flex flex-col gap-1.5 p-2.5 bg-bg border border-border-subtle">
            <div className="flex justify-between">
              <span className="text-muted">Coalesce Paused Gap</span>
              <span className="tabular text-ink font-medium">{coalesceSecs}s</span>
            </div>
            <input type="range" min={0} max={600} step={30} value={coalesceSecs} onChange={(e) => setCoalesceSecs(Number(e.target.value))} />
          </label>
        </div>

        <div className="flex flex-wrap items-center gap-4 text-sm">
          <label className="flex items-center gap-2 cursor-pointer">
            <input type="checkbox" checked={fuzzy} onChange={(e) => setFuzzy(e.target.checked)} />
            <span>Fuzzy track matching</span>
          </label>
          {fuzzy && (
            <label className="flex items-center gap-2 text-xs text-muted">
              Threshold
              <input
                type="number"
                step="0.01"
                min="0.5"
                max="1"
                className="px-2.5 py-1 bg-bg border border-border text-ink tabular text-xs w-20"
                value={fuzzyThreshold}
                onChange={(e) => setFuzzyThreshold(Number(e.target.value))}
              />
            </label>
          )}
          <label className="flex items-center gap-2 cursor-pointer">
            <input type="checkbox" checked={saveDefaults} onChange={(e) => setSaveDefaults(e.target.checked)} />
            <span>Save as database defaults</span>
          </label>
          <div className="flex-1" />
          <button
            type="button"
            className="px-3.5 py-1.5 text-xs font-medium border border-accent text-accent bg-accent/10 hover:bg-accent/20 disabled:opacity-40 cursor-pointer"
            disabled={busy}
            onClick={() => void run(false)}
          >
            {busy ? "Running..." : "Preview Dry-Run"}
          </button>
          <button
            type="button"
            className="px-3.5 py-1.5 text-xs font-medium border border-warn text-warn bg-warn/10 hover:bg-warn/20 disabled:opacity-40 cursor-pointer"
            disabled={busy}
            onClick={() => void run(true)}
          >
            Apply Rebuild
          </button>
        </div>
        {errMsg && <div className="text-xs text-err">{errMsg}</div>}
      </section>

      {report && (
        <section className="p-4 panel flex flex-col gap-4">
          <div className="flex justify-between items-center gap-2 flex-wrap">
            <h2 className="section-label m-0">{report.dry_run ? "Preview Result" : "Applied Result"}</h2>
            <span className="tabular text-xs text-ok">
              {fmtNum(report.raw_events_scanned)} raw → {fmtNum(report.canonical_listens)} unique ({fmtNum(report.duplicates_merged)} merged)
            </span>
          </div>
          <DedupeDiagnostics reasonCounts={report.reason_counts} deltaHistogram={report.delta_histogram} />
          {splitNotice && <div className="p-2.5 bg-bg border border-ok text-ok text-xs">{splitNotice}</div>}
          <div className="overflow-x-auto">
            <table className="w-full border-collapse text-xs tabular">
              <thead>
                <tr className="border-b border-border text-muted text-left">
                  <th className="py-2 px-2">Artist</th>
                  <th className="py-2 px-2">Track</th>
                  <th className="py-2 px-2">Primary</th>
                  <th className="py-2 px-2">Merged</th>
                  <th className="py-2 px-2">Reason</th>
                  <th className="py-2 px-2 text-right">Offset</th>
                  <th className="py-2 px-2 text-right" />
                </tr>
              </thead>
              <tbody>
                {report.samples.map((s, i) => (
                  <tr key={i} className="border-b border-border-subtle">
                    <td className="py-2 px-2 text-ink">{s.artist}</td>
                    <td className="py-2 px-2 text-ink">{s.track}</td>
                    <td className="py-2 px-2"><SourceBadge source={s.primary_source} mode="detail" /></td>
                    <td className="py-2 px-2"><SourceBadge source={s.merged_source} mode="detail" /></td>
                    <td className="py-2 px-2 text-muted">{s.match_reason}</td>
                    <td className="py-2 px-2 text-right">{s.delta_secs}s</td>
                    <td className="py-2 px-2 text-right">
                      {s.primary_raw_id > 0 && s.merged_raw_id > 0 && (
                        <button
                          type="button"
                          className="px-2 py-0.5 text-xs border border-warn text-warn hover:bg-warn/10 cursor-pointer"
                          onClick={() => void handleQuickSplit(s.primary_raw_id, s.merged_raw_id)}
                        >
                          Split
                        </button>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </section>
      )}

      <ManualOverridesPanel />
    </div>
  );
}
