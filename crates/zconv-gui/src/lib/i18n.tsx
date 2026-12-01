import { createContext, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { languageKey, normalizeLanguage, translate, type Language } from "./translations";

function loadLanguage() {
  const system = typeof navigator === "undefined" ? "en" : navigator.language;
  try { return normalizeLanguage(localStorage.getItem(languageKey), system); }
  catch { return normalizeLanguage(null, system); }
}

const I18nContext = createContext<{
  language: Language;
  setLanguage: (language: Language) => void;
  t: (key: string, values?: Record<string, string | number>) => string;
} | null>(null);

export function I18nProvider({ children }: { children: ReactNode }) {
  const [language, setLanguage] = useState(loadLanguage);
  useEffect(() => {
    document.documentElement.lang = language;
    document.title = "zconv";
    try { localStorage.setItem(languageKey, language); } catch { /* Switching still works without storage. */ }
    if (isTauri()) void invoke("set_app_language", { language }).catch(() => {});
  }, [language]);
  const value = useMemo(() => ({ language, setLanguage, t: (key: string, values?: Record<string, string | number>) => translate(language, key, values) }), [language]);
  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n() {
  const context = useContext(I18nContext);
  if (!context) throw new Error("I18nProvider is required");
  return context;
}
