import React, { createContext, useContext, useMemo } from "react";
import { en, type Lang } from "./en";
import { ru } from "./ru";

const dicts: Record<Lang, Record<string, string>> = { en, ru };

type I18nCtx = {
  lang: Lang;
  t: (key: string, vars?: Record<string, string | number>) => string;
};

const Ctx = createContext<I18nCtx>({ lang: "en", t: (k) => k });

export function I18nProvider({ lang, children }: { lang: Lang; children: React.ReactNode }) {
  const value = useMemo<I18nCtx>(() => ({
    lang,
    t: (key: string, vars?: Record<string, string | number>) => {
      const d = dicts[lang] || dicts.en;
      let s = d[key] ?? en[key] ?? key;
      if (vars) {
        for (const [k, v] of Object.entries(vars)) s = s.replace(`{${k}}`, String(v));
      }
      return s;
    }
  }), [lang]);
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}

export function useI18n() { return useContext(Ctx); }

export function detectLangFromSystemLocale(locale: string | null | undefined): Lang {
  if (!locale) return "en";
  const l = locale.toLowerCase();
  if (l.startsWith("ru") || l.includes("ru-") || l.includes("_ru")) return "ru";
  return "en";
}
