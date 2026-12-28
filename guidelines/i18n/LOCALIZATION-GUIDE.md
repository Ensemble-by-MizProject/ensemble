# Ensemble Localization (i18n) Guide

This guide documents every translatable namespace in Ensemble, how to add a new language using the built-in template, and the checks required before submitting a translation.

## Architecture

- **Provider & hook:** [src/i18n/index.tsx](../../src/i18n/index.tsx) exports `I18nProvider` and `useI18n()`. It sets `document.documentElement.lang` whenever the active locale changes and falls back to English if an individual key is missing at runtime.
- **Registry:** [src/i18n/types.ts](../../src/i18n/types.ts) defines `UiLanguageCode`, `SUPPORTED_LOCALES`, and `normalizeUiLanguage()`.
- **Persistence:** `uiLanguage` is stored inside `ui_preferences.json` via [crates/ensemble-tauri/src/commands/theme.rs](../../crates/ensemble-tauri/src/commands/theme.rs). The backend normalizes aliases (`fil`, `tl`, `taglish` to `fil-PH`) and accepts safe BCP-47 tags (`2` to `16` ASCII alphanumeric or hyphen characters) so new languages persist without editing Rust code.
- **Template:** [src/i18n/locales/_template/](../../src/i18n/locales/_template/) mirrors the exact 6-namespace structure and keys of `en/`.
- **Validator:** [scripts/i18n-check.mjs](../../scripts/i18n-check.mjs) (`npm run i18n:check`) enforces 100% key parity, matching `{placeholder}` variables, non-empty values, and zero em dashes (`U+2014`).

## Namespace Map

Each locale lives at `src/i18n/locales/<locale-code>/` and splits its dictionary into 6 domain files plus an `index.ts` barrel:

| Namespace | File | Screens & Components Covered |
| --- | --- | --- |
| `shell` | `shell.ts` | Common actions, `App.tsx` titlebar labels/toasts, `Titlebar`, `AppMenuDropdown`, `StatusBar` (including MCP popover), `ThemeSwitcherPopover`, `WorkspaceSidebar`, `BrowserChrome`, and shared UI primitives (`SelectField`, `StateCards`, `UndoToast`, `TagAutocompleteInput`, `ModalDialog`, `ContextMenu`). |
| `welcome` | `welcome.ts` | `WelcomeScreen`: greetings, recent projects list and states, studio launcher cards, editorial tips, and the language dropdown label. |
| `editor` | `editor.ts` | `EditorWorkspace`, `FormattingToolbar`, `RichTextEditor`, `CodeEditorPane`, `Ao3LivePreview`, `DiagnosticsBanner`, `FindReplaceBar`, and `WorkSkinClassPicker`. |
| `modals` | `modals.ts` | `NewProjectWizardModal`, `ProjectPropertiesModal`, `Ao3ImportModal`, `SnapshotsModal`, `ImageEmbedModal`, `HelpAboutModal`, `TaskManagerModal`, `UnsavedChangesModal`, `McpApprovalBar`, `McpApprovalReviewModal`, `McpFirstEnableWarningModal`, `InsecureHttpWarningModal`, and `DraftBackdrop`. |
| `settings` | `settings.ts` | All 8 tabs of `SettingsScreen` (Appearance, Editor & Linting, AO3 Preview & Skins, AI & MCP Server, Plugins & Security, Wrangling, Keyboard Shortcuts, Flags), `EtdThemeManagerCard`, `LocalAiReadinessCard`, and `LocalModelForm`. |
| `workspace` | `workspace.ts` | `LoreScreen`, `PluginsScreen`, `PluginSecurityReviewModal`, `PluginWindowModal`, `LocalServiceWarning`, `SkillsScreen`, `SkillSecurityReviewModal`, `RemoteSkillReviewModal`, `MarketplaceScreen`, `MarketplaceItemDetailView`, and `AltchaStatusBadge`. |

## Adding a New Language

1. **Copy the template folder:**
   ```bash
   cp -r src/i18n/locales/_template src/i18n/locales/<bcp47-code>
   ```
   Example codes: `es`, `id-ID`, `ja-JP`, `pt-BR`.
2. **Rename exported constants inside the copied folder:**
   Replace `templateShell` -> `<camelCode>Shell`, `templateWelcome` -> `<camelCode>Welcome`, and so on across the 6 files and `index.ts`.
3. **Translate every string value** in `shell.ts`, `welcome.ts`, `editor.ts`, `modals.ts`, `settings.ts`, and `workspace.ts`.
4. **Register the locale:**
   - Add the code to `UiLanguageCode` and append an entry to `SUPPORTED_LOCALES` in `src/i18n/types.ts` (keep `label` concise, e.g., `"Filipino (Philippines)"` or `"Bahasa Indonesia"`).
   - Import the barrel and add it to `DICTIONARIES` in `src/i18n/index.tsx`.
   - Add the locale code to `LOCALES` and `EXPORT_NAME_BY_LOCALE` in `scripts/i18n-check.mjs`.
5. **Verify:**
   ```bash
   npm run i18n:check
   npm run build
   ```

## Writing & Translation Rules

- **Preserve placeholders verbatim:** If the English source contains `{count}`, `{fandoms}`, or `{date}`, the translated string must include the exact same `{placeholder}` tokens.
- **No em dashes (`U+2014`):** Use commas, colons, periods, or parentheses instead. `npm run i18n:check` rejects em dashes.
- **Keep canonical AO3/protocol terms untouched:** Keep values sent to Rust or AO3 APIs canonical in state; localize only display labels. Technical nouns like `Work Skin`, `HTML`, `CSS`, `MCP`, `IPC`, `OAuth`, `HTTPS`, `SHA-256`, `.ao3proj`, `.eff`, `.etd`, and `SKILL.md` generally read clearest when kept as-is.
- **Watch narrow layouts (`900x600`):** Keep button, tab, pill, and sidebar labels short so controls never wrap awkwardly or clip.
- **Tone for `fil-PH`:** Display label is `Filipino (Philippines)`. Internal phrasing uses natural conversational Taglish (everyday Filipino writing tone with Tagalog connectors and verb affixes such as `i-save`, `i-open`, `naka-on`, `naka-off`, `para sa`, `muna`, `pwede`) rather than stiff literal translations.
