import { createContext, useContext, useEffect, useState, type ReactNode } from "react";
import type { TimePreset } from "../components/TimeRangeBar";

export type ThemeSetting = "dark" | "light" | "system";
export type ResolvedTheme = "dark" | "light";
export type TimeMode = "local" | "utc";
export type DefaultRange = "all" | "1y" | "90d" | "30d";

interface PrefsContextValue {
  themeSetting: ThemeSetting;
  theme: ResolvedTheme;
  setThemeSetting: (t: ThemeSetting) => void;
  toggleTheme: () => void;
  timeMode: TimeMode;
  setTimeMode: (m: TimeMode) => void;
  toggleTimeMode: () => void;
  defaultRange: DefaultRange;
  setDefaultRange: (r: DefaultRange) => void;
}

const PrefsContext = createContext<PrefsContextValue | null>(null);

function loadThemeSetting(): ThemeSetting {
  try {
    const saved = localStorage.getItem("listenlog.theme");
    if (saved === "light" || saved === "dark" || saved === "system") return saved;
  } catch {
    // ignore
  }
  return "dark";
}

function loadTimeMode(): TimeMode {
  try {
    const saved = localStorage.getItem("listenlog.timeMode");
    if (saved === "local" || saved === "utc") return saved;
  } catch {
    // ignore
  }
  return "local";
}

function loadDefaultRange(): DefaultRange {
  try {
    const saved = localStorage.getItem("listenlog.defaultRange");
    if (saved === "all" || saved === "1y" || saved === "90d" || saved === "30d") return saved;
  } catch {
    // ignore
  }
  return "all";
}

function getSystemTheme(): ResolvedTheme {
  return window.matchMedia?.("(prefers-color-scheme: light)").matches ? "light" : "dark";
}

export function PrefsProvider({ children }: { children: ReactNode }) {
  const [themeSetting, setThemeSetting] = useState<ThemeSetting>(loadThemeSetting);
  const [systemTheme, setSystemTheme] = useState<ResolvedTheme>(getSystemTheme);
  const [timeMode, setTimeMode] = useState<TimeMode>(loadTimeMode);
  const [defaultRange, setDefaultRange] = useState<DefaultRange>(loadDefaultRange);

  const theme: ResolvedTheme = themeSetting === "system" ? systemTheme : themeSetting;

  useEffect(() => {
    const mq = window.matchMedia?.("(prefers-color-scheme: light)");
    if (!mq) return;
    const onChange = () => setSystemTheme(mq.matches ? "light" : "dark");
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, []);

  useEffect(() => {
    document.documentElement.dataset.theme = theme === "light" ? "light" : "";
    try {
      localStorage.setItem("listenlog.theme", themeSetting);
    } catch {
      // ignore
    }
  }, [theme, themeSetting]);

  useEffect(() => {
    try {
      localStorage.setItem("listenlog.timeMode", timeMode);
    } catch {
      // ignore
    }
  }, [timeMode]);

  useEffect(() => {
    try {
      localStorage.setItem("listenlog.defaultRange", defaultRange);
    } catch {
      // ignore
    }
  }, [defaultRange]);

  return (
    <PrefsContext.Provider
      value={{
        themeSetting,
        theme,
        setThemeSetting,
        toggleTheme: () => setThemeSetting(theme === "dark" ? "light" : "dark"),
        timeMode,
        setTimeMode,
        toggleTimeMode: () => setTimeMode((m) => (m === "local" ? "utc" : "local")),
        defaultRange,
        setDefaultRange,
      }}
    >
      {children}
    </PrefsContext.Provider>
  );
}

export function usePrefs(): PrefsContextValue {
  const ctx = useContext(PrefsContext);
  if (!ctx) throw new Error("usePrefs must be used inside PrefsProvider");
  return ctx;
}

export function asTimePreset(r: DefaultRange): TimePreset {
  return r;
}
