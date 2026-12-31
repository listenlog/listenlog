import { createContext, useContext, useEffect, useState, type ReactNode } from "react";

export type ThemeMode = "dark" | "light";
export type TimeMode = "local" | "utc";

interface PrefsContextValue {
  theme: ThemeMode;
  setTheme: (t: ThemeMode) => void;
  toggleTheme: () => void;
  timeMode: TimeMode;
  setTimeMode: (m: TimeMode) => void;
  toggleTimeMode: () => void;
}

const PrefsContext = createContext<PrefsContextValue | null>(null);

function loadInitialTheme(): ThemeMode {
  try {
    const saved = localStorage.getItem("listenlog.theme");
    if (saved === "light" || saved === "dark") return saved;
    if (window.matchMedia?.("(prefers-color-scheme: light)").matches) return "light";
  } catch {
    // ignore storage errors
  }
  return "dark";
}

function loadInitialTimeMode(): TimeMode {
  try {
    const saved = localStorage.getItem("listenlog.timeMode");
    if (saved === "local" || saved === "utc") return saved;
  } catch {
    // ignore storage errors
  }
  return "local";
}

export function PrefsProvider({ children }: { children: ReactNode }) {
  const [theme, setTheme] = useState<ThemeMode>(loadInitialTheme);
  const [timeMode, setTimeMode] = useState<TimeMode>(loadInitialTimeMode);

  useEffect(() => {
    document.documentElement.dataset.theme = theme === "light" ? "light" : "";
    try {
      localStorage.setItem("listenlog.theme", theme);
    } catch {
      // ignore
    }
  }, [theme]);

  useEffect(() => {
    try {
      localStorage.setItem("listenlog.timeMode", timeMode);
    } catch {
      // ignore
    }
  }, [timeMode]);

  return (
    <PrefsContext.Provider
      value={{
        theme,
        setTheme,
        toggleTheme: () => setTheme((t) => (t === "dark" ? "light" : "dark")),
        timeMode,
        setTimeMode,
        toggleTimeMode: () => setTimeMode((m) => (m === "local" ? "utc" : "local")),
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
