// UI-only preferences (theme, language), kept in localStorage.

import type { Lang } from "./i18n";

export type Theme = "system" | "light" | "dark";
export type LangPref = "system" | Lang;

export interface Prefs {
  theme: Theme;
  lang: LangPref;
}

const KEY = "zenfy.prefs";

export function parsePrefs(raw: string | null): Prefs {
  const fallback: Prefs = { theme: "system", lang: "system" };
  if (!raw) return fallback;
  try {
    const p = JSON.parse(raw) as Partial<Prefs>;
    return {
      theme: p.theme === "light" || p.theme === "dark" ? p.theme : "system",
      lang: p.lang === "en" || p.lang === "es" ? p.lang : "system",
    };
  } catch {
    return fallback;
  }
}

export function loadPrefs(): Prefs {
  return parsePrefs(localStorage.getItem(KEY));
}

export function savePrefs(p: Prefs) {
  localStorage.setItem(KEY, JSON.stringify(p));
}

export function applyTheme(t: Theme) {
  if (t === "system") delete document.documentElement.dataset.theme;
  else document.documentElement.dataset.theme = t;
}
