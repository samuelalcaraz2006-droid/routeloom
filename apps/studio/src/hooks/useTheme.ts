import { useCallback, useEffect, useState } from "react";

export type ThemeMode = "auto" | "light" | "dark";

const STORAGE_KEY = "routeloom-theme";
const ORDER: ThemeMode[] = ["auto", "light", "dark"];

const listeners = new Set<(mode: ThemeMode) => void>();

function readStoredTheme(): ThemeMode {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (raw === "light" || raw === "dark" || raw === "auto") {
      return raw;
    }
  } catch {
    // Ignore storage access errors in restricted/sandboxed environments.
  }
  return "auto";
}

function applyTheme(mode: ThemeMode) {
  if (typeof document === "undefined") {
    return;
  }
  if (mode === "auto") {
    delete document.documentElement.dataset.theme;
  } else {
    document.documentElement.dataset.theme = mode;
  }
}

export function setGlobalTheme(mode: ThemeMode) {
  applyTheme(mode);
  try {
    window.localStorage.setItem(STORAGE_KEY, mode);
  } catch {
    // Ignore storage errors.
  }
  for (const listener of listeners) {
    listener(mode);
  }
}

export function useTheme() {
  const [theme, setThemeState] = useState<ThemeMode>(() =>
    typeof window === "undefined" ? "auto" : readStoredTheme(),
  );

  useEffect(() => {
    const onUpdate = (mode: ThemeMode) => setThemeState(mode);
    listeners.add(onUpdate);
    applyTheme(readStoredTheme());
    return () => {
      listeners.delete(onUpdate);
    };
  }, []);

  const setTheme = useCallback((mode: ThemeMode) => {
    setGlobalTheme(mode);
  }, []);

  const cycleTheme = useCallback(() => {
    const current = readStoredTheme();
    const next = ORDER[(ORDER.indexOf(current) + 1) % ORDER.length];
    setGlobalTheme(next);
  }, []);

  return { theme, setTheme, cycleTheme };
}
