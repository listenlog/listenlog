import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { api } from "../api/client";
import type { OverrideAction } from "../generated/OverrideAction";
import { SkeletonRows } from "./Skeleton";

export function ManualOverridesPanel() {
  const qc = useQueryClient();
  const [idA, setIdA] = useState("");
  const [idB, setIdB] = useState("");
  const [action, setAction] = useState<OverrideAction>("force_split");
  const overrides = useQuery({ queryKey: ["overrides"], queryFn: api.dedupeOverrides });

  async function handleAddOverride(e: React.FormEvent) {
    e.preventDefault();
    const a = Number(idA);
    const b = Number(idB);
    if (!Number.isInteger(a) || !Number.isInteger(b)) return;
    await api.createOverride({ raw_event_id_a: a, raw_event_id_b: b, action });
    setIdA("");
    setIdB("");
    await qc.invalidateQueries({ queryKey: ["overrides"] });
  }

  const inputCls = "px-2.5 py-1 bg-bg border border-border text-ink tabular text-xs";

  return (
    <section className="p-4 panel flex flex-col gap-3">
      <h2 className="section-label m-0">Manual Overrides ({overrides.data?.length ?? 0})</h2>
      {overrides.isLoading ? (
        <SkeletonRows rows={3} cols={4} />
      ) : (overrides.data ?? []).length === 0 ? (
        <div className="text-xs text-muted">
          No manual overrides yet. Use the Split button in History provenance or Preview samples.
        </div>
      ) : (
        <table className="w-full border-collapse text-xs tabular">
          <thead>
            <tr className="border-b border-border text-muted text-left">
              <th className="py-2 px-2">Raw A</th>
              <th className="py-2 px-2">Raw B</th>
              <th className="py-2 px-2">Action</th>
              <th className="py-2 px-2" />
            </tr>
          </thead>
          <tbody>
            {(overrides.data ?? []).map((o) => (
              <tr
                key={`${o.raw_event_id_a}-${o.raw_event_id_b}`}
                className="border-b border-border-subtle"
              >
                <td className="py-2 px-2">#{o.raw_event_id_a}</td>
                <td className="py-2 px-2">#{o.raw_event_id_b}</td>
                <td className="py-2 px-2">{o.action}</td>
                <td className="py-2 px-2 text-right">
                  <button
                    type="button"
                    className="px-2 py-0.5 text-xs border border-err text-err hover:bg-err-soft cursor-pointer"
                    onClick={async () => {
                      await api.deleteOverride(o.raw_event_id_a, o.raw_event_id_b);
                      await qc.invalidateQueries({ queryKey: ["overrides"] });
                    }}
                  >
                    Remove
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}

      <details className="text-xs text-muted pt-1">
        <summary className="cursor-pointer hover:text-ink select-none">
          Advanced: add override by Raw Event ID
        </summary>
        <form className="flex flex-wrap gap-2 items-center mt-2.5" onSubmit={handleAddOverride}>
          <input
            className={`${inputCls} w-28`}
            placeholder="Raw ID A"
            value={idA}
            onChange={(e) => setIdA(e.target.value)}
          />
          <input
            className={`${inputCls} w-28`}
            placeholder="Raw ID B"
            value={idB}
            onChange={(e) => setIdB(e.target.value)}
          />
          <select
            className={inputCls}
            value={action}
            onChange={(e) => setAction(e.target.value as OverrideAction)}
          >
            <option value="force_split">Force split</option>
            <option value="force_merge">Force merge</option>
          </select>
          <button
            type="submit"
            className="px-3 py-1 text-xs border border-border bg-surface-alt text-ink hover:border-accent cursor-pointer"
          >
            Add Override
          </button>
        </form>
      </details>
    </section>
  );
}
