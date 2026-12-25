import {
  useCallback,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type FormEvent,
  type KeyboardEvent,
} from "react";
import { api, openPluginFileDialog } from "../lib/tauri";
import {
  type PluginPermissionsDto,
  type PluginSecurityReviewDto,
  type PluginExecutionResultDto,
  type PluginInfoDto,
  type PluginInstallProgressEvent,
  type PluginPermissionScopeDto,
  type PluginWindowDescriptorDto,
  type SamplePluginCatalogItemDto,
} from "../types/ipc";
import { PluginSecurityReviewModal } from "../components/plugins/PluginSecurityReviewModal";
import { LocalServiceWarning } from "../components/plugins/LocalServiceWarning";
import { PluginWindowModal } from "../components/plugins/PluginWindowModal";
import { Button } from "../components/ui/Button";
import { ContextualPillPopover } from "../components/ui/ContextualPillPopover";
import { Icon } from "../components/ui/Icon";
import { M3LoadingIndicator } from "../components/ui/M3LoadingIndicator";
import { M3ProgressBar } from "../components/ui/M3ProgressBar";
import { EmptyStateCard, ErrorStateCard, LoadingStateCard } from "../components/ui/StateCards";
import { SplitPillButton } from "../components/ui/SplitPillButton";
import { SwitchControl } from "../components/ui/SwitchControl";
import "../styles/plugins.css";

export type PluginsScreenTab = "installed" | "samples" | "permissions" | "security";

type CategoryFilter = "All Samples" | "Formatting" | "AO3 Export" | "Lore & Notes" | "Work Skins";

const CATEGORY_FILTERS: CategoryFilter[] = [
  "All Samples",
  "Formatting",
  "AO3 Export",
  "Lore & Notes",
  "Work Skins",
];

const DEFAULT_REPO_URL = "https://mizproject.bluepearl394.workers.dev/repository/tree.json";

export interface PluginsScreenProps {
  onBack?: () => void;
  showHeaderBack?: boolean;
  initialTab?: PluginsScreenTab;
  pinnedPluginIds?: string[];
  onTogglePinPlugin?: (pluginId: string) => void;
  onPluginsChanged?: (plugins: PluginInfoDto[]) => void;
  onWorkspaceUpdated?: () => void;
  onOpenMarketplace?: () => void;
  onNotify?: (message: string, tone?: "info" | "success" | "warning" | "danger") => void;
  onOpenPluginWindow?: (windowData: PluginWindowDescriptorDto) => void;
}

interface InstallProgressState {
  percent: number;
  stage: string;
}

type SecurityReviewRequest =
  | { mode: "install"; sourceKind: "local"; path: string }
  | { mode: "install"; sourceKind: "sample"; pluginId: string }
  | { mode: "edit"; pluginId: string };

function getScopeIcon(kind: PluginPermissionScopeDto["kind"]): string {
  switch (kind) {
    case "chapter":
      return "description";
    case "network":
      return "public";
    case "ui":
      return "web_asset";
    case "sandbox":
    default:
      return "shield_lock";
  }
}

function formatMemoryBytes(bytes: number): string {
  if (!bytes || bytes <= 0) return "0 KB";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

function validateHttpsRepoUrl(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed) return "Repository URL cannot be empty.";
  try {
    const parsed = new URL(trimmed);
    if (parsed.protocol !== "https:") {
      return "Repository URL must use https:// for sandbox integrity.";
    }
    if (!parsed.hostname) {
      return "Enter a valid HTTPS host name.";
    }
    return null;
  } catch {
    return "Enter a valid URL starting with https://.";
  }
}

export function PluginsScreen({
  onBack,
  showHeaderBack = true,
  initialTab = "installed",
  pinnedPluginIds = [],
  onTogglePinPlugin,
  onPluginsChanged,
  onWorkspaceUpdated,
  onOpenMarketplace,
  onNotify,
  onOpenPluginWindow,
}: PluginsScreenProps) {
  const searchInputId = useId();
  const repoInputId = useId();
  const tablistId = useId();
  const repoInputRef = useRef<HTMLInputElement>(null);

  const [activeTab, setActiveTab] = useState<PluginsScreenTab>(initialTab);
  const [selectedPermissionPluginId, setSelectedPermissionPluginId] = useState<string | null>(null);
  const [searchQuery, setSearchQuery] = useState("");
  const [categoryFilter, setCategoryFilter] = useState<CategoryFilter>("All Samples");

  const [plugins, setPlugins] = useState<PluginInfoDto[]>([]);
  const [catalog, setCatalog] = useState<SamplePluginCatalogItemDto[]>([]);
  const [repoUrl, setRepoUrl] = useState(DEFAULT_REPO_URL);
  const [repoInput, setRepoInput] = useState(DEFAULT_REPO_URL);
  const [repoError, setRepoError] = useState<string | null>(null);
  const [repoSavedMsg, setRepoSavedMsg] = useState<string | null>(null);
  const [savingRepo, setSavingRepo] = useState(false);

  const [loading, setLoading] = useState(true);
  const [syncing, setSyncing] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [actionBanner, setActionBanner] = useState<{
    tone: "info" | "success" | "warning" | "danger";
    text: string;
  } | null>(null);

  const [installingMap, setInstallingMap] = useState<Record<string, InstallProgressState>>({});
  const [busyPluginId, setBusyPluginId] = useState<string | null>(null);
  const [localWindow, setLocalWindow] = useState<PluginWindowDescriptorDto | null>(null);

  const [reviewRequest, setReviewRequest] = useState<SecurityReviewRequest | null>(null);
  const [reviewData, setReviewData] = useState<PluginSecurityReviewDto | null>(null);
  const [reviewLoading, setReviewLoading] = useState(false);
  const [reviewError, setReviewError] = useState<string | null>(null);
  const [reviewSubmitting, setReviewSubmitting] = useState(false);

  useEffect(() => {
    setActiveTab(initialTab);
  }, [initialTab]);

  const notify = useCallback(
    (message: string, tone: "info" | "success" | "warning" | "danger" = "info") => {
      setActionBanner({ tone, text: message });
      onNotify?.(message, tone);
    },
    [onNotify],
  );

  const loadData = useCallback(
    async (isRefresh = false) => {
      if (isRefresh) {
        setSyncing(true);
      } else {
        setLoading(true);
      }
      setLoadError(null);

      try {
        const [installedList, sampleList, currentRepoUrl] = await Promise.all([
          api.listInstalledPlugins(),
          api.listSamplePluginCatalog(),
          api.getMarketplaceRepoUrl(),
        ]);
        setPlugins(installedList);
        setCatalog(sampleList);
        setRepoUrl(currentRepoUrl);
        setRepoInput(currentRepoUrl);
        onPluginsChanged?.(installedList);
      } catch (err) {
        const message = err instanceof Error ? err.message : String(err);
        setLoadError(message || "Failed to load plugin catalog and sandbox state.");
      } finally {
        setLoading(false);
        setSyncing(false);
      }
    },
    [onPluginsChanged],
  );

  useEffect(() => {
    void loadData(false);
  }, [loadData]);

  const installedById = useMemo(() => {
    const map = new Map<string, PluginInfoDto>();
    for (const p of plugins) {
      map.set(p.id, p);
    }
    return map;
  }, [plugins]);

  const normalizedQuery = searchQuery.trim().toLowerCase();

  const filteredCatalog = useMemo(() => {
    return catalog.filter((item) => {
      if (categoryFilter !== "All Samples" && item.category !== categoryFilter) {
        return false;
      }
      if (!normalizedQuery) return true;
      const haystack = `${item.name} ${item.author} ${item.description} ${item.category} ${item.scopes
        .map((s) => s.label)
        .join(" ")}`.toLowerCase();
      return haystack.includes(normalizedQuery);
    });
  }, [catalog, categoryFilter, normalizedQuery]);

  const filteredInstalled = useMemo(() => {
    if (!normalizedQuery) return plugins;
    return plugins.filter((plugin) => {
      const haystack = `${plugin.name} ${plugin.author} ${plugin.description} ${plugin.filePath} ${plugin.scopes
        .map((s) => s.label)
        .join(" ")}`.toLowerCase();
      return haystack.includes(normalizedQuery);
    });
  }, [plugins, normalizedQuery]);

  const quarantinedPlugins = useMemo(
    () => plugins.filter((p) => p.quarantined),
    [plugins],
  );

  const approvedHosts = useMemo(() => {
    const domainMap = new Map<string, string[]>();
    for (const plugin of plugins) {
      for (const domain of plugin.allowedDomains) {
        const existing = domainMap.get(domain) ?? [];
        existing.push(plugin.name);
        domainMap.set(domain, existing);
      }
    }
    return Array.from(domainMap.entries()).map(([domain, pluginNames]) => ({
      domain,
      pluginNames,
    }));
  }, [plugins]);

  const activeInstallCount = Object.keys(installingMap).length;
  const quarantinedCount = quarantinedPlugins.length;

  const permissionCounts = useMemo(() => {
    let overlays = 0;
    let diagnostics = 0;
    let browser = 0;
    let network = 0;
    let externalFiles = 0;
    for (const plugin of plugins) {
      if (plugin.permissions.allowEditorOverlays) overlays += 1;
      if (plugin.permissions.allowLinterDiagnostics) diagnostics += 1;
      if (plugin.permissions.allowBrowser) browser += 1;
      if (plugin.permissions.allowNetwork) network += 1;
      if (plugin.permissions.allowExternalFiles) externalFiles += 1;
    }
    return { overlays, diagnostics, browser, network, externalFiles };
  }, [plugins]);

  const effectivePermissionPluginId = useMemo(() => {
    if (filteredInstalled.length === 0) return null;
    if (
      selectedPermissionPluginId &&
      filteredInstalled.some((p) => p.id === selectedPermissionPluginId)
    ) {
      return selectedPermissionPluginId;
    }
    return filteredInstalled[0].id;
  }, [filteredInstalled, selectedPermissionPluginId]);

  const selectedPermissionPlugin = useMemo(
    () => filteredInstalled.find((p) => p.id === effectivePermissionPluginId) ?? null,
    [filteredInstalled, effectivePermissionPluginId],
  );

  const countActiveCapabilities = (plugin: PluginInfoDto): number => {
    let count = 0;
    if (plugin.permissions.allowEditorOverlays) count += 1;
    if (plugin.permissions.allowLinterDiagnostics) count += 1;
    if (plugin.permissions.allowBrowser) count += 1;
    if (plugin.permissions.allowNetwork) count += 1;
    if (plugin.permissions.allowExternalFiles) count += 1;
    return count;
  };

  const handlePermissionListKeyDown = (
    event: KeyboardEvent<HTMLButtonElement>,
    idx: number,
  ) => {
    if (filteredInstalled.length === 0) return;
    if (event.key === "ArrowDown") {
      event.preventDefault();
      const next = filteredInstalled[(idx + 1) % filteredInstalled.length];
      setSelectedPermissionPluginId(next.id);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      const prev =
        filteredInstalled[(idx - 1 + filteredInstalled.length) % filteredInstalled.length];
      setSelectedPermissionPluginId(prev.id);
    } else if (event.key === "Home") {
      event.preventDefault();
      setSelectedPermissionPluginId(filteredInstalled[0].id);
    } else if (event.key === "End") {
      event.preventDefault();
      setSelectedPermissionPluginId(filteredInstalled[filteredInstalled.length - 1].id);
    }
  };

  const openSecurityReview = useCallback(async (req: SecurityReviewRequest) => {
    setReviewRequest(req);
    setReviewData(null);
    setReviewError(null);
    setReviewLoading(true);
    try {
      const inspection =
        req.mode === "install"
          ? req.sourceKind === "local"
            ? await api.inspectLocalPlugin(req.path)
            : await api.inspectSamplePlugin(req.pluginId)
          : await api.inspectInstalledPlugin(req.pluginId);
      setReviewData(inspection);
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setReviewError(message || "Could not inspect this plugin script.");
    } finally {
      setReviewLoading(false);
    }
  }, []);

  const closeSecurityReview = useCallback(() => {
    if (reviewSubmitting) return;
    setReviewRequest(null);
    setReviewData(null);
    setReviewError(null);
  }, [reviewSubmitting]);

  const handleInstallLocal = async () => {
    try {
      const filePath = await openPluginFileDialog();
      if (!filePath) {
        return;
      }
      await openSecurityReview({ mode: "install", sourceKind: "local", path: filePath });
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      notify(`Could not open plugin file: ${message}`, "danger");
    }
  };

  const executeSampleInstall = async (
    pluginId: string,
    permissions?: PluginPermissionsDto,
  ) => {
    if (installingMap[pluginId]) return;

    setInstallingMap((prev) => ({
      ...prev,
      [pluginId]: { percent: 12, stage: "Preparing sandbox package..." },
    }));

    try {
      const updated = await api.installSamplePlugin(
        pluginId,
        (event: PluginInstallProgressEvent) => {
          if (event.event === "started") {
            setInstallingMap((prev) => ({
              ...prev,
              [event.data.pluginId]: {
                percent: 18,
                stage: `Loading ${event.data.name}...`,
              },
            }));
          } else if (event.event === "progress") {
            setInstallingMap((prev) => ({
              ...prev,
              [event.data.pluginId]: {
                percent: event.data.percent,
                stage: event.data.stage,
              },
            }));
          } else if (event.event === "completed") {
            setInstallingMap((prev) => {
              const next = { ...prev };
              delete next[event.data.pluginId];
              return next;
            });
          }
        },
        permissions,
      );

      setPlugins(updated);
      onPluginsChanged?.(updated);
      const refreshedCatalog = await api.listSamplePluginCatalog();
      setCatalog(refreshedCatalog);
      const installedItem = refreshedCatalog.find((c) => c.id === pluginId);
      notify(`Installed ${installedItem?.name ?? pluginId} into AST sandbox`, "success");
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      notify(`Install failed: ${message}`, "danger");
    } finally {
      setInstallingMap((prev) => {
        const next = { ...prev };
        delete next[pluginId];
        return next;
      });
    }
  };

  const handleConfirmSecurityReview = async (permissions: PluginPermissionsDto) => {
    if (!reviewRequest) return;
    setReviewSubmitting(true);
    try {
      if (reviewRequest.mode === "install" && reviewRequest.sourceKind === "local") {
        const updated = await api.installLocalPlugin(reviewRequest.path, permissions);
        setPlugins(updated);
        onPluginsChanged?.(updated);
        const refreshedCatalog = await api.listSamplePluginCatalog();
        setCatalog(refreshedCatalog);
        notify(`Installed ${reviewData?.name ?? reviewRequest.path}`, "success");
      } else if (reviewRequest.mode === "install" && reviewRequest.sourceKind === "sample") {
        await executeSampleInstall(reviewRequest.pluginId, permissions);
      } else if (reviewRequest.mode === "edit") {
        const updated = await api.updatePluginPermissions(reviewRequest.pluginId, permissions);
        setPlugins(updated);
        onPluginsChanged?.(updated);
        notify(
          `Updated sandbox permissions for ${reviewData?.name ?? reviewRequest.pluginId}.`,
          "success",
        );
      }
      setReviewRequest(null);
      setReviewData(null);
      setReviewError(null);
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setReviewError(message);
      notify(message, "danger");
    } finally {
      setReviewSubmitting(false);
    }
  };

  const handleToggleEnabled = async (pluginId: string, enabled: boolean) => {
    setBusyPluginId(pluginId);
    try {
      const updated = await api.togglePluginEnabled(pluginId, enabled);
      setPlugins(updated);
      onPluginsChanged?.(updated);
      const target = updated.find((p) => p.id === pluginId);
      notify(
        `${target?.name ?? pluginId} ${enabled ? "enabled" : "disabled"}.`,
        "info",
      );
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      notify(`Failed to toggle plugin: ${message}`, "danger");
    } finally {
      setBusyPluginId(null);
    }
  };

  const handleUninstall = async (pluginId: string, pluginName: string) => {
    setBusyPluginId(pluginId);
    try {
      const updated = await api.uninstallPlugin(pluginId);
      setPlugins(updated);
      onPluginsChanged?.(updated);
      const refreshedCatalog = await api.listSamplePluginCatalog();
      setCatalog(refreshedCatalog);
      if (localWindow?.pluginId === pluginId) {
        setLocalWindow(null);
      }
      notify(`Uninstalled ${pluginName}.`, "info");
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      notify(`Uninstall failed: ${message}`, "danger");
    } finally {
      setBusyPluginId(null);
    }
  };

  const handleQuickPermissionToggle = async (
    plugin: PluginInfoDto,
    key:
      | "allowEditorOverlays"
      | "allowLinterDiagnostics"
      | "allowBrowser"
      | "allowExternalFiles",
    checked: boolean,
  ) => {
    setBusyPluginId(plugin.id);
    try {
      const nextPerms: PluginPermissionsDto = {
        ...plugin.permissions,
        [key]: checked,
        ...(key === "allowBrowser" && checked ? { allowNetwork: true } : {}),
      };
      const updated = await api.updatePluginPermissions(plugin.id, nextPerms);
      setPlugins(updated);
      onPluginsChanged?.(updated);
      const label =
        key === "allowEditorOverlays"
          ? "Rich Text Overlays"
          : key === "allowLinterDiagnostics"
            ? "Linter Diagnostics"
            : "In-App Browser (HTTPS, No-Redirect)";
      notify(`${label} ${checked ? "enabled" : "disabled"} for ${plugin.name}.`, "success");
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      notify(`Failed to update permission: ${message}`, "danger");
    } finally {
      setBusyPluginId(null);
    }
  };

  const handleExecutionResult = useCallback(
    (result: PluginExecutionResultDto) => {
      if (result.workspaceModified) {
        onWorkspaceUpdated?.();
      }
      if (result.quarantines.length > 0) {
        const first = result.quarantines[0];
        notify(
          `${first.pluginName} was quarantined: ${first.reason} (${first.targetUrl})`,
          "danger",
        );
        void loadData(true);
      } else if (result.errors.length > 0) {
        notify(result.errors.join(" "), "danger");
      } else if (result.browserSessionOpened) {
        notify(`Opened plugin browser session (${result.browserSessionOpened})`, "info");
      } else if (result.toastMessage) {
        notify(result.toastMessage, "success");
      } else if (result.statusMessage) {
        notify(result.statusMessage, "info");
      }

      if (result.openWindow) {
        if (onOpenPluginWindow) {
          onOpenPluginWindow(result.openWindow);
        } else {
          setLocalWindow(result.openWindow);
        }
      }
    },
    [loadData, notify, onOpenPluginWindow, onWorkspaceUpdated],
  );

  const handleRunAction = async (plugin: PluginInfoDto, funcName: string) => {
    setBusyPluginId(plugin.id);
    try {
      const result = await api.runPluginAction(plugin.id, funcName);
      handleExecutionResult(result);
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      notify(`Plugin execution error: ${message}`, "danger");
    } finally {
      setBusyPluginId(null);
    }
  };

  const handleConfigureOrOpenUi = async (plugin: PluginInfoDto) => {
    if (plugin.toolbarActions.length > 0) {
      await handleRunAction(plugin, plugin.toolbarActions[0].funcName);
      return;
    }
    setBusyPluginId(plugin.id);
    try {
      const existing = await api.getPluginWindow(plugin.id);
      if (existing) {
        if (onOpenPluginWindow) {
          onOpenPluginWindow(existing);
        } else {
          setLocalWindow(existing);
        }
      } else {
        setActiveTab("security");
      }
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      notify(`Unable to open plugin UI: ${message}`, "warning");
    } finally {
      setBusyPluginId(null);
    }
  };

  const handleOpenRepoConfig = () => {
    setActiveTab("security");
    requestAnimationFrame(() => {
      repoInputRef.current?.focus();
    });
  };

  const handleSaveRepoUrl = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    setRepoError(null);
    setRepoSavedMsg(null);

    const validationError = validateHttpsRepoUrl(repoInput);
    if (validationError) {
      setRepoError(validationError);
      return;
    }

    setSavingRepo(true);
    try {
      const saved = await api.setMarketplaceRepoUrl(repoInput.trim());
      setRepoUrl(saved);
      setRepoInput(saved);
      setRepoSavedMsg("Marketplace repository URL saved.");
      notify(`Updated marketplace repository URL to ${saved}`, "success");
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setRepoError(message);
    } finally {
      setSavingRepo(false);
    }
  };

  const handleResetRepoUrl = async () => {
    setRepoError(null);
    setRepoSavedMsg(null);
    setSavingRepo(true);
    try {
      const saved = await api.setMarketplaceRepoUrl(DEFAULT_REPO_URL);
      setRepoUrl(saved);
      setRepoInput(saved);
      setRepoSavedMsg("Restored default Ensemble repository URL.");
      notify("Restored default marketplace repository URL.", "info");
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setRepoError(message);
    } finally {
      setSavingRepo(false);
    }
  };

  const tabs: { id: PluginsScreenTab; label: string; icon: string }[] = [
    { id: "installed", label: `Installed (${plugins.length})`, icon: "extension" },
    { id: "samples", label: `Samples (${catalog.length})`, icon: "science" },
    { id: "permissions", label: `Permissions (${plugins.length})`, icon: "tune" },
    { id: "security", label: "Sandbox & Security", icon: "shield" },
  ];

  const handleTabKeyDown = (event: KeyboardEvent<HTMLButtonElement>, idx: number) => {
    if (event.key === "ArrowRight") {
      event.preventDefault();
      setActiveTab(tabs[(idx + 1) % tabs.length].id);
    } else if (event.key === "ArrowLeft") {
      event.preventDefault();
      setActiveTab(tabs[(idx - 1 + tabs.length) % tabs.length].id);
    } else if (event.key === "Home") {
      event.preventDefault();
      setActiveTab(tabs[0].id);
    } else if (event.key === "End") {
      event.preventDefault();
      setActiveTab(tabs[tabs.length - 1].id);
    }
  };

  return (
    <section className="plugins-screen" aria-label="Plugins">
      <header className="plugins-header">
        <div className="plugins-header__top">
          <div className="plugins-header__title-row">
            {onBack && showHeaderBack && (
              <Button
                variant="text"
                size="sm"
                icon="arrow_back"
                onClick={onBack}
              >
                Back
              </Button>
            )}
            <div className="plugins-header__heading-group">
              <h1 className="plugins-header__title">Plugins</h1>
              <p className="plugins-header__subtitle">
                Installed .er extensions, bundled samples, and AST sandbox permissions
              </p>
            </div>
          </div>

          <div className="plugins-header__actions">
            {(syncing || activeInstallCount > 0) && (
              <M3LoadingIndicator
                size="compact"
                contained={false}
                label={
                  activeInstallCount > 0
                    ? "Installing sample..."
                    : "Refreshing..."
                }
              />
            )}

            {onOpenMarketplace && (
              <Button
                variant="outlined"
                size="sm"
                icon="storefront"
                onClick={onOpenMarketplace}
              >
                Marketplace
              </Button>
            )}

            <ContextualPillPopover
              icon={quarantinedCount > 0 ? "warning" : "verified_user"}
              label={quarantinedCount > 0 ? `Quarantine (${quarantinedCount})` : "Sandbox Active"}
              statusTone={quarantinedCount > 0 ? "warning" : "success"}
              title="Plugin AST Sandbox"
              statusText={
                quarantinedCount > 0
                  ? `${quarantinedCount} plugin quarantined for policy violation`
                  : "AST interpreter enforced (#![forbid(unsafe_code)])"
              }
              statusSubtext={`Memory cap: 64 MB per plugin · Repo: ${repoUrl}`}
              actions={[
                {
                  id: "sandbox-refresh",
                  label: "Refresh Samples & Plugins",
                  icon: "refresh",
                  onSelect: () => void loadData(true),
                },
                {
                  id: "sandbox-security-tab",
                  label: "Open Security & Permissions",
                  icon: "shield",
                  onSelect: () => setActiveTab("security"),
                },
                {
                  id: "sandbox-repo",
                  label: "Configure Repository URL",
                  icon: "link",
                  onSelect: handleOpenRepoConfig,
                },
              ]}
            />

            <SplitPillButton
              label="Install Local .er"
              icon="upload_file"
              variant="primary"
              size="md"
              onPrimaryClick={() => void handleInstallLocal()}
              items={[
                {
                  id: "install-local-er",
                  label: "Choose Local .er File...",
                  icon: "folder_open",
                  onSelect: () => void handleInstallLocal(),
                },
                {
                  id: "browse-samples",
                  label: "Browse Bundled Samples",
                  icon: "science",
                  onSelect: () => setActiveTab("samples"),
                },
                {
                  id: "configure-repo-url",
                  label: "Configure Repository URL...",
                  icon: "link",
                  onSelect: handleOpenRepoConfig,
                },
                { type: "divider", id: "div-1" },
                {
                  id: "refresh-catalog",
                  label: "Refresh Installed & Samples",
                  icon: "refresh",
                  onSelect: () => void loadData(true),
                },
              ]}
              menuAriaLabel="Local plugin and repository options"
              chevronAriaLabel="More install and repository options"
            />
          </div>
        </div>

        <div className="plugins-header__controls">
          <div
            id={tablistId}
            className="plugins-tabs"
            role="tablist"
            aria-label="Plugin sections"
          >
            {tabs.map((tab, idx) => {
              const selected = activeTab === tab.id;
              return (
                <button
                  key={tab.id}
                  id={`plugins-tab-${tab.id}`}
                  type="button"
                  role="tab"
                  aria-selected={selected}
                  aria-controls={`plugins-panel-${tab.id}`}
                  tabIndex={selected ? 0 : -1}
                  className={`plugins-tab${selected ? " is-active" : ""}`}
                  onClick={() => setActiveTab(tab.id)}
                  onKeyDown={(e) => handleTabKeyDown(e, idx)}
                >
                  <Icon name={tab.icon} size={16} />
                  <span>{tab.label}</span>
                </button>
              );
            })}
          </div>

          <div className="plugins-search">
            <label htmlFor={searchInputId} className="sr-only">
              Filter plugins
            </label>
            <Icon name="search" size={16} className="plugins-search__icon" />
            <input
              id={searchInputId}
              type="search"
              className="plugins-search__input"
              placeholder={activeTab === "samples" ? "Filter samples..." : "Filter plugins..."}
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
            />
            {searchQuery && (
              <Button
                variant="icon"
                size="sm"
                icon="close"
                aria-label="Clear plugin filter"
                onClick={() => setSearchQuery("")}
              />
            )}
          </div>
        </div>
      </header>

      <div className="plugins-scroll">
        <div className="plugins-content">
          {actionBanner && (
            <div
              className={`plugins-inline-banner is-${actionBanner.tone}`}
              role={actionBanner.tone === "danger" ? "alert" : "status"}
            >
              <Icon
                name={
                  actionBanner.tone === "danger"
                    ? "error"
                    : actionBanner.tone === "warning"
                      ? "warning"
                      : actionBanner.tone === "success"
                        ? "check_circle"
                        : "info"
                }
                size={16}
              />
              <span className="plugins-inline-banner__text">{actionBanner.text}</span>
              <Button
                variant="icon"
                size="sm"
                icon="close"
                aria-label="Dismiss status message"
                onClick={() => setActionBanner(null)}
              />
            </div>
          )}

          {loading ? (
            <LoadingStateCard
              title="Loading plugin catalog and sandbox status"
              detail="Inspecting installed .er scripts and sample catalog descriptors..."
            />
          ) : loadError ? (
            <ErrorStateCard
              title="Could not load plugins"
              cause={loadError}
              retryLabel="Retry"
              onRetry={() => void loadData(false)}
            />
          ) : (
            <>
              {activeTab === "samples" && (
                <div
                  id="plugins-panel-samples"
                  role="tabpanel"
                  aria-labelledby="plugins-tab-samples"
                  className="plugins-panel"
                >
                  <div
                    className="plugins-category-bar"
                    role="group"
                    aria-label="Sample plugin categories"
                  >
                    {CATEGORY_FILTERS.map((category) => {
                      const active = categoryFilter === category;
                      return (
                        <button
                          key={category}
                          type="button"
                          aria-pressed={active}
                          className={`plugins-filter-chip${active ? " is-active" : ""}`}
                          onClick={() => setCategoryFilter(category)}
                        >
                          {category}
                        </button>
                      );
                    })}
                  </div>

                  {filteredCatalog.length === 0 ? (
                    <EmptyStateCard
                      icon="search_off"
                      title="No matching sample plugins"
                      description="No bundled sample scripts match your current category or search query."
                      actionLabel="Reset Filters"
                      actionIcon="filter_alt_off"
                      onAction={() => {
                        setCategoryFilter("All Samples");
                        setSearchQuery("");
                      }}
                    />
                  ) : (
                    <div className="plugins-catalog-grid">
                      {filteredCatalog.map((item) => {
                        const installedPlugin = installedById.get(item.id);
                        const isInstalled = item.installed || Boolean(installedPlugin);
                        const installProgress = installingMap[item.id];
                        const isBusy = busyPluginId === item.id;
                        const isPinned = pinnedPluginIds.includes(item.id);

                        return (
                          <article key={item.id} className="plugin-card">
                            <div className="plugin-card__header">
                              <div className="plugin-card__title-wrap">
                                <h2 className="plugin-card__name">{item.name}</h2>
                                <div className="plugin-card__meta">
                                  <span className="plugin-card__version">
                                    v{item.version} · Bundled Sample
                                  </span>
                                  <span className="plugin-card__dot" aria-hidden="true">
                                    ·
                                  </span>
                                  <span className="plugin-card__author">{item.author}</span>
                                </div>
                              </div>
                              <span className="plugin-card__category">{item.category}</span>
                            </div>

                            <p className="plugin-card__description">{item.description}</p>

                            <div className="plugin-card__scopes" aria-label="Capability scopes">
                              {item.scopes.map((scope) => (
                                <span
                                  key={`${item.id}-${scope.label}`}
                                  className={`plugin-scope-chip is-${scope.kind}`}
                                >
                                  <Icon name={getScopeIcon(scope.kind)} size={13} />
                                  <span>{scope.label}</span>
                                </span>
                              ))}
                            </div>

                            <div className="plugin-card__footer">
                              {installProgress ? (
                                <div className="plugin-card__progress-wrap">
                                  <M3ProgressBar
                                    variant="linear"
                                    styleMode="wavy"
                                    value={installProgress.percent}
                                    label={installProgress.stage}
                                    showPercentage
                                  />
                                </div>
                              ) : isInstalled ? (
                                <>
                                  <span className="plugin-installed-badge">
                                    <Icon name="check_circle" size={14} filled />
                                    <span>Installed</span>
                                  </span>
                                  <div className="plugin-card__footer-actions">
                                    {onTogglePinPlugin && (
                                      <Button
                                        variant={isPinned ? "tonal" : "outlined"}
                                        size="sm"
                                        icon="push_pin"
                                        aria-pressed={isPinned}
                                        onClick={() => onTogglePinPlugin(item.id)}
                                      >
                                        {isPinned ? "Pinned" : "Pin"}
                                      </Button>
                                    )}
                                    {installedPlugin && installedPlugin.toolbarActions.length > 0 ? (
                                      <Button
                                        variant="outlined"
                                        size="sm"
                                        icon="play_arrow"
                                        disabled={
                                          isBusy ||
                                          !installedPlugin.enabled ||
                                          installedPlugin.quarantined
                                        }
                                        onClick={() =>
                                          void handleRunAction(
                                            installedPlugin,
                                            installedPlugin.toolbarActions[0].funcName,
                                          )
                                        }
                                      >
                                        Run
                                      </Button>
                                    ) : (
                                      <Button
                                        variant="outlined"
                                        size="sm"
                                        icon="tune"
                                        disabled={isBusy}
                                        onClick={() => setActiveTab("installed")}
                                      >
                                        Configure
                                      </Button>
                                    )}
                                  </div>
                                </>
                              ) : (
                                <>
                                  <span className="plugin-card__filename">{item.filename}</span>
                                  <SplitPillButton
                                    label="Install Sample"
                                    icon="download"
                                    variant="tonal"
                                    size="sm"
                                    align="right"
                                    onPrimaryClick={() =>
                                      void openSecurityReview({
                                        mode: "install",
                                        sourceKind: "sample",
                                        pluginId: item.id,
                                      })
                                    }
                                    items={[
                                      {
                                        id: `${item.id}-install-sample`,
                                        label: "Review & Install Sample",
                                        icon: "verified_user",
                                        onSelect: () =>
                                          void openSecurityReview({
                                            mode: "install",
                                            sourceKind: "sample",
                                            pluginId: item.id,
                                          }),
                                      },
                                      {
                                        id: `${item.id}-review-security`,
                                        label: "View Global Sandbox Policy",
                                        icon: "shield",
                                        onSelect: () => setActiveTab("security"),
                                      },
                                    ]}
                                    menuAriaLabel={`${item.name} install options`}
                                    chevronAriaLabel={`More options for ${item.name}`}
                                  />
                                </>
                              )}
                            </div>
                          </article>
                        );
                      })}
                    </div>
                  )}
                </div>
              )}

              {activeTab === "installed" && (
                <div
                  id="plugins-panel-installed"
                  role="tabpanel"
                  aria-labelledby="plugins-tab-installed"
                  className="plugins-panel"
                >
                  {plugins.length === 0 ? (
                    <EmptyStateCard
                      icon="extension_off"
                      title="No plugins installed"
                      description="Install a bundled sample script from Samples or load a local .er file inside Ensemble's AST sandbox."
                      actionLabel="Browse Samples"
                      actionIcon="science"
                      onAction={() => setActiveTab("samples")}
                      secondaryLabel="Install Local .er"
                      onSecondary={() => void handleInstallLocal()}
                    />
                  ) : filteredInstalled.length === 0 ? (
                    <EmptyStateCard
                      icon="search_off"
                      title="No installed plugins match your filter"
                      description="Clear the search field to inspect all installed plugins."
                      actionLabel="Clear Filter"
                      actionIcon="close"
                      onAction={() => setSearchQuery("")}
                    />
                  ) : (
                    <div className="plugins-installed-list">
                      {filteredInstalled.map((plugin) => {
                        const isBusy = busyPluginId === plugin.id;
                        const isPinned = pinnedPluginIds.includes(plugin.id);
                        const hasCtxActions =
                          plugin.contextMenuActions.length > 0 || plugin.toolbarActions.length > 0;
                        return (
                          <article key={plugin.id} className="installed-plugin-card">
                            <div className="installed-plugin-card__main">
                              <div className="installed-plugin-card__header">
                                <div className="installed-plugin-card__identity">
                                  <div className="installed-plugin-card__title-row">
                                    <h2 className="installed-plugin-card__name">{plugin.name}</h2>
                                    <span className="installed-plugin-card__version">
                                      v{plugin.version}
                                    </span>
                                    {plugin.quarantined ? (
                                      <span className="plugin-status-pill is-danger">
                                        <Icon name="gpp_bad" size={13} />
                                        <span>Quarantined</span>
                                      </span>
                                    ) : plugin.enabled ? (
                                      <span className="plugin-status-pill is-success">
                                        <Icon name="check_circle" size={13} />
                                        <span>Active</span>
                                      </span>
                                    ) : (
                                      <span className="plugin-status-pill is-muted">
                                        <Icon name="pause_circle" size={13} />
                                        <span>Disabled</span>
                                      </span>
                                    )}
                                  </div>
                                  <div className="installed-plugin-card__submeta">
                                    <span>{plugin.author || "Unknown author"}</span>
                                    <span aria-hidden="true">·</span>
                                    <code className="installed-plugin-card__path">
                                      {plugin.filePath}
                                    </code>
                                  </div>
                                </div>

                                <SwitchControl
                                  label={plugin.enabled ? "Enabled" : "Disabled"}
                                  checked={plugin.enabled}
                                  disabled={isBusy}
                                  onChange={(checked) =>
                                    void handleToggleEnabled(plugin.id, checked)
                                  }
                                />
                              </div>

                              <p className="installed-plugin-card__desc">{plugin.description}</p>

                              {(plugin.quarantined || plugin.lastError) && (
                                <div className="installed-plugin-card__alert" role="alert">
                                  <Icon name="warning" size={16} />
                                  <span>
                                    {plugin.quarantined
                                      ? plugin.quarantineReason ||
                                        "Quarantined for violating sandbox security policy."
                                      : plugin.lastError}
                                  </span>
                                </div>
                              )}

                              <div className="installed-plugin-card__telemetry">
                                <span className="plugin-telemetry-chip">
                                  <Icon name="memory" size={14} />
                                  <span>Peak: {formatMemoryBytes(plugin.peakMemoryBytes)}</span>
                                </span>
                                <span className="plugin-telemetry-chip">
                                  <Icon name="speed" size={14} />
                                  <span>Last exec: {plugin.lastExecMs} ms</span>
                                </span>
                                <span className="plugin-telemetry-chip">
                                  <Icon name="public" size={14} />
                                  <span>
                                    {plugin.allowedDomains.length > 0
                                      ? `Hosts: ${plugin.allowedDomains.join(", ")}`
                                      : "Offline only"}
                                  </span>
                                </span>
                                {hasCtxActions && (
                                  <span className="plugin-scope-chip is-ui">
                                    <Icon name="menu_open" size={13} />
                                    <span>Right-click: Plugins menu</span>
                                  </span>
                                )}
                                {plugin.permissions.allowEditorOverlays && (
                                  <span className="plugin-scope-chip is-ui">
                                    <Icon name="layers" size={13} />
                                    <span>Rich Text Overlays</span>
                                  </span>
                                )}
                                {plugin.permissions.allowLinterDiagnostics && (
                                  <span className="plugin-scope-chip is-ui">
                                    <Icon name="rule" size={13} />
                                    <span>Linter Diagnostics</span>
                                  </span>
                                )}
                                {plugin.permissions.allowBrowser && (
                                  <span className="plugin-scope-chip is-network">
                                    <Icon name="open_in_browser" size={13} />
                                    <span>In-App Browser (HTTPS, No-Redirect)</span>
                                  </span>
                                )}
                                {plugin.permissions.allowExternalFiles && (
                                  <span className="plugin-scope-chip is-sandbox">
                                    <Icon name="folder_managed" size={13} />
                                    <span>Sandboxed Files (Pseudo-FS)</span>
                                  </span>
                                )}
                                {plugin.scopes.map((scope) => (
                                  <span
                                    key={`${plugin.id}-inst-${scope.label}`}
                                    className={`plugin-scope-chip is-${scope.kind}`}
                                  >
                                    <Icon name={getScopeIcon(scope.kind)} size={13} />
                                    <span>{scope.label}</span>
                                  </span>
                                ))}
                              </div>
                            </div>

                            <div className="installed-plugin-card__actions">
                              {onTogglePinPlugin && (
                                <Button
                                  variant={isPinned ? "tonal" : "outlined"}
                                  size="sm"
                                  icon="push_pin"
                                  aria-pressed={isPinned}
                                  disabled={isBusy || !plugin.enabled || plugin.quarantined}
                                  onClick={() => onTogglePinPlugin(plugin.id)}
                                >
                                  {isPinned ? "Pinned to Toolbar" : "Pin to Toolbar"}
                                </Button>
                              )}

                              {plugin.toolbarActions.map((act) => (
                                <Button
                                  key={`${plugin.id}-${act.funcName}`}
                                  variant="tonal"
                                  size="sm"
                                  icon="play_arrow"
                                  disabled={isBusy || !plugin.enabled || plugin.quarantined}
                                  onClick={() => void handleRunAction(plugin, act.funcName)}
                                >
                                  {act.label || "Run"}
                                </Button>
                              ))}

                              <Button
                                variant="outlined"
                                size="sm"
                                icon="tune"
                                disabled={isBusy || !plugin.enabled || plugin.quarantined}
                                onClick={() => void handleConfigureOrOpenUi(plugin)}
                              >
                                {plugin.toolbarActions.length > 0 ? "Open UI" : "Configure"}
                              </Button>

                              <Button
                                variant="outlined"
                                size="sm"
                                icon="tune"
                                disabled={isBusy}
                                onClick={() => {
                                  setSelectedPermissionPluginId(plugin.id);
                                  setActiveTab("permissions");
                                }}
                              >
                                Permissions
                              </Button>

                              <Button
                                variant="outlined"
                                size="sm"
                                icon="delete"
                                className="plugins-danger-btn"
                                disabled={isBusy}
                                onClick={() => void handleUninstall(plugin.id, plugin.name)}
                              >
                                Uninstall
                              </Button>
                            </div>
                          </article>
                        );
                      })}
                    </div>
                  )}
                </div>
              )}

              {activeTab === "permissions" && (
                <div
                  id="plugins-panel-permissions"
                  role="tabpanel"
                  aria-labelledby="plugins-tab-permissions"
                  className="plugins-panel"
                >
                  {plugins.length === 0 ? (
                    <EmptyStateCard
                      icon="tune"
                      title="No plugins installed"
                      description="Install a local .er script or bundled sample to configure permissions and approved hosts."
                      actionLabel="Browse Samples"
                      actionIcon="science"
                      onAction={() => setActiveTab("samples")}
                      secondaryLabel="Install Local .er"
                      onSecondary={() => void handleInstallLocal()}
                    />
                  ) : filteredInstalled.length === 0 ? (
                    <EmptyStateCard
                      icon="search_off"
                      title="No matching plugins"
                      description="No installed plugins match your current filter."
                      actionLabel="Clear Filter"
                      actionIcon="close"
                      onAction={() => setSearchQuery("")}
                    />
                  ) : (
                    <div className="permissions-master-detail">
                      <aside className="permissions-list-pane" aria-label="Installed plugins">
                        <div className="permissions-pane-header">
                          <Icon name="extension" size={16} />
                          <h2 className="permissions-pane-header__title">
                            Plugins ({filteredInstalled.length})
                          </h2>
                        </div>
                        <div className="permissions-plugin-list" role="listbox" aria-label="Select a plugin to configure permissions">
                          {filteredInstalled.map((plugin, idx) => {
                            const selected = plugin.id === effectivePermissionPluginId;
                            const capCount = countActiveCapabilities(plugin);
                            return (
                              <button
                                key={`perm-nav-${plugin.id}`}
                                type="button"
                                role="option"
                                aria-selected={selected}
                                aria-current={selected ? "true" : undefined}
                                className={`permissions-list-item${selected ? " is-active" : ""}`}
                                onClick={() => setSelectedPermissionPluginId(plugin.id)}
                                onKeyDown={(e) => handlePermissionListKeyDown(e, idx)}
                              >
                                <div className="permissions-list-item__top">
                                  <span className="permissions-list-item__name">{plugin.name}</span>
                                  <span className="permissions-list-item__version">v{plugin.version}</span>
                                </div>
                                <div className="permissions-list-item__meta">
                                  <span
                                    className={`plugin-status-pill ${
                                      plugin.quarantined
                                        ? "is-danger"
                                        : plugin.enabled
                                          ? "is-success"
                                          : "is-muted"
                                    }`}
                                  >
                                    {plugin.quarantined
                                      ? "Quarantined"
                                      : plugin.enabled
                                        ? "Enabled"
                                        : "Disabled"}
                                  </span>
                                  <span className="permissions-list-item__caps">
                                    {capCount === 0
                                      ? "Sandbox only"
                                      : `${capCount} ${capCount === 1 ? "capability" : "capabilities"} active`}
                                  </span>
                                </div>
                              </button>
                            );
                          })}
                        </div>
                      </aside>

                      <section className="permissions-detail-pane" aria-label="Selected plugin permissions">
                        {selectedPermissionPlugin ? (
                          <>
                            <div className="permissions-detail-header">
                              <div className="permissions-detail-header__identity">
                                <div className="permissions-detail-header__title-row">
                                  <h2 className="permissions-detail-header__name">
                                    {selectedPermissionPlugin.name}
                                  </h2>
                                  <span className="installed-plugin-card__version">
                                    v{selectedPermissionPlugin.version}
                                  </span>
                                </div>
                                <div className="installed-plugin-card__submeta">
                                  <span>By {selectedPermissionPlugin.author || "Unknown"}</span>
                                  <span aria-hidden="true">·</span>
                                  <span>
                                    Peak {formatMemoryBytes(selectedPermissionPlugin.peakMemoryBytes)} / 64 MB
                                  </span>
                                </div>
                              </div>
                              <div className="permissions-detail-header__actions">
                                <SwitchControl
                                  label={selectedPermissionPlugin.enabled ? "Enabled" : "Disabled"}
                                  checked={selectedPermissionPlugin.enabled}
                                  disabled={
                                    busyPluginId === selectedPermissionPlugin.id ||
                                    selectedPermissionPlugin.quarantined
                                  }
                                  onChange={(checked) =>
                                    void handleToggleEnabled(selectedPermissionPlugin.id, checked)
                                  }
                                />
                                <Button
                                  variant="outlined"
                                  size="sm"
                                  icon="verified_user"
                                  disabled={busyPluginId === selectedPermissionPlugin.id}
                                  onClick={() =>
                                    void openSecurityReview({
                                      mode: "edit",
                                      pluginId: selectedPermissionPlugin.id,
                                    })
                                  }
                                >
                                  Full Security Review
                                </Button>
                              </div>
                            </div>

                            {selectedPermissionPlugin.quarantined && (
                              <div className="installed-plugin-card__alert" role="alert">
                                <Icon name="gpp_maybe" size={16} />
                                <span>
                                  {selectedPermissionPlugin.quarantineReason ||
                                    selectedPermissionPlugin.lastError ||
                                    "Quarantined due to a sandbox policy violation."}
                                </span>
                              </div>
                            )}

                            <div className="permissions-detail-section">
                              <h3 className="permissions-detail-section__title">Declared Scopes</h3>
                              <div className="plugin-card__scopes">
                                {selectedPermissionPlugin.scopes.map((scope) => (
                                  <span
                                    key={`perm-scope-${selectedPermissionPlugin.id}-${scope.label}`}
                                    className={`plugin-scope-chip is-${scope.kind}`}
                                  >
                                    <Icon name={getScopeIcon(scope.kind)} size={13} />
                                    <span>{scope.label}</span>
                                  </span>
                                ))}
                              </div>
                            </div>

                            <div className="permissions-detail-section">
                              <h3 className="permissions-detail-section__title">
                                Runtime Capabilities
                              </h3>
                              <div className="security-perm-toggles">
                                <SwitchControl
                                  label="Rich Text Overlays"
                                  description="Allow this plugin to render non-destructive inline annotations over the Rich Text editor."
                                  checked={selectedPermissionPlugin.permissions.allowEditorOverlays}
                                  disabled={busyPluginId === selectedPermissionPlugin.id}
                                  onChange={(checked) =>
                                    void handleQuickPermissionToggle(
                                      selectedPermissionPlugin,
                                      "allowEditorOverlays",
                                      checked,
                                    )
                                  }
                                />
                                <SwitchControl
                                  label="Linter Diagnostics"
                                  description="Allow this plugin to contribute warnings and notes in the Diagnostics Plugins tab."
                                  checked={selectedPermissionPlugin.permissions.allowLinterDiagnostics}
                                  disabled={busyPluginId === selectedPermissionPlugin.id}
                                  onChange={(checked) =>
                                    void handleQuickPermissionToggle(
                                      selectedPermissionPlugin,
                                      "allowLinterDiagnostics",
                                      checked,
                                    )
                                  }
                                />
                                <SwitchControl
                                  label="In-App Browser (HTTPS, No-Redirect)"
                                  description={
                                    selectedPermissionPlugin.permissions.allowNetwork
                                      ? "Scoped strictly to approved HTTPS domains with redirects blocked."
                                      : "Requires network access and approved hosts."
                                  }
                                  checked={selectedPermissionPlugin.permissions.allowBrowser}
                                  disabled={
                                    busyPluginId === selectedPermissionPlugin.id ||
                                    (!selectedPermissionPlugin.permissions.allowNetwork &&
                                      !selectedPermissionPlugin.permissions.allowBrowser)
                                  }
                                  onChange={(checked) =>
                                    void handleQuickPermissionToggle(
                                      selectedPermissionPlugin,
                                      "allowBrowser",
                                      checked,
                                    )
                                  }
                                />
                                <label
                                  className="permissions-external-files-check"
                                  htmlFor={`ext-files-${selectedPermissionPlugin.id}`}
                                >
                                  <input
                                    id={`ext-files-${selectedPermissionPlugin.id}`}
                                    type="checkbox"
                                    checked={Boolean(
                                      selectedPermissionPlugin.permissions.allowExternalFiles,
                                    )}
                                    disabled={busyPluginId === selectedPermissionPlugin.id}
                                    onChange={(e) =>
                                      void handleQuickPermissionToggle(
                                        selectedPermissionPlugin,
                                        "allowExternalFiles",
                                        e.target.checked,
                                      )
                                    }
                                  />
                                  <span className="permissions-external-files-check__copy">
                                    <strong className="permissions-external-files-check__title">
                                      Allow grabbing files outside Ensemble&apos;s boundary
                                      (Sandboxed Pseudo-FS)
                                    </strong>
                                    <span className="permissions-external-files-check__desc">
                                      Disabled by default. Lets you pick files from your computer
                                      to copy into isolated virtual paths (
                                      <code>/picked/</code>, <code>/storage/</code>, or{" "}
                                      <code>/project/</code>). Plugins never see your real folder
                                      paths.
                                    </span>
                                  </span>
                                </label>
                              </div>
                            </div>

                            <div className="permissions-detail-section">
                              <div className="permissions-detail-section__head">
                                <h3 className="permissions-detail-section__title">
                                  Approved hosts
                                </h3>
                                <span className="plugin-status-pill is-muted">
                                  {selectedPermissionPlugin.permissions.allowNetwork
                                    ? "Network on"
                                    : "Network off"}
                                </span>
                              </div>
                              <LocalServiceWarning hosts={[...selectedPermissionPlugin.detectedDomains, ...selectedPermissionPlugin.allowedDomains]} />
                              {selectedPermissionPlugin.allowedDomains.length === 0 ? (
                                <div className="security-well">
                                  <Icon name="wifi_off" size={16} />
                                  <span>
                                    You haven’t approved any hosts for this plugin.
                                  </span>
                                </div>
                              ) : (
                                <ul className="security-domain-list">
                                  {selectedPermissionPlugin.allowedDomains.map((domain) => (
                                    <li
                                      key={`sel-dom-${selectedPermissionPlugin.id}-${domain}`}
                                      className="security-domain-item"
                                    >
                                      <code className="security-domain-item__host">{domain}</code>
                                      <span className="security-domain-item__plugins">
                                        {selectedPermissionPlugin.permissions.allowNetwork
                                          ? "Allowed when plugin runs"
                                          : "Enable network access in Full Security Review to use this host"}
                                      </span>
                                    </li>
                                  ))}
                                </ul>
                              )}
                            </div>

                            <div className="security-well" role="note">
                              <Icon name="content_paste_off" size={16} />
                              <span>
                                System clipboard reads always return <code>null</code> unless you
                                paste text directly.
                              </span>
                            </div>
                          </>
                        ) : (
                          <EmptyStateCard
                            compact
                            icon="tune"
                            title="Select a plugin"
                            description="Choose an installed plugin from the list to inspect and edit its permissions."
                          />
                        )}
                      </section>
                    </div>
                  )}
                </div>
              )}

              {activeTab === "security" && (
                <div
                  id="plugins-panel-security"
                  role="tabpanel"
                  aria-labelledby="plugins-tab-security"
                  className="plugins-panel"
                >
                  <div className="plugins-security-banner" role="note" aria-label="Sandbox security guarantees">
                    <div className="plugins-security-banner__icon">
                      <Icon name="shield" size={20} />
                    </div>
                    <div className="plugins-security-banner__body">
                      <div className="plugins-security-banner__title">
                        Sandboxed execution and network restrictions
                      </div>
                      <p className="plugins-security-banner__text">
                        Ensemble isolates each <code>.er</code> plugin’s storage and blocks requests
                        to unapproved hosts. Plugins can use HTTP on localhost or 127.0.0.1 only
                        with your permission. Check the program on the port before granting access.
                        It could forward your writing to another server.
                      </p>
                    </div>
                  </div>

                  <div className="plugins-security-grid">
                  <section className="security-card">
                    <div className="security-card__header">
                      <Icon name="tune" size={18} />
                      <h2 className="security-card__title">Per-Plugin Permissions Summary</h2>
                    </div>
                    <p className="security-card__desc">
                      Manage permissions and approved hosts for each plugin on the
                      dedicated Permissions page.
                    </p>
                    <div className="security-summary-stats">
                      <div className="security-summary-stat">
                        <span className="security-summary-stat__value">{plugins.length}</span>
                        <span className="security-summary-stat__label">Installed</span>
                      </div>
                      <div className="security-summary-stat">
                        <span className="security-summary-stat__value">
                          {permissionCounts.overlays}
                        </span>
                        <span className="security-summary-stat__label">Overlays</span>
                      </div>
                      <div className="security-summary-stat">
                        <span className="security-summary-stat__value">
                          {permissionCounts.diagnostics}
                        </span>
                        <span className="security-summary-stat__label">Diagnostics</span>
                      </div>
                      <div className="security-summary-stat">
                        <span className="security-summary-stat__value">
                          {permissionCounts.browser}
                        </span>
                        <span className="security-summary-stat__label">Browser</span>
                      </div>
                      <div className="security-summary-stat">
                        <span className="security-summary-stat__value">
                          {permissionCounts.network}
                        </span>
                        <span className="security-summary-stat__label">Network</span>
                      </div>
                      <div className="security-summary-stat">
                        <span className="security-summary-stat__value">
                          {permissionCounts.externalFiles}
                        </span>
                        <span className="security-summary-stat__label">Pseudo-FS</span>
                      </div>
                    </div>
                    <div>
                      <Button
                        variant="outlined"
                        icon="tune"
                        onClick={() => setActiveTab("permissions")}
                      >
                        Manage Plugin Permissions
                      </Button>
                    </div>
                  </section>

                  <section className="security-card">
                    <div className="security-card__header">
                      <Icon name="public" size={18} />
                      <h2 className="security-card__title">Approved hosts</h2>
                    </div>
                    <p className="security-card__desc">
                      Network access starts off. Remote requests require HTTPS by default.
                    </p>
                    <LocalServiceWarning hosts={approvedHosts.map((entry) => entry.domain)} />
                    {approvedHosts.length === 0 ? (
                      <div className="security-well">
                        <Icon name="wifi_off" size={16} />
                        <span>
                          You haven’t approved any hosts for installed plugins.
                        </span>
                      </div>
                    ) : (
                      <ul className="security-domain-list">
                        {approvedHosts.map((entry) => (
                          <li key={entry.domain} className="security-domain-item">
                            <code className="security-domain-item__host">{entry.domain}</code>
                            <span className="security-domain-item__plugins">
                              Used by: {entry.pluginNames.join(", ")}
                            </span>
                          </li>
                        ))}
                      </ul>
                    )}
                  </section>

                  <section className="security-card">
                    <div className="security-card__header">
                      <Icon name="gpp_maybe" size={18} />
                      <h2 className="security-card__title">Quarantined Plugins</h2>
                    </div>
                    {quarantinedPlugins.length === 0 ? (
                      <div className="security-well is-success">
                        <Icon name="check_circle" size={16} />
                        <span>0 plugins quarantined. No sandbox policy violations detected.</span>
                      </div>
                    ) : (
                      <ul className="security-quarantine-list">
                        {quarantinedPlugins.map((plugin) => (
                          <li key={`q-${plugin.id}`} className="security-quarantine-item">
                            <div className="security-quarantine-item__head">
                              <strong>{plugin.name}</strong>
                              <span>v{plugin.version}</span>
                            </div>
                            <p className="security-quarantine-item__reason">
                              {plugin.quarantineReason || plugin.lastError || "Sandbox violation"}
                            </p>
                          </li>
                        ))}
                      </ul>
                    )}
                  </section>

                  <section className="security-card">
                    <div className="security-card__header">
                      <Icon name="link" size={18} />
                      <h2 className="security-card__title">Marketplace Repository URL</h2>
                    </div>
                    <p className="security-card__desc">
                      Configure the HTTPS index endpoint used for marketplace metadata. Non-HTTPS URLs
                      are rejected to preserve sandbox integrity.
                    </p>

                    <form className="security-repo-form" onSubmit={(e) => void handleSaveRepoUrl(e)}>
                      <label htmlFor={repoInputId} className="security-repo-form__label">
                        Repository Endpoint (HTTPS required)
                      </label>
                      <div className="security-repo-form__row">
                        <input
                          ref={repoInputRef}
                          id={repoInputId}
                          type="url"
                          className={`security-repo-form__input${repoError ? " has-error" : ""}`}
                          value={repoInput}
                          onChange={(e) => {
                            setRepoInput(e.target.value);
                            setRepoError(null);
                            setRepoSavedMsg(null);
                          }}
                          placeholder="https://mizproject.bluepearl394.workers.dev/repository/tree.json"
                          aria-invalid={Boolean(repoError)}
                        />
                        <Button
                          type="submit"
                          variant="primary"
                          size="md"
                          icon="save"
                          disabled={savingRepo}
                        >
                          {savingRepo ? "Saving..." : "Save URL"}
                        </Button>
                        <Button
                          type="button"
                          variant="outlined"
                          size="md"
                          disabled={savingRepo || repoUrl === DEFAULT_REPO_URL}
                          onClick={() => void handleResetRepoUrl()}
                        >
                          Reset Default
                        </Button>
                      </div>

                      {repoError && (
                        <div className="security-repo-form__feedback is-error" role="alert">
                          <Icon name="error" size={15} />
                          <span>{repoError}</span>
                        </div>
                      )}

                      {repoSavedMsg && !repoError && (
                        <div className="security-repo-form__feedback is-success" role="status">
                          <Icon name="check_circle" size={15} />
                          <span>{repoSavedMsg}</span>
                        </div>
                      )}
                    </form>
                  </section>
                  </div>
                </div>
              )}
            </>
          )}
        </div>
      </div>

      <PluginSecurityReviewModal
        open={reviewRequest !== null}
        mode={reviewRequest?.mode ?? "install"}
        review={reviewData}
        loading={reviewLoading}
        error={reviewError}
        submitting={reviewSubmitting}
        onRetry={() => {
          if (reviewRequest) {
            void openSecurityReview(reviewRequest);
          }
        }}
        onClose={closeSecurityReview}
        onConfirm={(perms) => void handleConfirmSecurityReview(perms)}
      />

      {!onOpenPluginWindow && (
        <PluginWindowModal
          windowData={localWindow}
          open={Boolean(localWindow && localWindow.visible)}
          onClose={() => setLocalWindow(null)}
          onWindowUpdate={(nextWin) => setLocalWindow(nextWin)}
          onExecutionResult={handleExecutionResult}
          onNotify={notify}
        />
      )}
    </section>
  );
}
