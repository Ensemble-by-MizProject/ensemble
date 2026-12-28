import {
  useCallback,
  useEffect,
  useId,
  useMemo,
  useState,
  type KeyboardEvent,
} from "react";
import { useI18n } from "../i18n";
import { api, copyToClipboard, openSkillMarkdownDialog } from "../lib/tauri";
import type {
  AppSettingsDto,
  InstalledSkillInfoDto,
  LocalSkillPackageInspectionDto,
  MarketplaceRuntimeInfoDto,
  RemoteSkillInspectionDto,
  SkillSecurityReportDto,
} from "../types/ipc";
import { RemoteSkillReviewModal } from "../components/skills/RemoteSkillReviewModal";
import { SkillPackageReviewModal } from "../components/skills/SkillPackageReviewModal";
import { SkillSecurityReviewModal } from "../components/skills/SkillSecurityReviewModal";
import { Button } from "../components/ui/Button";
import { ContextualPillPopover } from "../components/ui/ContextualPillPopover";
import { Icon } from "../components/ui/Icon";
import { M3LoadingIndicator } from "../components/ui/M3LoadingIndicator";
import { ModalDialog } from "../components/ui/ModalDialog";
import { SelectField } from "../components/ui/SelectField";
import { SplitPillButton } from "../components/ui/SplitPillButton";
import { SwitchControl } from "../components/ui/SwitchControl";
import { EmptyStateCard, ErrorStateCard, LoadingStateCard } from "../components/ui/StateCards";
import "../styles/plugins.css";

export type SkillsScreenTab = "bundled" | "local" | "security";

export interface SkillsScreenProps {
  onBack?: () => void;
  showHeaderBack?: boolean;
  initialSearch?: string;
  initialTab?: SkillsScreenTab;
  settings: AppSettingsDto;
  onOpenMarketplace?: () => void;
  onNotify?: (message: string, tone?: "info" | "success" | "warning" | "danger") => void;
}

function formatByteSize(bytes: number): string {
  if (!bytes || bytes < 1024) return `${bytes || 0} B`;
  return `${(bytes / 1024).toFixed(1)} KB`;
}

export function SkillsScreen({
  onBack,
  showHeaderBack = true,
  initialSearch = "",
  initialTab = "bundled",
  settings,
  onOpenMarketplace,
  onNotify,
}: SkillsScreenProps) {
  const { t } = useI18n();
  const searchInputId = useId();
  const categorySelectId = useId();
  const remoteInputId = useId();
  const tablistId = useId();

  const [activeTab, setActiveTab] = useState<SkillsScreenTab>(initialTab);
  const [searchQuery, setSearchQuery] = useState(initialSearch);
  const [selectedCategory, setSelectedCategory] = useState("all");
  const [skills, setSkills] = useState<InstalledSkillInfoDto[]>([]);
  const [loading, setLoading] = useState(true);
  const [syncingAgents, setSyncingAgents] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [actionBanner, setActionBanner] = useState<{
    tone: "info" | "success" | "warning" | "danger";
    text: string;
  } | null>(null);

  const [busySlug, setBusySlug] = useState<string | null>(null);
  const [previewSkill, setPreviewSkill] = useState<InstalledSkillInfoDto | null>(null);

  const [reviewPath, setReviewPath] = useState<string | null>(null);
  const [reviewReport, setReviewReport] = useState<SkillSecurityReportDto | null>(null);
  const [reviewLoading, setReviewLoading] = useState(false);
  const [reviewError, setReviewError] = useState<string | null>(null);
  const [reviewSubmitting, setReviewSubmitting] = useState(false);

  const [packageOpen, setPackageOpen] = useState(false);
  const [packageInspection, setPackageInspection] = useState<LocalSkillPackageInspectionDto | null>(null);
  const [packageLoading, setPackageLoading] = useState(false);
  const [packageError, setPackageError] = useState<string | null>(null);
  const [packageInstalling, setPackageInstalling] = useState(false);

  const [runtimeInfo, setRuntimeInfo] = useState<MarketplaceRuntimeInfoDto | null>(null);
  const [remoteSourceInput, setRemoteSourceInput] = useState("");
  const [remoteBusy, setRemoteBusy] = useState(false);
  const [remoteInspection, setRemoteInspection] = useState<RemoteSkillInspectionDto | null>(null);
  const [remoteInstalling, setRemoteInstalling] = useState(false);

  useEffect(() => {
    setActiveTab(initialTab);
  }, [initialTab]);

  useEffect(() => {
    if (!settings.flagCommunityGithubSkills) return;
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
  }, [settings.flagCommunityGithubSkills]);

  const notify = useCallback(
    (message: string, tone: "info" | "success" | "warning" | "danger" = "info") => {
      setActionBanner({ tone, text: message });
      onNotify?.(message, tone);
    },
    [onNotify],
  );

  const loadSkills = useCallback(async () => {
    setLoading(true);
    setLoadError(null);
    try {
      const list = await api.listInstalledSkills();
      setSkills(list);
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setLoadError(message || t("skills.loadErrorFallback"));
    } finally {
      setLoading(false);
    }
  }, [t]);

  useEffect(() => {
    void loadSkills();
  }, [loadSkills]);

  const bundledSkills = useMemo(
    () => skills.filter((s) => s.source === "bundled"),
    [skills],
  );

  const localSkills = useMemo(
    () => skills.filter((s) => s.source === "community" || s.source === "local"),
    [skills],
  );

  const enabledSkillsCount = useMemo(
    () => skills.filter((s) => s.enabled).length,
    [skills],
  );

  const blockedSkillsCount = useMemo(
    () => skills.filter((s) => !s.securityPassed).length,
    [skills],
  );

  const categoryOptions = useMemo(() => {
    const set = new Set<string>();
    for (const s of skills) {
      if (s.category) set.add(s.category);
    }
    return Array.from(set).sort();
  }, [skills]);

  const normalizedQuery = searchQuery.trim().toLowerCase();

  const filterList = useCallback(
    (items: InstalledSkillInfoDto[]) =>
      items.filter((item) => {
        if (selectedCategory !== "all" && (item.category ?? "") !== selectedCategory) {
          return false;
        }
        if (!normalizedQuery) return true;
        const haystack = `${item.title} ${item.slug} ${item.author} ${item.uri} ${item.description} ${item.category ?? ""} ${item.subcategory ?? ""} ${item.fandom ?? ""} ${(item.tags ?? []).join(" ")}`.toLowerCase();
        return haystack.includes(normalizedQuery);
      }),
    [normalizedQuery, selectedCategory],
  );

  const filteredBundled = useMemo(() => filterList(bundledSkills), [bundledSkills, filterList]);
  const filteredLocal = useMemo(() => filterList(localSkills), [localSkills, filterList]);

  const openSkillInspection = useCallback(async (path: string) => {
    setReviewPath(path);
    setReviewReport(null);
    setReviewError(null);
    setReviewLoading(true);
    try {
      const report = await api.inspectSkillImport(path);
      setReviewReport(report);
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setReviewError(message || t("skills.err.inspect"));
    } finally {
      setReviewLoading(false);
    }
  }, [t]);

  const openPackageInspection = useCallback(
    async (path: string) => {
      setPackageOpen(true);
      setPackageInspection(null);
      setPackageError(null);
      setPackageLoading(true);
      try {
        const inspected = await api.inspectSkillPackage(path);
        setPackageInspection(inspected);
      } catch (err) {
        const message = err instanceof Error ? err.message : String(err);
        setPackageError(message || t("skills.err.inspect"));
      } finally {
        setPackageLoading(false);
      }
    },
    [t],
  );

  const handleChooseLocalSkill = async () => {
    try {
      const filePath = await openSkillMarkdownDialog();
      if (!filePath) return;
      await openPackageInspection(filePath);
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      notify(t("skills.err.openFile", { message }), "danger");
    }
  };

  const handleConfirmPackageInstall = async (
    inspectionId: string,
    selectedSlugs: string[],
    allowOverwrite: boolean,
  ) => {
    setPackageInstalling(true);
    try {
      const res = await api.installStagedSkillPackage(
        inspectionId,
        selectedSlugs,
        allowOverwrite,
      );
      setSkills(res.skills);
      if (res.installedSlugs.length > 0) {
        setPackageOpen(false);
        setPackageInspection(null);
        setPackageError(null);
        setActiveTab("local");
        notify(
          t("skills.toast.installedRemote", { slugs: res.installedSlugs.join(", ") }),
          "success",
        );
      } else if (res.skippedMessages.length > 0) {
        notify(res.skippedMessages[0], "warning");
      }
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      notify(message, "danger");
    } finally {
      setPackageInstalling(false);
    }
  };

  const handleConfirmSkillImport = async (slugOverride?: string, authorOverride?: string) => {
    if (!reviewPath) return;
    setReviewSubmitting(true);
    try {
      const result = await api.importLocalSkill(reviewPath, slugOverride, authorOverride);
      if (!result.imported) {
        setReviewReport(result.report);
        notify(result.report.summary || t("skills.err.importBlocked"), "danger");
        return;
      }
      setReviewPath(null);
      setReviewReport(null);
      setReviewError(null);
      await loadSkills();
      setActiveTab("local");
      notify(
        t("skills.toast.imported", { slug: result.slug, uri: result.uri }),
        "success",
      );
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setReviewError(message);
      notify(message, "danger");
    } finally {
      setReviewSubmitting(false);
    }
  };

  const handleSyncToAgents = async () => {
    setSyncingAgents(true);
    try {
      const res = await api.installMcpAgentConfigs();
      if (res.errors.length > 0) {
        notify(t("skills.toast.syncWarn", { message: res.errors[0] }), "warning");
      } else {
        notify(
          t("skills.toast.syncSuccess", {
            configs: res.updatedConfigs.length,
            manuals: res.installedManuals.length,
          }),
          "success",
        );
      }
      await loadSkills();
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      notify(t("skills.err.syncFailed", { message }), "danger");
    } finally {
      setSyncingAgents(false);
    }
  };

  const handleToggleSkillEnabled = async (skill: InstalledSkillInfoDto, enabled: boolean) => {
    setBusySlug(skill.uri);
    try {
      const updated = await api.toggleSkillEnabled(skill.uri, enabled);
      setSkills(updated);
      if (previewSkill?.uri === skill.uri) {
        const refreshed = updated.find((s) => s.uri === skill.uri) ?? null;
        setPreviewSkill(refreshed);
      }
      notify(
        enabled
          ? t("skills.toast.toggledOn", { title: skill.title })
          : t("skills.toast.toggledOff", { title: skill.title }),
        "info",
      );
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      notify(t("skills.err.toggleFailed", { message }), "danger");
    } finally {
      setBusySlug(null);
    }
  };

  const handleUninstallLocal = async (skill: InstalledSkillInfoDto) => {
    setBusySlug(skill.uri);
    try {
      const updated = await api.uninstallLocalSkill(skill.uri);
      setSkills(updated);
      if (previewSkill?.uri === skill.uri) {
        setPreviewSkill(null);
      }
      notify(t("skills.toast.removed", { title: skill.title }), "info");
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      notify(t("skills.err.removeFailed", { message }), "danger");
    } finally {
      setBusySlug(null);
    }
  };

  const handleInspectRemoteSource = async () => {
    const trimmed = remoteSourceInput.trim();
    if (!trimmed) {
      notify(t("skills.err.emptyRemote"), "warning");
      return;
    }
    setRemoteBusy(true);
    try {
      const inspection = await api.inspectCommunitySkillSource(trimmed);
      setRemoteInspection(inspection);
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      notify(message, "warning");
    } finally {
      setRemoteBusy(false);
    }
  };

  const handleCheckRemoteUpdates = async () => {
    setRemoteBusy(true);
    try {
      const res = await api.checkCommunitySkillUpdates();
      if (res.stagedInspection) {
        setRemoteInspection(res.stagedInspection);
        notify(t("skills.toast.updatesFound"), "info");
      } else if (res.errors.length > 0) {
        notify(t("skills.toast.updateErrors", { message: res.errors[0] }), "warning");
      } else {
        notify(t("skills.toast.upToDate"), "success");
      }
      await loadSkills();
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      notify(message, "warning");
    } finally {
      setRemoteBusy(false);
    }
  };

  const handleSyncRevocations = async () => {
    setRemoteBusy(true);
    try {
      const res = await api.syncSkillRevocations();
      if (res.error) {
        notify(t("skills.toast.advisoriesWarn", { message: res.error }), "warning");
      } else {
        notify(
          t("skills.toast.advisoriesSuccess", {
            count: res.advisoryCount,
            source: res.source,
          }),
          "success",
        );
      }
      await loadSkills();
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      notify(message, "danger");
    } finally {
      setRemoteBusy(false);
    }
  };

  const handleConfirmRemoteInstall = async (
    inspectionId: string,
    selectedSlugs: string[],
    allowOverwrite: boolean,
  ) => {
    setRemoteInstalling(true);
    try {
      const res = await api.installStagedCommunitySkills(
        inspectionId,
        selectedSlugs,
        allowOverwrite,
      );
      setSkills(res.skills);
      if (res.installedSlugs.length > 0) {
        setRemoteInspection(null);
        setRemoteSourceInput("");
        setActiveTab("local");
        notify(
          t("skills.toast.installedRemote", { slugs: res.installedSlugs.join(", ") }),
          "success",
        );
      } else if (res.skippedMessages.length > 0) {
        notify(res.skippedMessages[0], "warning");
      }
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      notify(message, "danger");
    } finally {
      setRemoteInstalling(false);
    }
  };

  const tabs: { id: SkillsScreenTab; label: string; icon: string }[] = [
    { id: "bundled", label: t("skills.tab.bundled", { count: bundledSkills.length }), icon: "menu_book" },
    { id: "local", label: t("skills.tab.local", { count: localSkills.length }), icon: "folder_special" },
    { id: "security", label: t("skills.tab.security"), icon: "verified_user" },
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

  const renderSkillCard = (skill: InstalledSkillInfoDto) => {
    const isBusy = busySlug === skill.uri;
    const isBundled = skill.source === "bundled";

    return (
      <article key={skill.uri} className="plugin-card">
        <div className="plugin-card__header">
          <div className="plugin-card__title-wrap">
            <h2 className="plugin-card__name">{skill.title}</h2>
            <div className="plugin-card__meta">
              <code className="plugin-card__version">{skill.author}/{skill.slug}</code>
              {skill.version && (
                <>
                  <span className="plugin-card__dot" aria-hidden="true">
                    ·
                  </span>
                  <code className="plugin-card__version">v{skill.version}</code>
                </>
              )}
              <span className="plugin-card__dot" aria-hidden="true">
                ·
              </span>
              <span className="plugin-card__author">
                {t("skills.card.linesMeta", {
                  size: formatByteSize(skill.byteSize),
                  lines: skill.lineCount,
                })}
              </span>
              <span
                className={`plugin-status-pill ${skill.revoked ? "is-danger" : skill.enabled ? "is-success" : "is-muted"}`}
              >
                <Icon
                  name={skill.revoked ? "gpp_bad" : skill.enabled ? "check_circle" : "pause_circle"}
                  size={12}
                />
                <span>
                  {skill.revoked
                    ? t("skills.card.revoked")
                    : skill.enabled
                      ? t("skills.card.enabled")
                      : t("skills.card.disabled")}
                </span>
              </span>
            </div>
          </div>
          <SwitchControl
            label={
              skill.revoked
                ? t("skills.card.revoked")
                : skill.enabled
                  ? t("skills.card.enabled")
                  : t("skills.card.disabled")
            }
            checked={skill.enabled}
            disabled={isBusy || Boolean(skill.revoked)}
            onChange={(checked) => void handleToggleSkillEnabled(skill, checked)}
          />
        </div>

        {skill.revoked && (
          <div className="plugins-inline-banner is-danger" role="alert">
            <Icon name="gpp_bad" size={16} />
            <span className="plugins-inline-banner__text">
              {t("skills.card.revokedBanner", {
                advisory: skill.revocationAdvisoryId ?? t("skills.card.advisoryFallback"),
                reason: skill.revocationReason ?? t("skills.card.revokedReasonFallback"),
              })}
            </span>
          </div>
        )}

        <p className="plugin-card__description">{skill.description}</p>

        <div className="plugin-card__scopes" aria-label={t("skills.card.scopesAria")}>
          <span className="plugin-scope-chip is-chapter">
            <Icon name="hub" size={13} />
            <span>{skill.uri}</span>
          </span>
          <span className="plugin-scope-chip is-ui">
            <Icon name="description" size={13} />
            <span>
              {isBundled
                ? t("skills.card.sourceBundled")
                : skill.source === "community"
                  ? t("skills.card.sourceCommunity")
                  : t("skills.card.sourceLocal")}
            </span>
          </span>
          {skill.category && (
            <span className="plugin-scope-chip is-ui">
              <Icon name="category" size={13} />
              <span>
                {skill.subcategory ? `${skill.category}/${skill.subcategory}` : skill.category}
              </span>
            </span>
          )}
          <span
            className={`plugin-scope-chip ${skill.securityPassed ? "is-sandbox" : "is-network"}`}
          >
            <Icon name={skill.securityPassed ? "verified_user" : "warning"} size={13} />
            <span>
              {skill.securityPassed
                ? t("skills.card.verifiedSafe")
                : t("skills.card.securityAlerts", { count: skill.securityFindingsCount })}
            </span>
          </span>
        </div>

        <div className="plugin-card__footer">
          <span className="plugin-card__filename" title={skill.installedPath ?? skill.uri}>
            {skill.installedPath ?? t("skills.card.builtInPath")}
          </span>
          <div className="plugin-card__footer-actions">
            <Button
              variant="outlined"
              size="sm"
              icon="content_copy"
              disabled={isBusy}
              onClick={() =>
                void copyToClipboard(skill.uri).then(() =>
                  notify(t("skills.card.copiedUri", { uri: skill.uri }), "success"),
                )
              }
            >
              {t("skills.card.copyUri")}
            </Button>
            <Button
              variant="outlined"
              size="sm"
              icon="visibility"
              disabled={isBusy}
              onClick={() => setPreviewSkill(skill)}
            >
              {t("skills.card.preview")}
            </Button>
            {!isBundled && (
              <Button
                variant="outlined"
                size="sm"
                icon="delete"
                className="plugins-danger-btn"
                disabled={isBusy}
                onClick={() => void handleUninstallLocal(skill)}
              >
                {t("skills.card.remove")}
              </Button>
            )}
          </div>
        </div>
      </article>
    );
  };

  return (
    <section className="plugins-screen" aria-label={t("skills.ariaLabel")}>
      <header className="plugins-header">
        <div className="plugins-header__top">
          <div className="plugins-header__title-row">
            {onBack && showHeaderBack && (
              <Button variant="text" size="sm" icon="arrow_back" onClick={onBack}>
                {t("skills.back")}
              </Button>
            )}
            <div className="plugins-header__heading-group">
              <h1 className="plugins-header__title">{t("skills.title")}</h1>
              <p className="plugins-header__subtitle">
                {t("skills.subtitle")}
              </p>
            </div>
          </div>

          <div className="plugins-header__actions">
            {syncingAgents && (
              <M3LoadingIndicator
                size="compact"
                contained={false}
                label={t("skills.syncingAgents")}
              />
            )}

            {onOpenMarketplace && (
              <Button
                variant="outlined"
                size="sm"
                icon="storefront"
                onClick={onOpenMarketplace}
              >
                {t("skills.marketplaceBtn")}
              </Button>
            )}

            <ContextualPillPopover
              icon={blockedSkillsCount > 0 ? "warning" : "verified_user"}
              label={
                blockedSkillsCount > 0
                  ? t("skills.guard.alertsLabel", { count: blockedSkillsCount })
                  : t("skills.guard.activeLabel")
              }
              statusTone={blockedSkillsCount > 0 ? "warning" : "success"}
              title={t("skills.guard.title")}
              statusText={
                blockedSkillsCount > 0
                  ? t("skills.guard.alertsText", { count: blockedSkillsCount })
                  : t("skills.guard.activeText")
              }
              statusSubtext={t("skills.guard.subtext")}
              actions={[
                {
                  id: "skills-sync",
                  label: t("skills.guard.actionSync"),
                  icon: "sync",
                  onSelect: () => void handleSyncToAgents(),
                },
                {
                  id: "skills-policy",
                  label: t("skills.guard.actionRules"),
                  icon: "shield",
                  onSelect: () => setActiveTab("security"),
                },
                ...(onOpenMarketplace
                  ? [
                      {
                        id: "skills-marketplace",
                        label: t("skills.guard.actionMarketplace"),
                        icon: "storefront",
                        onSelect: onOpenMarketplace,
                      },
                    ]
                  : []),
              ]}
            />

            <SplitPillButton
              label={t("skills.importLocalBtn")}
              icon="upload_file"
              variant="primary"
              size="md"
              onPrimaryClick={() => void handleChooseLocalSkill()}
              items={[
                {
                  id: "skill-import-md",
                  label: t("skills.menu.chooseFile"),
                  icon: "folder_open",
                  onSelect: () => void handleChooseLocalSkill(),
                },
                {
                  id: "skill-sync-agents",
                  label: t("skills.menu.syncAgents"),
                  icon: "sync",
                  onSelect: () => void handleSyncToAgents(),
                },
                {
                  id: "skill-refresh",
                  label: t("skills.menu.refresh"),
                  icon: "refresh",
                  onSelect: () => void loadSkills(),
                },
              ]}
              menuAriaLabel={t("skills.menu.aria")}
              chevronAriaLabel={t("skills.menu.chevronAria")}
            />
          </div>
        </div>

        <div className="plugins-header__controls">
          <div id={tablistId} className="plugins-tabs" role="tablist" aria-label={t("skills.tabsAria")}>
            {tabs.map((tab, idx) => {
              const selected = activeTab === tab.id;
              return (
                <button
                  key={tab.id}
                  id={`skills-tab-${tab.id}`}
                  type="button"
                  role="tab"
                  aria-selected={selected}
                  aria-controls={`skills-panel-${tab.id}`}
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
              {t("skills.filter.label")}
            </label>
            <Icon name="search" size={16} className="plugins-search__icon" />
            <input
              id={searchInputId}
              type="search"
              className="plugins-search__input"
              placeholder={t("skills.filter.placeholder")}
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
            />
            {searchQuery && (
              <Button
                variant="icon"
                size="sm"
                icon="close"
                aria-label={t("skills.filter.clearAria")}
                onClick={() => setSearchQuery("")}
              />
            )}
          </div>
          {categoryOptions.length > 0 && (
            <SelectField
              id={categorySelectId}
              label={t("skills.filter.categoryLabel")}
              value={selectedCategory}
              onChange={setSelectedCategory}
              options={[
                { value: "all", label: t("skills.filter.allCategories") },
                ...categoryOptions.map((c) => ({ value: c, label: c })),
              ]}
            />
          )}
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
                aria-label={t("skills.banner.dismissAria")}
                onClick={() => setActionBanner(null)}
              />
            </div>
          )}

          {loading ? (
            <LoadingStateCard
              title={t("skills.loadingTitle")}
              detail={t("skills.loadingDetail")}
            />
          ) : loadError ? (
            <ErrorStateCard
              title={t("skills.loadErrorTitle")}
              cause={loadError}
              retryLabel={t("skills.retry")}
              onRetry={() => void loadSkills()}
            />
          ) : (
            <>
              {activeTab === "bundled" && (
                <div
                  id="skills-panel-bundled"
                  role="tabpanel"
                  aria-labelledby="skills-tab-bundled"
                  className="plugins-panel"
                >
                  <div
                    className="plugins-security-banner"
                    role="note"
                    aria-label={t("skills.bundled.noticeAria")}
                  >
                    <div className="plugins-security-banner__icon">
                      <Icon name="menu_book" size={20} />
                    </div>
                    <div className="plugins-security-banner__body">
                      <div className="plugins-security-banner__title">
                        {t("skills.bundled.noticeTitle", { count: bundledSkills.length })}
                      </div>
                      <p className="plugins-security-banner__text">
                        {t("skills.bundled.noticePrefix")} <code>skills.sh</code>{" "}
                        {t("skills.bundled.noticeSuffix")}
                      </p>
                    </div>
                  </div>

                  {filteredBundled.length === 0 ? (
                    <EmptyStateCard
                      icon="search_off"
                      title={t("skills.bundled.emptyTitle")}
                      description={t("skills.bundled.emptyDesc")}
                      actionLabel={t("skills.bundled.clearFilter")}
                      actionIcon="close"
                      onAction={() => setSearchQuery("")}
                    />
                  ) : (
                    <div className="plugins-catalog-grid">
                      {filteredBundled.map(renderSkillCard)}
                    </div>
                  )}
                </div>
              )}

              {activeTab === "local" && (
                <div
                  id="skills-panel-local"
                  role="tabpanel"
                  aria-labelledby="skills-tab-local"
                  className="plugins-panel"
                >
                  {settings.flagCommunityGithubSkills && (
                    <section
                      className="remote-import-bar"
                      aria-label={t("skills.local.remoteAria")}
                    >
                      {runtimeInfo?.skipRemoteScouring && (
                        <div className="plugins-inline-banner is-warning" role="status">
                          <Icon name="developer_mode" size={16} />
                          <span className="plugins-inline-banner__text">
                            {t("skills.local.remotePausedPrefix")}
                            <code>ENSEMBLE_MARKETPLACE_*_URL</code>
                            {t("skills.local.remotePausedSuffix")}
                          </span>
                        </div>
                      )}
                      <div className="remote-import-bar__row">
                        <label htmlFor={remoteInputId} className="sr-only">
                          {t("skills.local.remoteLabel")}
                        </label>
                        <input
                          id={remoteInputId}
                          type="text"
                          className="remote-import-bar__input"
                          placeholder={t("skills.local.remotePlaceholder")}
                          value={remoteSourceInput}
                          disabled={remoteBusy || Boolean(runtimeInfo?.skipRemoteScouring)}
                          onChange={(e) => setRemoteSourceInput(e.target.value)}
                          onKeyDown={(e) => {
                            if (e.key === "Enter") {
                              void handleInspectRemoteSource();
                            }
                          }}
                        />
                        <Button
                          variant="primary"
                          size="sm"
                          icon="verified_user"
                          disabled={remoteBusy || Boolean(runtimeInfo?.skipRemoteScouring)}
                          onClick={() => void handleInspectRemoteSource()}
                        >
                          {remoteBusy ? t("skills.local.inspecting") : t("skills.local.inspectGithub")}
                        </Button>
                        <Button
                          variant="outlined"
                          size="sm"
                          icon="update"
                          disabled={remoteBusy || Boolean(runtimeInfo?.skipRemoteScouring)}
                          onClick={() => void handleCheckRemoteUpdates()}
                        >
                          {t("skills.local.checkUpdates")}
                        </Button>
                        <Button
                          variant="outlined"
                          size="sm"
                          icon="shield"
                          disabled={remoteBusy}
                          onClick={() => void handleSyncRevocations()}
                        >
                          {t("skills.local.syncAdvisories")}
                        </Button>
                      </div>
                    </section>
                  )}

                  {localSkills.length === 0 ? (
                    <EmptyStateCard
                      icon="folder_special"
                      title={t("skills.local.emptyTitle")}
                      description={t("skills.local.emptyDesc")}
                      actionLabel={t("skills.importLocalBtn")}
                      actionIcon="upload_file"
                      onAction={() => void handleChooseLocalSkill()}
                      secondaryLabel={t("skills.local.browseBundled")}
                      onSecondary={() => setActiveTab("bundled")}
                    />
                  ) : filteredLocal.length === 0 ? (
                    <EmptyStateCard
                      icon="search_off"
                      title={t("skills.local.filteredEmptyTitle")}
                      description={t("skills.local.filteredEmptyDesc")}
                      actionLabel={t("skills.bundled.clearFilter")}
                      actionIcon="close"
                      onAction={() => setSearchQuery("")}
                    />
                  ) : (
                    <div className="plugins-catalog-grid">
                      {filteredLocal.map(renderSkillCard)}
                    </div>
                  )}
                </div>
              )}

              {activeTab === "security" && (
                <div
                  id="skills-panel-security"
                  role="tabpanel"
                  aria-labelledby="skills-tab-security"
                  className="plugins-panel"
                >
                  <div
                    className="plugins-security-banner"
                    role="note"
                    aria-label={t("skills.security.policyAria")}
                  >
                    <div className="plugins-security-banner__icon">
                      <Icon name="verified_user" size={20} />
                    </div>
                    <div className="plugins-security-banner__body">
                      <div className="plugins-security-banner__title">
                        {t("skills.security.policyTitle")}
                      </div>
                      <p className="plugins-security-banner__text">
                        {t("skills.security.policyBody")}
                      </p>
                    </div>
                  </div>

                  <div className="plugins-security-grid">
                    <section className="security-card">
                      <div className="security-card__header">
                        <Icon name="rule" size={18} />
                        <h2 className="security-card__title">{t("skills.security.checksTitle")}</h2>
                      </div>
                      <ul className="security-domain-list">
                        <li className="security-domain-item">
                          <strong className="security-perm-item__name">
                            {t("skills.security.check1Title")}
                          </strong>
                          <span className="security-domain-item__plugins">
                            {t("skills.security.check1Body")}
                          </span>
                        </li>
                        <li className="security-domain-item">
                          <strong className="security-perm-item__name">
                            {t("skills.security.check2Title")}
                          </strong>
                          <span className="security-domain-item__plugins">
                            {t("skills.security.check2Body")}
                          </span>
                        </li>
                        <li className="security-domain-item">
                          <strong className="security-perm-item__name">
                            {t("skills.security.check3Title")}
                          </strong>
                          <span className="security-domain-item__plugins">
                            {t("skills.security.check3Body")}
                          </span>
                        </li>
                        <li className="security-domain-item">
                          <strong className="security-perm-item__name">
                            {t("skills.security.check4Title")}
                          </strong>
                          <span className="security-domain-item__plugins">
                            {t("skills.security.check4Body")}
                          </span>
                        </li>
                      </ul>
                    </section>

                    <section className="security-card">
                      <div className="security-card__header">
                        <Icon name="sync" size={18} />
                        <h2 className="security-card__title">{t("skills.security.agentTitle")}</h2>
                      </div>
                      <p className="security-card__desc">
                        {t("skills.security.agentBodyPrefix")} <code>ensemble-studio</code>{" "}
                        {t("skills.security.agentBodyMid")}{" "}
                        <code>ensemble://guide/co-authoring</code>{" "}
                        {t("skills.security.agentBodySuffix")}
                      </p>
                      <div className="security-well is-success">
                        <Icon name="check_circle" size={16} />
                        <span>
                          {t("skills.security.activeSummary", {
                            enabled: enabledSkillsCount,
                            total: skills.length,
                            bundled: bundledSkills.length,
                            local: localSkills.length,
                            blocked: blockedSkillsCount,
                          })}
                        </span>
                      </div>
                      <div className="settings-actions-row">
                        <Button
                          variant="primary"
                          size="md"
                          icon="sync"
                          disabled={syncingAgents}
                          onClick={() => void handleSyncToAgents()}
                        >
                          {syncingAgents ? t("skills.security.syncing") : t("skills.guard.actionSync")}
                        </Button>
                        <Button
                          variant="outlined"
                          size="md"
                          icon="upload_file"
                          onClick={() => void handleChooseLocalSkill()}
                        >
                          {t("skills.security.inspectLocal")}
                        </Button>
                      </div>
                    </section>
                  </div>
                </div>
              )}
            </>
          )}
        </div>
      </div>

      <SkillSecurityReviewModal
        open={reviewPath !== null}
        sourcePath={reviewPath}
        report={reviewReport}
        loading={reviewLoading}
        error={reviewError}
        submitting={reviewSubmitting}
        onRetry={() => {
          if (reviewPath) {
            void openSkillInspection(reviewPath);
          }
        }}
        onClose={() => {
          if (reviewSubmitting) return;
          setReviewPath(null);
          setReviewReport(null);
          setReviewError(null);
        }}
        onConfirm={(slugOverride, authorOverride) =>
          void handleConfirmSkillImport(slugOverride, authorOverride)
        }
      />

      <RemoteSkillReviewModal
        open={remoteInspection !== null}
        inspection={remoteInspection}
        submitting={remoteInstalling}
        onClose={() => {
          if (!remoteInstalling) setRemoteInspection(null);
        }}
        onConfirm={(id, slugs, overwrite) => void handleConfirmRemoteInstall(id, slugs, overwrite)}
      />

      <SkillPackageReviewModal
        open={packageOpen}
        inspection={packageInspection}
        loading={packageLoading}
        error={packageError}
        submitting={packageInstalling}
        onNotify={notify}
        onClose={() => {
          if (packageInstalling) return;
          setPackageOpen(false);
          setPackageInspection(null);
          setPackageError(null);
        }}
        onConfirm={(id, slugs, overwrite) =>
          void handleConfirmPackageInstall(id, slugs, overwrite)
        }
      />

      <ModalDialog
        open={previewSkill !== null}
        onClose={() => setPreviewSkill(null)}
        title={previewSkill?.title ?? t("skills.preview.defaultTitle")}
        subtitle={
          previewSkill
            ? `${previewSkill.slug}${previewSkill.uri ? ` · ${previewSkill.uri}` : ""}`
            : undefined
        }
        icon="menu_book"
        size="lg"
        footer={
          <div className="security-review-footer">
            <span className="security-review-footer__meta">
              {previewSkill
                ? t("skills.card.linesMeta", {
                    size: formatByteSize(previewSkill.byteSize),
                    lines: previewSkill.lineCount,
                  })
                : ""}
            </span>
            <div className="security-review-footer__actions">
              {previewSkill?.uri && (
                <Button
                  variant="tonal"
                  size="sm"
                  icon="content_copy"
                  onClick={() => {
                    if (!previewSkill?.uri) return;
                    void copyToClipboard(previewSkill.uri).then(() =>
                      notify(t("skills.preview.copiedMcpUri", { uri: previewSkill.uri }), "success"),
                    );
                  }}
                >
                  {t("skills.preview.copyMcpUri")}
                </Button>
              )}
              <Button variant="primary" size="sm" onClick={() => setPreviewSkill(null)}>
                {t("skills.preview.close")}
              </Button>
            </div>
          </div>
        }
      >
        {previewSkill && (
          <pre className="skill-preview-markdown">{previewSkill.markdownPreview}</pre>
        )}
      </ModalDialog>
    </section>
  );
}
