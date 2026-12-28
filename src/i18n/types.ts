// To add a new UI language:
// 1. Copy src/i18n/locales/_template/ to src/i18n/locales/<code>/ and translate every string.
// 2. Add the BCP-47 locale tag to `UiLanguageCode` and append an entry to `SUPPORTED_LOCALES`.
// 3. Register the locale barrel inside `DICTIONARIES` in src/i18n/index.tsx.
// 4. Add the locale code to `scripts/i18n-check.mjs` and run `npm run i18n:check`.

export type UiLanguageCode = "en" | "fil-PH";

export interface LocaleOption {
  code: UiLanguageCode;
  label: string;
  nativeLabel: string;
  description: string;
}

export const SUPPORTED_LOCALES: LocaleOption[] = [
  {
    code: "en",
    label: "English",
    nativeLabel: "English",
    description: "English",
  },
  {
    code: "fil-PH",
    label: "Filipino (Philippines)",
    nativeLabel: "Filipino (Philippines)",
    description: "Filipino (Philippines)",
  },
];

export function normalizeUiLanguage(raw?: string | null): UiLanguageCode {
  if (!raw) return "en";
  const lower = raw.trim().toLowerCase();
  if (lower === "fil-ph" || lower === "fil" || lower === "tl" || lower === "taglish") {
    return "fil-PH";
  }
  return "en";
}
