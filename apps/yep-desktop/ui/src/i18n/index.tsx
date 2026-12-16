import React, { createContext, useCallback, useContext, useEffect, useMemo, useState } from "react";
import { enUS, type TranslationSchema } from "./locales/en-US";
import { zhCN } from "./locales/zh-CN";

export type Locale = "zh-CN" | "en-US";

export const SUPPORTED_LOCALES: { code: Locale; label: string; shortLabel: string }[] = [
  { code: "zh-CN", label: "简体中文", shortLabel: "中文" },
  { code: "en-US", label: "English", shortLabel: "EN" },
];

const LOCALE_STORAGE_KEY = "yep.ui.locale";

const DICTIONARIES: Record<Locale, TranslationSchema> = {
  "zh-CN": zhCN,
  "en-US": enUS,
};

type NestedKeyOf<T> = {
  [K in keyof T & string]: T[K] extends string ? K : `${K}.${NestedKeyOf<T[K]>}`;
}[keyof T & string];

export type TranslationKey = NestedKeyOf<TranslationSchema>;

export type TranslationParams = Record<string, string | number>;

function detectInitialLocale(): Locale {
  try {
    const saved = localStorage.getItem(LOCALE_STORAGE_KEY);
    if (saved === "zh-CN" || saved === "en-US") {
      return saved;
    }
  } catch {
    // ignore storage errors
  }

  if (typeof navigator !== "undefined") {
    const langs = [navigator.language, ...(navigator.languages ?? [])];
    for (const lang of langs) {
      if (lang.toLowerCase().startsWith("zh")) {
        return "zh-CN";
      }
      if (lang.toLowerCase().startsWith("en")) {
        return "en-US";
      }
    }
  }

  return "zh-CN";
}

function resolveKey(dict: TranslationSchema, key: TranslationKey): string {
  const parts = key.split(".");
  let current: unknown = dict;
  for (const part of parts) {
    if (current && typeof current === "object" && part in current) {
      current = (current as Record<string, unknown>)[part];
    } else {
      return key;
    }
  }
  return typeof current === "string" ? current : key;
}

function interpolate(template: string, params?: TranslationParams): string {
  if (!params) return template;
  return template.replace(/\{\{(\w+)\}\}/g, (_, k: string) =>
    k in params ? String(params[k]) : `{{${k}}}`
  );
}

interface I18nContextValue {
  locale: Locale;
  setLocale: (locale: Locale) => void;
  t: (key: TranslationKey, params?: TranslationParams) => string;
}

const I18nContext = createContext<I18nContextValue | null>(null);

export function I18nProvider({ children }: { children: React.ReactNode }) {
  const [locale, setLocaleState] = useState<Locale>(detectInitialLocale);

  const setLocale = useCallback((next: Locale) => {
    setLocaleState(next);
    try {
      localStorage.setItem(LOCALE_STORAGE_KEY, next);
    } catch {
      // ignore storage errors
    }
  }, []);

  const t = useCallback(
    (key: TranslationKey, params?: TranslationParams) => {
      const template = resolveKey(DICTIONARIES[locale], key);
      return interpolate(template, params);
    },
    [locale]
  );

  useEffect(() => {
    document.documentElement.lang = locale;
    document.title = resolveKey(DICTIONARIES[locale], "app.title");
  }, [locale]);

  const value = useMemo(() => ({ locale, setLocale, t }), [locale, setLocale, t]);

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n(): I18nContextValue {
  const ctx = useContext(I18nContext);
  if (!ctx) {
    throw new Error("useI18n must be used within an I18nProvider");
  }
  return ctx;
}
