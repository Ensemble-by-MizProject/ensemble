import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  type ReactNode,
} from "react";
import { en, type TranslationDict, type TranslationKey } from "./locales/en";
import { filPH } from "./locales/fil-PH";
import {
  SUPPORTED_LOCALES,
  normalizeUiLanguage,
  type LocaleOption,
  type UiLanguageCode,
} from "./types";

const DICTIONARIES: Record<UiLanguageCode, TranslationDict> = {
  en,
  "fil-PH": filPH,
};

interface I18nContextValue {
  locale: UiLanguageCode;
  locales: LocaleOption[];
  t: (key: TranslationKey, vars?: Record<string, string | number>) => string;
}

const I18nContext = createContext<I18nContextValue>({
  locale: "en",
  locales: SUPPORTED_LOCALES,
  t: (key, vars) => formatTemplate(en[key] ?? key, vars),
});

function formatTemplate(
  template: string,
  vars?: Record<string, string | number>,
): string {
  if (!vars) return template;
  return template.replace(/\{(\w+)\}/g, (_match, name: string) =>
    Object.prototype.hasOwnProperty.call(vars, name) ? String(vars[name]) : `{${name}}`,
  );
}

export interface I18nProviderProps {
  locale?: string | null;
  children: ReactNode;
}

export function I18nProvider({ locale, children }: I18nProviderProps) {
  const normalized = normalizeUiLanguage(locale);

  useEffect(() => {
    if (typeof document !== "undefined") {
      document.documentElement.lang = normalized;
    }
  }, [normalized]);

  const t = useCallback(
    (key: TranslationKey, vars?: Record<string, string | number>) => {
      const dict = DICTIONARIES[normalized] ?? en;
      return formatTemplate(dict[key] ?? en[key] ?? key, vars);
    },
    [normalized],
  );

  const value = useMemo<I18nContextValue>(
    () => ({
      locale: normalized,
      locales: SUPPORTED_LOCALES,
      t,
    }),
    [normalized, t],
  );

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n(): I18nContextValue {
  return useContext(I18nContext);
}

export type { TranslationKey, UiLanguageCode, LocaleOption };
export { SUPPORTED_LOCALES, normalizeUiLanguage };
