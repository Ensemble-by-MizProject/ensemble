import { enEditor } from "./editor";
import { enModals } from "./modals";
import { enSettings } from "./settings";
import { enShell } from "./shell";
import { enWelcome } from "./welcome";
import { enWorkspace } from "./workspace";

export const en = {
  ...enShell,
  ...enWelcome,
  ...enEditor,
  ...enModals,
  ...enSettings,
  ...enWorkspace,
} as const;

export type TranslationKey = keyof typeof en;
export type TranslationDict = Record<TranslationKey, string>;
