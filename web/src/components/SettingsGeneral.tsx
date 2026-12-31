import {
  usePrefs,
  type DefaultRange,
  type ThemeSetting,
  type TimeMode,
} from "../state/prefs";
import { DesktopConnectionCard } from "./DesktopConnectionCard";

function SegmentedRow<T extends string>({
  title,
  description,
  value,
  options,
  onChange,
}: {
  title: string;
  description: string;
  value: T;
  options: Array<{ id: T; label: string }>;
  onChange: (next: T) => void;
}) {
  return (
    <div className="py-4 flex items-center justify-between gap-4 flex-wrap">
      <div className="flex flex-col gap-0.5 max-w-md">
        <span className="text-sm font-medium text-ink">{title}</span>
        <span className="text-xs text-muted">{description}</span>
      </div>
      <div className="inline-flex shrink-0">
        {options.map((opt, idx) => {
          const active = value === opt.id;
          return (
            <button
              key={opt.id}
              type="button"
              onClick={() => onChange(opt.id)}
              className={`px-3 py-1.5 text-xs border cursor-pointer ${idx > 0 ? "-ml-px" : ""} ${
                active
                  ? "border-accent bg-accent-soft text-accent z-10 font-medium"
                  : "border-border bg-bg text-muted hover:text-ink"
              }`}
            >
              {opt.label}
            </button>
          );
        })}
      </div>
    </div>
  );
}

export function SettingsGeneral() {
  const {
    themeSetting,
    setThemeSetting,
    timeMode,
    setTimeMode,
    defaultRange,
    setDefaultRange,
  } = usePrefs();

  return (
    <div className="flex flex-col gap-4">
      <DesktopConnectionCard />
      <section className="p-5 panel flex flex-col gap-2">
      <div>
        <h2 className="section-label m-0">General &amp; Display</h2>
        <p className="text-xs text-muted m-0 mt-1">
          Preferences are saved locally in your browser and never sent to any external service.
        </p>
      </div>

      <div className="divide-y divide-border-subtle mt-2">
        <SegmentedRow<ThemeSetting>
          title="Appearance"
          description="Choose dark graphite, drafting-paper light mode, or follow your OS theme."
          value={themeSetting}
          options={[
            { id: "dark", label: "Dark" },
            { id: "light", label: "Light" },
            { id: "system", label: "System" },
          ]}
          onChange={setThemeSetting}
        />

        <SegmentedRow<TimeMode>
          title="Timestamp Display"
          description="Show relative local times in History and Imports, or strict ISO UTC timestamps."
          value={timeMode}
          options={[
            { id: "local", label: "Local Time" },
            { id: "utc", label: "UTC" },
          ]}
          onChange={setTimeMode}
        />

        <SegmentedRow<DefaultRange>
          title="Default Analytics Range"
          description="Initial time window selected when opening Overview and Insights."
          value={defaultRange}
          options={[
            { id: "all", label: "All Time" },
            { id: "1y", label: "1Y" },
            { id: "90d", label: "90D" },
            { id: "30d", label: "30D" },
          ]}
          onChange={setDefaultRange}
        />
      </div>
      </section>
    </div>
  );
}
