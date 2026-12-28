// Copy src/i18n/locales/_template/ to src/i18n/locales/<code>/ and register it in:
// 1. src/i18n/types.ts (UiLanguageCode + SUPPORTED_LOCALES)
// 2. src/i18n/index.tsx (DICTIONARIES)
// 3. scripts/i18n-check.mjs (LOCALES)
import type { TranslationDict } from "../en";
import { templateEditor } from "./editor";
import { templateModals } from "./modals";
import { templateSettings } from "./settings";
import { templateShell } from "./shell";
import { templateWelcome } from "./welcome";
import { templateWorkspace } from "./workspace";

export const templateLocale: TranslationDict = {
  ...templateShell,
  ...templateWelcome,
  ...templateEditor,
  ...templateModals,
  ...templateSettings,
  ...templateWorkspace,
};
