import { useNavigate, useSearch } from "@tanstack/react-router";
import { SettingsAbout } from "../components/SettingsAbout";
import { SettingsGeneral } from "../components/SettingsGeneral";
import { SettingsHealth } from "../components/SettingsHealth";
import { SettingsNotices } from "../components/SettingsNotices";
import { Deduplicate } from "./Deduplicate";

export type SettingsSection = "general" | "deduplication" | "health" | "about" | "notices";

const SECTIONS: Array<{ id: SettingsSection; label: string; desc: string }> = [
  { id: "general", label: "General", desc: "Theme, time & defaults" },
  { id: "deduplication", label: "Deduplication", desc: "Merge rules & overrides" },
  { id: "health", label: "Database Health", desc: "Integrity, WAL & doctor" },
  { id: "about", label: "About", desc: "Version, links & license" },
  { id: "notices", label: "Notices", desc: "Trademarks & icon use" },
];

export function Settings({ defaultSection = "general" }: { defaultSection?: SettingsSection }) {
  const navigate = useNavigate();
  const search = useSearch({ strict: false }) as { section?: SettingsSection };
  const active: SettingsSection =
    search.section && SECTIONS.some((s) => s.id === search.section)
      ? search.section
      : defaultSection;

  function selectSection(id: SettingsSection) {
    void navigate({ to: "/settings", search: { section: id } });
  }

  return (
    <div className="grid grid-cols-1 md:grid-cols-[220px_1fr] gap-4 items-start">
      <nav className="panel p-2 flex flex-row md:flex-col gap-1 overflow-x-auto" aria-label="Settings sections">
        {SECTIONS.map((s) => {
          const isActive = active === s.id;
          return (
            <button
              key={s.id}
              type="button"
              onClick={() => selectSection(s.id)}
              className={`px-3 py-2 text-left border transition-colors cursor-pointer shrink-0 ${
                isActive
                  ? "border-accent bg-accent-soft text-ink"
                  : "border-transparent text-muted hover:text-ink hover:bg-surface-alt"
              }`}
            >
              <div className={`text-sm ${isActive ? "font-semibold text-accent" : "font-medium"}`}>
                {s.label}
              </div>
              <div className="text-xs text-muted hidden md:block">{s.desc}</div>
            </button>
          );
        })}
      </nav>

      <div className="min-w-0 flex flex-col gap-4">
        {active === "general" && <SettingsGeneral />}
        {active === "deduplication" && <Deduplicate />}
        {active === "health" && <SettingsHealth />}
        {active === "about" && <SettingsAbout />}
        {active === "notices" && <SettingsNotices />}
      </div>
    </div>
  );
}
