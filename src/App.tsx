import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  api,
  copyToClipboard,
  isTauriRuntime,
  openProjectDialog,
  readFromClipboard,
  saveProjectDialog,
} from "./lib/tauri";
import { I18nProvider, normalizeUiLanguage, type TranslationKey, type UiLanguageCode } from "./i18n";
import { en } from "./i18n/locales/en";
import { filPH } from "./i18n/locales/fil-PH";
import type {
  AppSettingsDto,
  ApprovalDecision,
  ContextMenuStyle,
  DiagnosticItemDto,
  EditorMode,
  McpStatusDto,
  McpTestResultDto,
  MizProjectAccountStatusDto,
  PendingApprovalRequestDto,
  PluginDiagnosticDescriptorDto,
  PluginInfoDto,
  PluginOverlayDescriptorDto,
  PluginWindowDescriptorDto,
  ProjectMetadataDto,
  RemoteSkillInspectionDto,
  ThemePreference,
  ThemeStateDto,
  WorkspaceStateDto,
} from "./types/ipc";
import { EdgeResizeHandles } from "./components/shell/EdgeResizeHandles";
import { Titlebar } from "./components/shell/Titlebar";
import {
  WorkspaceSidebar,
  type WorkspaceDestination,
} from "./components/shell/WorkspaceSidebar";
import { WorkspaceTools, type ToolSelection } from "./components/shell/WorkspaceTools";
import { ProjectSearch } from "./components/shell/ProjectSearch";
import type { SearchTarget } from "./lib/projectSearch";
import { StatusBar, type SaveStatusKind } from "./components/shell/StatusBar";
import { EditorWorkspace } from "./components/editor/EditorWorkspace";
import { AgentChatDrawer } from "./components/editor/AgentChatDrawer";
import { WelcomeScreen } from "./screens/WelcomeScreen";
import { SettingsScreen, type SettingsCategoryId } from "./screens/SettingsScreen";
import { PluginsScreen, type PluginsScreenTab } from "./screens/PluginsScreen";
import { SkillsScreen, type SkillsScreenTab } from "./screens/SkillsScreen";
import { MarketplaceScreen, type MarketplaceTab } from "./screens/MarketplaceScreen";
import { LoreScreen } from "./screens/LoreScreen";
import { ProjectPropertiesModal } from "./components/modals/ProjectPropertiesModal";
import { NewProjectWizardModal } from "./components/modals/NewProjectWizardModal";
import { SnapshotsModal } from "./components/modals/SnapshotsModal";
import { TaskManagerModal } from "./components/modals/TaskManagerModal";
import { ImageEmbedModal } from "./components/modals/ImageEmbedModal";
import { McpApprovalBar } from "./components/modals/McpApprovalBar";
import { McpApprovalReviewModal } from "./components/modals/McpApprovalReviewModal";
import { McpFirstEnableWarningModal } from "./components/modals/McpFirstEnableWarningModal";
import {
  UnsavedChangesModal,
  type UnsavedActionKind,
} from "./components/modals/UnsavedChangesModal";
import { Ao3ImportModal } from "./components/modals/Ao3ImportModal";
import { Ao3DirectUploadModal } from "./components/modals/Ao3DirectUploadModal";
import { HelpAboutModal } from "./components/modals/HelpAboutModal";
import { PluginWindowsLayer, type PluginFloatingSession } from "./components/plugins/PluginWindowModal";
import { RemoteSkillReviewModal } from "./components/skills/RemoteSkillReviewModal";
import { applyDocumentTheme, derivePreferenceFromTheme } from "./lib/themeDom";
import { UndoToast } from "./components/ui/UndoToast";
import { ContextMenu, type ContextMenuItem } from "./components/ui/ContextMenu";
import type { PopoverMenuItem } from "./components/ui/PopoverMenu";

type AppView =
  | "welcome"
  | "editor"
  | "settings"
  | "plugins"
  | "skills"
  | "marketplace"
  | "snapshots"
  | "lore";
type PendingUnsavedAction =
  | { kind: Exclude<UnsavedActionKind, "open-recent"> }
  | { kind: "open-recent"; path: string };
type ActiveModal =
  | "none"
  | "new-project-wizard"
  | "properties"
  | "snapshots"
  | "task-manager"
  | "image-embed"
  | "ao3-import"
  | "ao3-upload"
  | "help"
  | "about";

interface ToastState {
  visible: boolean;
  message: string;
  tone: "info" | "success" | "warning" | "danger";
  undoLabel?: string;
  onUndo?: () => void;
}

const DEFAULT_THEME_STATE: ThemeStateDto = {
  currentTheme: "reversi",
  skinFlavor: "ensemble",
  isDarkMode: true,
  isOledMode: false,
  isAo3Reversi: true,
  isMaterialYou: false,
  wallpaperName: "Default Palette",
  wallpaperStatus: "AO3 Reversi editorial defaults",
  materialYouAccentHex: "#990000",
  tokens: {
    themeAttribute: "reversi",
    surfaceBase: "#141213",
    surfaceContainer: "#1e1b1c",
    surfaceContainerHigh: "#272325",
    surfaceElevated: "#2f2a2c",
    textPrimary: "#efeae6",
    textSecondary: "#b5aca7",
    accentPrimary: "#990000",
    accentPrimaryHover: "#b31b1b",
    accentOnPrimary: "#fff8f7",
    accentText: "#f07a7a",
    accentTonalBg: "#421c1e",
    accentOnTonal: "#ffdad8",
    borderSubtle: "#363032",
    borderOutline: "#786e71",
    focusRing: "#f07a7a",
    statusSuccess: "#6ee7a0",
    statusWarning: "#fbbf4d",
    statusDanger: "#f87171",
    elevationOverlay: "0 8px 24px rgba(0, 0, 0, 0.45)",
  },
  settings: {
    theme: "reversi",
    skinFlavor: "ensemble",
    gpuAcceleration: true,
    autoFormatHtml: true,
    hoverElementInfo: true,
    highlightErrors: true,
    hoverErrorDetails: true,
    mimicAo3Body: true,
    allowMcpAccess: false,
    allowApiAccess: false,
    localLlmsMcpEnabled: false,
    mcpEnabled: false,
    mcpWarningAcknowledged: false,
    mcpAccessMode: "ask-before-write",
    mcpAllowDiskReload: false,
    mcpRequireChapterRevision: false,
    mcpHttpEnabled: false,
    mcpChapterReadLimit: 3,
    mcpAllowFullChapterRead: false,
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
    wranglingAutocompleteEnabled: true,
    flagGuidedNewProjectWizard: false,
    flagZstdProjectCompression: false,
    flagLegacyJsonAo3proj: false,
    flagEffFormatPreview: false,
    flagAo3DirectUpload: false,
    customAccentHex: null,
    customSurfaceTint: "neutral",
    uiTexture: "none",
    uiCornerStyle: "editorial",
    uiDensity: "comfortable",
    uiButtonFeel: "standard",
    codexEnabled: false,
    antigravityEnabled: false,
    antigravityExecutionMode: "safe-mode",
    codexDefaultModel: "",
    antigravityDefaultModel: "",
    codexDefaultEffort: "medium",
    antigravityDefaultEffort: "medium",
    antigravityChromiumPath: "",
    antigravityShowThoughts: false,
    codexAutoCompact: true,
    antigravityAutoCompact: true,
    codexAutoCompactThreshold: 85,
    antigravityAutoCompactThreshold: 85,
    editorAgentPanelOpen: false,
    uiLanguage: "en",
    proseFont: "Literata",
    codeFont: "IBM Plex Mono",
    proseFontSize: 16,
    preserveTabState: true,
    contextMenuStyle: "material-expressive",
    pinnedPluginIds: [],
    browserDisableGifRender: false,
    browserRejectOversizedImages: true,
    browserMaxImageDownloadMb: 5,
    browserSendDoNotTrack: true,
    browserDisableJavascript: false,
  },
};

const DEFAULT_MCP_STATUS: McpStatusDto = {
  running: false,
  allowMcpAccess: false,
  warningAcknowledged: false,
  accessMode: "ask-before-write",
  allowDiskReload: false,
  requireChapterRevision: false,
  chapterReadLimit: 3,
  allowFullChapterRead: false,
  httpEnabled: false,
  port: 0,
  endpoint: "",
  ipcPath: "~/.config/Ensemble/mcp.sock",
  connectedClients: 0,
  connectedAgents: [],
  activeGrants: [],
  pendingApprovals: [],
  discoveryFilePath: "",
};

function formatAppMessage(
  locale: UiLanguageCode,
  key: TranslationKey,
  vars?: Record<string, string | number>,
): string {
  const dict = locale === "fil-PH" ? filPH : en;
  const tpl = dict[key] ?? en[key] ?? key;
  if (!vars) return tpl;
  return tpl.replace(/\{(\w+)\}/g, (_m, name: string) =>
    Object.prototype.hasOwnProperty.call(vars, name) ? String(vars[name]) : `{${name}}`,
  );
}

export function App() {
  const [workspace, setWorkspace] = useState<WorkspaceStateDto>({
    hasProject: false,
    metadata: null,
    chapters: [],
    activeChapterIndex: 0,
    activeChapter: null,
    recentProjects: [],
  });
  const [workspaceLoading, setWorkspaceLoading] = useState(true);
  const [workspaceError, setWorkspaceError] = useState<string | null>(null);

  const [themeState, setThemeState] = useState<ThemeStateDto>(DEFAULT_THEME_STATE);
  const uiLang: UiLanguageCode = normalizeUiLanguage(themeState.settings.uiLanguage);
  const uiLangRef = useRef<UiLanguageCode>(uiLang);
  uiLangRef.current = uiLang;
  const appT = useCallback(
    (key: TranslationKey, vars?: Record<string, string | number>) =>
      formatAppMessage(uiLang, key, vars),
    [uiLang],
  );
  const appTLive = useCallback(
    (key: TranslationKey, vars?: Record<string, string | number>) =>
      formatAppMessage(uiLangRef.current, key, vars),
    [],
  );
  const [themePref, setThemePref] = useState<ThemePreference>("reversi");
  const [mcpStatus, setMcpStatus] = useState<McpStatusDto>(DEFAULT_MCP_STATUS);
  const [accountStatus, setAccountStatus] = useState<MizProjectAccountStatusDto | null>(null);
  const [accountBusy, setAccountBusy] = useState(false);
  const [syncedSkillReview, setSyncedSkillReview] = useState<RemoteSkillInspectionDto | null>(null);
  const [installingSyncedSkills, setInstallingSyncedSkills] = useState(false);
  const autoSyncedSessionRef = useRef<string | null>(null);
  const [reviewingApprovalId, setReviewingApprovalId] = useState<string | null>(null);
  const [approvalSubmitting, setApprovalSubmitting] = useState(false);
  const [showMcpWarningModal, setShowMcpWarningModal] = useState(false);
  const [mcpWarningSubmitting, setMcpWarningSubmitting] = useState(false);
  const [pendingUnsavedAction, setPendingUnsavedAction] =
    useState<PendingUnsavedAction | null>(null);
  const [unsavedActionBusy, setUnsavedActionBusy] = useState(false);
  const [plugins, setPlugins] = useState<PluginInfoDto[]>([]);
  const [pluginOverlays, setPluginOverlays] = useState<PluginOverlayDescriptorDto[]>([]);
  const [pluginDiagnostics, setPluginDiagnostics] = useState<PluginDiagnosticDescriptorDto[]>([]);
  const [snapshotCount, setSnapshotCount] = useState(0);

  const [view, setView] = useState<AppView>("welcome");
  const [settingsCategory, setSettingsCategory] = useState<SettingsCategoryId>("appearance");
  const [settingsNavNonce, setSettingsNavNonce] = useState(0);
  const openSettingsCategory = useCallback((category: SettingsCategoryId) => {
    setSettingsCategory(category);
    setSettingsNavNonce((n) => n + 1);
    setView("settings");
  }, []);
  const [pluginsTab, setPluginsTab] = useState<PluginsScreenTab>("installed");
  const [skillsTab, setSkillsTab] = useState<SkillsScreenTab>("bundled");
  const [marketplaceTab, setMarketplaceTab] = useState<MarketplaceTab>("plugins");
  const [activeModal, setActiveModal] = useState<ActiveModal>("none");
  const [openPluginSessions, setOpenPluginSessions] = useState<PluginFloatingSession[]>([]);
  const nextPluginZRef = useRef(20);

  const [pane, setPane] = useState<WorkspaceDestination>("chapters");
  const [paneMaximized, setPaneMaximized] = useState(false);
  const [toolSelection, setToolSelection] = useState<ToolSelection>({});
  const [searchFocus, setSearchFocus] = useState({ replace: false });
  const [searchTarget, setSearchTarget] = useState<SearchTarget | null>(null);
  const [sidebarCollapsed, setSidebarCollapsed] = useState(false);
  const [editorMode, setEditorMode] = useState<EditorMode>("rich");
  const [showPreview, setShowPreview] = useState(true);
  const [diagnosticsExpanded, setDiagnosticsExpanded] = useState(false);
  const [htmlDiagnostics, setHtmlDiagnostics] = useState<DiagnosticItemDto[]>([]);
  const [cssDiagnostics, setCssDiagnostics] = useState<DiagnosticItemDto[]>([]);
  const [diagnosticsSummary, setDiagnosticsSummary] = useState("0 Problems");
  const [cursorPos, setCursorPos] = useState({ line: 1, col: 1 });
  const [saveStatus, setSaveStatus] = useState<SaveStatusKind>("saved");
  const [saveErrorDetail, setSaveErrorDetail] = useState<string | undefined>(undefined);
  const [windowFocused, setWindowFocused] = useState(true);

  const [toast, setToast] = useState<ToastState>({
    visible: false,
    message: "",
    tone: "info",
  });
  const [inputContextMenu, setInputContextMenu] = useState<{
    open: boolean;
    x: number;
    y: number;
    target: HTMLInputElement | HTMLTextAreaElement | null;
  }>({ open: false, x: 0, y: 0, target: null });
  const toastTimerRef = useRef<number | null>(null);
  const htmlWrite = useRef<Promise<unknown>>(Promise.resolve());
  const htmlSaveTimerRef = useRef<number | null>(null);
  const cssWrite = useRef<Promise<unknown>>(Promise.resolve());
  const cssSaveTimerRef = useRef<number | null>(null);
  const lintTimerRef = useRef<number | null>(null);
  const hasUnsavedChangesRef = useRef(false);
  const activeViewRef = useRef<AppView>(view);
  const allowWindowCloseRef = useRef(false);

  const isNeverSavedProject = Boolean(workspace.hasProject && !workspace.metadata?.filePath);
  const hasUnsavedChanges = useMemo(() => {
    if (!workspace.hasProject) return false;
    if (saveStatus === "dirty" || saveStatus === "error" || workspace.metadata?.dirty) {
      return true;
    }
    if (!workspace.metadata?.filePath) {
      const title = (workspace.metadata?.title ?? "").trim();
      const totalWords = workspace.metadata?.totalWords ?? 0;
      return totalWords > 0 || workspace.chapters.length > 1 || (title !== "" && title !== "Untitled Work");
    }
    return false;
  }, [
    saveStatus,
    workspace.chapters.length,
    workspace.hasProject,
    workspace.metadata?.dirty,
    workspace.metadata?.filePath,
    workspace.metadata?.title,
    workspace.metadata?.totalWords,
  ]);

  useEffect(() => {
    hasUnsavedChangesRef.current = hasUnsavedChanges;
  }, [hasUnsavedChanges]);

  useEffect(() => {
    activeViewRef.current = view;
  }, [view]);

  const showToast = useCallback(
    (
      message: string,
      tone: ToastState["tone"] = "info",
      options?: { undoLabel?: string; onUndo?: () => void; durationMs?: number },
    ) => {
      if (toastTimerRef.current !== null) {
        window.clearTimeout(toastTimerRef.current);
      }
      setToast({
        visible: true,
        message,
        tone,
        undoLabel: options?.undoLabel,
        onUndo: options?.onUndo,
      });
      toastTimerRef.current = window.setTimeout(() => {
        setToast((prev) => ({ ...prev, visible: false }));
      }, options?.durationMs ?? 5500);
    },
    [],
  );

  const dismissToast = useCallback(() => {
    if (toastTimerRef.current !== null) {
      window.clearTimeout(toastTimerRef.current);
    }
    setToast((prev) => ({ ...prev, visible: false }));
  }, []);

  const refreshPluginEditorState = useCallback(async () => {
    try {
      const [overlays, diags] = await Promise.all([
        api.getPluginOverlays(),
        api.getPluginDiagnostics(),
      ]);
      setPluginOverlays(overlays);
      setPluginDiagnostics(diags);
    } catch {
      // Ignore transient plugin state refresh failures
    }
  }, []);

  const refreshAuxiliaryState = useCallback(async (hasProj: boolean) => {
    try {
      const [mcp, plugList] = await Promise.all([
        api.getMcpStatus(),
        api.listInstalledPlugins(),
      ]);
      setMcpStatus(mcp);
      setPlugins(plugList);
      void refreshPluginEditorState();
      if (hasProj) {
        const snaps = await api.listSnapshots();
        setSnapshotCount(snaps.length);
      } else {
        setSnapshotCount(0);
      }
    } catch {
      // Auxiliary status refresh failures do not block editor interactivity
    }
  }, [refreshPluginEditorState]);

  const applyWorkspace = useCallback(
    (next: WorkspaceStateDto, switchToEditorIfLoaded = false) => {
      setWorkspace(next);
      setSaveStatus(next.metadata?.dirty ? "dirty" : "saved");
      setSaveErrorDetail(undefined);
      if (switchToEditorIfLoaded && next.hasProject) {
        setView("editor");
      } else if (!next.hasProject && (view === "editor" || view === "lore" || view === "snapshots")) {
        setView("welcome");
      }
      void refreshAuxiliaryState(next.hasProject);
    },
    [refreshAuxiliaryState, view],
  );

  const bootstrapApp = useCallback(async () => {
    setWorkspaceLoading(true);
    setWorkspaceError(null);
    try {
      const [ws, theme, mcp, plugList, overlays, pluginDiags, acct] = await Promise.all([
        api.getWorkspaceState(),
        api.getThemeState(),
        api.getMcpStatus(),
        api.listInstalledPlugins(),
        api.getPluginOverlays().catch(() => []),
        api.getPluginDiagnostics().catch(() => []),
        api.accountGetStatus().catch(() => null),
      ]);
      setWorkspace(ws);
      setThemeState(theme);
      const initialPref = derivePreferenceFromTheme(theme);
      setThemePref(initialPref);
      applyDocumentTheme(theme, initialPref);
      setMcpStatus(mcp);
      setPlugins(plugList);
      setPluginOverlays(overlays);
      setPluginDiagnostics(pluginDiags);
      if (acct) {
        setAccountStatus(acct);
      }
      setSaveStatus(ws.metadata?.dirty ? "dirty" : "saved");
      if (ws.hasProject) {
        setView("editor");
        const snaps = await api.listSnapshots();
        setSnapshotCount(snaps.length);
      }
    } catch (err) {
      setWorkspaceError(err instanceof Error ? err.message : String(err));
    } finally {
      setWorkspaceLoading(false);
    }
  }, []);

  useEffect(() => {
    void bootstrapApp();
  }, [bootstrapApp]);

  // Listen to backend Tauri events (MCP updates, approval requests, agent activity, single-instance file open)
  useEffect(() => {
    let unlistenWs: (() => void) | null = null;
    let unlistenImported: (() => void) | null = null;
    let unlistenOpen: (() => void) | null = null;
    let unlistenActivity: (() => void) | null = null;
    let unlistenMcpStatus: (() => void) | null = null;
    let unlistenApprovalReq: (() => void) | null = null;
    let unlistenApprovalRes: (() => void) | null = null;
    let unlistenAccount: (() => void) | null = null;
    let unlistenPluginEditor: (() => void) | null = null;

    void api.onPluginEditorStateUpdated(() => {
      void refreshPluginEditorState();
    }).then((fn) => {
      unlistenPluginEditor = fn;
    });

    void api.onAccountStatusChanged((status) => {
      setAccountStatus(status);
    }).then((fn) => {
      unlistenAccount = fn;
    });

    void api.onWorkspaceUpdated(async () => {
      try {
        const ws = await api.getWorkspaceState();
        setWorkspace(ws);
        setSaveStatus(ws.metadata?.dirty ? "dirty" : "saved");
        setSaveErrorDetail(undefined);
        if (ws.hasProject) {
          setView((curr) => (curr === "welcome" ? "editor" : curr));
        } else {
          setView((curr) => (curr === "editor" || curr === "lore" || curr === "snapshots" ? "welcome" : curr));
        }
        void refreshAuxiliaryState(ws.hasProject);
      } catch {
        // Ignore transient background refresh errors
      }
    }).then((fn) => {
      unlistenWs = fn;
    });

    void api.onProjectImported(async () => {
      try {
        const ws = await api.getWorkspaceState();
        const shouldToast = activeViewRef.current !== "editor";
        applyWorkspace(ws, true);
        setActiveModal((curr) => (curr === "ao3-import" ? "none" : curr));
        if (isTauriRuntime()) {
          void getCurrentWindow().setFocus().catch(() => {});
        }
        if (shouldToast && ws.hasProject) {
          showToast(appTLive("toast.imported", { title: ws.metadata?.title ?? "AO3 Work" }), "success");
        }
      } catch {
        // Ignore transient background refresh errors
      }
    }).then((fn) => {
      unlistenImported = fn;
    });

    void api.onOpenFileRequest(async (path) => {
      if (hasUnsavedChangesRef.current) {
        setPendingUnsavedAction({ kind: "open-recent", path });
        return;
      }
      try {
        const ws = await api.openProjectFile(path);
        applyWorkspace(ws, true);
        showToast(appTLive("toast.opened", { title: ws.metadata?.title ?? "project" }), "success");
      } catch (err) {
        showToast(err instanceof Error ? err.message : String(err), "danger");
      }
    }).then((fn) => {
      unlistenOpen = fn;
    });

    void api.onAgentActivity((ev) => {
      showToast(`${ev.agentName}: ${ev.summary}`, "info");
    }).then((fn) => {
      unlistenActivity = fn;
    });

    void api.onMcpStatusChanged((status) => {
      setMcpStatus(status);
      setThemeState((prev) => ({
        ...prev,
        settings: {
          ...prev.settings,
          allowMcpAccess: status.allowMcpAccess,
          mcpEnabled: status.allowMcpAccess,
          mcpWarningAcknowledged:
            prev.settings.mcpWarningAcknowledged || status.warningAcknowledged,
        },
      }));
      setReviewingApprovalId((prev) =>
        prev && status.pendingApprovals.some((r) => r.requestId === prev) ? prev : null,
      );
    }).then((fn) => {
      unlistenMcpStatus = fn;
    });

    void api.onMcpApprovalRequested((req: PendingApprovalRequestDto) => {
      setMcpStatus((prev) => {
        if (prev.pendingApprovals.some((existing) => existing.requestId === req.requestId)) {
          return prev;
        }
        return {
          ...prev,
          pendingApprovals: [...prev.pendingApprovals, req],
        };
      });
    }).then((fn) => {
      unlistenApprovalReq = fn;
    });

    void api.onMcpApprovalResolved((requestId) => {
      setMcpStatus((prev) => ({
        ...prev,
        pendingApprovals: prev.pendingApprovals.filter((r) => r.requestId !== requestId),
      }));
      setReviewingApprovalId((prev) => (prev === requestId ? null : prev));
    }).then((fn) => {
      unlistenApprovalRes = fn;
    });

    return () => {
      unlistenWs?.();
      unlistenImported?.();
      unlistenOpen?.();
      unlistenActivity?.();
      unlistenMcpStatus?.();
      unlistenApprovalReq?.();
      unlistenApprovalRes?.();
      unlistenAccount?.();
      unlistenPluginEditor?.();
    };
  }, [applyWorkspace, appTLive, refreshAuxiliaryState, refreshPluginEditorState, showToast]);

  const handleAccountSignIn = useCallback(async () => {
    setAccountBusy(true);
    try {
      const next = await api.accountBeginOAuthSignIn();
      setAccountStatus(next);
      showToast(
        next.user
          ? appTLive("toast.signedInAs", {
              name: next.user.displayName,
              handle: next.user.handle,
            })
          : appTLive("toast.accountConnected"),
        "success",
      );
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "warning");
    } finally {
      setAccountBusy(false);
    }
  }, [appTLive, showToast]);

  const handleAccountSignOut = useCallback(async () => {
    setAccountBusy(true);
    try {
      const next = await api.accountSignOut();
      setAccountStatus(next);
      autoSyncedSessionRef.current = null;
      if (next.revocationWarning) {
        showToast(next.revocationWarning, "warning", { durationMs: 10000 });
      } else {
        showToast(appTLive("toast.signedOut"), "info");
      }
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "warning");
    } finally {
      setAccountBusy(false);
    }
  }, [appTLive, showToast]);

  const handleAccountSignOutAllDevices = useCallback(async () => {
    setAccountBusy(true);
    try {
      const next = await api.accountSignOutAllDevices();
      setAccountStatus(next);
      autoSyncedSessionRef.current = null;
      if (next.revocationWarning) {
        showToast(next.revocationWarning, "warning", { durationMs: 10000 });
      } else {
        showToast(appTLive("toast.signedOutAll"), "success");
      }
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "warning");
    } finally {
      setAccountBusy(false);
    }
  }, [appTLive, showToast]);

  const handleAccountCheckDeviceSession = useCallback(async () => {
    setAccountBusy(true);
    try {
      const next = await api.accountCheckDeviceSession();
      setAccountStatus(next);
      if (next.remoteSignOutNotice) {
        autoSyncedSessionRef.current = null;
        showToast(next.remoteSignOutNotice, "warning", { durationMs: 10000 });
      } else if (next.offlineWarning) {
        showToast(appTLive("toast.authUnreachable", { message: next.offlineWarning }), "warning");
      } else if (next.signedIn) {
        showToast(appTLive("toast.deviceSessionActive"), "success");
      }
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "warning");
    } finally {
      setAccountBusy(false);
    }
  }, [appTLive, showToast]);

  const handleAccountSyncSkills = useCallback(
    async (allowAutoInstall: boolean) => {
      setAccountBusy(true);
      try {
        const res = await api.accountSyncMissingSkills(allowAutoInstall);
        setAccountStatus(res.status);
        if (res.autoInstalledSlugs.length > 0) {
          showToast(
            appTLive("toast.autoSyncedSkills", {
              count: res.autoInstalledSlugs.length,
              slugs: res.autoInstalledSlugs.join(", "),
            }),
            "success",
          );
        } else if (res.stagedInspection) {
          setSyncedSkillReview(res.stagedInspection);
        } else if (res.skippedMessages.length > 0) {
          showToast(res.skippedMessages[0], "warning");
        } else {
          showToast(appTLive("toast.allSkillsInstalled"), "success");
        }
      } catch (err) {
        showToast(err instanceof Error ? err.message : String(err), "warning");
      } finally {
        setAccountBusy(false);
      }
    },
    [appTLive, showToast],
  );

  useEffect(() => {
    if (
      !accountStatus?.signedIn ||
      !accountStatus.user ||
      accountStatus.skillSyncMode !== "auto" ||
      accountStatus.missingSkillsCount === 0 ||
      accountStatus.skipRemoteScouring
    ) {
      return;
    }
    const key = `${accountStatus.user.userKey}:${accountStatus.missingSkillsCount}`;
    if (autoSyncedSessionRef.current === key) return;
    autoSyncedSessionRef.current = key;
    void handleAccountSyncSkills(true);
  }, [accountStatus, handleAccountSyncSkills]);

  // Track window focus for titlebar 0.65 opacity when unfocused
  useEffect(() => {
    const onFocus = () => setWindowFocused(true);
    const onBlur = () => setWindowFocused(false);
    window.addEventListener("focus", onFocus);
    window.addEventListener("blur", onBlur);

    let unlistenTauriFocus: (() => void) | null = null;
    if (isTauriRuntime()) {
      void getCurrentWindow()
        .onFocusChanged(({ payload: focused }) => {
          setWindowFocused(focused);
        })
        .then((fn) => {
          unlistenTauriFocus = fn;
        });
    }

    return () => {
      window.removeEventListener("focus", onFocus);
      window.removeEventListener("blur", onBlur);
      unlistenTauriFocus?.();
    };
  }, []);

  // Periodic device login check every 5 minutes while signed in and focused
  useEffect(() => {
    if (!accountStatus?.signedIn || !windowFocused) return;
    const timer = window.setInterval(() => {
      void api
        .accountCheckDeviceSession()
        .then((next) => {
          setAccountStatus(next);
          if (next.remoteSignOutNotice) {
            autoSyncedSessionRef.current = null;
            showToast(next.remoteSignOutNotice, "warning", { durationMs: 10000 });
          }
        })
        .catch(() => {});
    }, 5 * 60 * 1000);
    return () => window.clearInterval(timer);
  }, [accountStatus?.signedIn, windowFocused, showToast]);

  // Re-apply Follow System theme when OS preference changes
  useEffect(() => {
    applyDocumentTheme(themeState, themePref);
    if (themePref !== "system" || typeof window === "undefined" || !window.matchMedia) {
      return;
    }
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const listener = () => {
      applyDocumentTheme(themeState, "system");
    };
    mq.addEventListener("change", listener);
    return () => mq.removeEventListener("change", listener);
  }, [themeState, themePref]);

  // Debounced HTML & CSS diagnostics
  const activeHtml = workspace.activeChapter?.html ?? "";
  const activeCss = workspace.metadata?.workSkinCss ?? "";

  useEffect(() => {
    if (!workspace.hasProject || !themeState.settings.highlightErrors) {
      setHtmlDiagnostics([]);
      setCssDiagnostics([]);
      setDiagnosticsSummary("0 Problems");
      return;
    }

    if (lintTimerRef.current !== null) {
      window.clearTimeout(lintTimerRef.current);
    }

    lintTimerRef.current = window.setTimeout(() => {
      void Promise.all([api.lintHtml(activeHtml), api.lintCss(activeCss)])
        .then(([htmlRes, cssRes]) => {
          setHtmlDiagnostics(htmlRes.issues);
          setCssDiagnostics(cssRes.issues);
          setDiagnosticsSummary(htmlRes.summaryText);
        })
        .catch(() => {});
    }, 240);

    return () => {
      if (lintTimerRef.current !== null) {
        window.clearTimeout(lintTimerRef.current);
      }
    };
  }, [workspace.hasProject, activeHtml, activeCss, themeState.settings.highlightErrors]);

  const diagnosticCounts = useMemo(() => {
    const core = [...htmlDiagnostics, ...cssDiagnostics];
    const errors =
      core.filter((d) => d.severity === "error").length +
      pluginDiagnostics.filter((d) => d.severity === "error").length;
    const warnings =
      core.filter((d) => d.severity === "warning").length +
      pluginDiagnostics.filter((d) => d.severity === "warning").length;
    return { errors, warnings };
  }, [htmlDiagnostics, cssDiagnostics, pluginDiagnostics]);

  const handleSelectThemePreference = useCallback(
    async (pref: ThemePreference) => {
      setThemePref(pref);
      try {
        let next: ThemeStateDto;
        if (pref === "system") {
          const prefersDark =
            typeof window !== "undefined" &&
            window.matchMedia &&
            window.matchMedia("(prefers-color-scheme: dark)").matches;
          await api.setSkinFlavor("ensemble");
          next = await api.setTheme(prefersDark ? "reversi" : "paper-light");
        } else if (pref === "material-you") {
          await api.setSkinFlavor("materialyou");
          next = await api.setTheme(themeState.isDarkMode ? "dark" : "light");
        } else {
          await api.setSkinFlavor("ensemble");
          next = await api.setTheme(pref);
        }
        setThemeState(next);
        applyDocumentTheme(next, pref);
      } catch (err) {
        showToast(err instanceof Error ? err.message : String(err), "danger");
      }
    },
    [showToast, themeState.isDarkMode],
  );

  const flushPendingEdits = useCallback(async () => {
    if (htmlSaveTimerRef.current !== null && workspace.activeChapter) {
      window.clearTimeout(htmlSaveTimerRef.current);
      htmlSaveTimerRef.current = null;
      const current = workspace.activeChapter;
      htmlWrite.current = htmlWrite.current.catch(() => {}).then(() =>
        api.updateChapterHtml(current.index, current.html),
      );
    }
    if (cssSaveTimerRef.current !== null && workspace.metadata) {
      window.clearTimeout(cssSaveTimerRef.current);
      cssSaveTimerRef.current = null;
      const current = workspace.metadata;
      cssWrite.current = cssWrite.current.catch(() => {}).then(() =>
        api.updateWorkSkinCss(current.workSkinCss),
      );
    }
    await Promise.all([htmlWrite.current, cssWrite.current]);
  }, [workspace.activeChapter, workspace.metadata]);

  const handleSaveProject = useCallback(
    async (forcePrompt = false): Promise<boolean> => {
      if (!workspace.hasProject || !workspace.metadata) return false;
      try {
        setSaveStatus("saving");
        await flushPendingEdits();
        let targetPath = workspace.metadata.filePath;
        if (forcePrompt || !targetPath) {
          const chosen = await saveProjectDialog(workspace.metadata.title);
          if (!chosen) {
            setSaveStatus(workspace.metadata.dirty ? "dirty" : "saved");
            return false;
          }
          targetPath = chosen;
        }
        const ws = await api.saveProject(targetPath);
        applyWorkspace(ws, false);
        showToast(appTLive("toast.saved", { title: ws.metadata?.title ?? "project" }), "success");
        return true;
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        setSaveStatus("error");
        setSaveErrorDetail(msg);
        showToast(appTLive("toast.saveFailed", { message: msg }), "danger");
        return false;
      }
    },
    [applyWorkspace, appTLive, flushPendingEdits, showToast, workspace.hasProject, workspace.metadata],
  );

  const executePendingUnsavedAction = useCallback(
    async (action: PendingUnsavedAction) => {
      try {
        switch (action.kind) {
          case "close-window": {
            allowWindowCloseRef.current = true;
            if (isTauriRuntime()) {
              const win = getCurrentWindow();
              await win.close().catch(() => win.destroy());
            }
            return;
          }
          case "return-welcome": {
            if (htmlSaveTimerRef.current !== null) {
              window.clearTimeout(htmlSaveTimerRef.current);
              htmlSaveTimerRef.current = null;
            }
            if (cssSaveTimerRef.current !== null) {
              window.clearTimeout(cssSaveTimerRef.current);
              cssSaveTimerRef.current = null;
            }
            const ws = await api.closeProjectToWelcome();
            applyWorkspace(ws, false);
            setView("welcome");
            return;
          }
          case "new-project": {
            setActiveModal("new-project-wizard");
            return;
          }
          case "open-project": {
            const path = await openProjectDialog();
            if (!path) return;
            const ws = await api.openProjectFile(path);
            applyWorkspace(ws, true);
            showToast(appTLive("toast.opened", { title: ws.metadata?.title ?? "project" }), "success");
            return;
          }
          case "open-recent": {
            const ws = await api.openProjectFile(action.path);
            applyWorkspace(ws, true);
            showToast(appTLive("toast.opened", { title: ws.metadata?.title ?? "project" }), "success");
            return;
          }
          case "import-ao3": {
            setActiveModal("ao3-import");
            return;
          }
        }
      } catch (err) {
        allowWindowCloseRef.current = false;
        showToast(err instanceof Error ? err.message : String(err), "danger");
      }
    },
    [applyWorkspace, appTLive, showToast],
  );

  const requestProtectedAction = useCallback(
    (action: PendingUnsavedAction) => {
      if (hasUnsavedChanges) {
        setPendingUnsavedAction(action);
        return;
      }
      void executePendingUnsavedAction(action);
    },
    [executePendingUnsavedAction, hasUnsavedChanges],
  );

  const handleUnsavedSaveAndContinue = useCallback(async () => {
    if (!pendingUnsavedAction) return;
    const action = pendingUnsavedAction;
    setUnsavedActionBusy(true);
    try {
      const saved = await handleSaveProject(false);
      if (!saved) return;
      setPendingUnsavedAction(null);
      await executePendingUnsavedAction(action);
    } finally {
      setUnsavedActionBusy(false);
    }
  }, [executePendingUnsavedAction, handleSaveProject, pendingUnsavedAction]);

  const handleDiscardCurrentProject = useCallback(async (): Promise<boolean> => {
    try {
      if (htmlSaveTimerRef.current !== null) {
        window.clearTimeout(htmlSaveTimerRef.current);
        htmlSaveTimerRef.current = null;
      }
      if (cssSaveTimerRef.current !== null) {
        window.clearTimeout(cssSaveTimerRef.current);
        cssSaveTimerRef.current = null;
      }
      const ws = await api.closeProjectToWelcome();
      applyWorkspace(ws, false);
      showToast(appTLive("toast.discardedUnsaved"), "info");
      return true;
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "danger");
      return false;
    }
  }, [applyWorkspace, appTLive, showToast]);

  const handleUnsavedDiscardAndContinue = useCallback(async () => {
    if (!pendingUnsavedAction) return;
    const action = pendingUnsavedAction;
    setUnsavedActionBusy(true);
    try {
      if (action.kind === "import-ao3") {
        const discarded = await handleDiscardCurrentProject();
        if (!discarded) return;
      }
      setPendingUnsavedAction(null);
      await executePendingUnsavedAction(action);
    } finally {
      setUnsavedActionBusy(false);
    }
  }, [executePendingUnsavedAction, handleDiscardCurrentProject, pendingUnsavedAction]);

  const handleOpenAo3Import = useCallback(() => {
    requestProtectedAction({ kind: "import-ao3" });
  }, [requestProtectedAction]);

  const handleNewProject = useCallback(() => {
    requestProtectedAction({ kind: "new-project" });
  }, [requestProtectedAction]);

  const handleOpenRecent = useCallback(
    (path: string) => {
      requestProtectedAction({ kind: "open-recent", path });
    },
    [requestProtectedAction],
  );

  const handleOpenProject = useCallback(async () => {
    if (hasUnsavedChanges) {
      try {
        const path = await openProjectDialog();
        if (!path) return;
        setPendingUnsavedAction({ kind: "open-recent", path });
      } catch (err) {
        showToast(err instanceof Error ? err.message : String(err), "danger");
      }
      return;
    }
    void executePendingUnsavedAction({ kind: "open-project" });
  }, [executePendingUnsavedAction, hasUnsavedChanges, showToast]);

  const handleReturnToWelcome = useCallback(() => {
    requestProtectedAction({ kind: "return-welcome" });
  }, [requestProtectedAction]);

  useEffect(() => {
    if (isTauriRuntime()) {
      let unlisten: (() => void) | null = null;
      void getCurrentWindow()
        .onCloseRequested((event) => {
          if (hasUnsavedChangesRef.current && !allowWindowCloseRef.current) {
            event.preventDefault();
            setPendingUnsavedAction({ kind: "close-window" });
          }
        })
        .then((fn) => {
          unlisten = fn;
        })
        .catch(() => {});
      return () => {
        unlisten?.();
      };
    }

    const handleBeforeUnload = (event: BeforeUnloadEvent) => {
      if (!hasUnsavedChangesRef.current) return;
      event.preventDefault();
      event.returnValue = "";
    };
    window.addEventListener("beforeunload", handleBeforeUnload);
    return () => window.removeEventListener("beforeunload", handleBeforeUnload);
  }, []);

  const handleChapterHtmlChange = useCallback(
    (html: string) => {
      setSaveStatus("dirty");
      setWorkspace((prev) => {
        if (!prev.activeChapter) return prev;
        const plainWords = html
          .replace(/<[^>]*>/g, " ")
          .replace(/&nbsp;/g, " ")
          .trim()
          .split(/\s+/)
          .filter(Boolean).length;
        const chapters = prev.chapters.map((ch, idx) =>
          idx === prev.activeChapter?.index ? { ...ch, wordCount: plainWords, dirty: true } : ch,
        );
        const totalWords = chapters.reduce((acc, c) => acc + c.wordCount, 0);
        return {
          ...prev,
          chapters,
          activeChapter: { ...prev.activeChapter, html, wordCount: plainWords },
          metadata: prev.metadata ? { ...prev.metadata, dirty: true, totalWords } : null,
        };
      });

      if (htmlSaveTimerRef.current !== null) {
        window.clearTimeout(htmlSaveTimerRef.current);
      }
      const chIndex = workspace.activeChapter?.index ?? 0;
      htmlSaveTimerRef.current = window.setTimeout(() => {
        htmlSaveTimerRef.current = null;
        htmlWrite.current = htmlWrite.current.catch(() => {}).then(() => api.updateChapterHtml(chIndex, html));
        void htmlWrite.current.catch(() => {});
      }, 280);
    },
    [workspace.activeChapter?.index],
  );

  const handleWorkSkinCssChange = useCallback((css: string) => {
    setSaveStatus("dirty");
    setWorkspace((prev) => ({
      ...prev,
      metadata: prev.metadata ? { ...prev.metadata, workSkinCss: css, dirty: true } : null,
    }));

    if (cssSaveTimerRef.current !== null) {
      window.clearTimeout(cssSaveTimerRef.current);
    }
    cssSaveTimerRef.current = window.setTimeout(() => {
      cssSaveTimerRef.current = null;
      cssWrite.current = cssWrite.current.catch(() => {}).then(() => api.updateWorkSkinCss(css));
      void cssWrite.current.catch(() => {});
    }, 280);
  }, []);

  const handleSelectChapter = useCallback(
    async (index: number) => {
      try {
        await flushPendingEdits();
        const ws = await api.selectChapter(index);
        applyWorkspace(ws, false);
        setView("editor");
      } catch (err) {
        showToast(err instanceof Error ? err.message : String(err), "danger");
      }
    },
    [applyWorkspace, flushPendingEdits, showToast],
  );

  const handleAddChapter = useCallback(async () => {
    try {
      await flushPendingEdits();
      const ws = await api.addChapter("");
      applyWorkspace(ws, false);
      setView("editor");
      showToast(appTLive("toast.addedChapter", { title: ws.activeChapter?.title ?? "chapter" }), "success");
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "danger");
    }
  }, [applyWorkspace, appTLive, flushPendingEdits, showToast]);

  const handleRenameChapter = useCallback(
    async (index: number, title: string) => {
      try {
        const ws = await api.renameChapter(index, title);
        applyWorkspace(ws, false);
      } catch (err) {
        showToast(err instanceof Error ? err.message : String(err), "danger");
      }
    },
    [applyWorkspace, showToast],
  );

  const handleDeleteChapter = useCallback(
    async (index: number) => {
      const deletedTitle = workspace.chapters[index]?.title ?? `Chapter ${index + 1}`;
      try {
        await flushPendingEdits();
        const ws = await api.deleteChapter(index);
        applyWorkspace(ws, false);
        showToast(appTLive("toast.deletedChapter", { title: deletedTitle }), "warning", {
          undoLabel: appTLive("ui.undo"),
          durationMs: 7500,
          onUndo: () => {
            void api
              .restoreDeletedChapter()
              .then((res) => {
                applyWorkspace(res.workspace, false);
                showToast(appTLive("toast.restoredChapter", { title: res.title }), "success");
              })
              .catch((err) => {
                showToast(err instanceof Error ? err.message : String(err), "danger");
              });
          },
        });
      } catch (err) {
        showToast(err instanceof Error ? err.message : String(err), "danger");
      }
    },
    [applyWorkspace, appTLive, flushPendingEdits, showToast, workspace.chapters],
  );

  const handleReorderChapter = useCallback(
    async (fromIndex: number, toIndex: number) => {
      try {
        const ws = await api.reorderChapter(fromIndex, toIndex);
        applyWorkspace(ws, false);
      } catch (err) {
        showToast(err instanceof Error ? err.message : String(err), "danger");
      }
    },
    [applyWorkspace, showToast],
  );

  const handleDuplicateChapter = useCallback(
    async (index: number) => {
      try {
        await flushPendingEdits();
        const ws = await api.duplicateChapter(index);
        applyWorkspace(ws, false);
        showToast(appTLive("toast.duplicatedChapter", { title: ws.activeChapter?.title ?? "chapter" }), "success");
      } catch (err) {
        showToast(err instanceof Error ? err.message : String(err), "danger");
      }
    },
    [applyWorkspace, appTLive, flushPendingEdits, showToast],
  );

  const handleCopyAo3Html = useCallback(async () => {
    try {
      const sanitized = await api.exportAo3Html(activeHtml);
      await copyToClipboard(sanitized);
      showToast(appTLive("toast.copiedAo3Html"), "success");
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "danger");
    }
  }, [activeHtml, appTLive, showToast]);

  const copyAo3MenuItems: PopoverMenuItem[] = useMemo(
    () => [
      {
        id: "copy-raw-html",
        label: appT("titlebar.copyRawHtml"),
        icon: "code",
        onSelect: () => {
          void copyToClipboard(activeHtml).then(() =>
            showToast(appTLive("toast.copiedRawHtml"), "success"),
          );
        },
      },
      {
        id: "copy-workskin",
        label: appT("titlebar.copyWorkSkinCss"),
        icon: "brush",
        onSelect: () => {
          void copyToClipboard(activeCss).then(() =>
            showToast(appTLive("toast.copiedWorkSkin"), "success"),
          );
        },
      },
      {
        id: "format-chapter-html",
        label: appT("titlebar.formatSanitizeHtml"),
        icon: "auto_fix_high",
        onSelect: () => {
          void api.formatHtml(activeHtml).then((formatted) => {
            handleChapterHtmlChange(formatted);
            showToast(appTLive("toast.formattedHtml"), "success");
          });
        },
      },
      {
        id: "insert-image-embed",
        label: appT("titlebar.insertImageEmbed"),
        icon: "image",
        dividerBefore: true,
        onSelect: () => setActiveModal("image-embed"),
      },
      ...(themeState.settings.flagAo3DirectUpload
        ? [
            {
              id: "upload-to-ao3",
              label: appT("titlebar.uploadToAo3"),
              icon: "cloud_upload",
              dividerBefore: true,
              onSelect: () => setActiveModal("ao3-upload"),
            },
          ]
        : []),
    ],
    [activeCss, activeHtml, appT, appTLive, handleChapterHtmlChange, showToast, themeState.settings.flagAo3DirectUpload],
  );

  const handleCopyMcpEndpoint = useCallback(async () => {
    const target = mcpStatus.httpEnabled && mcpStatus.endpoint ? mcpStatus.endpoint : mcpStatus.ipcPath;
    if (!target) {
      showToast(appTLive("toast.noMcpTarget"), "warning");
      return;
    }
    try {
      await copyToClipboard(target);
      showToast(appTLive("toast.copiedTarget", { target }), "success");
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "danger");
    }
  }, [appTLive, mcpStatus.endpoint, mcpStatus.httpEnabled, mcpStatus.ipcPath, showToast]);

  const handleToggleMcp = useCallback(
    async (enabled: boolean) => {
      if (enabled) {
        setShowMcpWarningModal(true);
        return;
      }
      try {
        const next = await api.setMcpEnabled(false);
        setMcpStatus(next);
        setThemeState((prev) => ({
          ...prev,
          settings: {
            ...prev.settings,
            allowMcpAccess: next.allowMcpAccess,
            mcpEnabled: next.allowMcpAccess,
            mcpWarningAcknowledged: next.warningAcknowledged,
          },
        }));
        showToast(appTLive("toast.mcpDisabled"), "info");
      } catch (err) {
        showToast(err instanceof Error ? err.message : String(err), "danger");
      }
    },
    [appTLive, showToast],
  );

  const handleConfirmMcpWarning = useCallback(async () => {
    setMcpWarningSubmitting(true);
    try {
      const next = await api.acknowledgeMcpWarning(true);
      setMcpStatus(next);
      setThemeState((prev) => ({
        ...prev,
        settings: {
          ...prev.settings,
          allowMcpAccess: next.allowMcpAccess,
          mcpEnabled: next.allowMcpAccess,
          mcpWarningAcknowledged: true,
        },
      }));
      setShowMcpWarningModal(false);
      showToast(
        next.httpEnabled
          ? appTLive("toast.mcpActiveHttp", { endpoint: next.endpoint })
          : appTLive("toast.mcpActiveIpc"),
        "success",
      );
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "danger");
    } finally {
      setMcpWarningSubmitting(false);
    }
  }, [appTLive, showToast]);

  const handleResolveMcpApproval = useCallback(
    async (requestId: string, decision: ApprovalDecision) => {
      setApprovalSubmitting(true);
      try {
        const next = await api.resolveMcpApproval(requestId, decision);
        setMcpStatus(next);
        setReviewingApprovalId((prev) => (prev === requestId ? null : prev));
        if (decision === "deny") {
          showToast(appTLive("toast.mcpDenied"), "info");
        } else if (decision === "allow-tool-10m") {
          showToast(appTLive("toast.mcpAllowed10m"), "success");
        } else if (decision === "allow-session") {
          showToast(appTLive("toast.mcpAllowedSession"), "success");
        } else {
          showToast(appTLive("toast.mcpAllowedOnce"), "success");
        }
      } catch (err) {
        showToast(err instanceof Error ? err.message : String(err), "danger");
      } finally {
        setApprovalSubmitting(false);
      }
    },
    [appTLive, showToast],
  );

  const handleRevokeMcpGrant = useCallback(
    async (grantId?: string) => {
      try {
        const next = await api.revokeMcpGrants(grantId);
        setMcpStatus(next);
        showToast(
          grantId ? appTLive("toast.mcpRevokedGrant") : appTLive("toast.mcpRevokedAll"),
          "info",
        );
      } catch (err) {
        showToast(err instanceof Error ? err.message : String(err), "danger");
      }
    },
    [appTLive, showToast],
  );

  const handleRotateMcpToken = useCallback(async () => {
    try {
      const next = await api.rotateMcpToken();
      setMcpStatus(next);
      showToast(appTLive("toast.mcpRotatedToken"), "info");
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "danger");
    }
  }, [appTLive, showToast]);

  const handleTestMcpConnection = useCallback(async (): Promise<McpTestResultDto> => {
    return api.testMcpConnection();
  }, []);

  const handleInstallMcpConfigs = useCallback(async () => {
    try {
      const res = await api.installMcpAgentConfigs();
      if (res.errors.length > 0) {
        showToast(
          appTLive("toast.mcpInstalledWithWarnings", {
            count: res.updatedConfigs.length,
            errors: res.errors.length,
          }),
          "warning",
        );
      } else {
        showToast(
          appTLive("toast.mcpInstalled", { count: res.updatedConfigs.length }),
          "success",
        );
      }
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "danger");
    }
  }, [appTLive, showToast]);

  const handleUpdateSettings = useCallback(
    async (nextSettings: AppSettingsDto) => {
      try {
        const next = await api.updateAppSettings(nextSettings);
        setThemeState(next);
        applyDocumentTheme(next, themePref);
      } catch (err) {
        showToast(err instanceof Error ? err.message : String(err), "danger");
      }
    },
    [showToast, themePref],
  );

  const handleTogglePinPlugin = useCallback(
    async (pluginId: string) => {
      const current = themeState.settings.pinnedPluginIds ?? [];
      const isPinned = current.includes(pluginId);
      const nextPinned = isPinned
        ? current.filter((id) => id !== pluginId)
        : [...current, pluginId];
      await handleUpdateSettings({
        ...themeState.settings,
        pinnedPluginIds: nextPinned,
      });
      const targetName =
        plugins.find((p) => p.id === pluginId)?.name ?? "Plugin";
      showToast(
        isPinned
          ? appTLive("toast.pluginUnpinned", { name: targetName })
          : appTLive("toast.pluginPinned", { name: targetName }),
        "info",
      );
    },
    [appTLive, handleUpdateSettings, plugins, showToast, themeState.settings],
  );

  const openOrFocusPluginWindow = useCallback((win: PluginWindowDescriptorDto) => {
    nextPluginZRef.current += 1;
    const zIndex = nextPluginZRef.current;

    setOpenPluginSessions((prev) => {
      const existing = prev.find((s) => s.window.pluginId === win.pluginId);
      if (existing) {
        return prev.map((s) =>
          s.window.pluginId === win.pluginId
            ? { ...s, window: win, minimized: false, zIndex }
            : s,
        );
      }
      const offset = prev.length % 5;
      const maxX = typeof window !== "undefined" ? Math.max(120, window.innerWidth - 460) : 600;
      const maxY = typeof window !== "undefined" ? Math.max(64, window.innerHeight - 420) : 300;
      return [
        ...prev,
        {
          window: win,
          x: Math.min(maxX, 104 + offset * 34),
          y: Math.min(maxY, 72 + offset * 28),
          width: 440,
          height: 400,
          zIndex,
          minimized: false,
          pinned: false,
        },
      ];
    });
  }, []);

  const handleClosePluginSession = useCallback((pluginId: string) => {
    setOpenPluginSessions((prev) =>
      prev.filter((s) => s.window.pluginId !== pluginId || s.pinned),
    );
  }, []);

  const handleFocusPluginSession = useCallback((pluginId: string) => {
    nextPluginZRef.current += 1;
    const zIndex = nextPluginZRef.current;
    setOpenPluginSessions((prev) =>
      prev.map((s) =>
        s.window.pluginId === pluginId ? { ...s, zIndex } : s,
      ),
    );
  }, []);

  const handleMinimizePluginSession = useCallback((pluginId: string, minimized: boolean) => {
    setOpenPluginSessions((prev) =>
      prev.map((s) =>
        s.window.pluginId === pluginId ? { ...s, minimized } : s,
      ),
    );
  }, []);

  const handleTogglePinPluginSession = useCallback((pluginId: string, pinned: boolean) => {
    setOpenPluginSessions((prev) =>
      prev.map((s) =>
        s.window.pluginId === pluginId ? { ...s, pinned } : s,
      ),
    );
  }, []);

  const handleMovePluginSession = useCallback((pluginId: string, x: number, y: number) => {
    setOpenPluginSessions((prev) =>
      prev.map((s) => (s.window.pluginId === pluginId ? { ...s, x, y } : s)),
    );
  }, []);

  const handleResizePluginSession = useCallback(
    (pluginId: string, width: number, height: number) => {
      setOpenPluginSessions((prev) =>
        prev.map((s) =>
          s.window.pluginId === pluginId ? { ...s, width, height } : s,
        ),
      );
    },
    [],
  );

  const handleUpdatePluginSessionWindow = useCallback(
    (pluginId: string, nextWin: PluginWindowDescriptorDto) => {
      setOpenPluginSessions((prev) =>
        prev.map((s) =>
          s.window.pluginId === pluginId ? { ...s, window: nextWin } : s,
        ),
      );
    },
    [],
  );

  const handleClearPluginOverlays = useCallback(
    async (pluginId?: string) => {
      try {
        const next = await api.clearPluginOverlays(pluginId);
        setPluginOverlays(next);
      } catch (err) {
        showToast(err instanceof Error ? err.message : String(err), "danger");
      }
    },
    [showToast],
  );

  const handleClearPluginDiagnostics = useCallback(
    async (pluginId?: string) => {
      try {
        const next = await api.clearPluginDiagnostics(pluginId);
        setPluginDiagnostics(next);
      } catch (err) {
        showToast(err instanceof Error ? err.message : String(err), "danger");
      }
    },
    [showToast],
  );

  const pluginSelectionBridgeRef = useRef<{
    getSelectedText: () => string;
    replaceSelection: (text: string) => boolean;
  } | null>(null);

  const handleRunPluginAction = useCallback(
    async (pluginId: string, funcName: string, selectedText?: string) => {
      try {
        const res = await api.runPluginAction(pluginId, funcName, selectedText);
        if (res.pendingSelectionReplacement) {
          pluginSelectionBridgeRef.current?.replaceSelection(
            res.pendingSelectionReplacement,
          );
        }
        if (res.openWindow) {
          openOrFocusPluginWindow(res.openWindow);
        }
        if (res.overlaysUpdated || res.diagnosticsUpdated) {
          void refreshPluginEditorState();
        }
        if (res.workspaceModified) {
          const ws = await api.getWorkspaceState();
          applyWorkspace(ws, false);
        }
        if (res.browserSessionOpened) {
          showToast(
            appTLive("toast.pluginBrowserOpened", { id: res.browserSessionOpened }),
            "info",
          );
        } else if (res.errors.length > 0) {
          showToast(res.errors[0], "danger");
        } else if (res.toastMessage || res.statusMessage) {
          showToast(res.toastMessage ?? res.statusMessage ?? "", "success");
        }
        const refreshed = await api.listInstalledPlugins();
        setPlugins(refreshed);
      } catch (err) {
        showToast(err instanceof Error ? err.message : String(err), "danger");
      }
    },
    [applyWorkspace, appTLive, openOrFocusPluginWindow, refreshPluginEditorState, showToast],
  );

  const handleOpenPluginSession = useCallback(
    async (plugin: PluginInfoDto) => {
      const existing = openPluginSessions.find((s) => s.window.pluginId === plugin.id);
      if (existing) {
        if (existing.minimized) {
          handleMinimizePluginSession(plugin.id, false);
        }
        handleFocusPluginSession(plugin.id);
        return;
      }

      try {
        const win = await api.getPluginWindow(plugin.id);
        if (win) {
          openOrFocusPluginWindow(win);
          return;
        }
      } catch {
        // Fall through to invoking the primary declared action or opening Plugins view
      }

      const primaryAction =
        plugin.toolbarActions[0] ?? plugin.contextMenuActions[0];
      if (primaryAction) {
        await handleRunPluginAction(plugin.id, primaryAction.funcName);
        return;
      }

      setPluginsTab("installed");
      setView("plugins");
      showToast(appTLive("toast.openedPluginInManager", { name: plugin.name }), "info");
    },
    [
      appTLive,
      handleFocusPluginSession,
      handleMinimizePluginSession,
      handleRunPluginAction,
      openOrFocusPluginWindow,
      openPluginSessions,
      showToast,
    ],
  );

  function handleSidebarDestination(dest: WorkspaceDestination) {
    setPaneMaximized(false);
    setSidebarCollapsed(!sidebarCollapsed && pane === dest);
    setPane(dest);
    if (dest === "search") setSearchFocus({ replace: false });
  }

  function expandWorkspaceTool(selection: ToolSelection = {}) {
    if (pane === "chapters" || pane === "search") {
      setPaneMaximized(value => !value);
      return;
    }
    setToolSelection(selection);
    if (pane === "plugins") setPluginsTab("installed");
    if (pane === "skills") setSkillsTab(selection.skill ?? "bundled");
    if (pane === "marketplace" && selection.catalog) setMarketplaceTab(selection.catalog);
    if (pane === "settings") openSettingsCategory(selection.category ?? "appearance");
    else setView(pane);
  }

  useEffect(() => {
    if (view === "editor" && activeModal === "none") setToolSelection({});
  }, [view, activeModal]);

  const handleSearchHandled = useCallback((selected: boolean) => {
    setSearchTarget(null);
    if (!selected) showToast(appTLive("projectSearch.stale"), "warning");
  }, [showToast, appTLive]);

  async function jumpToSearchResult(target: SearchTarget) {
    try {
      if (target.chapterId && target.chapterId !== workspace.activeChapter?.id) {
        const index = workspace.chapters.findIndex(chapter => chapter.id === target.chapterId);
        if (index < 0) return handleSearchHandled(false);
        await flushPendingEdits();
        const ws = await api.selectChapter(index);
        applyWorkspace(ws, false);
        if (ws.activeChapter?.id !== target.chapterId) return handleSearchHandled(false);
      }
      setPaneMaximized(false);
      setEditorMode(target.mode);
      setSearchTarget(target);
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "danger");
    }
  }

  // Disable native WebKitGTK Inspect Element context menu globally and serve Material 3 menu on native inputs
  useEffect(() => {
    const handleGlobalContextMenu = (event: MouseEvent) => {
      event.preventDefault();
      const target = event.target;
      if (
        (target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement) &&
        !target.disabled
      ) {
        setInputContextMenu({
          open: true,
          x: event.clientX,
          y: event.clientY,
          target,
        });
      } else {
        setInputContextMenu((prev) => (prev.open ? { ...prev, open: false } : prev));
      }
    };

    window.addEventListener("contextmenu", handleGlobalContextMenu);
    return () => window.removeEventListener("contextmenu", handleGlobalContextMenu);
  }, []);

  // Global keyboard shortcuts (also suppresses F12 / Ctrl+Shift+I DevTools shortcuts)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (document.querySelector(".search-review")) return;
      if (
        e.key === "F12" ||
        ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === "i")
      ) {
        e.preventDefault();
        return;
      }

      if (e.key === "F1") {
        e.preventDefault();
        setActiveModal("help");
        return;
      }

      if (view === "editor" && activeModal === "none" && e.key === "Escape" && !e.defaultPrevented) {
        setPaneMaximized(false);
      }
      const mod = e.ctrlKey || e.metaKey;
      if (!mod) return;

      const key = e.key.toLowerCase();
      if ((key === "f" || key === "h") && e.shiftKey && view === "editor" && activeModal === "none") {
        e.preventDefault();
        setPane("search");
        setSidebarCollapsed(false);
        setSearchFocus({ replace: key === "h" });
      } else if (key === "n") {
        e.preventDefault();
        void handleNewProject();
      } else if (key === "o") {
        e.preventDefault();
        void handleOpenProject();
      } else if (key === "s") {
        e.preventDefault();
        void handleSaveProject(e.shiftKey);
      } else if (key === "p") {
        e.preventDefault();
        if (workspace.hasProject) setShowPreview((p) => !p);
      } else if (key === ",") {
        e.preventDefault();
        openSettingsCategory("appearance");
      } else if (key === "1" && workspace.hasProject) {
        e.preventDefault();
        setPaneMaximized(false);
        setView("editor");
        setEditorMode("rich");
      } else if (key === "2" && workspace.hasProject) {
        e.preventDefault();
        setPaneMaximized(false);
        setView("editor");
        setEditorMode("html");
      } else if (key === "3" && workspace.hasProject) {
        e.preventDefault();
        setPaneMaximized(false);
        setView("editor");
        setEditorMode("css");
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [handleNewProject, handleOpenProject, handleSaveProject, workspace.hasProject, view, activeModal, openSettingsCategory]);

  const titlebarBackLabel =
    view === "settings" ||
    view === "plugins" ||
    view === "skills" ||
    view === "marketplace" ||
    view === "lore" ||
    view === "snapshots" ||
    (view === "welcome" && workspace.hasProject)
      ? workspace.hasProject
        ? appT("titlebar.backToEditor")
        : appT("titlebar.backToWelcome")
      : undefined;

  const activePluginCount = useMemo(
    () => plugins.filter((p) => p.enabled && !p.quarantined).length,
    [plugins],
  );

  const openPluginIds = useMemo(
    () => openPluginSessions.map((s) => s.window.pluginId),
    [openPluginSessions],
  );

  const surfaceThemeAttr =
    themeState.tokens.themeAttribute === "paper-light" ? "paper-light" : themeState.tokens.themeAttribute;

  return (
    <I18nProvider locale={themeState.settings.uiLanguage}>
    <div className={`app-shell${windowFocused ? "" : " is-unfocused"}`}>
      <EdgeResizeHandles />

      <Titlebar
        projectTitle={workspace.metadata?.title}
        chapterTitle={
          view === "welcome"
            ? appT("titlebar.welcome")
            : view === "settings"
              ? appT("titlebar.settingsPreferences")
              : view === "plugins"
                ? appT("nav.plugins")
                : view === "skills"
                  ? appT("nav.skills")
                  : view === "marketplace"
                    ? appT("nav.marketplace")
                    : view === "lore"
                      ? appT("nav.lore")
                      : view === "snapshots"
                        ? appT("nav.snapshots")
                        : workspace.activeChapter?.title
        }
        hasProject={workspace.hasProject}
        isDirty={Boolean(workspace.metadata?.dirty)}
        isSaving={saveStatus === "saving"}
        isDarkMode={themeState.isDarkMode}
        activeThemePreference={themePref}
        materialYouAccentHex={themeState.materialYouAccentHex}
        previewOpen={showPreview}
        diagnosticErrors={diagnosticCounts.errors}
        diagnosticWarnings={diagnosticCounts.warnings}
        diagnosticsOpen={diagnosticsExpanded}
        backLabel={titlebarBackLabel}
        onBack={
          titlebarBackLabel
            ? () => setView(workspace.hasProject ? "editor" : "welcome")
            : undefined
        }
        onProjectSwitcherClick={() => {
          if (workspace.hasProject) setActiveModal("properties");
        }}
        onSaveProject={() => void handleSaveProject(false)}
        onTogglePreview={
          view === "editor" && workspace.hasProject
            ? () => setShowPreview((p) => !p)
            : undefined
        }
        onCopyAo3Html={
          view === "editor" && workspace.hasProject
            ? () => void handleCopyAo3Html()
            : undefined
        }
        copyAo3MenuItems={
          view === "editor" && workspace.hasProject ? copyAo3MenuItems : undefined
        }
        onToggleDiagnostics={
          view === "editor" && workspace.hasProject
            ? () => setDiagnosticsExpanded((v) => !v)
            : undefined
        }
        onSelectThemePreference={(pref) => void handleSelectThemePreference(pref)}
        onNewProject={() => void handleNewProject()}
        onOpenProject={() => void handleOpenProject()}
        onSaveAs={() => void handleSaveProject(true)}
        onOpenProperties={() => setActiveModal("properties")}
        onOpenAo3Import={handleOpenAo3Import}
        onOpenLore={() => setView("lore")}
        onOpenTaskManager={() => setActiveModal("task-manager")}
        onOpenPlugins={() => {
          setPluginsTab("installed");
          setView("plugins");
        }}
        onOpenSkills={() => {
          setSkillsTab("bundled");
          setView("skills");
        }}
        onOpenMarketplace={() => {
          setMarketplaceTab("plugins");
          setView("marketplace");
        }}
        onOpenSettings={() => openSettingsCategory("appearance")}
        onOpenHelp={() => setActiveModal("help")}
        onReturnToWelcome={() => void handleReturnToWelcome()}
        accountStatus={accountStatus}
        accountBusy={accountBusy}
        onAccountSignIn={() => void handleAccountSignIn()}
        onAccountSignOut={() => void handleAccountSignOut()}
        onAccountSignOutAllDevices={() => void handleAccountSignOutAllDevices()}
        onAccountCheckDeviceSession={() => void handleAccountCheckDeviceSession()}
        onAccountListDeviceSessions={() => api.accountListDeviceSessions()}
        onAccountRevokeDeviceSession={(familyId) => api.accountRevokeDeviceSession(familyId)}
        onAccountSyncSkills={() =>
          void handleAccountSyncSkills(accountStatus?.skillSyncMode === "auto")
        }
        onAccountOpenSettings={() => {
          void api.openMarketplacePortalUrl("/settings").catch((err) => {
            showToast(err instanceof Error ? err.message : String(err), "warning");
          });
        }}
        agentPanelOpen={Boolean(themeState.settings.editorAgentPanelOpen)}
        onToggleAgentPanel={
          view === "editor" &&
          workspace.hasProject &&
          themeState.settings.allowMcpAccess &&
          (themeState.settings.antigravityEnabled || themeState.settings.codexEnabled)
            ? () =>
                void handleUpdateSettings({
                  ...themeState.settings,
                  editorAgentPanelOpen: !themeState.settings.editorAgentPanelOpen,
                })
            : undefined
        }
      />

      <main className="app-main">
        {view === "welcome" && (
          <WelcomeScreen
            recentProjects={workspace.recentProjects}
            isLoading={workspaceLoading}
            errorMessage={workspaceError}
            onRetryRecent={() => void bootstrapApp()}
            onNewProject={() => void handleNewProject()}
            onOpenProject={() => void handleOpenProject()}
            onOpenRecent={(path) => void handleOpenRecent(path)}
            onImportAo3={handleOpenAo3Import}
            onOpenSettings={() => openSettingsCategory("appearance")}
            onOpenPlugins={() => {
              setPluginsTab("installed");
              setView("plugins");
            }}
            onOpenSkills={() => {
              setSkillsTab("bundled");
              setView("skills");
            }}
            onOpenMarketplace={() => {
              setMarketplaceTab("plugins");
              setView("marketplace");
            }}
            onOpenHelp={() => setActiveModal("help")}
            uiLanguage={themeState.settings.uiLanguage ?? "en"}
            onChangeLanguage={(lang) =>
              void handleUpdateSettings({
                ...themeState.settings,
                uiLanguage: lang,
              })
            }
          />
        )}

        {workspace.hasProject && (
          <div className="workspace-layout" style={{ display: view === "editor" ? "flex" : "none", flex: 1, minHeight: 0, overflow: "hidden" }}>
            <WorkspaceSidebar
              collapsed={sidebarCollapsed}
              maximized={paneMaximized}
              onExpand={() => expandWorkspaceTool()}
              onOpenPlugins={() => { setPluginsTab("installed"); setView("plugins"); }}
              onToggleCollapse={() => { setPaneMaximized(false); setSidebarCollapsed(true); }}
              activeDestination={pane}
              onSelectDestination={handleSidebarDestination}
              chapters={workspace.chapters}
              activeChapterIndex={workspace.activeChapterIndex}
              loadingChapters={workspaceLoading}
              snapshotCount={snapshotCount}
              pluginCount={plugins.length}
              plugins={plugins}
              pinnedPluginIds={themeState.settings.pinnedPluginIds ?? []}
              activePluginIds={openPluginIds}
              onLaunchPlugin={(plugin) => void handleOpenPluginSession(plugin)}
              onTogglePinPlugin={(pluginId) => void handleTogglePinPlugin(pluginId)}
              onBrowsePluginSamples={() => {
                setPluginsTab("samples");
                setView("plugins");
              }}
              onSelectChapter={(idx) => { setPaneMaximized(false); void handleSelectChapter(idx); }}
              onAddChapter={() => { setPaneMaximized(false); void handleAddChapter(); }}
              onRenameChapter={(idx, title) => void handleRenameChapter(idx, title)}
              onDeleteChapter={(idx) => void handleDeleteChapter(idx)}
              onDuplicateChapter={(idx) => void handleDuplicateChapter(idx)}
              onReorderChapter={(from, to) => void handleReorderChapter(from, to)}
            >
              <ProjectSearch key={workspace.metadata?.createdDate} workspace={workspace}
                visible={!sidebarCollapsed && view === "editor" && pane === "search"}
                onJump={jumpToSearchResult} focusRequest={searchFocus}
                onApply={async payload => {
                  await flushPendingEdits();
                  applyWorkspace(await api.applySearchEdits(payload), false);
                }} />
              {!sidebarCollapsed && view === "editor" && pane !== "search" && pane !== "chapters" && (
                <WorkspaceTools key={pane} tool={pane} plugins={plugins} snapshotCount={snapshotCount}
                  liveSkills={themeState.settings.flagSkillsMarketplaceLive}
                  catalog={marketplaceTab} onCatalog={setMarketplaceTab} onOpen={expandWorkspaceTool}
                  onLaunch={plugin => void handleOpenPluginSession(plugin)}
                  onBrowseSamples={() => { setPluginsTab("samples"); setView("plugins"); }} />
              )}
            </WorkspaceSidebar>

            <EditorWorkspace
              chapters={workspace.chapters}
              searchTarget={searchTarget}
              onSearchHandled={handleSearchHandled}
              chapterId={workspace.activeChapter?.id ?? "empty-chapter"}
              chapterTitle={workspace.activeChapter?.title ?? appT("common.untitledChapter")}
              chapterHtml={activeHtml}
              workSkinCss={activeCss}
              activeMode={editorMode}
              showPreview={showPreview}
              diagnostics={htmlDiagnostics}
              cssDiagnostics={cssDiagnostics}
              pluginOverlays={pluginOverlays}
              pluginDiagnostics={pluginDiagnostics}
              onClearPluginOverlays={(pid) => void handleClearPluginOverlays(pid)}
              onClearPluginDiagnostics={(pid) => void handleClearPluginDiagnostics(pid)}
              diagnosticsSummary={diagnosticsSummary}
              diagnosticsExpanded={diagnosticsExpanded}
              proseFont={themeState.settings.proseFont}
              codeFont={themeState.settings.codeFont}
              proseFontSize={themeState.settings.proseFontSize}
              appTheme={surfaceThemeAttr}
              contextMenuStyle={themeState.settings.contextMenuStyle}
              plugins={plugins}
              pinnedPluginIds={themeState.settings.pinnedPluginIds ?? []}
              onChangeMenuStyle={(style: ContextMenuStyle) => {
                void handleUpdateSettings({
                  ...themeState.settings,
                  contextMenuStyle: style,
                });
              }}
              onModeChange={setEditorMode}
              onChapterHtmlChange={handleChapterHtmlChange}
              onWorkSkinCssChange={handleWorkSkinCssChange}
              onCursorChange={(line, col) => setCursorPos({ line, col })}
              onToggleDiagnosticsExpanded={() => setDiagnosticsExpanded((v) => !v)}
              onGenerateImageEmbed={(url, alt, width, height) =>
                api.generateImageEmbedHtml(url, alt, width, height)
              }
              onFormatHtml={() => {
                void api.formatHtml(activeHtml).then((formatted) => {
                  handleChapterHtmlChange(formatted);
                  showToast(appTLive("toast.formattedHtml"), "success");
                });
              }}
              onRunPluginAction={(pid, fn, sel) =>
                void handleRunPluginAction(pid, fn, sel)
              }
              selectionBridgeRef={pluginSelectionBridgeRef}
              onLaunchPluginSession={(plugin) => void handleOpenPluginSession(plugin)}
              onTogglePinPlugin={(pid) => void handleTogglePinPlugin(pid)}
              onOpenPluginsManager={() => {
                setPluginsTab("installed");
                setView("plugins");
              }}
            />

            {themeState.settings.allowMcpAccess && (themeState.settings.antigravityEnabled || themeState.settings.codexEnabled) && (
              <AgentChatDrawer
                open={Boolean(themeState.settings.editorAgentPanelOpen)}
                projectKey={
                  workspace.metadata?.filePath ||
                  workspace.metadata?.createdDate ||
                  workspace.metadata?.title ||
                  "default-project"
                }
                chapterTitle={workspace.activeChapter?.title ?? appT("common.untitledChapter")}
                getChapterContext={() => activeHtml}
                themeState={themeState}
                onClose={() =>
                  void handleUpdateSettings({
                    ...themeState.settings,
                    editorAgentPanelOpen: false,
                  })
                }
                onOpenSettings={() => openSettingsCategory("mcp")}
                onInsertText={(text) => {
                  const replaced = pluginSelectionBridgeRef.current?.replaceSelection(text);
                  if (!replaced && workspace.activeChapter) {
                    const escaped = text
                      .replace(/&/g, "&amp;")
                      .replace(/</g, "&lt;")
                      .replace(/>/g, "&gt;");
                    const blocks = escaped
                      .split(/\n{2,}/)
                      .map((p) => `<p>${p.replace(/\n/g, "<br />")}</p>`)
                      .join("\n");
                    handleChapterHtmlChange(`${activeHtml}\n${blocks}`);
                  }
                  showToast(appTLive("agentDrawer.insertedToast"), "success");
                }}
              />
            )}
          </div>
        )}

        {view === "settings" && (
          <SettingsScreen
            themeState={themeState}
            mcpStatus={mcpStatus}
            hasActiveProject={workspace.hasProject}
            initialCategory={settingsCategory}
            categoryNavNonce={settingsNavNonce}
            showHeaderBack={false}
            onBackToEditor={() => setView(workspace.hasProject ? "editor" : "welcome")}
            onSetTheme={(theme) => {
              const mapped: ThemePreference =
                theme === "light" || theme === "paper-light"
                  ? "paper-light"
                  : theme === "darker"
                    ? "darker"
                    : theme === "system"
                      ? "system"
                      : "reversi";
              void handleSelectThemePreference(mapped);
            }}
            onSetSkinFlavor={(flavor) => {
              void api.setSkinFlavor(flavor).then((next) => {
                const pref = derivePreferenceFromTheme(next);
                setThemeState(next);
                setThemePref(pref);
                applyDocumentTheme(next, pref);
              });
            }}
            onUpdateSettings={(next) => void handleUpdateSettings(next)}
            onThemeStateChange={(next) => {
              const pref = derivePreferenceFromTheme(next);
              setThemeState(next);
              setThemePref(pref);
              applyDocumentTheme(next, pref);
            }}
            onResetDefaults={() => {
              void api.resetAppSettings().then((next) => {
                setThemeState(next);
                setThemePref("reversi");
                applyDocumentTheme(next, "reversi");
                showToast(appTLive("toast.settingsReset"), "info");
              });
            }}
            onRescanWallpaper={() => {
              void api.rescanWallpaperColor().then((next) => {
                setThemeState(next);
                applyDocumentTheme(next, themePref);
                showToast(appTLive("toast.extractedPalette", { name: next.wallpaperName }), "success");
              });
            }}
            onToggleMcp={(enabled) => void handleToggleMcp(enabled)}
            onTestMcpConnection={handleTestMcpConnection}
            onRevokeAllMcpGrants={() => void handleRevokeMcpGrant()}
            onRotateMcpToken={() => void handleRotateMcpToken()}
            onInstallMcpConfigs={() => void handleInstallMcpConfigs()}
            onCopyMcpEndpoint={() => void handleCopyMcpEndpoint()}
            onOpenPlugins={() => {
              setPluginsTab("installed");
              setView("plugins");
            }}
            onOpenSkills={() => {
              setSkillsTab("bundled");
              setView("skills");
            }}
            onOpenMarketplace={() => {
              setMarketplaceTab("plugins");
              setView("marketplace");
            }}
          />
        )}

        {view === "plugins" && (
          <PluginsScreen
            initialSearch={toolSelection.search}
            initialTab={pluginsTab}
            showHeaderBack={false}
            pinnedPluginIds={themeState.settings.pinnedPluginIds ?? []}
            onTogglePinPlugin={(pid) => void handleTogglePinPlugin(pid)}
            onBack={() => setView(workspace.hasProject ? "editor" : "welcome")}
            onPluginsChanged={setPlugins}
            onWorkspaceUpdated={() => {
              void api.getWorkspaceState().then((ws) => applyWorkspace(ws, false));
            }}
            onOpenMarketplace={() => {
              setMarketplaceTab("plugins");
              setView("marketplace");
            }}
            onNotify={(msg, tone) => showToast(msg, tone ?? "info")}
            onOpenPluginWindow={(win) => {
              openOrFocusPluginWindow(win);
            }}
          />
        )}

        {view === "skills" && (
          <SkillsScreen
            initialSearch={toolSelection.search}
            initialTab={skillsTab}
            settings={themeState.settings}
            showHeaderBack={false}
            onBack={() => setView(workspace.hasProject ? "editor" : "welcome")}
            onOpenMarketplace={() => {
              setMarketplaceTab("skills");
              setView("marketplace");
            }}
            onNotify={(msg, tone) => showToast(msg, tone ?? "info")}
          />
        )}

        {view === "marketplace" && (
          <MarketplaceScreen
            initialSearch={toolSelection.search}
            initialTab={marketplaceTab}
            settings={themeState.settings}
            showHeaderBack={false}
            onBack={() => setView(workspace.hasProject ? "editor" : "welcome")}
            onOpenPlugins={(tab = "installed") => {
              setPluginsTab(tab);
              setView("plugins");
            }}
            onOpenSkills={(tab = "bundled") => {
              setSkillsTab(tab);
              setView("skills");
            }}
            onOpenSettingsFlags={() => openSettingsCategory("flags")}
            onNotify={(msg, tone) => showToast(msg, tone ?? "info")}
            accountStatus={accountStatus}
          />
        )}

        <SnapshotsModal
          initialHash={toolSelection.hash}
          open={view === "snapshots" || activeModal === "snapshots"}
          fullScreen={view === "snapshots"}
          onToggleFullScreen={() => {
            setActiveModal(view === "snapshots" ? "snapshots" : "none");
            setView(view === "snapshots" ? "editor" : "snapshots");
          }}
          onClose={() => {
            if (view === "snapshots") setView("editor");
            else setActiveModal("none");
          }}
          hasProject={workspace.hasProject}
          autoSnapshotEnabled={themeState.settings.flagAutoSnapshotAutomation}
          onOpenFlags={() => {
            setActiveModal("none");
            openSettingsCategory("flags");
          }}
          onFlush={flushPendingEdits}
          onRestored={(ws) => {
            applyWorkspace(ws, true);
            setActiveModal("none");
            showToast(appTLive("snapshots.restored"), "success");
          }}
          onSnapshotCreated={() => {
            setSaveStatus("dirty");
            setWorkspace((prev) => prev.metadata
              ? { ...prev, metadata: { ...prev.metadata, dirty: true } }
              : prev);
            setSnapshotCount((c) => c + 1);
          }}
        />

        {view === "lore" && (
          <LoreScreen
            initialTab={toolSelection.lore}
            hasProject={workspace.hasProject}
            projectTitle={workspace.metadata?.title}
            showHeaderBack={false}
            onBack={() => setView(workspace.hasProject ? "editor" : "welcome")}
            onWorkspaceDirty={() => {
              void api.getWorkspaceState().then((ws) => applyWorkspace(ws, false));
            }}
          />
        )}
      </main>

      <StatusBar
        chapterWords={workspace.activeChapter?.wordCount ?? 0}
        totalWords={workspace.metadata?.totalWords ?? 0}
        saveStatus={workspace.hasProject ? saveStatus : "saved"}
        saveStatusDetail={saveErrorDetail}
        cursorLine={cursorPos.line}
        cursorCol={cursorPos.col}
        activePluginCount={activePluginCount}
        mcpStatus={mcpStatus}
        onCopyMcpEndpoint={() => void handleCopyMcpEndpoint()}
        onToggleMcpServer={(enabled) => void handleToggleMcp(enabled)}
        onRevokeMcpGrant={(grantId) => void handleRevokeMcpGrant(grantId)}
        onReviewPendingApproval={(requestId) => setReviewingApprovalId(requestId)}
        onOpenMcpSettings={() => openSettingsCategory("mcp")}
        onOpenPlugins={() => {
          setPluginsTab("installed");
          setView("plugins");
        }}
      />

      {/* Modals */}
      <NewProjectWizardModal
        open={activeModal === "new-project-wizard"}
        onClose={() => setActiveModal("none")}
        autocompleteEnabled={themeState.settings.wranglingAutocompleteEnabled}
        useEffExtension={themeState.settings.flagEffFormatPreview}
        onCreate={async ({ metadata, firstChapterTitle, savePath }) => {
          await api.createNewProject();
          let ws = await api.updateProjectMetadata(metadata);
          if (firstChapterTitle && firstChapterTitle !== "Chapter 1") {
            ws = await api.renameChapter(0, firstChapterTitle);
          }
          if (savePath) {
            ws = await api.saveProject(savePath);
            applyWorkspace(ws, true);
            showToast(appTLive("toast.createdAndSaved", { title: metadata.title || "new project" }), "success");
          } else {
            applyWorkspace(ws, true);
            showToast(appTLive("toast.createdProject", { title: metadata.title || "new project" }), "success");
          }
        }}
      />

      <ProjectPropertiesModal
        open={activeModal === "properties"}
        onClose={() => setActiveModal("none")}
        metadata={workspace.metadata}
        autocompleteEnabled={themeState.settings.wranglingAutocompleteEnabled}
        allowAo3UrlEdit={themeState.settings.flagAo3DirectUpload}
        onSave={async (updated: Partial<ProjectMetadataDto>) => {
          const ws = await api.updateProjectMetadata(updated);
          applyWorkspace(ws, false);
          showToast(appTLive("toast.updatedMetadata"), "success");
        }}
      />

      <Ao3DirectUploadModal
        open={activeModal === "ao3-upload"}
        onClose={() => setActiveModal("none")}
        activeChapterIndex={workspace.activeChapterIndex}
        onOpenSettings={() => openSettingsCategory("ao3-upload")}
      />

      <TaskManagerModal
        open={activeModal === "task-manager"}
        onClose={() => setActiveModal("none")}
      />

      <ImageEmbedModal
        open={activeModal === "image-embed"}
        onClose={() => setActiveModal("none")}
        canInsert={workspace.hasProject && Boolean(workspace.activeChapter)}
        onInsertHtml={(imgTag) => {
          if (!workspace.activeChapter) return;
          handleChapterHtmlChange(`${activeHtml}\n<p>${imgTag}</p>`);
          showToast(appTLive("toast.insertedImage"), "success");
        }}
      />

      <Ao3ImportModal
        open={activeModal === "ao3-import"}
        onClose={() => setActiveModal("none")}
        hasActiveProject={workspace.hasProject}
        hasUnsavedChanges={hasUnsavedChanges}
        onSaveCurrentProject={() => handleSaveProject(false)}
        onDiscardCurrentProject={handleDiscardCurrentProject}
        onApplyWorkSkinCss={(css) => {
          handleWorkSkinCssChange(css);
          showToast(appTLive("toast.appliedWorkSkin"), "success");
        }}
        onImported={(ws) => {
          applyWorkspace(ws, true);
          showToast(appTLive("toast.imported", { title: ws.metadata?.title ?? "AO3 Work" }), "success");
        }}
      />

      <HelpAboutModal
        open={activeModal === "help" || activeModal === "about"}
        mode={activeModal === "about" ? "about" : "help"}
        onModeChange={(nextMode) => setActiveModal(nextMode)}
        onClose={() => setActiveModal("none")}
      />

      <PluginWindowsLayer
        sessions={openPluginSessions}
        onCloseSession={handleClosePluginSession}
        onFocusSession={handleFocusPluginSession}
        onMinimizeSession={handleMinimizePluginSession}
        onTogglePinSession={handleTogglePinPluginSession}
        onMoveSession={handleMovePluginSession}
        onResizeSession={handleResizePluginSession}
        onUpdateSessionWindow={handleUpdatePluginSessionWindow}
        getSelectedText={() =>
          pluginSelectionBridgeRef.current?.getSelectedText() ?? ""
        }
            onExecutionResult={(res) => {
              if (res.pendingSelectionReplacement) {
                pluginSelectionBridgeRef.current?.replaceSelection(
                  res.pendingSelectionReplacement,
                );
              }
              if (res.overlaysUpdated || res.diagnosticsUpdated) {
                void refreshPluginEditorState();
              }
              if (res.browserSessionOpened) {
                showToast(
                  appTLive("toast.pluginBrowserOpened", { id: res.browserSessionOpened }),
                  "info",
                );
              }
              if (res.workspaceModified) {
                void api.getWorkspaceState().then((ws) => applyWorkspace(ws, false));
              }
            }}
        onNotify={(msg, tone) => showToast(msg, tone ?? "info")}
      />

      <UndoToast
        className={view === "editor" && themeState.settings.editorAgentPanelOpen ? "beside-chat" : ""}
        visible={toast.visible}
        message={toast.message}
        tone={toast.tone}
        undoLabel={toast.undoLabel}
        onUndo={toast.onUndo}
        onDismiss={dismissToast}
      />

      <McpApprovalBar
        pendingApprovals={mcpStatus.pendingApprovals}
        submitting={approvalSubmitting}
        onReview={(requestId) => setReviewingApprovalId(requestId)}
        onDecision={(requestId, decision) => void handleResolveMcpApproval(requestId, decision)}
      />

      <McpApprovalReviewModal
        request={
          mcpStatus.pendingApprovals.find((r) => r.requestId === reviewingApprovalId) ?? null
        }
        submitting={approvalSubmitting}
        onClose={() => setReviewingApprovalId(null)}
        onDecision={(requestId, decision) => void handleResolveMcpApproval(requestId, decision)}
      />

      <McpFirstEnableWarningModal
        open={showMcpWarningModal}
        submitting={mcpWarningSubmitting}
        onCancel={() => setShowMcpWarningModal(false)}
        onConfirmEnable={() => void handleConfirmMcpWarning()}
      />

      <UnsavedChangesModal
        open={pendingUnsavedAction !== null}
        projectTitle={workspace.metadata?.title ?? appT("common.untitledWork")}
        isNeverSaved={isNeverSavedProject}
        actionKind={pendingUnsavedAction?.kind ?? null}
        saving={unsavedActionBusy}
        onSaveAndContinue={() => void handleUnsavedSaveAndContinue()}
        onDiscardAndContinue={() => void handleUnsavedDiscardAndContinue()}
        onCancel={() => {
          if (!unsavedActionBusy) setPendingUnsavedAction(null);
        }}
      />

      <RemoteSkillReviewModal
        open={syncedSkillReview !== null}
        inspection={syncedSkillReview}
        submitting={installingSyncedSkills}
        onClose={() => {
          if (!installingSyncedSkills) setSyncedSkillReview(null);
        }}
        onConfirm={(id, slugs, overwrite) => {
          setInstallingSyncedSkills(true);
          void api
            .installStagedCommunitySkills(id, slugs, overwrite)
            .then((res) => {
              if (res.installedSlugs.length > 0) {
                showToast(appTLive("toast.redownloadedSkills", { slugs: res.installedSlugs.join(", ") }), "success");
                setSyncedSkillReview(null);
                void api.accountRefreshSync().then(setAccountStatus).catch(() => {});
              } else if (res.skippedMessages.length > 0) {
                showToast(res.skippedMessages[0], "warning");
              }
            })
            .catch((err) => {
              showToast(err instanceof Error ? err.message : String(err), "danger");
            })
            .finally(() => {
              setInstallingSyncedSkills(false);
            });
        }}
      />

      <ContextMenu
        open={inputContextMenu.open}
        x={inputContextMenu.x}
        y={inputContextMenu.y}
        onClose={() => setInputContextMenu((prev) => ({ ...prev, open: false }))}
        restoreFocusTo={inputContextMenu.target}
        ariaLabel={appT("ui.textFieldActions")}
        items={((): ContextMenuItem[] => {
          const el = inputContextMenu.target;
          if (!el) return [];
          const start = el.selectionStart ?? 0;
          const end = el.selectionEnd ?? 0;
          const hasSelection = end > start;
          const isReadOnly = el.readOnly;
          const selected = hasSelection ? el.value.slice(start, end) : "";
          const activeMenuStyle = themeState.settings.contextMenuStyle || "material-expressive";

          const replaceInputRange = (nextInsert: string) => {
            if (isReadOnly) return;
            el.focus();
            el.setRangeText(nextInsert, start, end, "end");
            el.dispatchEvent(new Event("input", { bubbles: true }));
          };

          return [
            {
              id: "input-cut",
              label: appT("ui.cut"),
              icon: "content_cut",
              shortcut: "Ctrl+X",
              disabled: !hasSelection || isReadOnly,
              onSelect: () => {
                if (selected) void copyToClipboard(selected);
                replaceInputRange("");
              },
            },
            {
              id: "input-copy",
              label: appT("ui.copy"),
              icon: "content_copy",
              shortcut: "Ctrl+C",
              disabled: !hasSelection,
              onSelect: () => {
                if (selected) void copyToClipboard(selected);
              },
            },
            {
              id: "input-paste",
              label: appT("ui.paste"),
              icon: "content_paste",
              shortcut: "Ctrl+V",
              disabled: isReadOnly,
              onSelect: () => {
                void readFromClipboard().then((txt) => {
                  if (txt) replaceInputRange(txt);
                });
              },
            },
            {
              id: "input-delete",
              label: appT("ui.delete"),
              icon: "backspace",
              disabled: !hasSelection || isReadOnly,
              onSelect: () => replaceInputRange(""),
            },
            { type: "divider", id: "input-ctx-div-1" },
            {
              id: "input-select-all",
              label: appT("ui.selectAll"),
              icon: "select_all",
              shortcut: "Ctrl+A",
              onSelect: () => {
                el.focus();
                el.select();
              },
            },
            { type: "divider", id: "input-ctx-div-2" },
            {
              type: "submenu",
              id: "input-menu-style",
              label: appT("ui.menuStyle"),
              icon: "palette",
              children: [
                {
                  id: "input-style-expressive",
                  label: appT("ui.menuStyleExpressive"),
                  icon: "auto_awesome_mosaic",
                  checked: activeMenuStyle === "material-expressive",
                  onSelect: () =>
                    void handleUpdateSettings({
                      ...themeState.settings,
                      contextMenuStyle: "material-expressive",
                    }),
                },
                {
                  id: "input-style-compact",
                  label: appT("ui.menuStyleCompact"),
                  icon: "density_small",
                  checked: activeMenuStyle === "material-compact",
                  onSelect: () =>
                    void handleUpdateSettings({
                      ...themeState.settings,
                      contextMenuStyle: "material-compact",
                    }),
                },
                {
                  id: "input-style-tonal",
                  label: appT("ui.menuStyleTonal"),
                  icon: "contrast",
                  checked: activeMenuStyle === "material-tonal",
                  onSelect: () =>
                    void handleUpdateSettings({
                      ...themeState.settings,
                      contextMenuStyle: "material-tonal",
                    }),
                },
              ],
            },
          ];
        })()}
      />
    </div>
    </I18nProvider>
  );
}
