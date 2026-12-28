import type { TranslationDict } from "../en";
import { filPHEditor } from "./editor";
import { filPHModals } from "./modals";
import { filPHSettings } from "./settings";
import { filPHShell } from "./shell";
import { filPHWelcome } from "./welcome";
import { filPHWorkspace } from "./workspace";

export const filPH: TranslationDict = {
  ...filPHShell,
  ...filPHWelcome,
  ...filPHEditor,
  ...filPHModals,
  ...filPHSettings,
  ...filPHWorkspace,
};
