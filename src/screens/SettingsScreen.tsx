import { useEffect, useId, useMemo, useState } from "react";
import { api } from "../lib/tauri";
import { LocalModelForm } from "../components/LocalModelForm";
import { InsecureHttpWarningModal } from "../components/modals/InsecureHttpWarningModal";
import { Button } from "../components/ui/Button";
import { Icon } from "../components/ui/Icon";
import { M3LoadingIndicator } from "../components/ui/M3LoadingIndicator";
import { SelectField, type SelectOption } from "../components/ui/SelectField";
import { EmptyStateCard } from "../components/ui/StateCards";
import { SwitchControl } from "../components/ui/SwitchControl";
import type {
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
  onBackToEditor: () => void;
  onSetTheme: (theme: string) => void;
  onSetSkinFlavor: (flavor: string) => void;
  onUpdateSettings: (settings: AppSettingsDto) => void;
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
  | "wrangling"
  | "shortcuts"
  | "flags";

interface CategoryMeta {
  id: SettingsCategoryId;
  label: string;
  icon: string;
  keywords: string;
}

const CATEGORIES: CategoryMeta[] = [
  {
    id: "appearance",
    label: "Appearance & Theme",
    icon: "palette",
    keywords: "theme surface reversi paper light oled darker follow system material you wallpaper accent context menu style",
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
    keywords: "mcp ipc streamable http bearer 26303 ask write read-only approval revision reload client config revoke llama.cpp local model prompt",
  },
  {
    id: "plugins",
    label: "Plugins & Security",
    icon: "shield",
    keywords: "plugins sandbox er forbid unsafe code domain quarantine memory cap api access marketplace",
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
  label: string;
  description: string;
  previewBg: string;
  previewSurface: string;
  previewAccent: string;
  previewText: string;
  isSplitPreview?: boolean;
}

const THEME_CARDS: ThemeCardOption[] = [
  {
    id: "system",
    label: "Follow System",
    description: "Matches your OS dark or light mode.",
    previewBg: "#1e1b1c",
    previewSurface: "#faf7f4",
    previewAccent: "#990000",
    previewText: "#efeae6",
    isSplitPreview: true,
  },
  {
    id: "paper-light",
    label: "Paper Light",
    description: "Warm editorial paper for daylight drafting.",
    previewBg: "#faf7f4",
    previewSurface: "#f1ebe5",
    previewAccent: "#990000",
    previewText: "#1d191a",
  },
  {
    id: "reversi",
    label: "AO3 Reversi",
    description: "Signature dark charcoal studio with lifted crimson.",
    previewBg: "#141213",
    previewSurface: "#1e1b1c",
    previewAccent: "#f07a7a",
    previewText: "#efeae6",
  },
  {
    id: "darker",
    label: "OLED Darker",
    description: "True black canvas for low-light focus.",
    previewBg: "#000000",
    previewSurface: "#0c0b0d",
    previewAccent: "#f07a7a",
    previewText: "#f5f1ee",
  },
];

const MENU_STYLE_OPTIONS: SelectOption[] = [
  { value: "material-expressive", label: "Material 3 Expressive (Default)" },
  { value: "material-compact", label: "Material 3 Compact" },
  { value: "material-tonal", label: "Material 3 Tonal" },
];

const PROSE_FONT_OPTIONS: SelectOption[] = [
  { value: "Literata", label: "Literata", description: "Editorial serif tuned for long-form prose" },
  { value: "Georgia", label: "Georgia", description: "Classic system reading serif" },
  { value: "Plus Jakarta Sans", label: "Plus Jakarta Sans", description: "Clean geometric sans-serif" },
];

const CODE_FONT_OPTIONS: SelectOption[] = [
  { value: "IBM Plex Mono", label: "IBM Plex Mono", description: "Crisp monospace for HTML tags and CSS" },
  { value: "monospace", label: "System Monospace", description: "Default platform fixed-width font" },
];

const FONT_SIZE_OPTIONS: SelectOption[] = [
  { value: "14", label: "14 px", description: "Compact manuscript measure" },
  { value: "15", label: "15 px", description: "Slightly tighter reading size" },
  { value: "16", label: "16 px", description: "Default editorial prose size" },
  { value: "18", label: "18 px", description: "Comfortable large print" },
  { value: "20", label: "20 px", description: "High-visibility drafting size" },
];

interface ShortcutEntry {
  action: string;
  scope: string;
  keys: string;
}

const KEYBOARD_SHORTCUTS: ShortcutEntry[] = [
  { action: "New Project", scope: "Global", keys: "Ctrl+N" },
  { action: "Open Project", scope: "Global", keys: "Ctrl+O" },
  { action: "Save Project", scope: "Editor", keys: "Ctrl+S" },
  { action: "Save Project As", scope: "Editor", keys: "Ctrl+Shift+S" },
  { action: "Toggle AO3 Live Preview", scope: "Editor", keys: "Ctrl+P" },
  { action: "Find in Chapter", scope: "Editor", keys: "Ctrl+F" },
  { action: "Find and Replace", scope: "Editor", keys: "Ctrl+R" },
  { action: "Switch to Rich Text Mode", scope: "Editor", keys: "Ctrl+1" },
  { action: "Switch to Raw HTML Mode", scope: "Editor", keys: "Ctrl+2" },
  { action: "Switch to Work Skin CSS", scope: "Editor", keys: "Ctrl+3" },
  { action: "Open Settings & Preferences", scope: "Global", keys: "Ctrl+," },
  { action: "Open Help Guide", scope: "Global", keys: "F1" },
  { action: "Close Active Menu or Dialog", scope: "Global", keys: "Esc" },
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
  label: string;
  description: string;
}[] = [
  {
    key: "flagAllowHttpBuiltinBrowser",
    label: "Allow HTTP in Official Built-in Browser",
    description:
      "Allow unencrypted http:// pages inside Ensemble's official built-in browser window. Keep OFF unless testing a known local or legacy endpoint.",
  },
  {
    key: "flagAllowHttpPluginBrowser",
    label: "Allow HTTP in Plugin Browser Summons",
    description:
      "Allow .er plugins using browser.open() to summon unencrypted http:// pages on allowlisted domains (zero-redirect and homograph blocks still apply).",
  },
  {
    key: "flagAllowHttpPlugins",
    label: "Allow HTTP Requests in Ensemble Plugins",
    description:
      "Allow unencrypted requests to approved remote hosts. Leave this off for llama.cpp. Approved localhost and 127.0.0.1 requests already work.",
  },
];

export function SettingsScreen({
  themeState,
  mcpStatus,
  hasActiveProject,
  initialCategory = "appearance",
  onBackToEditor,
  onSetTheme,
  onSetSkinFlavor,
  onUpdateSettings,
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

  useEffect(() => {
    setActiveCategory(initialCategory);
  }, [initialCategory]);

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
          text: `Approved JSON release ${status.latestAvailableTag} is available.`,
        });
      } else if (status.latestAvailableTag) {
        setWranglingMsg({
          tone: "success",
          text: `Up to date with approved release ${status.latestAvailableTag}.`,
        });
      } else {
        setWranglingMsg({
          tone: "info",
          text: "Checked wrangling repository. No public SemVer release tag has been published yet; continuing with the built-in starter dataset.",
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
        text: `Cached verified JSON release ${status.installedTag ?? "latest"} (${status.shardCount} shards).`,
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
        text: "Cleared local wrangling cache. Reverted to built-in starter index.",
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
    });
    if (mcpStatus.activeGrants.length > 0) {
      onRevokeAllMcpGrants();
    }
  };

  // Filter visibility helpers for live search across all sections
  const showAppearanceTheme = isSearching
    ? matchesFilter(
        normalizedQuery,
        "theme surface mode follow system paper light ao3 reversi oled darker appearance",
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
        "ai embedded mcp server local ipc streamable http bearer 26303 ask write read-only approval revision reload install client config reset mcp defaults",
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

  const showWrangling = isSearching
    ? matchesFilter(
        normalizedQuery,
        "wrangling fandom character ship relationship tag autocomplete cache index json release github request",
      )
    : activeCategory === "wrangling";

  const filteredShortcuts = useMemo(() => {
    if (!isSearching) return KEYBOARD_SHORTCUTS;
    return KEYBOARD_SHORTCUTS.filter((item) =>
      matchesFilter(normalizedQuery, item.action, item.scope, item.keys, "keyboard shortcut"),
    );
  }, [isSearching, normalizedQuery]);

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
    showWrangling ||
    showShortcuts ||
    showFlags;

  const proseFontValue = PROSE_FONT_OPTIONS.some((o) => o.value === themeState.settings.proseFont)
    ? themeState.settings.proseFont
    : "Literata";

  const codeFontValue = CODE_FONT_OPTIONS.some((o) => o.value === themeState.settings.codeFont)
    ? themeState.settings.codeFont
    : "IBM Plex Mono";

  const fontSizeValue = FONT_SIZE_OPTIONS.some(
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
              {hasActiveProject ? "Back to Editor" : "Back to Welcome"}
            </Button>
          )}
          <div className="settings-topbar__titles">
            <h1 className="settings-topbar__heading">Settings & Preferences</h1>
          </div>
        </div>

        <div className="settings-topbar__right">
          <div className="settings-search">
            <label htmlFor={searchInputId} className="settings-search__label">
              Search settings
            </label>
            <div className="settings-search__box">
              <Icon name="search" size={16} className="settings-search__icon" />
              <input
                id={searchInputId}
                type="search"
                className="settings-search__input"
                placeholder="Search settings..."
                value={searchQuery}
                onChange={(event) => setSearchQuery(event.target.value)}
              />
              {searchQuery && (
                <button
                  type="button"
                  className="settings-search__clear"
                  aria-label="Clear settings search"
                  onClick={() => setSearchQuery("")}
                >
                  <Icon name="close" size={14} />
                </button>
              )}
            </div>
          </div>
          <Button variant="outlined" size="sm" icon="restart_alt" onClick={onResetDefaults}>
            Reset All Preferences
          </Button>
        </div>
      </header>

      <div className="settings-layout">
        <nav className="settings-rail" aria-label="Settings categories">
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
                    <span className="settings-rail__label">{cat.label}</span>
                  </button>
                </li>
              );
            })}
          </ul>
        </nav>

        <main className="settings-content" aria-label="Settings panels">
          <div className="settings-content__inner">
            {isSearching && (
              <div className="settings-search-banner" role="status" aria-live="polite">
                <span>
                  Showing settings matching <strong>"{searchQuery.trim()}"</strong>
                </span>
                <Button variant="text" size="sm" onClick={() => setSearchQuery("")}>
                  Clear filter
                </Button>
              </div>
            )}

            {isSearching && !hasAnySearchMatch && (
              <EmptyStateCard
                icon="search"
                title={`No settings match "${searchQuery.trim()}"`}
                description="Try searching for theme, font, Work Skin, MCP, sandbox, or shortcut keys."
                actionLabel="Clear filter"
                onAction={() => setSearchQuery("")}
              />
            )}

            {showAppearanceTheme && (
              <section className="settings-card" aria-labelledby="settings-heading-theme">
                <div className="settings-card__header">
                  <div>
                    <h2 id="settings-heading-theme" className="settings-card__title">
                      Theme & Surface Mode
                    </h2>
                    <p className="settings-card__subtitle">
                      Applies Editorial Material 3 tokens across the shell, toolbars, and manuscript canvas.
                    </p>
                  </div>
                  <Button variant="outlined" size="sm" icon="restart_alt" onClick={handleResetTheme}>
                    Reset Theme
                  </Button>
                </div>

                <div
                  className="theme-preview-grid"
                  role="radiogroup"
                  aria-label="Theme and surface mode"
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
                            <span className="theme-preview-card__title">{card.label}</span>
                            {isSelected && (
                              <Icon
                                name="check_circle"
                                size={16}
                                filled
                                className="theme-preview-card__check"
                              />
                            )}
                          </span>
                          <span className="theme-preview-card__desc">{card.description}</span>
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
                      Context Menu & Popover Style
                    </h2>
                    <p className="settings-card__subtitle">
                      Replaces the native browser context menu (and disables Inspect Element) with an Editorial Material 3 menu across editors and inputs.
                    </p>
                  </div>
                </div>

                <SelectField
                  label="Menu Density & Surface"
                  value={themeState.settings.contextMenuStyle || "material-expressive"}
                  options={MENU_STYLE_OPTIONS}
                  helperText="You can also switch menu styles directly from any right-click Menu Style submenu."
                  onChange={(val) => updateSetting("contextMenuStyle", val as ContextMenuStyle)}
                />
              </section>
            )}

            {showMaterialYou && (
              <section className="settings-card" aria-labelledby="settings-heading-materialyou">
                <div className="settings-card__header">
                  <div>
                    <h2 id="settings-heading-materialyou" className="settings-card__title">
                      Material You Wallpaper Accent
                    </h2>
                    <p className="settings-card__subtitle">
                      Extracts an adaptive accent color from your desktop wallpaper. Selecting Material You switches away from AO3 Reversi to neutral dark or light surfaces.
                    </p>
                  </div>
                </div>

                <SwitchControl
                  label="Use Material You Wallpaper Accent"
                  description="Adapt tonal surface highlights from your active desktop background."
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
                        {themeState.wallpaperName || "Default Palette"}
                      </span>
                      <span className="settings-wallpaper-status">
                        {themeState.wallpaperStatus || "AO3 Reversi editorial defaults"}
                      </span>
                    </div>
                  </div>
                  <Button
                    variant="outlined"
                    size="sm"
                    icon="refresh"
                    onClick={onRescanWallpaper}
                  >
                    Rescan Wallpaper
                  </Button>
                </div>
              </section>
            )}

            {showTypography && (
              <section className="settings-card" aria-labelledby="settings-heading-typography">
                <div className="settings-card__header">
                  <div>
                    <h2 id="settings-heading-typography" className="settings-card__title">
                      Manuscript Typography
                    </h2>
                    <p className="settings-card__subtitle">
                      Controls fonts and scale for the Rich Text canvas and Raw HTML / Work Skin CSS panes.
                    </p>
                  </div>
                  <Button
                    variant="outlined"
                    size="sm"
                    icon="restart_alt"
                    onClick={handleResetTypography}
                  >
                    Reset Typography
                  </Button>
                </div>

                <div className="settings-fields-grid">
                  <SelectField
                    label="Manuscript Prose Font"
                    value={proseFontValue}
                    options={PROSE_FONT_OPTIONS}
                    onChange={(val) => updateSetting("proseFont", val)}
                    helperText="Used in Rich Text drafting and chapter headings."
                  />
                  <SelectField
                    label="HTML / CSS Code Font"
                    value={codeFontValue}
                    options={CODE_FONT_OPTIONS}
                    onChange={(val) => updateSetting("codeFont", val)}
                    helperText="Used in Raw HTML and Work Skin CSS tabs."
                  />
                  <SelectField
                    label="Prose Font Size"
                    value={fontSizeValue}
                    options={FONT_SIZE_OPTIONS}
                    onChange={(val) => updateSetting("proseFontSize", Number(val))}
                    helperText="Applies to manuscript body copy in Rich Text."
                  />
                </div>
              </section>
            )}

            {showEditorSwitches && (
              <section className="settings-card" aria-labelledby="settings-heading-editor-behavior">
                <div className="settings-card__header">
                  <div>
                    <h2 id="settings-heading-editor-behavior" className="settings-card__title">
                      HTML Formatting & Linting
                    </h2>
                    <p className="settings-card__subtitle">
                      Keep markup compliant with AO3 tag rules and preserve drafting context between mode switches.
                    </p>
                  </div>
                </div>

                <div className="settings-switch-list">
                  <SwitchControl
                    label="Auto-Format AO3 HTML on Save"
                    description="Normalize indentation and paragraph breaks before writing .ao3proj archives."
                    checked={themeState.settings.autoFormatHtml}
                    onChange={(checked) => updateSetting("autoFormatHtml", checked)}
                  />
                  <SwitchControl
                    label="Highlight AO3 Tag Errors Inline"
                    description="Underline disallowed attributes, inline styles, and unclosed tags in Raw HTML."
                    checked={themeState.settings.highlightErrors}
                    onChange={(checked) => updateSetting("highlightErrors", checked)}
                  />
                  <SwitchControl
                    label="Show Hover Element Info"
                    description="Display AO3 tag allowance and Work Skin class details on hover."
                    checked={themeState.settings.hoverElementInfo}
                    onChange={(checked) => updateSetting("hoverElementInfo", checked)}
                  />
                  <SwitchControl
                    label="Preserve Scroll & Cursor Across Mode Tabs"
                    description="Retain scroll position, selection, and undo history when switching between Rich Text, Raw HTML, and Work Skin CSS."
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
                      AO3 Preview & Rendering
                    </h2>
                    <p className="settings-card__subtitle">
                      Configure how the live #workskin preview mirrors Archive of Our Own stylesheets.
                    </p>
                  </div>
                </div>

                <div className="settings-switch-list">
                  <SwitchControl
                    label="Mimic AO3 #workskin Body"
                    description="Scope live preview rules to AO3's userstuff and #workskin container defaults."
                    checked={themeState.settings.mimicAo3Body}
                    onChange={(checked) => updateSetting("mimicAo3Body", checked)}
                  />
                  <SwitchControl
                    label="GPU Hardware Acceleration"
                    description="Use WebView hardware compositing for smoother scrolling in long multi-chapter works."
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
                      AI &amp; Embedded MCP Server
                    </h2>
                    <p className="settings-card__subtitle">
                      Expose live project chapters, AO3 lint checks, and Lore Graph tools over a private Local OS IPC socket or opt-in Streamable HTTP.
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
                          ? `Active via Local OS IPC (${mcpStatus.connectedClients} ${mcpStatus.connectedClients === 1 ? "session" : "sessions"})`
                          : mcpStatus.running
                            ? "MCP access is turned off"
                            : "Embedded MCP server is stopped"}
                      </span>
                    </span>
                    <code className="settings-mcp-endpoint-box__code">
                      {mcpStatus.ipcPath || "Local OS IPC"}
                    </code>
                    {mcpStatus.httpEnabled && mcpStatus.endpoint && (
                      <span className="settings-mcp-endpoint-box__discovery">
                        Streamable HTTP (Bearer auth): <code>{mcpStatus.endpoint}</code>
                      </span>
                    )}
                    {mcpStatus.discoveryFilePath && (
                      <span className="settings-mcp-endpoint-box__discovery">
                        Discovery file: <code>{mcpStatus.discoveryFilePath}</code>
                      </span>
                    )}
                  </div>
                  <Button
                    variant="outlined"
                    size="sm"
                    icon={copiedEndpoint ? "check" : "content_copy"}
                    onClick={handleCopyEndpoint}
                  >
                    {copiedEndpoint ? "Copied" : mcpStatus.httpEnabled ? "Copy Endpoint" : "Copy IPC Path"}
                  </Button>
                </div>

                <div className="settings-switch-list">
                  <SwitchControl
                    label="Allow MCP access"
                    description="Master gate for all external AI assistants. When turned off, tool calls, resources, and local HTTP access fail immediately."
                    checked={themeState.settings.allowMcpAccess}
                    onChange={(checked) => onToggleMcp(checked)}
                  />
                </div>

                <fieldset
                  className="settings-radio-group"
                  role="radiogroup"
                  aria-label="MCP Agent Access Mode"
                  disabled={!themeState.settings.allowMcpAccess}
                >
                  <legend className="settings-radio-group__legend">Agent Access Mode</legend>
                  {(
                    [
                      {
                        value: "ask-before-write",
                        title: "Ask before write (Recommended)",
                        desc: "Read tools and resources run immediately. Write and delete tools pause for your decision.",
                      },
                      {
                        value: "always-allow",
                        title: "Always allow",
                        desc: "Permit both reads and writes without prompts during trusted local sessions.",
                      },
                      {
                        value: "read-only",
                        title: "Read-only",
                        desc: "Allow reading project chapters and resources while blocking every write or delete call.",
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
                    label="Allow agent-triggered disk reloads"
                    description="Conditional flag (default OFF): enables reload_project with fromDisk: true when external workflows alter your .ao3proj file."
                    checked={themeState.settings.mcpAllowDiskReload}
                    disabled={!themeState.settings.allowMcpAccess}
                    onChange={(checked) => updateSetting("mcpAllowDiskReload", checked)}
                  />
                  <SwitchControl
                    label="Require optimistic chapter revision checks"
                    description="Conditional flag (default OFF): requires expectedRevision from get_chapter on chapter writes. Provided revisions are always verified."
                    checked={themeState.settings.mcpRequireChapterRevision}
                    disabled={!themeState.settings.allowMcpAccess}
                    onChange={(checked) => updateSetting("mcpRequireChapterRevision", checked)}
                  />
                  <SwitchControl
                    label="Enable local Streamable HTTP endpoint"
                    description="Conditional flag (default OFF): starts the loopback Bearer-authenticated /mcp HTTP server alongside Local OS IPC."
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
                      <strong>{mcpTestError ? "Connection probe failed" : mcpTestResult?.statusMessage}</strong>
                      {mcpTestError && <span>: {mcpTestError}</span>}
                    </div>
                    {mcpTestResult && (
                      <div className="settings-mcp-test-result__meta">
                        IPC: {mcpTestResult.ipcReachable ? "reachable" : "offline"} | HTTP:{" "}
                        {mcpTestResult.httpEnabled
                          ? mcpTestResult.loopbackReachable
                            ? `active (${mcpTestResult.httpAuthEnforced ? "Bearer + Origin enforced" : "open"})`
                            : "unreachable"
                          : "disabled"}{" "}
                        | Latency: {mcpTestResult.latencyMs}ms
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
                    {testingMcp ? "Testing..." : "Test Connection"}
                  </Button>
                  <Button variant="tonal" icon="hub" onClick={onInstallMcpConfigs}>
                    Install MCP Client Config
                  </Button>
                  {onOpenSkills && (
                    <Button variant="outlined" icon="menu_book" onClick={onOpenSkills}>
                      Manage Agent Skills
                    </Button>
                  )}
                  {mcpStatus.activeGrants.length > 0 && (
                    <Button variant="outlined" icon="block" onClick={onRevokeAllMcpGrants}>
                      Revoke grants ({mcpStatus.activeGrants.length})
                    </Button>
                  )}
                  {mcpStatus.httpEnabled && onRotateMcpToken && (
                    <Button variant="outlined" icon="key" onClick={onRotateMcpToken}>
                      Rotate Token &amp; Revoke Grants
                    </Button>
                  )}
                  <Button variant="outlined" icon="restart_alt" onClick={handleResetMcpDefaults}>
                    Reset MCP Defaults
                  </Button>
                </div>

                <div className="settings-security-well">
                  <Icon name="menu_book" size={18} className="settings-security-well__icon" />
                  <div className="settings-security-well__body">
                    <div className="settings-security-well__title">
                      Connect other MCP clients
                    </div>
                    <p className="settings-security-well__desc">
                      In any MCP client that supports stdio, set the command to the path of the
                      Ensemble executable and add <code>--mcp-bridge</code> as its argument.
                      Install MCP Client Config also installs the bundled writing skills locally.
                    </p>
                  </div>
                </div>
              </section>
            )}

            {showLocalModel && (
              <details
                className="local-model-options"
                onToggle={({ currentTarget }) => {
                  setLocalModelOpen(currentTarget.open);
                  if (currentTarget.open) currentTarget.scrollIntoView({ block: "start" });
                }}
              >
                <summary>
                  Local model options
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
                      Plugins & Security Sandbox
                    </h2>
                    <p className="settings-card__subtitle">
                      Each .er plugin needs permission to contact a host. HTTPS is the default for remote requests.
                    </p>
                  </div>
                </div>

                <div className="settings-security-well">
                  <Icon name="shield" size={18} className="settings-security-well__icon" />
                  <div className="settings-security-well__body">
                    <div className="settings-security-well__title">
                      Check local services before granting access
                    </div>
                    <p className="settings-security-well__desc">
                      Approving localhost or 127.0.0.1 lets a plugin use HTTP on any port of that host. A local
                      program can act as a proxy and forward your writing elsewhere. Check which
                      program listens on the port. If you distrust either the program or the plugin,
                      leave network access off.
                    </p>
                  </div>
                </div>

                <div className="settings-switch-list">
                  <SwitchControl
                    label="Allow Plugin API Access"
                    description="Allow enabled .er plugins to read active chapter HTML and register toolbar actions."
                    checked={themeState.settings.allowApiAccess}
                    onChange={(checked) => updateSetting("allowApiAccess", checked)}
                  />
                </div>

                {(onOpenPlugins || onOpenMarketplace) && (
                  <div className="settings-actions-row">
                    {onOpenPlugins && (
                      <Button variant="tonal" icon="extension" onClick={onOpenPlugins}>
                        Manage Installed Plugins
                      </Button>
                    )}
                    {onOpenMarketplace && (
                      <Button variant="outlined" icon="storefront" onClick={onOpenMarketplace}>
                        Open Marketplace
                      </Button>
                    )}
                  </div>
                )}
              </section>
            )}

            {showShortcuts && (
              <section className="settings-card" aria-labelledby="settings-heading-shortcuts">
                <div className="settings-card__header">
                  <div>
                    <h2 id="settings-heading-shortcuts" className="settings-card__title">
                      Keyboard Shortcuts
                    </h2>
                    <p className="settings-card__subtitle">
                      Core navigation and drafting bindings across the Tauri desktop shell.
                    </p>
                  </div>
                </div>

                <div className="settings-shortcuts-wrap">
                  <table className="settings-shortcuts-table">
                    <thead>
                      <tr>
                        <th scope="col">Action</th>
                        <th scope="col">Scope</th>
                        <th scope="col" className="is-right">
                          Shortcut
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      {filteredShortcuts.map((item) => (
                        <tr key={item.action}>
                          <td>{item.action}</td>
                          <td>
                            <span className="settings-shortcut-scope">{item.scope}</span>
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
                      Wrangling &amp; Tag Autocomplete
                    </h2>
                    <p className="settings-card__subtitle">
                      Manage the local JSON-only wrangling cache used for AO3-style fandom, character,
                      relationship, and tag suggestions.
                    </p>
                  </div>
                </div>

                <div className="settings-switch-list">
                  <SwitchControl
                    label="Enable AO3-Style Tag Autocomplete"
                    description="Suggest canonical fandoms, characters, relationships, and additional tags while typing in Project Properties and the New Project Wizard."
                    checked={themeState.settings.wranglingAutocompleteEnabled}
                    onChange={(checked) => updateSetting("wranglingAutocompleteEnabled", checked)}
                  />
                </div>

                <div className="settings-security-well" role="note">
                  <Icon name="verified_user" size={18} className="settings-security-well__icon" />
                  <div className="settings-security-well__body">
                    <div className="settings-security-well__title">
                      Strict JSON-Only Tag-Based Release Policy
                    </div>
                    <p className="settings-security-well__desc">
                      Updates are fetched exclusively from approved SemVer GitHub Releases (never
                      mutable branches). Every shard must be valid UTF-8 <code>.json</code> verified
                      by SHA-256; all other file types are blocked.
                    </p>
                  </div>
                </div>

                {wranglingStatus && (
                  <div className="security-summary-stats" aria-label="Cached wrangling entry counts">
                    <div className="security-summary-stat">
                      <span className="security-summary-stat__value">
                        {wranglingStatus.totals.fandoms}
                      </span>
                      <span className="security-summary-stat__label">Fandoms</span>
                    </div>
                    <div className="security-summary-stat">
                      <span className="security-summary-stat__value">
                        {wranglingStatus.totals.characters}
                      </span>
                      <span className="security-summary-stat__label">Characters</span>
                    </div>
                    <div className="security-summary-stat">
                      <span className="security-summary-stat__value">
                        {wranglingStatus.totals.relationships}
                      </span>
                      <span className="security-summary-stat__label">Ships</span>
                    </div>
                    <div className="security-summary-stat">
                      <span className="security-summary-stat__value">
                        {wranglingStatus.totals.freeforms}
                      </span>
                      <span className="security-summary-stat__label">Tags</span>
                    </div>
                  </div>
                )}

                {wranglingStatus && (
                  <p className="settings-card__subtitle">
                    Active source:{" "}
                    <strong>
                      {wranglingStatus.source === "release-cache"
                        ? `Release Cache (${wranglingStatus.installedTag ?? "unknown"})`
                        : "Built-in Starter Index"}
                    </strong>
                    {wranglingStatus.latestAvailableTag
                      ? ` · Latest release: ${wranglingStatus.latestAvailableTag}`
                      : ""}
                    {wranglingStatus.cacheBytes > 0
                      ? ` · Cache size: ${(wranglingStatus.cacheBytes / 1024).toFixed(1)} KB`
                      : ""}
                    {wranglingStatus.lastCheckedAt
                      ? ` · Checked ${new Date(wranglingStatus.lastCheckedAt).toLocaleString()}`
                      : ""}
                  </p>
                )}

                {wranglingBusy && (
                  <div className="settings-inline-loading" role="status">
                    <M3LoadingIndicator size="compact" label="Updating wrangling index" />
                    <span>
                      {wranglingBusy === "check"
                        ? "Checking SemVer GitHub Releases..."
                        : wranglingBusy === "sync"
                          ? "Downloading and verifying JSON shards..."
                          : "Clearing local wrangling cache..."}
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
                    Check for Updates
                  </Button>
                  <Button
                    variant="primary"
                    icon="download"
                    disabled={wranglingBusy !== null}
                    onClick={() => void handleWranglingSync()}
                  >
                    Download / Update Cache
                  </Button>
                  <Button
                    variant="text"
                    icon="delete_sweep"
                    disabled={
                      wranglingBusy !== null || wranglingStatus?.source !== "release-cache"
                    }
                    onClick={() => void handleWranglingClear()}
                  >
                    Clear Local Cache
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
                    Request Fandom or Character on GitHub
                  </Button>
                </div>
              </section>
            )}

            {showFlags && (
              <section className="settings-card" aria-labelledby="settings-heading-flags">
                <div className="settings-card__header">
                  <div>
                    <h2 id="settings-heading-flags" className="settings-card__title">
                      Experimental Flags
                    </h2>
                    <p className="settings-card__subtitle">
                      Toggle in-development marketplace, GitHub skills, and portal integration features.
                    </p>
                  </div>
                </div>

                {!themeState.settings.experimentalFlagsAcknowledged ? (
                  <div className="flags-warning-gate" role="alert">
                    <div className="flags-warning-gate__header">
                      <Icon name="warning" size={22} filled />
                      <h3 className="flags-warning-gate__title">
                        Proceed with caution: experimental features can break Ensemble
                      </h3>
                    </div>
                    <p className="flags-warning-gate__desc">
                      These flags turn on unfinished features that may cause crashes, failed
                      network requests, broken layouts, or unexpected changes to local caches.
                      Keep them off for regular drafting sessions, and back up your{" "}
                      <code>.ao3proj</code> files before testing.
                    </p>
                    <label htmlFor={flagsAckCheckboxId} className="flags-ack-row">
                      <input
                        id={flagsAckCheckboxId}
                        type="checkbox"
                        checked={flagsAckChecked}
                        onChange={(e) => setFlagsAckChecked(e.target.checked)}
                      />
                      <span>
                        I understand that experimental flags can break Ensemble and want to unlock this tab.
                      </span>
                    </label>
                    <div className="settings-actions-row">
                      <Button
                        variant="primary"
                        icon="lock_open"
                        disabled={!flagsAckChecked}
                        onClick={() => updateSetting("experimentalFlagsAcknowledged", true)}
                      >
                        Unlock Experimental Flags
                      </Button>
                    </div>
                  </div>
                ) : (
                  <>
                    <div className="flags-warning-banner" role="note">
                      <Icon name="warning" size={18} />
                      <span>
                        Experimental features may break Ensemble. Disable any flag below if you encounter instability.
                      </span>
                    </div>

                    {runtimeInfo?.devOverrideActive && (
                      <div className="settings-security-well" role="status">
                        <Icon name="developer_mode" size={18} className="settings-security-well__icon" />
                        <div className="settings-security-well__body">
                          <div className="settings-security-well__title">
                            Localhost Dev Feed Override Active
                          </div>
                          <p className="settings-security-well__desc">
                            Catalog: <code>{runtimeInfo.catalogPrimaryUrl}</code>
                            <br />
                            Revocations: <code>{runtimeInfo.revocationsPrimaryUrl}</code>
                            <br />
                            Portal: <code>{runtimeInfo.webPortalUrl}</code>
                            {runtimeInfo.skipRemoteScouring
                              ? " | Remote GitHub skill scouring is paused while local fixture env overrides are set."
                              : ""}
                          </p>
                        </div>
                      </div>
                    )}

                    <div className="settings-switch-list">
                      <SwitchControl
                        label="Live Skills Marketplace Catalog"
                        description="Fetch catalog.json and revocations.json using conditional 304 requests (or localhost fixture overrides in debug builds)."
                        checked={themeState.settings.flagSkillsMarketplaceLive}
                        onChange={(checked) => updateSetting("flagSkillsMarketplaceLive", checked)}
                      />
                      <SwitchControl
                        label="Community GitHub Skills Import & Updates"
                        description="Allow pasting GitHub repository URLs or install specs in Skills with in-memory security inspection and manual update checks."
                        checked={themeState.settings.flagCommunityGithubSkills}
                        onChange={(checked) => updateSetting("flagCommunityGithubSkills", checked)}
                      />
                      <SwitchControl
                        label="Web Portal Health Handshake"
                        description="Check mizproject-web /api/health when loading the Marketplace so web advisory and submit links display live reachability."
                        checked={themeState.settings.flagMarketplacePortalHandshake}
                        onChange={(checked) =>
                          updateSetting("flagMarketplacePortalHandshake", checked)
                        }
                      />
                      <SwitchControl
                        label="Deep Link Skill Install Handler"
                        description="Accept ensemble://install-skill links to open the in-memory security review modal (never auto-installs)."
                        checked={themeState.settings.flagDeepLinkSkillInstall}
                        onChange={(checked) => updateSetting("flagDeepLinkSkillInstall", checked)}
                      />
                      <SwitchControl
                        label="Automatic Snapshots on Plugin & MCP Edits"
                        description="Automatically record baseline and post-change revision snapshots whenever a plugin or MCP agent modifies chapters, Work Skin CSS, metadata, or Lore."
                        checked={themeState.settings.flagAutoSnapshotAutomation}
                        onChange={(checked) => updateSetting("flagAutoSnapshotAutomation", checked)}
                      />
                      <SwitchControl
                        label="CLI Plugin & Skill Installer"
                        description="Allow running 'ensemble plugin install/uninstall' (including '--local' directory paths and GitHub skill bundles) from your terminal."
                        checked={themeState.settings.flagCliPluginInstaller}
                        onChange={(checked) => updateSetting("flagCliPluginInstaller", checked)}
                      />
                      <SwitchControl
                        label="Guided New Project Wizard"
                        description="Use a step-by-step Material 3 Expressive setup wizard (rating, warnings, fandoms, characters, relationships, and tags) when creating a new project."
                        checked={themeState.settings.flagGuidedNewProjectWizard}
                        onChange={(checked) => updateSetting("flagGuidedNewProjectWizard", checked)}
                      />
                    </div>

                    <div className="flags-http-section" role="region" aria-labelledby="flags-formats-heading">
                      <div className="flags-http-header">
                        <h3 id="flags-formats-heading" className="flags-http-header__title">
                          Project Formats &amp; Upcoming Features
                        </h3>
                        <p className="flags-http-header__desc">
                          Opt-in archive formats, deprecated legacy loaders, and locked previews under active testing.
                        </p>
                      </div>

                      <div className="flags-warning-banner" role="note">
                        <Icon name="inventory_2" size={18} />
                        <span>
                          Native ZSTD compression is newly implemented in 1.3.x (earlier Qt builds did not ship working ZSTD). Keep backups of non-compressed .ao3proj files while testing.
                        </span>
                      </div>

                      <div className="settings-switch-list">
                        <SwitchControl
                          label="Native ZSTD Archive Compression (Beta)"
                          description="Save .ao3proj and .eff projects with native Rust Zstandard compression instead of standard PKZIP. Planned to become the default in 1.5.x or earlier."
                          checked={themeState.settings.flagZstdProjectCompression}
                          onChange={(checked) => updateSetting("flagZstdProjectCompression", checked)}
                        />
                        <SwitchControl
                          label="Legacy JSON .ao3proj Support (Legacy)"
                          description="Disabled by default. Allows opening older v1 JSON-formatted .ao3proj and .json files so you can migrate them. Planned to be phased out in 1.5.x."
                          checked={themeState.settings.flagLegacyJsonAo3proj}
                          onChange={(checked) => updateSetting("flagLegacyJsonAo3proj", checked)}
                        />
                        <SwitchControl
                          label="Ensemble Fanfic File (.eff) Format & MIME Scheme (Beta Preview)"
                          description="Preview the 3-letter .eff container (MIME: application/vnd.ensemble.takoluka+eff, magic header EFF\\x01TAKO03) to avoid long-extension Windows constraints and pivot away from AO3 branding."
                          checked={themeState.settings.flagEffFormatPreview}
                          onChange={(checked) => updateSetting("flagEffFormatPreview", checked)}
                        />
                        <SwitchControl
                          label="User-Generated Themes for Ensemble (Internal Testing)"
                          description="Allows changing Ensemble's UI appearance and behavior with custom themes. Currently greyed out and locked for internal testing."
                          checked={false}
                          disabled={true}
                          onChange={() => {}}
                        />
                      </div>
                    </div>

                    <div className="flags-http-section" role="region" aria-labelledby="flags-http-heading">
                      <div className="flags-http-header">
                        <h3 id="flags-http-heading" className="flags-http-header__title">
                          Unsafe Network Overrides (HTTP)
                        </h3>
                        <p className="flags-http-header__desc">
                          Each toggle independently relaxes HTTPS-only enforcement. Leave all three OFF for normal drafting and browsing.
                        </p>
                      </div>

                      <div className="flags-danger-banner" role="alert">
                        <Icon name="gpp_bad" size={18} />
                        <span>
                          Plain HTTP traffic is not encrypted and can expose requests, sessions, and page contents to anyone on the network path.
                        </span>
                      </div>

                      <div className="settings-switch-list">
                        {HTTP_OVERRIDE_FLAGS.map((flag) => (
                          <SwitchControl
                            key={flag.key}
                            label={flag.label}
                            description={flag.description}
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
                            flagUserGeneratedThemes: false,
                          })
                        }
                      >
                        Reset All Flags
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
                            flagUserGeneratedThemes: false,
                          });
                        }}
                      >
                        Re-lock Flags Warning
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
        flagLabel={activePendingHttpMeta?.label ?? ""}
        flagScopeDescription={activePendingHttpMeta?.description ?? ""}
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
