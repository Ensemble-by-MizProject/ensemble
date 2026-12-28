import { useEffect, useId, useMemo, useState } from "react";
import { useI18n, type TranslationKey, type UiLanguageCode } from "../i18n";
import { api } from "../lib/tauri";
import { LocalModelForm } from "../components/LocalModelForm";
import { AppearanceCustomizerCard } from "../components/settings/AppearanceCustomizerCard";
import { CodexIntegrationCard } from "../components/settings/CodexIntegrationCard";
import { AntigravityIntegrationCard } from "../components/settings/AntigravityIntegrationCard";
import { InsecureHttpWarningModal } from "../components/modals/InsecureHttpWarningModal";
import { Button } from "../components/ui/Button";
import { Icon } from "../components/ui/Icon";
import { M3LoadingIndicator } from "../components/ui/M3LoadingIndicator";
import { SelectField, type SelectOption } from "../components/ui/SelectField";
import { EmptyStateCard } from "../components/ui/StateCards";
import { SwitchControl } from "../components/ui/SwitchControl";
import type {
  Ao3UploadMode,
  Ao3UploadStage,
  Ao3UploadStatusDto,
  AppSettingsDto,
  ContextMenuStyle,
  MarketplaceRuntimeInfoDto,
  McpAccessMode,
  McpStatusDto,
  McpTestResultDto,
  ThemeStateDto,
  WranglingCacheStatusDto,
} from "../types/ipc";

export interface SettingsScreenProps {
  themeState: ThemeStateDto;
  mcpStatus: McpStatusDto;
  hasActiveProject: boolean;
  initialCategory?: SettingsCategoryId;
  categoryNavNonce?: number;
  onBackToEditor: () => void;
  onSetTheme: (theme: string) => void;
  onSetSkinFlavor: (flavor: string) => void;
  onUpdateSettings: (settings: AppSettingsDto) => void;
  onThemeStateChange?: (next: ThemeStateDto) => void;
  onResetDefaults: () => void;
  onRescanWallpaper: () => void;
  onToggleMcp: (enabled: boolean) => void;
  onTestMcpConnection: () => Promise<McpTestResultDto>;
  onRevokeAllMcpGrants: () => void;
  onRotateMcpToken?: () => void;
  onInstallMcpConfigs: () => void;
  onCopyMcpEndpoint: () => void;
  onOpenPlugins?: () => void;
  onOpenSkills?: () => void;
  onOpenMarketplace?: () => void;
  showHeaderBack?: boolean;
}

export type SettingsCategoryId =
  | "appearance"
  | "editor"
  | "preview"
  | "mcp"
  | "plugins"
  | "browser"
  | "ao3-upload"
  | "wrangling"
  | "shortcuts"
  | "flags";

interface CategoryMeta {
  id: SettingsCategoryId;
  label: string;
  icon: string;
  keywords: string;
}

export const catLabelKey: Record<SettingsCategoryId, TranslationKey> = {
  appearance: "settings.cat.appearance",
  editor: "settings.cat.editor",
  preview: "settings.cat.preview",
  mcp: "settings.cat.mcp",
  plugins: "settings.cat.plugins",
  browser: "settings.cat.browser",
  "ao3-upload": "settings.cat.ao3Upload",
  wrangling: "settings.cat.wrangling",
  shortcuts: "settings.cat.shortcuts",
  flags: "settings.cat.flags",
};

export const CATEGORIES: CategoryMeta[] = [
  {
    id: "appearance",
    label: "Appearance & Theme",
    icon: "palette",
    keywords: "theme surface reversi paper light oled darker follow system material you wallpaper accent context menu style customizer color tint texture corners density button feel preview",
  },
  {
    id: "editor",
    label: "Editor & Linting",
    icon: "edit_note",
    keywords: "font literata georgia plus jakarta sans ibm plex mono monospace size html format lint tag errors hover scroll cursor tab",
  },
  {
    id: "preview",
    label: "AO3 Preview & Skins",
    icon: "visibility",
    keywords: "ao3 workskin body preview gpu hardware acceleration rendering",
  },
  {
    id: "mcp",
    label: "AI & MCP Server",
    icon: "hub",
    keywords: "mcp ipc streamable http bearer 26303 ask write read-only approval revision reload client config revoke llama.cpp local model prompt antigravity agy openai codex agent quota orchestrator side question chromium",
  },
  {
    id: "plugins",
    label: "Plugins & Security",
    icon: "shield",
    keywords: "plugins sandbox er forbid unsafe code domain quarantine memory cap api access marketplace",
  },
  {
    id: "browser",
    label: "Browser",
    icon: "public",
    keywords: "browser webview gif animated image download size mb limit do not track dnt javascript privacy media",
  },
  {
    id: "ao3-upload",
    label: "AO3 Direct Upload",
    icon: "cloud_upload",
    keywords: "ao3 archive of our own direct upload beta cookie vault auth draft ask publish cloudflare",
  },
  {
    id: "wrangling",
    label: "Wrangling",
    icon: "local_offer",
    keywords: "wrangling fandom character ship relationship tag autocomplete cache index json release github request",
  },
  {
    id: "shortcuts",
    label: "Keyboard Shortcuts",
    icon: "keyboard",
    keywords: "keyboard shortcuts hotkeys ctrl save open new find replace preview preferences help",
  },
  {
    id: "flags",
    label: "Flags",
    icon: "science",
    keywords: "flags experimental features labs unstable marketplace github skills portal handshake deep link localhost dev override http unencrypted insecure browser plugins network",
  },
];

interface ThemeCardOption {
  id: "system" | "paper-light" | "reversi" | "darker";
  labelKey: TranslationKey;
  descKey: TranslationKey;
  previewBg: string;
  previewSurface: string;
  previewAccent: string;
  previewText: string;
  isSplitPreview?: boolean;
}

const THEME_CARDS: ThemeCardOption[] = [
  {
    id: "system",
    labelKey: "settings.theme.system.label",
    descKey: "settings.theme.system.desc",
    previewBg: "#1e1b1c",
    previewSurface: "#faf7f4",
    previewAccent: "#990000",
    previewText: "#efeae6",
    isSplitPreview: true,
  },
  {
    id: "paper-light",
    labelKey: "settings.theme.paperLight.label",
    descKey: "settings.theme.paperLight.desc",
    previewBg: "#faf7f4",
    previewSurface: "#f1ebe5",
    previewAccent: "#990000",
    previewText: "#1d191a",
  },
  {
    id: "reversi",
    labelKey: "settings.theme.reversi.label",
    descKey: "settings.theme.reversi.desc",
    previewBg: "#141213",
    previewSurface: "#1e1b1c",
    previewAccent: "#f07a7a",
    previewText: "#efeae6",
  },
  {
    id: "darker",
    labelKey: "settings.theme.darker.label",
    descKey: "settings.theme.darker.desc",
    previewBg: "#000000",
    previewSurface: "#0c0b0d",
    previewAccent: "#f07a7a",
    previewText: "#f5f1ee",
  },
];

const MENU_STYLE_KEYS: { value: ContextMenuStyle; labelKey: TranslationKey }[] = [
  { value: "material-expressive", labelKey: "settings.menuStyle.expressive" },
  { value: "material-compact", labelKey: "settings.menuStyle.compact" },
  { value: "material-tonal", labelKey: "settings.menuStyle.tonal" },
];

const PROSE_FONT_KEYS: { value: string; label: string; descKey: TranslationKey }[] = [
  { value: "Literata", label: "Literata", descKey: "settings.editor.font.literataDesc" },
  { value: "Georgia", label: "Georgia", descKey: "settings.editor.font.georgiaDesc" },
  { value: "Plus Jakarta Sans", label: "Plus Jakarta Sans", descKey: "settings.editor.font.jakartaDesc" },
];

const CODE_FONT_KEYS: { value: string; labelKey?: TranslationKey; label?: string; descKey: TranslationKey }[] = [
  { value: "IBM Plex Mono", label: "IBM Plex Mono", descKey: "settings.editor.font.ibmMonoDesc" },
  { value: "monospace", labelKey: "settings.editor.font.sysMonoLabel", descKey: "settings.editor.font.sysMonoDesc" },
];

const FONT_SIZE_KEYS: { value: string; label: string; descKey: TranslationKey }[] = [
  { value: "14", label: "14 px", descKey: "settings.editor.fontSize.14Desc" },
  { value: "15", label: "15 px", descKey: "settings.editor.fontSize.15Desc" },
  { value: "16", label: "16 px", descKey: "settings.editor.fontSize.16Desc" },
  { value: "18", label: "18 px", descKey: "settings.editor.fontSize.18Desc" },
  { value: "20", label: "20 px", descKey: "settings.editor.fontSize.20Desc" },
];

interface ShortcutEntry {
  actionKey: TranslationKey;
  scopeKey: TranslationKey;
  keys: string;
}

const KEYBOARD_SHORTCUTS: ShortcutEntry[] = [
  { actionKey: "settings.shortcuts.newProject", scopeKey: "settings.shortcuts.scopeGlobal", keys: "Ctrl+N" },
  { actionKey: "settings.shortcuts.openProject", scopeKey: "settings.shortcuts.scopeGlobal", keys: "Ctrl+O" },
  { actionKey: "settings.shortcuts.saveProject", scopeKey: "settings.shortcuts.scopeEditor", keys: "Ctrl+S" },
  { actionKey: "settings.shortcuts.saveProjectAs", scopeKey: "settings.shortcuts.scopeEditor", keys: "Ctrl+Shift+S" },
  { actionKey: "settings.shortcuts.togglePreview", scopeKey: "settings.shortcuts.scopeEditor", keys: "Ctrl+P" },
  { actionKey: "settings.shortcuts.findInChapter", scopeKey: "settings.shortcuts.scopeEditor", keys: "Ctrl+F" },
  { actionKey: "nav.search", scopeKey: "settings.shortcuts.scopeEditor", keys: "Ctrl+Shift+F" },
  { actionKey: "projectSearch.replace", scopeKey: "settings.shortcuts.scopeEditor", keys: "Ctrl+Shift+H" },
  { actionKey: "settings.shortcuts.findReplace", scopeKey: "settings.shortcuts.scopeEditor", keys: "Ctrl+R" },
  { actionKey: "settings.shortcuts.modeRich", scopeKey: "settings.shortcuts.scopeEditor", keys: "Ctrl+1" },
  { actionKey: "settings.shortcuts.modeHtml", scopeKey: "settings.shortcuts.scopeEditor", keys: "Ctrl+2" },
  { actionKey: "settings.shortcuts.modeCss", scopeKey: "settings.shortcuts.scopeEditor", keys: "Ctrl+3" },
  { actionKey: "settings.shortcuts.openSettings", scopeKey: "settings.shortcuts.scopeGlobal", keys: "Ctrl+," },
  { actionKey: "settings.shortcuts.openHelp", scopeKey: "settings.shortcuts.scopeGlobal", keys: "F1" },
  { actionKey: "settings.shortcuts.closeActive", scopeKey: "settings.shortcuts.scopeGlobal", keys: "Esc" },
];

function resolveSelectedThemeCard(themeState: ThemeStateDto): ThemeCardOption["id"] {
  const pref = themeState.settings.theme.toLowerCase();
  if (pref === "system") return "system";
  const current = themeState.currentTheme.toLowerCase();
  if (current === "paper-light" || current === "light" || !themeState.isDarkMode) return "paper-light";
  if (current === "darker" || themeState.isOledMode) return "darker";
  return "reversi";
}

function matchesFilter(query: string, ...fields: string[]): boolean {
  if (!query) return true;
  const hay = fields.join(" ").toLowerCase();
  return query
    .split(/\s+/)
    .filter(Boolean)
    .every((token) => hay.includes(token));
}

type HttpOverrideFlagKey =
  | "flagAllowHttpBuiltinBrowser"
  | "flagAllowHttpPluginBrowser"
  | "flagAllowHttpPlugins";

const HTTP_OVERRIDE_FLAGS: {
  key: HttpOverrideFlagKey;
  labelKey: TranslationKey;
  descKey: TranslationKey;
}[] = [
  {
    key: "flagAllowHttpBuiltinBrowser",
    labelKey: "settings.flags.httpBuiltinLabel",
    descKey: "settings.flags.httpBuiltinDesc",
  },
  {
    key: "flagAllowHttpPluginBrowser",
    labelKey: "settings.flags.httpPluginBrowserLabel",
    descKey: "settings.flags.httpPluginBrowserDesc",
  },
  {
    key: "flagAllowHttpPlugins",
    labelKey: "settings.flags.httpPluginsLabel",
    descKey: "settings.flags.httpPluginsDesc",
  },
];

export function SettingsScreen({
  themeState,
  mcpStatus,
  hasActiveProject,
  initialCategory = "appearance",
  categoryNavNonce = 0,
  onBackToEditor,
  onSetTheme,
  onSetSkinFlavor,
  onUpdateSettings,
  onThemeStateChange,
  onResetDefaults,
  onRescanWallpaper,
  onToggleMcp,
  onTestMcpConnection,
  onRevokeAllMcpGrants,
  onRotateMcpToken,
  onInstallMcpConfigs,
  onCopyMcpEndpoint,
  onOpenPlugins,
  onOpenSkills,
  onOpenMarketplace,
  showHeaderBack = true,
}: SettingsScreenProps) {
  const searchInputId = useId();
  const flagsAckCheckboxId = useId();
  const { t, locales } = useI18n();
  const [activeCategory, setActiveCategory] = useState<SettingsCategoryId>(initialCategory);
  const [searchQuery, setSearchQuery] = useState("");
  const [flagsAckChecked, setFlagsAckChecked] = useState(false);
  const [pendingHttpFlag, setPendingHttpFlag] = useState<HttpOverrideFlagKey | null>(null);
  const [runtimeInfo, setRuntimeInfo] = useState<MarketplaceRuntimeInfoDto | null>(null);
  const [copiedEndpoint, setCopiedEndpoint] = useState(false);
  const [testingMcp, setTestingMcp] = useState(false);
  const [mcpTestResult, setMcpTestResult] = useState<McpTestResultDto | null>(null);
  const [mcpTestError, setMcpTestError] = useState<string | null>(null);
  const [wranglingStatus, setWranglingStatus] = useState<WranglingCacheStatusDto | null>(null);
  const [wranglingBusy, setWranglingBusy] = useState<"check" | "sync" | "clear" | null>(null);
  const [wranglingMsg, setWranglingMsg] = useState<{ tone: "info" | "success" | "error"; text: string } | null>(null);
  const [localModelOpen, setLocalModelOpen] = useState(false);
  const [clearBrowserCache, setClearBrowserCache] = useState(true);
  const [clearBrowserCookies, setClearBrowserCookies] = useState(true);
  const [clearingBrowserData, setClearingBrowserData] = useState(false);
  const [clearBrowserMsg, setClearBrowserMsg] = useState<{
    tone: "success" | "error";
    text: string;
  } | null>(null);
  const [ao3UploadStatus, setAo3UploadStatus] = useState<Ao3UploadStatusDto | null>(null);
  const [ao3UploadLoading, setAo3UploadLoading] = useState(false);
  const [ao3UploadStage, setAo3UploadStage] = useState<Ao3UploadStage>("idle");
  const [ao3UploadBusy, setAo3UploadBusy] = useState<
    "browser" | "capture" | "verify" | "clear" | "mode" | null
  >(null);
  const [ao3UploadMsg, setAo3UploadMsg] = useState<{
    tone: "info" | "warning" | "success" | "error";
    title?: string;
    text: string;
  } | null>(null);

  useEffect(() => {
    setActiveCategory(initialCategory);
    setSearchQuery("");
    const contentEl = document.querySelector<HTMLElement>(".settings-content");
    if (contentEl) contentEl.scrollTo({ top: 0 });
  }, [initialCategory, categoryNavNonce]);

  useEffect(() => {
    if (activeCategory !== "flags" && !themeState.settings.experimentalFlagsAcknowledged) return;
    let cancelled = false;
    void api
      .getMarketplaceRuntimeInfo()
      .then((info) => {
        if (!cancelled) setRuntimeInfo(info);
      })
      .catch(() => {
        if (!cancelled) setRuntimeInfo(null);
      });
    return () => {
      cancelled = true;
    };
  }, [activeCategory, themeState.settings.experimentalFlagsAcknowledged]);

  useEffect(() => {
    if (activeCategory !== "wrangling" && searchQuery.trim().length === 0) return;
    let cancelled = false;
    void api
      .getWranglingCacheStatus()
      .then((status) => {
        if (!cancelled) setWranglingStatus(status);
      })
      .catch((err) => {
        if (!cancelled) {
          setWranglingMsg({
            tone: "error",
            text: err instanceof Error ? err.message : String(err),
          });
        }
      });
    return () => {
      cancelled = true;
    };
  }, [activeCategory, searchQuery]);

  const handleWranglingCheck = async () => {
    setWranglingBusy("check");
    setWranglingMsg(null);
    try {
      const status = await api.checkWranglingUpdates();
      setWranglingStatus(status);
      if (status.updateAvailable && status.latestAvailableTag) {
        setWranglingMsg({
          tone: "info",
          text: t("settings.wrangling.msgUpdateAvailable", { tag: status.latestAvailableTag }),
        });
      } else if (status.latestAvailableTag) {
        setWranglingMsg({
          tone: "success",
          text: t("settings.wrangling.msgUpToDate", { tag: status.latestAvailableTag }),
        });
      } else {
        setWranglingMsg({
          tone: "info",
          text: t("settings.wrangling.msgNoRelease"),
        });
      }
    } catch (err) {
      setWranglingMsg({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setWranglingBusy(null);
    }
  };

  const handleWranglingSync = async () => {
    setWranglingBusy("sync");
    setWranglingMsg(null);
    try {
      const status = await api.syncWranglingCache();
      setWranglingStatus(status);
      setWranglingMsg({
        tone: "success",
        text: t("settings.wrangling.msgSynced", {
          tag: status.installedTag ?? "latest",
          count: status.shardCount,
        }),
      });
    } catch (err) {
      setWranglingMsg({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setWranglingBusy(null);
    }
  };

  const handleWranglingClear = async () => {
    setWranglingBusy("clear");
    setWranglingMsg(null);
    try {
      const status = await api.clearWranglingCache();
      setWranglingStatus(status);
      setWranglingMsg({
        tone: "info",
        text: t("settings.wrangling.msgCleared"),
      });
    } catch (err) {
      setWranglingMsg({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setWranglingBusy(null);
    }
  };

  const handleRunMcpTest = async () => {
    setTestingMcp(true);
    setMcpTestError(null);
    try {
      const res = await onTestMcpConnection();
      setMcpTestResult(res);
    } catch (err) {
      setMcpTestError(err instanceof Error ? err.message : String(err));
    } finally {
      setTestingMcp(false);
    }
  };

  const normalizedQuery = searchQuery.trim().toLowerCase();
  const isSearching = normalizedQuery.length > 0;
  const activeThemeCard = resolveSelectedThemeCard(themeState);

  const updateSetting = <K extends keyof AppSettingsDto>(key: K, value: AppSettingsDto[K]) => {
    onUpdateSettings({
      ...themeState.settings,
      [key]: value,
    });
  };

  const handleCopyEndpoint = () => {
    onCopyMcpEndpoint();
    setCopiedEndpoint(true);
    window.setTimeout(() => setCopiedEndpoint(false), 1800);
  };

  const handleResetTheme = () => {
    onSetTheme("reversi");
    onSetSkinFlavor("ensemble");
  };

  const handleResetTypography = () => {
    onUpdateSettings({
      ...themeState.settings,
      proseFont: "Literata",
      codeFont: "IBM Plex Mono",
      proseFontSize: 16,
    });
  };

  const handleResetMcpDefaults = () => {
    onUpdateSettings({
      ...themeState.settings,
      mcpAccessMode: "ask-before-write",
      mcpAllowDiskReload: false,
      mcpRequireChapterRevision: false,
      mcpHttpEnabled: false,
      mcpChapterReadLimit: 3,
      mcpAllowFullChapterRead: false,
    });
    if (mcpStatus.activeGrants.length > 0) {
      onRevokeAllMcpGrants();
    }
  };

  // Filter visibility helpers for live search across all sections
  const showAppearanceTheme = isSearching
    ? matchesFilter(
        normalizedQuery,
        "theme surface mode follow system paper light ao3 reversi oled darker appearance language filipino taglish wika localization region customizer color accent tint texture corners density button feel preview",
      )
    : activeCategory === "appearance";

  const showMaterialYou = isSearching
    ? matchesFilter(
        normalizedQuery,
        "material you wallpaper accent color rescan dynamic palette",
        themeState.wallpaperName,
        themeState.wallpaperStatus,
      )
    : activeCategory === "appearance";

  const showTypography = isSearching
    ? matchesFilter(
        normalizedQuery,
        "manuscript typography font prose literata georgia plus jakarta sans code html css ibm plex mono monospace size",
      )
    : activeCategory === "editor";

  const showEditorSwitches = isSearching
    ? matchesFilter(
        normalizedQuery,
        "auto-format ao3 html save highlight tag errors inline hover element info preserve scroll cursor mode tabs",
      )
    : activeCategory === "editor";

  const showPreviewSkins = isSearching
    ? matchesFilter(
        normalizedQuery,
        "ao3 preview workskin body mimic gpu hardware acceleration rendering",
      )
    : activeCategory === "preview";

  const showMcpServer = isSearching
    ? matchesFilter(
        normalizedQuery,
        "ai embedded mcp server local ipc streamable http bearer 26303 ask write read-only approval revision reload install client config reset mcp defaults antigravity agy openai codex agent quota orchestrator side question chromium",
        mcpStatus.endpoint || mcpStatus.ipcPath,
      )
    : activeCategory === "mcp";

  const showLocalModel = isSearching
    ? matchesFilter(normalizedQuery, "ai mcp local model options ask llama.cpp prompt server url")
    : activeCategory === "mcp";

  const showPluginsSecurity = isSearching
    ? matchesFilter(
        normalizedQuery,
        "plugins security sandbox er forbid unsafe code domain quarantine memory cap api access marketplace",
      )
    : activeCategory === "plugins";

  const showBrowser = isSearching
    ? matchesFilter(
        normalizedQuery,
        "browser webview gif animated image download size mb limit do not track dnt javascript privacy media",
      )
    : activeCategory === "browser";

  const showAo3Upload = isSearching
    ? matchesFilter(
        normalizedQuery,
        "ao3 archive of our own direct upload beta cookie vault auth draft ask publish cloudflare",
      )
    : activeCategory === "ao3-upload";

  const ao3UploadRelevant = showAo3Upload && themeState.settings.flagAo3DirectUpload;

  useEffect(() => {
    if (!ao3UploadRelevant) {
      setAo3UploadStage("idle");
      return;
    }
    let unlisten: (() => void) | null = null;
    let disposed = false;
    void api
      .onAo3UploadStage((stage) => {
        if (!disposed) setAo3UploadStage(stage);
      })
      .then((fn) => {
        if (disposed) {
          fn();
        } else {
          unlisten = fn;
        }
      })
      .catch(() => {});
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [ao3UploadRelevant]);

  useEffect(() => {
    if (!ao3UploadRelevant) return;
    let cancelled = false;
    setAo3UploadLoading(true);
    void api
      .ao3UploadGetStatus()
      .then((status) => {
        if (!cancelled) setAo3UploadStatus(status);
      })
      .catch(() => {})
      .finally(() => {
        if (!cancelled) setAo3UploadLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [ao3UploadRelevant]);

  const ao3UploadActiveStageLabel =
    ao3UploadStage === "decrypting"
      ? t("settings.ao3Upload.stageDecrypting")
      : ao3UploadStage === "encrypting"
        ? t("settings.ao3Upload.stageEncrypting")
        : ao3UploadStage === "verifying"
          ? t("settings.ao3Upload.stageVerifying")
          : ao3UploadBusy === "clear"
            ? t("settings.ao3Upload.stageClearing")
            : ao3UploadBusy === "capture"
              ? t("settings.ao3Upload.stageEncrypting")
              : ao3UploadBusy === "verify"
                ? t("settings.ao3Upload.stageVerifying")
                : ao3UploadLoading
                  ? t("settings.ao3Upload.stageLoading")
                  : null;

  const showWrangling = isSearching
    ? matchesFilter(
        normalizedQuery,
        "wrangling fandom character ship relationship tag autocomplete cache index json release github request",
      )
    : activeCategory === "wrangling";

  const menuStyleOptions = useMemo<SelectOption[]>(
    () => MENU_STYLE_KEYS.map((item) => ({ value: item.value, label: t(item.labelKey) })),
    [t],
  );

  const proseFontOptions = useMemo<SelectOption[]>(
    () =>
      PROSE_FONT_KEYS.map((item) => ({
        value: item.value,
        label: item.label,
        description: t(item.descKey),
      })),
    [t],
  );

  const codeFontOptions = useMemo<SelectOption[]>(
    () =>
      CODE_FONT_KEYS.map((item) => ({
        value: item.value,
        label: item.labelKey ? t(item.labelKey) : item.label ?? item.value,
        description: t(item.descKey),
      })),
    [t],
  );

  const fontSizeOptions = useMemo<SelectOption[]>(
    () =>
      FONT_SIZE_KEYS.map((item) => ({
        value: item.value,
        label: item.label,
        description: t(item.descKey),
      })),
    [t],
  );

  const filteredShortcuts = useMemo(() => {
    if (!isSearching) return KEYBOARD_SHORTCUTS;
    return KEYBOARD_SHORTCUTS.filter((item) =>
      matchesFilter(
        normalizedQuery,
        t(item.actionKey),
        t(item.scopeKey),
        item.keys,
        "keyboard shortcut",
      ),
    );
  }, [isSearching, normalizedQuery, t]);

  const showShortcuts = isSearching
    ? filteredShortcuts.length > 0
    : activeCategory === "shortcuts";

  const showFlags = isSearching
    ? matchesFilter(
        normalizedQuery,
        "flags experimental unstable marketplace github skills portal handshake deep link localhost http unencrypted insecure browser plugins network override",
      )
    : activeCategory === "flags";

  const activePendingHttpMeta = pendingHttpFlag
    ? HTTP_OVERRIDE_FLAGS.find((item) => item.key === pendingHttpFlag) ?? null
    : null;

  const handleToggleHttpOverride = (key: HttpOverrideFlagKey, nextChecked: boolean) => {
    if (!nextChecked) {
      updateSetting(key, false);
      return;
    }
    setPendingHttpFlag(key);
  };

  const hasAnySearchMatch =
    showAppearanceTheme ||
    showMaterialYou ||
    showTypography ||
    showEditorSwitches ||
    showPreviewSkins ||
    showMcpServer ||
    showLocalModel ||
    showPluginsSecurity ||
    showBrowser ||
    showWrangling ||
    showShortcuts ||
    showFlags;

  const proseFontValue = proseFontOptions.some((o) => o.value === themeState.settings.proseFont)
    ? themeState.settings.proseFont
    : "Literata";

  const codeFontValue = codeFontOptions.some((o) => o.value === themeState.settings.codeFont)
    ? themeState.settings.codeFont
    : "IBM Plex Mono";

  const fontSizeValue = fontSizeOptions.some(
    (o) => o.value === String(themeState.settings.proseFontSize),
  )
    ? String(themeState.settings.proseFontSize)
    : "16";

  return (
    <div className="settings-screen">
      <header className="settings-topbar">
        <div className="settings-topbar__left">
          {showHeaderBack && (
            <Button variant="tonal" size="sm" icon="arrow_back" onClick={onBackToEditor}>
              {hasActiveProject ? t("settings.backToEditor") : t("settings.backToWelcome")}
            </Button>
          )}
          <div className="settings-topbar__titles">
            <h1 className="settings-topbar__heading">{t("settings.heading")}</h1>
          </div>
        </div>

        <div className="settings-topbar__right">
          <div className="settings-search">
            <label htmlFor={searchInputId} className="settings-search__label">
              {t("settings.searchLabel")}
            </label>
            <div className="settings-search__box">
              <Icon name="search" size={16} className="settings-search__icon" />
              <input
                id={searchInputId}
                type="search"
                className="settings-search__input"
                placeholder={t("settings.searchPlaceholder")}
                value={searchQuery}
                onChange={(event) => setSearchQuery(event.target.value)}
              />
              {searchQuery && (
                <button
                  type="button"
                  className="settings-search__clear"
                  aria-label={t("settings.searchClearAria")}
                  onClick={() => setSearchQuery("")}
                >
                  <Icon name="close" size={14} />
                </button>
              )}
            </div>
          </div>
          <Button variant="outlined" size="sm" icon="restart_alt" onClick={onResetDefaults}>
            {t("settings.resetAll")}
          </Button>
        </div>
      </header>

      <div className="settings-layout">
        <nav className="settings-rail" aria-label={t("settings.categoriesAria")}>
          <ul className="settings-rail__list">
            {CATEGORIES.map((cat) => {
              const isActive = !isSearching && activeCategory === cat.id;
              return (
                <li key={cat.id}>
                  <button
                    type="button"
                    aria-current={isActive ? "page" : undefined}
                    className={`settings-rail__item${isActive ? " is-active" : ""}`}
                    onClick={() => {
                      setSearchQuery("");
                      setActiveCategory(cat.id);
                    }}
                  >
                    {isActive && <span className="settings-rail__bar" aria-hidden="true" />}
                    <Icon name={cat.icon} size={18} filled={isActive} />
                    <span className="settings-rail__label">{t(catLabelKey[cat.id])}</span>
                  </button>
                </li>
              );
            })}
          </ul>
        </nav>

        <main className="settings-content" aria-label={t("settings.panelsAria")}>
          <div className="settings-content__inner">
            {isSearching && (
              <div className="settings-search-banner" role="status" aria-live="polite">
                <span>
                  {t("settings.searchShowingPrefix")}{" "}
                  <strong>"{searchQuery.trim()}"</strong>
                </span>
                <Button variant="text" size="sm" onClick={() => setSearchQuery("")}>
                  {t("settings.searchClearFilter")}
                </Button>
              </div>
            )}

            {isSearching && !hasAnySearchMatch && (
              <EmptyStateCard
                icon="search"
                title={t("settings.searchEmptyTitle", { query: searchQuery.trim() })}
                description={t("settings.searchEmptyDesc")}
                actionLabel={t("settings.searchClearFilter")}
                onAction={() => setSearchQuery("")}
              />
            )}

            {showAppearanceTheme && (
              <section className="settings-card" aria-labelledby="settings-heading-language">
                <div className="settings-card__header">
                  <div>
                    <h2 id="settings-heading-language" className="settings-card__title">
                      {t("settings.languageHeading")}
                    </h2>
                    <p className="settings-card__subtitle">
                      {t("settings.languageSubtitle")}
                    </p>
                  </div>
                </div>
                <div className="settings-select-constrained">
                  <SelectField
                    label={t("settings.languageSelectLabel")}
                    value={themeState.settings.uiLanguage ?? "en"}
                    options={locales.map((loc) => ({
                      value: loc.code,
                      label: loc.label,
                    }))}
                    helperText={t("settings.languageHelper")}
                    onChange={(val) => updateSetting("uiLanguage", val as UiLanguageCode)}
                  />
                </div>
              </section>
            )}

            {showAppearanceTheme && (
              <section className="settings-card" aria-labelledby="settings-heading-theme">
                <div className="settings-card__header">
                  <div>
                    <h2 id="settings-heading-theme" className="settings-card__title">
                      {t("settings.themeHeading")}
                    </h2>
                    <p className="settings-card__subtitle">
                      {t("settings.themeSubtitle")}
                    </p>
                  </div>
                  <Button variant="outlined" size="sm" icon="restart_alt" onClick={handleResetTheme}>
                    {t("settings.resetTheme")}
                  </Button>
                </div>

                <div
                  className="theme-preview-grid"
                  role="radiogroup"
                  aria-label={t("settings.theme.groupAria")}
                >
                  {THEME_CARDS.map((card) => {
                    const isSelected = activeThemeCard === card.id;
                    return (
                      <button
                        key={card.id}
                        type="button"
                        role="radio"
                        aria-checked={isSelected}
                        className={`theme-preview-card${isSelected ? " is-selected" : ""}`}
                        onClick={() => onSetTheme(card.id)}
                      >
                        <div
                          className="theme-preview-card__swatch"
                          aria-hidden="true"
                          style={{ backgroundColor: card.previewBg }}
                        >
                          {card.isSplitPreview ? (
                            <div className="theme-preview-card__split">
                              <span
                                className="theme-preview-card__split-half"
                                style={{ backgroundColor: "#141213" }}
                              />
                              <span
                                className="theme-preview-card__split-half"
                                style={{ backgroundColor: "#faf7f4" }}
                              />
                            </div>
                          ) : null}
                          <span
                            className="theme-preview-card__mini-bar"
                            style={{ backgroundColor: card.previewSurface }}
                          >
                            <span
                              className="theme-preview-card__mini-dot"
                              style={{ backgroundColor: card.previewAccent }}
                            />
                          </span>
                          <span className="theme-preview-card__mini-lines">
                            <span
                              className="theme-preview-card__mini-line is-wide"
                              style={{ backgroundColor: card.previewText }}
                            />
                            <span
                              className="theme-preview-card__mini-line is-short"
                              style={{ backgroundColor: card.previewAccent }}
                            />
                          </span>
                        </div>

                        <div className="theme-preview-card__meta">
                          <span className="theme-preview-card__title-row">
                            <span className="theme-preview-card__title">{t(card.labelKey)}</span>
                            {isSelected && (
                              <Icon
                                name="check_circle"
                                size={16}
                                filled
                                className="theme-preview-card__check"
                              />
                            )}
                          </span>
                          <span className="theme-preview-card__desc">{t(card.descKey)}</span>
                        </div>
                      </button>
                    );
                  })}
                </div>
              </section>
            )}

            {showAppearanceTheme && (
              <section className="settings-card" aria-labelledby="settings-heading-menustyle">
                <div className="settings-card__header">
                  <div>
                    <h2 id="settings-heading-menustyle" className="settings-card__title">
                      {t("settings.menuStyleHeading")}
                    </h2>
                    <p className="settings-card__subtitle">
                      {t("settings.menuStyleSubtitle")}
                    </p>
                  </div>
                </div>

                <div className="settings-select-constrained">
                  <SelectField
                    label={t("settings.menuStyle.label")}
                    value={themeState.settings.contextMenuStyle || "material-expressive"}
                    options={menuStyleOptions}
                    helperText={t("settings.menuStyle.helper")}
                    onChange={(val) => updateSetting("contextMenuStyle", val as ContextMenuStyle)}
                  />
                </div>
              </section>
            )}

            {showAppearanceTheme && (
              <AppearanceCustomizerCard
                themeState={themeState}
                onApply={(patch) => onUpdateSettings({ ...themeState.settings, ...patch })}
              />
            )}

            {showMaterialYou && (
              <section className="settings-card" aria-labelledby="settings-heading-materialyou">
                <div className="settings-card__header">
                  <div>
                    <h2 id="settings-heading-materialyou" className="settings-card__title">
                      {t("settings.materialYou.heading")}
                    </h2>
                    <p className="settings-card__subtitle">
                      {t("settings.materialYou.subtitle")}
                    </p>
                  </div>
                </div>

                <SwitchControl
                  label={t("settings.materialYou.toggleLabel")}
                  description={t("settings.materialYou.toggleDesc")}
                  checked={themeState.isMaterialYou}
                  onChange={(checked) => onSetSkinFlavor(checked ? "materialyou" : "ensemble")}
                />

                <div className="settings-wallpaper-row">
                  <div className="settings-wallpaper-info">
                    <span
                      className="settings-wallpaper-swatch"
                      aria-hidden="true"
                      style={{ backgroundColor: themeState.materialYouAccentHex || "#990000" }}
                    />
                    <div className="settings-wallpaper-text">
                      <span className="settings-wallpaper-name">
                        {themeState.wallpaperName || t("settings.materialYou.defaultPalette")}
                      </span>
                      <span className="settings-wallpaper-status">
                        {themeState.wallpaperStatus || t("settings.materialYou.defaultStatus")}
                      </span>
                    </div>
                  </div>
                  <Button
                    variant="outlined"
                    size="sm"
                    icon="refresh"
                    onClick={onRescanWallpaper}
                  >
                    {t("settings.materialYou.rescan")}
                  </Button>
                </div>
              </section>
            )}

            {showTypography && (
              <section className="settings-card" aria-labelledby="settings-heading-typography">
                <div className="settings-card__header">
                  <div>
                    <h2 id="settings-heading-typography" className="settings-card__title">
                      {t("settings.editor.typographyHeading")}
                    </h2>
                    <p className="settings-card__subtitle">
                      {t("settings.editor.typographySubtitle")}
                    </p>
                  </div>
                  <Button
                    variant="outlined"
                    size="sm"
                    icon="restart_alt"
                    onClick={handleResetTypography}
                  >
                    {t("settings.editor.resetTypography")}
                  </Button>
                </div>

                <div className="settings-fields-grid">
                  <SelectField
                    label={t("settings.editor.proseFontLabel")}
                    value={proseFontValue}
                    options={proseFontOptions}
                    onChange={(val) => updateSetting("proseFont", val)}
                    helperText={t("settings.editor.proseFontHelper")}
                  />
                  <SelectField
                    label={t("settings.editor.codeFontLabel")}
                    value={codeFontValue}
                    options={codeFontOptions}
                    onChange={(val) => updateSetting("codeFont", val)}
                    helperText={t("settings.editor.codeFontHelper")}
                  />
                  <SelectField
                    label={t("settings.editor.fontSizeLabel")}
                    value={fontSizeValue}
                    options={fontSizeOptions}
                    onChange={(val) => updateSetting("proseFontSize", Number(val))}
                    helperText={t("settings.editor.fontSizeHelper")}
                  />
                </div>
              </section>
            )}

            {showEditorSwitches && (
              <section className="settings-card" aria-labelledby="settings-heading-editor-behavior">
                <div className="settings-card__header">
                  <div>
                    <h2 id="settings-heading-editor-behavior" className="settings-card__title">
                      {t("settings.editor.behaviorHeading")}
                    </h2>
                    <p className="settings-card__subtitle">
                      {t("settings.editor.behaviorSubtitle")}
                    </p>
                  </div>
                </div>

                <div className="settings-switch-list">
                  <SwitchControl
                    label={t("settings.editor.autoFormatLabel")}
                    description={t("settings.editor.autoFormatDesc")}
                    checked={themeState.settings.autoFormatHtml}
                    onChange={(checked) => updateSetting("autoFormatHtml", checked)}
                  />
                  <SwitchControl
                    label={t("settings.editor.highlightErrorsLabel")}
                    description={t("settings.editor.highlightErrorsDesc")}
                    checked={themeState.settings.highlightErrors}
                    onChange={(checked) => updateSetting("highlightErrors", checked)}
                  />
                  <SwitchControl
                    label={t("settings.editor.hoverInfoLabel")}
                    description={t("settings.editor.hoverInfoDesc")}
                    checked={themeState.settings.hoverElementInfo}
                    onChange={(checked) => updateSetting("hoverElementInfo", checked)}
                  />
                  <SwitchControl
                    label={t("settings.editor.preserveTabLabel")}
                    description={t("settings.editor.preserveTabDesc")}
                    checked={themeState.settings.preserveTabState}
                    onChange={(checked) => updateSetting("preserveTabState", checked)}
                  />
                </div>
              </section>
            )}

            {showPreviewSkins && (
              <section className="settings-card" aria-labelledby="settings-heading-preview">
                <div className="settings-card__header">
                  <div>
                    <h2 id="settings-heading-preview" className="settings-card__title">
                      {t("settings.preview.heading")}
                    </h2>
                    <p className="settings-card__subtitle">
                      {t("settings.preview.subtitle")}
                    </p>
                  </div>
                </div>

                <div className="settings-switch-list">
                  <SwitchControl
                    label={t("settings.preview.mimicBodyLabel")}
                    description={t("settings.preview.mimicBodyDesc")}
                    checked={themeState.settings.mimicAo3Body}
                    onChange={(checked) => updateSetting("mimicAo3Body", checked)}
                  />
                  <SwitchControl
                    label={t("settings.preview.gpuLabel")}
                    description={t("settings.preview.gpuDesc")}
                    checked={themeState.settings.gpuAcceleration}
                    onChange={(checked) => updateSetting("gpuAcceleration", checked)}
                  />
                </div>
              </section>
            )}

            {showMcpServer && (
              <section className="settings-card" aria-labelledby="settings-heading-mcp">
                <div className="settings-card__header">
                  <div>
                    <h2 id="settings-heading-mcp" className="settings-card__title">
                      {t("settings.mcp.heading")}
                    </h2>
                    <p className="settings-card__subtitle">
                      {t("settings.mcp.subtitle")}
                    </p>
                  </div>
                </div>

                <div className="settings-mcp-endpoint-box">
                  <div className="settings-mcp-endpoint-box__info">
                    <span className="settings-mcp-endpoint-box__status">
                      <Icon
                        name={
                          mcpStatus.running && themeState.settings.allowMcpAccess
                            ? "check_circle"
                            : "pause_circle"
                        }
                        size={16}
                        className={
                          mcpStatus.running && themeState.settings.allowMcpAccess
                            ? "settings-mcp-status-icon is-online"
                            : "settings-mcp-status-icon is-offline"
                        }
                      />
                      <span>
                        {mcpStatus.running && themeState.settings.allowMcpAccess
                          ? mcpStatus.connectedClients === 1
                            ? t("settings.mcp.statusActiveOne", { count: mcpStatus.connectedClients })
                            : t("settings.mcp.statusActiveMany", { count: mcpStatus.connectedClients })
                          : mcpStatus.running
                            ? t("settings.mcp.statusOff")
                            : t("settings.mcp.statusStopped")}
                      </span>
                    </span>
                    <code className="settings-mcp-endpoint-box__code">
                      {mcpStatus.ipcPath || t("settings.mcp.ipcFallback")}
                    </code>
                    {mcpStatus.httpEnabled && mcpStatus.endpoint && (
                      <span className="settings-mcp-endpoint-box__discovery">
                        {t("settings.mcp.httpLabel")} <code>{mcpStatus.endpoint}</code>
                      </span>
                    )}
                    {mcpStatus.discoveryFilePath && (
                      <span className="settings-mcp-endpoint-box__discovery">
                        {t("settings.mcp.discoveryLabel")} <code>{mcpStatus.discoveryFilePath}</code>
                      </span>
                    )}
                  </div>
                  <Button
                    variant="outlined"
                    size="sm"
                    icon={copiedEndpoint ? "check" : "content_copy"}
                    onClick={handleCopyEndpoint}
                  >
                    {copiedEndpoint
                      ? t("settings.mcp.copied")
                      : mcpStatus.httpEnabled
                        ? t("settings.mcp.copyEndpoint")
                        : t("settings.mcp.copyIpcPath")}
                  </Button>
                </div>

                <div className="settings-switch-list">
                  <SwitchControl
                    label={t("settings.mcp.allowAccessLabel")}
                    description={t("settings.mcp.allowAccessDesc")}
                    checked={themeState.settings.allowMcpAccess}
                    onChange={(checked) => onToggleMcp(checked)}
                  />
                </div>

                <fieldset
                  className="settings-radio-group"
                  role="radiogroup"
                  aria-label={t("settings.mcp.accessModeAria")}
                  disabled={!themeState.settings.allowMcpAccess}
                >
                  <legend className="settings-radio-group__legend">{t("settings.mcp.accessModeLegend")}</legend>
                  {(
                    [
                      {
                        value: "ask-before-write",
                        title: t("settings.mcp.mode.askTitle"),
                        desc: t("settings.mcp.mode.askDesc"),
                      },
                      {
                        value: "always-allow",
                        title: t("settings.mcp.mode.allowTitle"),
                        desc: t("settings.mcp.mode.allowDesc"),
                      },
                      {
                        value: "read-only",
                        title: t("settings.mcp.mode.readOnlyTitle"),
                        desc: t("settings.mcp.mode.readOnlyDesc"),
                      },
                    ] as const
                  ).map((opt) => {
                    const selected = themeState.settings.mcpAccessMode === opt.value;
                    const disabled = !themeState.settings.allowMcpAccess;
                    return (
                      <label
                        key={opt.value}
                        className={`settings-radio-option${selected ? " is-selected" : ""}${disabled ? " is-disabled" : ""}`}
                      >
                        <input
                          type="radio"
                          name="mcp-access-mode"
                          value={opt.value}
                          checked={selected}
                          disabled={disabled}
                          onChange={() => updateSetting("mcpAccessMode", opt.value as McpAccessMode)}
                        />
                        <span className="settings-radio-option__text">
                          <span className="settings-radio-option__title">{opt.title}</span>
                          <span className="settings-radio-option__desc">{opt.desc}</span>
                        </span>
                      </label>
                    );
                  })}
                </fieldset>

                <div className="settings-switch-list">
                  <SwitchControl
                    label={t("settings.mcp.diskReloadLabel")}
                    description={t("settings.mcp.diskReloadDesc")}
                    checked={themeState.settings.mcpAllowDiskReload}
                    disabled={!themeState.settings.allowMcpAccess}
                    onChange={(checked) => updateSetting("mcpAllowDiskReload", checked)}
                  />
                  <SwitchControl
                    label={t("settings.mcp.revisionCheckLabel")}
                    description={t("settings.mcp.revisionCheckDesc")}
                    checked={themeState.settings.mcpRequireChapterRevision}
                    disabled={!themeState.settings.allowMcpAccess}
                    onChange={(checked) => updateSetting("mcpRequireChapterRevision", checked)}
                  />
                  <SwitchControl
                    label={t("settings.mcp.fullChapterReadLabel")}
                    description={t("settings.mcp.fullChapterReadDesc")}
                    checked={Boolean(themeState.settings.mcpAllowFullChapterRead)}
                    disabled={!themeState.settings.allowMcpAccess}
                    onChange={(checked) => updateSetting("mcpAllowFullChapterRead", checked)}
                  />
                  <div className="settings-inline-select-row">
                    <div className="settings-inline-select-row__text">
                      <span className="settings-inline-select-row__label">
                        {t("settings.mcp.chapterReadLimitLabel")}
                      </span>
                      <p className="settings-inline-select-row__desc">
                        {t("settings.mcp.chapterReadLimitDesc")}
                      </p>
                    </div>
                    <SelectField
                      label={t("settings.mcp.chapterReadLimitLabel")}
                      hideLabel
                      width="md"
                      menuMinWidth={160}
                      disabled={
                        !themeState.settings.allowMcpAccess ||
                        Boolean(themeState.settings.mcpAllowFullChapterRead) ||
                        themeState.settings.mcpAccessMode === "always-allow"
                      }
                      value={String(themeState.settings.mcpChapterReadLimit ?? 3)}
                      options={[
                        { value: "1", label: "1 chapter" },
                        { value: "3", label: "3 chapters" },
                        { value: "5", label: "5 chapters" },
                        { value: "10", label: "10 chapters" },
                      ]}
                      onChange={(val) => updateSetting("mcpChapterReadLimit", Number(val))}
                    />
                  </div>
                  <SwitchControl
                    label={t("settings.mcp.httpEnabledLabel")}
                    description={t("settings.mcp.httpEnabledDesc")}
                    checked={themeState.settings.mcpHttpEnabled}
                    disabled={!themeState.settings.allowMcpAccess}
                    onChange={(checked) => updateSetting("mcpHttpEnabled", checked)}
                  />
                </div>

                {(mcpTestResult || mcpTestError) && (
                  <div
                    className={`settings-mcp-test-result ${mcpTestError || !mcpTestResult?.success ? "is-error" : "is-ok"}`}
                    role="status"
                  >
                    <div>
                      <strong>{mcpTestError ? t("settings.mcp.testFailed") : mcpTestResult?.statusMessage}</strong>
                      {mcpTestError && <span>: {mcpTestError}</span>}
                    </div>
                    {mcpTestResult && (
                      <div className="settings-mcp-test-result__meta">
                        {t("settings.mcp.metaIpc")}:{" "}
                        {mcpTestResult.ipcReachable
                          ? t("settings.mcp.metaReachable")
                          : t("settings.mcp.metaOffline")}{" "}
                        | {t("settings.mcp.metaHttp")}:{" "}
                        {mcpTestResult.httpEnabled
                          ? mcpTestResult.loopbackReachable
                            ? mcpTestResult.httpAuthEnforced
                              ? t("settings.mcp.metaHttpActiveAuth")
                              : t("settings.mcp.metaHttpActiveOpen")
                            : t("settings.mcp.metaHttpUnreachable")
                          : t("settings.mcp.metaHttpDisabled")}{" "}
                        | {t("settings.mcp.metaLatency", { ms: mcpTestResult.latencyMs })}
                      </div>
                    )}
                  </div>
                )}

                <div className="settings-actions-row">
                  <Button
                    variant="outlined"
                    icon="network_check"
                    disabled={testingMcp}
                    onClick={() => void handleRunMcpTest()}
                  >
                    {testingMcp ? t("settings.mcp.testing") : t("settings.mcp.testConnection")}
                  </Button>
                  <Button variant="tonal" icon="hub" onClick={onInstallMcpConfigs}>
                    {t("settings.mcp.installConfigs")}
                  </Button>
                  {onOpenSkills && (
                    <Button variant="outlined" icon="menu_book" onClick={onOpenSkills}>
                      {t("settings.mcp.manageSkills")}
                    </Button>
                  )}
                  {mcpStatus.activeGrants.length > 0 && (
                    <Button variant="outlined" icon="block" onClick={onRevokeAllMcpGrants}>
                      {t("settings.mcp.revokeGrants", { count: mcpStatus.activeGrants.length })}
                    </Button>
                  )}
                  {mcpStatus.httpEnabled && onRotateMcpToken && (
                    <Button variant="outlined" icon="key" onClick={onRotateMcpToken}>
                      {t("settings.mcp.rotateToken")}
                    </Button>
                  )}
                  <Button variant="outlined" icon="restart_alt" onClick={handleResetMcpDefaults}>
                    {t("settings.mcp.resetDefaults")}
                  </Button>
                </div>

                <div className="settings-security-well">
                  <Icon name="menu_book" size={18} className="settings-security-well__icon" />
                  <div className="settings-security-well__body">
                    <div className="settings-security-well__title">
                      {t("settings.mcp.otherClientsTitle")}
                    </div>
                    <p className="settings-security-well__desc">
                      {t("settings.mcp.otherClientsDescBefore")}{" "}
                      <code>--mcp-bridge</code>{" "}
                      {t("settings.mcp.otherClientsDescAfter")}
                    </p>
                  </div>
                </div>
              </section>
            )}

            {showMcpServer && !themeState.settings.allowMcpAccess && (
              <div className="settings-note-banner" role="note">
                <Icon name="visibility_off" size={16} />
                <span>{t("settings.mcp.puristHiddenNote")}</span>
              </div>
            )}

            {showMcpServer && [AntigravityIntegrationCard, CodexIntegrationCard].map((ProviderCard) => (
              <ProviderCard key={ProviderCard.name}
                themeState={themeState}
                onUpdateSettings={onUpdateSettings}
                onThemeStateChange={(next) => {
                  if (onThemeStateChange) onThemeStateChange(next);
                  else onUpdateSettings(next.settings);
                }}
              />
            ))}

            {showLocalModel && themeState.settings.allowMcpAccess && (
              <details
                className="local-model-options"
                onToggle={({ currentTarget }) => {
                  setLocalModelOpen(currentTarget.open);
                  if (currentTarget.open) currentTarget.scrollIntoView({ block: "start" });
                }}
              >
                <summary>
                  {t("settings.mcp.localModelSummary")}
                  <Icon name="expand_more" size={20} />
                </summary>
                <LocalModelForm
                  canShare={hasActiveProject && mcpStatus.running && mcpStatus.allowMcpAccess}
                  isOpen={localModelOpen}
                />
              </details>
            )}

            {showPluginsSecurity && (
              <section className="settings-card" aria-labelledby="settings-heading-plugins">
                <div className="settings-card__header">
                  <div>
                    <h2 id="settings-heading-plugins" className="settings-card__title">
                      {t("settings.plugins.heading")}
                    </h2>
                    <p className="settings-card__subtitle">
                      {t("settings.plugins.subtitle")}
                    </p>
                  </div>
                </div>

                <div className="settings-security-well">
                  <Icon name="shield" size={18} className="settings-security-well__icon" />
                  <div className="settings-security-well__body">
                    <div className="settings-security-well__title">
                      {t("settings.plugins.localWarningTitle")}
                    </div>
                    <p className="settings-security-well__desc">
                      {t("settings.plugins.localWarningDesc")}
                    </p>
                  </div>
                </div>

                <div className="settings-switch-list">
                  <SwitchControl
                    label={t("settings.plugins.apiAccessLabel")}
                    description={t("settings.plugins.apiAccessDesc")}
                    checked={themeState.settings.allowApiAccess}
                    onChange={(checked) => updateSetting("allowApiAccess", checked)}
                  />
                </div>

                {(onOpenPlugins || onOpenMarketplace) && (
                  <div className="settings-actions-row">
                    {onOpenPlugins && (
                      <Button variant="tonal" icon="extension" onClick={onOpenPlugins}>
                        {t("settings.plugins.manageInstalled")}
                      </Button>
                    )}
                    {onOpenMarketplace && (
                      <Button variant="outlined" icon="storefront" onClick={onOpenMarketplace}>
                        {t("settings.plugins.openMarketplace")}
                      </Button>
                    )}
                  </div>
                )}
              </section>
            )}

            {showBrowser && (
              <>
                <section className="settings-card" aria-labelledby="settings-heading-browser-privacy">
                  <div className="settings-card__header">
                    <div>
                      <h2 id="settings-heading-browser-privacy" className="settings-card__title">
                        {t("settings.browser.privacyHeading")}
                      </h2>
                      <p className="settings-card__subtitle">
                        {t("settings.browser.privacySubtitle")}
                      </p>
                    </div>
                  </div>
                  <div className="settings-switch-list">
                    <SwitchControl
                      checked={Boolean(themeState.settings.browserDisableJavascript)}
                      onChange={(checked) => updateSetting("browserDisableJavascript", checked)}
                      label={t("settings.browser.disableJsLabel")}
                      description={t("settings.browser.disableJsDesc")}
                    />
                    <SwitchControl
                      checked={themeState.settings.browserSendDoNotTrack ?? true}
                      onChange={(checked) => updateSetting("browserSendDoNotTrack", checked)}
                      label={t("settings.browser.dntLabel")}
                      description={t("settings.browser.dntDesc")}
                    />
                  </div>
                </section>

                <section className="settings-card" aria-labelledby="settings-heading-browser-media">
                  <div className="settings-card__header">
                    <div>
                      <h2 id="settings-heading-browser-media" className="settings-card__title">
                        {t("settings.browser.mediaHeading")}
                      </h2>
                      <p className="settings-card__subtitle">
                        {t("settings.browser.mediaSubtitle")}
                      </p>
                    </div>
                  </div>
                  <div className="settings-switch-list">
                    <SwitchControl
                      checked={Boolean(themeState.settings.browserDisableGifRender)}
                      onChange={(checked) => updateSetting("browserDisableGifRender", checked)}
                      label={t("settings.browser.disableGifLabel")}
                      description={t("settings.browser.disableGifDesc")}
                    />
                    <SwitchControl
                      checked={themeState.settings.browserRejectOversizedImages ?? true}
                      onChange={(checked) => updateSetting("browserRejectOversizedImages", checked)}
                      label={t("settings.browser.rejectOversizedLabel")}
                      description={t("settings.browser.rejectOversizedDesc")}
                    />
                  </div>
                  <div className="form-field">
                    <label htmlFor="browser-max-image-mb" className="form-field__label">
                      {t("settings.browser.maxImageLabel")}
                    </label>
                    <div className="settings-size-row">
                      <input
                        id="browser-max-image-mb"
                        type="number"
                        min={1}
                        max={100}
                        step={1}
                        className="form-input settings-size-input"
                        disabled={!(themeState.settings.browserRejectOversizedImages ?? true)}
                        value={themeState.settings.browserMaxImageDownloadMb ?? 5}
                        onChange={(event) => {
                          const parsed = Number.parseInt(event.target.value, 10);
                          const clamped = Number.isFinite(parsed)
                            ? Math.min(100, Math.max(1, parsed))
                            : 5;
                          updateSetting("browserMaxImageDownloadMb", clamped);
                        }}
                      />
                      {[2, 5, 10, 25].map((preset) => {
                        const isSelected =
                          (themeState.settings.browserMaxImageDownloadMb ?? 5) === preset;
                        return (
                          <Button
                            key={preset}
                            variant={isSelected ? "tonal" : "outlined"}
                            size="sm"
                            disabled={!(themeState.settings.browserRejectOversizedImages ?? true)}
                            onClick={() => updateSetting("browserMaxImageDownloadMb", preset)}
                          >
                            {t("settings.browser.presetBtn", { size: preset })}
                          </Button>
                        );
                      })}
                    </div>
                    <p className="form-field__helper">{t("settings.browser.maxImageHelper")}</p>
                  </div>
                  <div className="settings-note-banner" role="note">
                    <Icon name="info" size={16} />
                    <span>{t("settings.browser.scopeNote")}</span>
                  </div>
                </section>

                <section className="settings-card" aria-labelledby="settings-heading-browser-data">
                  <div className="settings-card__header">
                    <div>
                      <h2 id="settings-heading-browser-data" className="settings-card__title">
                        {t("settings.browser.dataHeading")}
                      </h2>
                      <p className="settings-card__subtitle">
                        {t("settings.browser.dataSubtitle")}
                      </p>
                    </div>
                  </div>
                  <div className="settings-switch-list">
                    <SwitchControl
                      checked={clearBrowserCache}
                      onChange={setClearBrowserCache}
                      label={t("settings.browser.clearCacheLabel")}
                      description={t("settings.browser.clearCacheDesc")}
                    />
                    <SwitchControl
                      checked={clearBrowserCookies}
                      onChange={setClearBrowserCookies}
                      label={t("settings.browser.clearCookiesLabel")}
                      description={t("settings.browser.clearCookiesDesc")}
                    />
                  </div>
                  <div className="settings-actions-row">
                    <Button
                      variant="tonal"
                      icon="delete_sweep"
                      disabled={clearingBrowserData || (!clearBrowserCache && !clearBrowserCookies)}
                      onClick={() => {
                        if (!clearBrowserCache && !clearBrowserCookies) {
                          setClearBrowserMsg({
                            tone: "error",
                            text: t("settings.browser.clearDataSelectOne"),
                          });
                          return;
                        }
                        setClearingBrowserData(true);
                        setClearBrowserMsg(null);
                        void api
                          .browserClearBrowsingData(clearBrowserCache, clearBrowserCookies)
                          .then((res) => {
                            setClearBrowserMsg({ tone: "success", text: res.message });
                          })
                          .catch((err) => {
                            setClearBrowserMsg({
                              tone: "error",
                              text: err instanceof Error ? err.message : String(err),
                            });
                          })
                          .finally(() => {
                            setClearingBrowserData(false);
                          });
                      }}
                    >
                      {clearingBrowserData
                        ? t("settings.browser.clearingDataBtn")
                        : t("settings.browser.clearDataBtn")}
                    </Button>
                  </div>
                  {clearBrowserMsg && (
                    <div
                      className={
                        clearBrowserMsg.tone === "error"
                          ? "flags-danger-banner"
                          : "settings-note-banner"
                      }
                      role={clearBrowserMsg.tone === "error" ? "alert" : "status"}
                    >
                      <Icon
                        name={clearBrowserMsg.tone === "error" ? "error" : "check_circle"}
                        size={16}
                      />
                      <span>{clearBrowserMsg.text}</span>
                    </div>
                  )}
                </section>
              </>
            )}

            {showAo3Upload && (
              <>
                {!themeState.settings.flagAo3DirectUpload ? (
                  <section className="settings-card" aria-labelledby="settings-heading-ao3-upload-off">
                    <div className="settings-card__header">
                      <div>
                        <h2 id="settings-heading-ao3-upload-off" className="settings-card__title">
                          {t("settings.ao3Upload.disabledHeading")}
                        </h2>
                        <p className="settings-card__subtitle">
                          {t("settings.ao3Upload.disabledDesc")}
                        </p>
                      </div>
                    </div>
                    <div className="settings-actions-row">
                      <Button
                        variant="tonal"
                        icon="science"
                        onClick={() => {
                          setSearchQuery("");
                          setActiveCategory("flags");
                        }}
                      >
                        {t("settings.ao3Upload.openFlagsBtn")}
                      </Button>
                    </div>
                  </section>
                ) : (
                  <>
                    <section className="settings-card" aria-labelledby="settings-heading-ao3-upload-auth">
                      <div className="settings-card__header">
                        <div>
                          <h2 id="settings-heading-ao3-upload-auth" className="settings-card__title">
                            {t("settings.ao3Upload.authHeading")}
                          </h2>
                          <p className="settings-card__subtitle">
                            {t("settings.ao3Upload.authSubtitle")}
                          </p>
                        </div>
                      </div>

                      <div className="modal-meta-strip">
                        <span className="modal-meta-chip">
                          <Icon
                            name={
                              ao3UploadStage === "decrypting"
                                ? "lock_open"
                                : ao3UploadStatus?.vault.authenticated
                                  ? "verified_user"
                                  : "person_off"
                            }
                            size={14}
                          />
                          <span>
                            {ao3UploadStage === "decrypting"
                              ? t("settings.ao3Upload.statusDecrypting")
                              : ao3UploadStatus?.vault.authenticated
                                ? t("settings.ao3Upload.statusSignedIn", {
                                    user: ao3UploadStatus.vault.username || "AO3 User",
                                  })
                                : t("settings.ao3Upload.statusSignedOut")}
                          </span>
                        </span>
                        <span className="modal-meta-chip">
                          <Icon name="lock" size={14} />
                          <span>{t("settings.ao3Upload.vaultEncrypted")}</span>
                        </span>
                        <span className="modal-meta-chip">
                          <Icon name="cookie" size={14} />
                          <span>
                            {t("settings.ao3Upload.cookieCount", {
                              count: ao3UploadStatus?.vault.cookieCount ?? 0,
                            })}
                          </span>
                        </span>
                        {ao3UploadStatus?.vault.hasCfClearance && (
                          <span className="modal-meta-chip">
                            <Icon name="shield" size={14} />
                            <span>{t("settings.ao3Upload.cfClearanceActive")}</span>
                          </span>
                        )}
                      </div>

                      {ao3UploadActiveStageLabel && (
                        <div className="settings-note-banner" role="status" aria-live="polite">
                          <M3LoadingIndicator
                            size="md"
                            contained
                            label={ao3UploadActiveStageLabel}
                            layout="row"
                          />
                        </div>
                      )}

                      {ao3UploadStatus?.vault.lastVerifiedAt && (
                        <p className="form-field__hint" style={{ marginTop: "0.35rem" }}>
                          {t("settings.ao3Upload.lastVerified", {
                            when: new Date(ao3UploadStatus.vault.lastVerifiedAt).toLocaleString(),
                          })}
                        </p>
                      )}

                      <div
                        className="settings-actions-row"
                        style={{ flexWrap: "wrap", justifyContent: "flex-start", gap: "0.5rem" }}
                      >
                        <Button
                          variant="primary"
                          icon="open_in_browser"
                          disabled={ao3UploadBusy !== null || ao3UploadLoading}
                          onClick={() => {
                            setAo3UploadBusy("browser");
                            setAo3UploadMsg(null);
                            void api
                              .ao3UploadOpenAuthBrowser()
                              .then((st) => {
                                setAo3UploadStatus(st);
                              })
                              .catch((err) => {
                                setAo3UploadMsg({
                                  tone: "error",
                                  text: err instanceof Error ? err.message : String(err),
                                });
                              })
                              .finally(() => setAo3UploadBusy(null));
                          }}
                        >
                          {t("settings.ao3Upload.openBrowserBtn")}
                        </Button>
                        <Button
                          variant="tonal"
                          icon="key"
                          disabled={ao3UploadBusy !== null || ao3UploadLoading}
                          onClick={() => {
                            setAo3UploadBusy("capture");
                            setAo3UploadMsg(null);
                            void api
                              .ao3UploadCaptureBrowserAuth()
                              .then((res) => {
                                setAo3UploadStatus((prev) =>
                                  prev ? { ...prev, vault: res.vault } : prev,
                                );
                                if (res.ok) {
                                  setAo3UploadMsg({ tone: "success", text: res.message });
                                } else if (
                                  res.errorKind === "cloudflare_challenge" ||
                                  res.errorKind === "cloudflare_blocked"
                                ) {
                                  setAo3UploadMsg({
                                    tone: "warning",
                                    title: t("settings.ao3Upload.cfBannerTitle"),
                                    text: res.message,
                                  });
                                } else {
                                  setAo3UploadMsg({ tone: "error", text: res.message });
                                }
                              })
                              .catch((err) => {
                                setAo3UploadMsg({
                                  tone: "error",
                                  text: err instanceof Error ? err.message : String(err),
                                });
                              })
                              .finally(() => setAo3UploadBusy(null));
                          }}
                        >
                          {t("settings.ao3Upload.captureBtn")}
                        </Button>
                        <Button
                          variant="outlined"
                          icon="refresh"
                          disabled={
                            ao3UploadBusy !== null ||
                            ao3UploadLoading ||
                            !ao3UploadStatus?.vault.authenticated
                          }
                          onClick={() => {
                            setAo3UploadBusy("verify");
                            setAo3UploadMsg(null);
                            void api
                              .ao3UploadVerifySession()
                              .then((res) => {
                                setAo3UploadStatus((prev) =>
                                  prev ? { ...prev, vault: res.vault } : prev,
                                );
                                if (res.ok) {
                                  setAo3UploadMsg({ tone: "success", text: res.message });
                                } else if (
                                  res.errorKind === "cloudflare_challenge" ||
                                  res.errorKind === "cloudflare_blocked"
                                ) {
                                  setAo3UploadMsg({
                                    tone: "warning",
                                    title: t("settings.ao3Upload.cfBannerTitle"),
                                    text: res.message,
                                  });
                                } else {
                                  setAo3UploadMsg({ tone: "error", text: res.message });
                                }
                              })
                              .catch((err) => {
                                setAo3UploadMsg({
                                  tone: "error",
                                  text: err instanceof Error ? err.message : String(err),
                                });
                              })
                              .finally(() => setAo3UploadBusy(null));
                          }}
                        >
                          {t("settings.ao3Upload.verifyBtn")}
                        </Button>
                        <Button
                          variant="text"
                          icon="delete_sweep"
                          disabled={ao3UploadBusy !== null || ao3UploadLoading}
                          onClick={() => {
                            setAo3UploadBusy("clear");
                            setAo3UploadMsg(null);
                            void api
                              .ao3UploadClearAuth()
                              .then((st) => {
                                setAo3UploadStatus(st);
                                setAo3UploadMsg({
                                  tone: "info",
                                  text: t("settings.ao3Upload.clearedMsg"),
                                });
                              })
                              .catch((err) => {
                                setAo3UploadMsg({
                                  tone: "error",
                                  text: err instanceof Error ? err.message : String(err),
                                });
                              })
                              .finally(() => setAo3UploadBusy(null));
                          }}
                        >
                          {t("settings.ao3Upload.clearBtn")}
                        </Button>
                      </div>

                      {ao3UploadMsg && (
                        <div
                          className={
                            ao3UploadMsg.tone === "error"
                              ? "flags-danger-banner"
                              : ao3UploadMsg.tone === "warning"
                                ? "flags-warning-banner"
                                : "settings-note-banner"
                          }
                          role={ao3UploadMsg.tone === "error" || ao3UploadMsg.tone === "warning" ? "alert" : "status"}
                        >
                          <Icon
                            name={
                              ao3UploadMsg.tone === "error"
                                ? "error"
                                : ao3UploadMsg.tone === "warning"
                                  ? "verified_user"
                                  : ao3UploadMsg.tone === "success"
                                    ? "check_circle"
                                    : "info"
                            }
                            size={16}
                          />
                          <div>
                            {ao3UploadMsg.title && (
                              <strong style={{ display: "block" }}>{ao3UploadMsg.title}</strong>
                            )}
                            <span>{ao3UploadMsg.text}</span>
                          </div>
                        </div>
                      )}

                      <div className="settings-note-banner" role="note">
                        <Icon name="info" size={16} />
                        <span>{t("settings.ao3Upload.existingOnlyNote")}</span>
                      </div>
                    </section>

                    <section className="settings-card" aria-labelledby="settings-heading-ao3-upload-mode">
                      <div className="settings-card__header">
                        <div>
                          <h2 id="settings-heading-ao3-upload-mode" className="settings-card__title">
                            {t("settings.ao3Upload.modeHeading")}
                          </h2>
                          <p className="settings-card__subtitle">
                            {t("settings.ao3Upload.modeSubtitle")}
                          </p>
                        </div>
                      </div>

                      <fieldset
                        className="settings-radio-group"
                        role="radiogroup"
                        aria-label={t("settings.ao3Upload.modeHeading")}
                        disabled={ao3UploadBusy !== null}
                      >
                        {(
                          [
                            {
                              value: "draft" as Ao3UploadMode,
                              titleKey: "settings.ao3Upload.modeDraftTitle" as TranslationKey,
                              descKey: "settings.ao3Upload.modeDraftDesc" as TranslationKey,
                            },
                            {
                              value: "ask" as Ao3UploadMode,
                              titleKey: "settings.ao3Upload.modeAskTitle" as TranslationKey,
                              descKey: "settings.ao3Upload.modeAskDesc" as TranslationKey,
                            },
                            {
                              value: "publish" as Ao3UploadMode,
                              titleKey: "settings.ao3Upload.modePublishTitle" as TranslationKey,
                              descKey: "settings.ao3Upload.modePublishDesc" as TranslationKey,
                            },
                          ] as const
                        ).map((opt) => {
                          const selected = (ao3UploadStatus?.vault.uploadMode ?? "draft") === opt.value;
                          const disabled = ao3UploadBusy !== null;
                          return (
                            <label
                              key={opt.value}
                              className={`settings-radio-option${selected ? " is-selected" : ""}${disabled ? " is-disabled" : ""}`}
                            >
                              <input
                                type="radio"
                                name="ao3-upload-mode"
                                value={opt.value}
                                checked={selected}
                                disabled={disabled}
                                onChange={() => {
                                  setAo3UploadBusy("mode");
                                  void api
                                    .ao3UploadSetMode(opt.value)
                                    .then((vault) => {
                                      setAo3UploadStatus((prev) =>
                                        prev ? { ...prev, vault } : prev,
                                      );
                                    })
                                    .catch((err) => {
                                      setAo3UploadMsg({
                                        tone: "error",
                                        text: err instanceof Error ? err.message : String(err),
                                      });
                                    })
                                    .finally(() => setAo3UploadBusy(null));
                                }}
                              />
                              <span className="settings-radio-option__text">
                                <span className="settings-radio-option__title">{t(opt.titleKey)}</span>
                                <span className="settings-radio-option__desc">{t(opt.descKey)}</span>
                              </span>
                            </label>
                          );
                        })}
                      </fieldset>
                    </section>
                  </>
                )}
              </>
            )}

            {showShortcuts && (
              <section className="settings-card" aria-labelledby="settings-heading-shortcuts">
                <div className="settings-card__header">
                  <div>
                    <h2 id="settings-heading-shortcuts" className="settings-card__title">
                      {t("settings.shortcuts.heading")}
                    </h2>
                    <p className="settings-card__subtitle">
                      {t("settings.shortcuts.subtitle")}
                    </p>
                  </div>
                </div>

                <div className="settings-shortcuts-wrap">
                  <table className="settings-shortcuts-table">
                    <thead>
                      <tr>
                        <th scope="col">{t("settings.shortcuts.colAction")}</th>
                        <th scope="col">{t("settings.shortcuts.colScope")}</th>
                        <th scope="col" className="is-right">
                          {t("settings.shortcuts.colShortcut")}
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      {filteredShortcuts.map((item) => (
                        <tr key={item.actionKey}>
                          <td>{t(item.actionKey)}</td>
                          <td>
                            <span className="settings-shortcut-scope">{t(item.scopeKey)}</span>
                          </td>
                          <td className="is-right">
                            <kbd className="settings-shortcut-kbd">{item.keys}</kbd>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </section>
            )}

            {showWrangling && (
              <section className="settings-card" aria-labelledby="settings-heading-wrangling">
                <div className="settings-card__header">
                  <div>
                    <h2 id="settings-heading-wrangling" className="settings-card__title">
                      {t("settings.wrangling.heading")}
                    </h2>
                    <p className="settings-card__subtitle">
                      {t("settings.wrangling.subtitle")}
                    </p>
                  </div>
                </div>

                <div className="settings-switch-list">
                  <SwitchControl
                    label={t("settings.wrangling.enableLabel")}
                    description={t("settings.wrangling.enableDesc")}
                    checked={themeState.settings.wranglingAutocompleteEnabled}
                    onChange={(checked) => updateSetting("wranglingAutocompleteEnabled", checked)}
                  />
                </div>

                <div className="settings-security-well" role="note">
                  <Icon name="verified_user" size={18} className="settings-security-well__icon" />
                  <div className="settings-security-well__body">
                    <div className="settings-security-well__title">
                      {t("settings.wrangling.policyTitle")}
                    </div>
                    <p className="settings-security-well__desc">
                      {t("settings.wrangling.policyDescBefore")}{" "}
                      <code>.json</code>{" "}
                      {t("settings.wrangling.policyDescAfter")}
                    </p>
                  </div>
                </div>

                {wranglingStatus && (
                  <div className="security-summary-stats" aria-label={t("settings.wrangling.statsAria")}>
                    <div className="security-summary-stat">
                      <span className="security-summary-stat__value">
                        {wranglingStatus.totals.fandoms}
                      </span>
                      <span className="security-summary-stat__label">{t("settings.wrangling.countFandoms")}</span>
                    </div>
                    <div className="security-summary-stat">
                      <span className="security-summary-stat__value">
                        {wranglingStatus.totals.characters}
                      </span>
                      <span className="security-summary-stat__label">{t("settings.wrangling.countCharacters")}</span>
                    </div>
                    <div className="security-summary-stat">
                      <span className="security-summary-stat__value">
                        {wranglingStatus.totals.relationships}
                      </span>
                      <span className="security-summary-stat__label">{t("settings.wrangling.countShips")}</span>
                    </div>
                    <div className="security-summary-stat">
                      <span className="security-summary-stat__value">
                        {wranglingStatus.totals.freeforms}
                      </span>
                      <span className="security-summary-stat__label">{t("settings.wrangling.countTags")}</span>
                    </div>
                  </div>
                )}

                {wranglingStatus && (
                  <p className="settings-card__subtitle">
                    {t("settings.wrangling.activeSource")}{" "}
                    <strong>
                      {wranglingStatus.source === "release-cache"
                        ? t("settings.wrangling.sourceReleaseCache", {
                            tag: wranglingStatus.installedTag ?? t("settings.wrangling.unknownTag"),
                          })
                        : t("settings.wrangling.sourceStarter")}
                    </strong>
                    {wranglingStatus.latestAvailableTag
                      ? ` · ${t("settings.wrangling.latestRelease", { tag: wranglingStatus.latestAvailableTag })}`
                      : ""}
                    {wranglingStatus.cacheBytes > 0
                      ? ` · ${t("settings.wrangling.cacheSize", { kb: (wranglingStatus.cacheBytes / 1024).toFixed(1) })}`
                      : ""}
                    {wranglingStatus.lastCheckedAt
                      ? ` · ${t("settings.wrangling.checkedAt", { date: new Date(wranglingStatus.lastCheckedAt).toLocaleString() })}`
                      : ""}
                  </p>
                )}

                {wranglingBusy && (
                  <div className="settings-inline-loading" role="status">
                    <M3LoadingIndicator size="compact" label={t("settings.wrangling.updatingLabel")} />
                    <span>
                      {wranglingBusy === "check"
                        ? t("settings.wrangling.busyCheck")
                        : wranglingBusy === "sync"
                          ? t("settings.wrangling.busySync")
                          : t("settings.wrangling.busyClear")}
                    </span>
                  </div>
                )}

                {wranglingMsg && (
                  <div
                    className={`modal-alert ${wranglingMsg.tone === "error" ? "is-error" : ""}`}
                    role={wranglingMsg.tone === "error" ? "alert" : "status"}
                  >
                    <Icon
                      name={
                        wranglingMsg.tone === "error"
                          ? "error"
                          : wranglingMsg.tone === "success"
                            ? "check_circle"
                            : "info"
                      }
                      size={18}
                    />
                    <span>{wranglingMsg.text}</span>
                  </div>
                )}

                <div className="settings-actions-row">
                  <Button
                    variant="outlined"
                    icon="refresh"
                    disabled={wranglingBusy !== null}
                    onClick={() => void handleWranglingCheck()}
                  >
                    {t("settings.wrangling.btnCheck")}
                  </Button>
                  <Button
                    variant="primary"
                    icon="download"
                    disabled={wranglingBusy !== null}
                    onClick={() => void handleWranglingSync()}
                  >
                    {t("settings.wrangling.btnSync")}
                  </Button>
                  <Button
                    variant="text"
                    icon="delete_sweep"
                    disabled={
                      wranglingBusy !== null || wranglingStatus?.source !== "release-cache"
                    }
                    onClick={() => void handleWranglingClear()}
                  >
                    {t("settings.wrangling.btnClear")}
                  </Button>
                </div>

                <div className="settings-actions-row">
                  <Button
                    variant="outlined"
                    icon="open_in_new"
                    onClick={() =>
                      void api.openExternalReferenceUrl(
                        wranglingStatus?.issueRequestUrl ??
                          "https://github.com/Ensemble-by-MizProject/ensemble-public-wrangling-records/issues/new/choose",
                      )
                    }
                  >
                    {t("settings.wrangling.btnRequestGithub")}
                  </Button>
                </div>
              </section>
            )}

            {showFlags && (
              <section className="settings-card" aria-labelledby="settings-heading-flags">
                <div className="settings-card__header">
                  <div>
                    <h2 id="settings-heading-flags" className="settings-card__title">
                      {t("settings.flags.heading")}
                    </h2>
                    <p className="settings-card__subtitle">
                      {t("settings.flags.subtitle")}
                    </p>
                  </div>
                </div>

                {!themeState.settings.experimentalFlagsAcknowledged ? (
                  <div className="flags-warning-gate" role="alert">
                    <div className="flags-warning-gate__header">
                      <Icon name="warning" size={22} filled />
                      <h3 className="flags-warning-gate__title">
                        {t("settings.flags.gateTitle")}
                      </h3>
                    </div>
                    <p className="flags-warning-gate__desc">
                      {t("settings.flags.gateDescBefore")}{" "}
                      <code>.ao3proj</code>{" "}
                      {t("settings.flags.gateDescAfter")}
                    </p>
                    <label htmlFor={flagsAckCheckboxId} className="flags-ack-row">
                      <input
                        id={flagsAckCheckboxId}
                        type="checkbox"
                        checked={flagsAckChecked}
                        onChange={(e) => setFlagsAckChecked(e.target.checked)}
                      />
                      <span>{t("settings.flags.gateAck")}</span>
                    </label>
                    <div className="settings-actions-row">
                      <Button
                        variant="primary"
                        icon="lock_open"
                        disabled={!flagsAckChecked}
                        onClick={() => updateSetting("experimentalFlagsAcknowledged", true)}
                      >
                        {t("settings.flags.gateUnlock")}
                      </Button>
                    </div>
                  </div>
                ) : (
                  <>
                    <div className="flags-warning-banner" role="note">
                      <Icon name="warning" size={18} />
                      <span>{t("settings.flags.activeBanner")}</span>
                    </div>

                    {runtimeInfo?.devOverrideActive && (
                      <div className="settings-security-well" role="status">
                        <Icon name="developer_mode" size={18} className="settings-security-well__icon" />
                        <div className="settings-security-well__body">
                          <div className="settings-security-well__title">
                            {t("settings.flags.devOverrideTitle")}
                          </div>
                          <p className="settings-security-well__desc">
                            {t("settings.flags.devCatalog")} <code>{runtimeInfo.catalogPrimaryUrl}</code>
                            <br />
                            {t("settings.flags.devRevocations")} <code>{runtimeInfo.revocationsPrimaryUrl}</code>
                            <br />
                            {t("settings.flags.devPortal")} <code>{runtimeInfo.webPortalUrl}</code>
                            {runtimeInfo.skipRemoteScouring
                              ? ` | ${t("settings.flags.devScourPaused")}`
                              : ""}
                          </p>
                        </div>
                      </div>
                    )}

                    <div className="settings-switch-list">
                      <SwitchControl
                        label={t("settings.flags.marketplaceLiveLabel")}
                        description={t("settings.flags.marketplaceLiveDesc")}
                        checked={themeState.settings.flagSkillsMarketplaceLive}
                        onChange={(checked) => updateSetting("flagSkillsMarketplaceLive", checked)}
                      />
                      <SwitchControl
                        label={t("settings.flags.githubSkillsLabel")}
                        description={t("settings.flags.githubSkillsDesc")}
                        checked={themeState.settings.flagCommunityGithubSkills}
                        onChange={(checked) => updateSetting("flagCommunityGithubSkills", checked)}
                      />
                      <SwitchControl
                        label={t("settings.flags.portalHandshakeLabel")}
                        description={t("settings.flags.portalHandshakeDesc")}
                        checked={themeState.settings.flagMarketplacePortalHandshake}
                        onChange={(checked) =>
                          updateSetting("flagMarketplacePortalHandshake", checked)
                        }
                      />
                      <SwitchControl
                        label={t("settings.flags.deepLinkLabel")}
                        description={t("settings.flags.deepLinkDesc")}
                        checked={themeState.settings.flagDeepLinkSkillInstall}
                        onChange={(checked) => updateSetting("flagDeepLinkSkillInstall", checked)}
                      />
                      <SwitchControl
                        label={t("settings.flags.autoSnapshotLabel")}
                        description={t("settings.flags.autoSnapshotDesc")}
                        checked={themeState.settings.flagAutoSnapshotAutomation}
                        onChange={(checked) => updateSetting("flagAutoSnapshotAutomation", checked)}
                      />
                      <SwitchControl
                        label={t("settings.flags.cliInstallerLabel")}
                        description={t("settings.flags.cliInstallerDesc")}
                        checked={themeState.settings.flagCliPluginInstaller}
                        onChange={(checked) => updateSetting("flagCliPluginInstaller", checked)}
                      />
                      <SwitchControl
                        label={t("settings.flags.ao3DirectUploadLabel")}
                        description={t("settings.flags.ao3DirectUploadDesc")}
                        checked={themeState.settings.flagAo3DirectUpload}
                        onChange={(checked) => updateSetting("flagAo3DirectUpload", checked)}
                      />
                    </div>

                    <div className="flags-http-section" role="region" aria-labelledby="flags-formats-heading">
                      <div className="flags-http-header">
                        <h3 id="flags-formats-heading" className="flags-http-header__title">
                          {t("settings.flags.formatsHeading")}
                        </h3>
                        <p className="flags-http-header__desc">
                          {t("settings.flags.formatsDesc")}
                        </p>
                      </div>

                      <div className="flags-warning-banner" role="note">
                        <Icon name="inventory_2" size={18} />
                        <span>{t("settings.flags.zstdBanner")}</span>
                      </div>

                      <div className="settings-switch-list">
                        <SwitchControl
                          label={t("settings.flags.zstdLabel")}
                          description={t("settings.flags.zstdDesc")}
                          checked={themeState.settings.flagZstdProjectCompression}
                          onChange={(checked) => updateSetting("flagZstdProjectCompression", checked)}
                        />
                        <SwitchControl
                          label={t("settings.flags.legacyJsonLabel")}
                          description={t("settings.flags.legacyJsonDesc")}
                          checked={themeState.settings.flagLegacyJsonAo3proj}
                          onChange={(checked) => updateSetting("flagLegacyJsonAo3proj", checked)}
                        />
                        <SwitchControl
                          label={t("settings.flags.effLabel")}
                          description={t("settings.flags.effDesc")}
                          checked={themeState.settings.flagEffFormatPreview}
                          onChange={(checked) => updateSetting("flagEffFormatPreview", checked)}
                        />
                      </div>
                    </div>

                    <div className="flags-http-section" role="region" aria-labelledby="flags-http-heading">
                      <div className="flags-http-header">
                        <h3 id="flags-http-heading" className="flags-http-header__title">
                          {t("settings.flags.httpHeading")}
                        </h3>
                        <p className="flags-http-header__desc">
                          {t("settings.flags.httpDesc")}
                        </p>
                      </div>

                      <div className="flags-danger-banner" role="alert">
                        <Icon name="gpp_bad" size={18} />
                        <span>{t("settings.flags.httpBanner")}</span>
                      </div>

                      <div className="settings-switch-list">
                        {HTTP_OVERRIDE_FLAGS.map((flag) => (
                          <SwitchControl
                            key={flag.key}
                            label={t(flag.labelKey)}
                            description={t(flag.descKey)}
                            checked={themeState.settings[flag.key]}
                            onChange={(checked) => handleToggleHttpOverride(flag.key, checked)}
                          />
                        ))}
                      </div>
                    </div>

                    <div className="settings-actions-row">
                      <Button
                        variant="outlined"
                        icon="restart_alt"
                        onClick={() =>
                          onUpdateSettings({
                            ...themeState.settings,
                            flagSkillsMarketplaceLive: false,
                            flagCommunityGithubSkills: false,
                            flagMarketplacePortalHandshake: false,
                            flagDeepLinkSkillInstall: false,
                            flagAllowHttpBuiltinBrowser: false,
                            flagAllowHttpPluginBrowser: false,
                            flagAllowHttpPlugins: false,
                            flagAutoSnapshotAutomation: true,
                            flagCliPluginInstaller: false,
                            flagGuidedNewProjectWizard: false,
                            flagZstdProjectCompression: false,
                            flagLegacyJsonAo3proj: false,
                            flagEffFormatPreview: false,
                            flagAo3DirectUpload: false,
                          })
                        }
                      >
                        {t("settings.flags.resetAll")}
                      </Button>
                      <Button
                        variant="text"
                        icon="lock"
                        onClick={() => {
                          setFlagsAckChecked(false);
                          setPendingHttpFlag(null);
                          onUpdateSettings({
                            ...themeState.settings,
                            experimentalFlagsAcknowledged: false,
                            flagSkillsMarketplaceLive: false,
                            flagCommunityGithubSkills: false,
                            flagMarketplacePortalHandshake: false,
                            flagDeepLinkSkillInstall: false,
                            flagAllowHttpBuiltinBrowser: false,
                            flagAllowHttpPluginBrowser: false,
                            flagAllowHttpPlugins: false,
                            flagAutoSnapshotAutomation: true,
                            flagCliPluginInstaller: false,
                            flagGuidedNewProjectWizard: false,
                            flagZstdProjectCompression: false,
                            flagLegacyJsonAo3proj: false,
                            flagEffFormatPreview: false,
                            flagAo3DirectUpload: false,
                          });
                        }}
                      >
                        {t("settings.flags.relockWarning")}
                      </Button>
                    </div>
                  </>
                )}
              </section>
            )}
          </div>
        </main>
      </div>

      <InsecureHttpWarningModal
        open={activePendingHttpMeta !== null}
        flagLabel={activePendingHttpMeta ? t(activePendingHttpMeta.labelKey) : ""}
        flagScopeDescription={activePendingHttpMeta ? t(activePendingHttpMeta.descKey) : ""}
        onCancel={() => setPendingHttpFlag(null)}
        onConfirm={() => {
          if (pendingHttpFlag) {
            updateSetting(pendingHttpFlag, true);
          }
          setPendingHttpFlag(null);
        }}
      />
    </div>
  );
}
