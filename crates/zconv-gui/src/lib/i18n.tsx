import { createContext, useContext, type ReactNode } from "react";
const value = {
  t: (key: string, values: Record<string, string | number> = {}) => key.replace(/\{(\w+)\}/g, (match, name: string) => String(values[name] ?? match)),
};
const TextContext = createContext(value);
export function I18nProvider({ children }: { children: ReactNode }) { return <TextContext.Provider value={value}>{children}</TextContext.Provider>; }
export function useI18n() { return useContext(TextContext); }
