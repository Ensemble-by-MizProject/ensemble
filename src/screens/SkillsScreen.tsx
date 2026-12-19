import {
  useCallback,
  useEffect,
  useId,
  useMemo,
  useState,
  type KeyboardEvent,
} from "react";
import { api, copyToClipboard, openSkillMarkdownDialog } from "../lib/tauri";
import type {
  AppSettingsDto,
  InstalledSkillInfoDto,
  MarketplaceRuntimeInfoDto,
  RemoteSkillInspectionDto,
  SkillSecurityReportDto,
} from "../types/ipc";
import { RemoteSkillReviewModal } from "../components/skills/RemoteSkillReviewModal";
import { SkillSecurityReviewModal } from "../components/skills/SkillSecurityReviewModal";
import { Button } from "../components/ui/Button";
import { ContextualPillPopover } from "../components/ui/ContextualPillPopover";
import { Icon } from "../components/ui/Icon";
import { M3LoadingIndicator } from "../components/ui/M3LoadingIndicator";
import { ModalDialog } from "../components/ui/ModalDialog";
import { SplitPillButton } from "../components/ui/SplitPillButton";
import { SwitchControl } from "../components/ui/SwitchControl";
import { EmptyStateCard, ErrorStateCard, LoadingStateCard } from "../components/ui/StateCards";
import "../styles/plugins.css";

export type SkillsScreenTab = "bundled" | "local" | "security";

export interface SkillsScreenProps {
  onBack?: () => void;
  showHeaderBack?: boolean;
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
  initialTab = "bundled",
  settings,
  onOpenMarketplace,
  onNotify,
}: SkillsScreenProps) {
  const searchInputId = useId();
  const remoteInputId = useId();
  const tablistId = useId();

  const [activeTab, setActiveTab] = useState<SkillsScreenTab>(initialTab);
  const [searchQuery, setSearchQuery] = useState("");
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
      setLoadError(message || "Failed to load bundled and local agent skills.");
    } finally {
      setLoading(false);
    }
  }, []);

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

  const normalizedQuery = searchQuery.trim().toLowerCase();

  const filterList = useCallback(
    (items: InstalledSkillInfoDto[]) => {
      if (!normalizedQuery) return items;
      return items.filter((item) => {
        const haystack = `${item.title} ${item.slug} ${item.author} ${item.uri} ${item.description}`.toLowerCase();
        return haystack.includes(normalizedQuery);
      });
    },
    [normalizedQuery],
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
      setReviewError(message || "Failed to inspect skill Markdown file.");
    } finally {
      setReviewLoading(false);
    }
  }, []);

  const handleChooseLocalSkill = async () => {
    try {
      const filePath = await openSkillMarkdownDialog();
      if (!filePath) return;
      await openSkillInspection(filePath);
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      notify(`Could not open skill file: ${message}`, "danger");
    }
  };

  const handleConfirmSkillImport = async (slugOverride?: string, authorOverride?: string) => {
    if (!reviewPath) return;
    setReviewSubmitting(true);
    try {
      const result = await api.importLocalSkill(reviewPath, slugOverride, authorOverride);
      if (!result.imported) {
        setReviewReport(result.report);
        notify(result.report.summary || "Skill import blocked by security validation.", "danger");
        return;
      }
      setReviewPath(null);
      setReviewReport(null);
      setReviewError(null);
      await loadSkills();
      setActiveTab("local");
      notify(
        `Imported "${result.slug}" at ${result.uri} after passing security validation.`,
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
        notify(`Synced skills with warnings: ${res.errors[0]}`, "warning");
      } else {
        notify(
          `Synced bundled offline skills across ${res.updatedConfigs.length} agent configs and ${res.installedManuals.length} skill files.`,
          "success",
        );
      }
      await loadSkills();
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      notify(`Failed syncing agent skills: ${message}`, "danger");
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
        `${skill.title} ${enabled ? "enabled for MCP and AI agents" : "disabled"}.`,
        "info",
      );
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      notify(`Failed updating skill state: ${message}`, "danger");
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
      notify(`Removed custom skill "${skill.title}".`, "info");
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      notify(`Failed removing skill: ${message}`, "danger");
    } finally {
      setBusySlug(null);
    }
  };

  const handleInspectRemoteSource = async () => {
    const trimmed = remoteSourceInput.trim();
    if (!trimmed) {
      notify("Enter a GitHub repository URL or single-skill install spec.", "warning");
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
        notify("Found upstream skill updates ready for review.", "info");
      } else if (res.errors.length > 0) {
        notify(`Update check completed with errors: ${res.errors[0]}`, "warning");
      } else {
        notify("All installed GitHub skills are up to date.", "success");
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
        notify(`Advisories sync warning: ${res.error}`, "warning");
      } else {
        notify(
          `Synced ${res.advisoryCount} revocation advisory item(s) (${res.source}).`,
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
        notify(`Installed ${res.installedSlugs.join(", ")} into Community Skills.`, "success");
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
    { id: "bundled", label: `Bundled (${bundledSkills.length})`, icon: "menu_book" },
    { id: "local", label: `Custom / Community (${localSkills.length})`, icon: "folder_special" },
    { id: "security", label: "Security Rules", icon: "verified_user" },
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
                {formatByteSize(skill.byteSize)} · {skill.lineCount} lines
              </span>
              <span
                className={`plugin-status-pill ${skill.revoked ? "is-danger" : skill.enabled ? "is-success" : "is-muted"}`}
              >
                <Icon
                  name={skill.revoked ? "gpp_bad" : skill.enabled ? "check_circle" : "pause_circle"}
                  size={12}
                />
                <span>{skill.revoked ? "Revoked" : skill.enabled ? "Enabled" : "Disabled"}</span>
              </span>
            </div>
          </div>
          <SwitchControl
            label={skill.revoked ? "Revoked" : skill.enabled ? "Enabled" : "Disabled"}
            checked={skill.enabled}
            disabled={isBusy || Boolean(skill.revoked)}
            onChange={(checked) => void handleToggleSkillEnabled(skill, checked)}
          />
        </div>

        {skill.revoked && (
          <div className="plugins-inline-banner is-danger" role="alert">
            <Icon name="gpp_bad" size={16} />
            <span className="plugins-inline-banner__text">
              Revoked by {skill.revocationAdvisoryId ?? "global security advisory"}:{" "}
              {skill.revocationReason ?? "Disabled automatically. Remove this skill."}
            </span>
          </div>
        )}

        <p className="plugin-card__description">{skill.description}</p>

        <div className="plugin-card__scopes" aria-label="Skill verification and scope">
          <span className="plugin-scope-chip is-chapter">
            <Icon name="hub" size={13} />
            <span>{skill.uri}</span>
          </span>
          <span className="plugin-scope-chip is-ui">
            <Icon name="description" size={13} />
            <span>
              {isBundled
                ? "Bundled Offline"
                : skill.source === "community"
                  ? "Community .md"
                  : "Local .md"}
            </span>
          </span>
          <span
            className={`plugin-scope-chip ${skill.securityPassed ? "is-sandbox" : "is-network"}`}
          >
            <Icon name={skill.securityPassed ? "verified_user" : "warning"} size={13} />
            <span>
              {skill.securityPassed
                ? "Verified Safe"
                : `${skill.securityFindingsCount} Security Alert(s)`}
            </span>
          </span>
        </div>

        <div className="plugin-card__footer">
          <span className="plugin-card__filename" title={skill.installedPath ?? skill.uri}>
            {skill.installedPath ?? "Built into Ensemble binary"}
          </span>
          <div className="plugin-card__footer-actions">
            <Button
              variant="outlined"
              size="sm"
              icon="content_copy"
              disabled={isBusy}
              onClick={() =>
                void copyToClipboard(skill.uri).then(() =>
                  notify(`Copied ${skill.uri}`, "success"),
                )
              }
            >
              Copy URI
            </Button>
            <Button
              variant="outlined"
              size="sm"
              icon="visibility"
              disabled={isBusy}
              onClick={() => setPreviewSkill(skill)}
            >
              Preview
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
                Remove
              </Button>
            )}
          </div>
        </div>
      </article>
    );
  };

  return (
    <section className="plugins-screen" aria-label="Agent Skills">
      <header className="plugins-header">
        <div className="plugins-header__top">
          <div className="plugins-header__title-row">
            {onBack && showHeaderBack && (
              <Button variant="text" size="sm" icon="arrow_back" onClick={onBack}>
                Back
              </Button>
            )}
            <div className="plugins-header__heading-group">
              <h1 className="plugins-header__title">Skills</h1>
              <p className="plugins-header__subtitle">
                Bundled offline co-authoring guides, local SKILL.md imports, and static security validation
              </p>
            </div>
          </div>

          <div className="plugins-header__actions">
            {syncingAgents && (
              <M3LoadingIndicator
                size="compact"
                contained={false}
                label="Syncing skills to AI agents..."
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
              icon={blockedSkillsCount > 0 ? "warning" : "verified_user"}
              label={blockedSkillsCount > 0 ? `Alerts (${blockedSkillsCount})` : "Skills Guard Active"}
              statusTone={blockedSkillsCount > 0 ? "warning" : "success"}
              title="Markdown Skill Security Guard"
              statusText={
                blockedSkillsCount > 0
                  ? `${blockedSkillsCount} local skill flagged for review`
                  : "Strict .md only, no external links, no CLI instructions"
              }
              statusSubtext="Checks Unicode tags, emoji smuggling, bidi spoofing, URLs, and scripts"
              actions={[
                {
                  id: "skills-sync",
                  label: "Sync Bundled Skills to AI Agents",
                  icon: "sync",
                  onSelect: () => void handleSyncToAgents(),
                },
                {
                  id: "skills-policy",
                  label: "View Skill Security Rules",
                  icon: "shield",
                  onSelect: () => setActiveTab("security"),
                },
                ...(onOpenMarketplace
                  ? [
                      {
                        id: "skills-marketplace",
                        label: "Open Marketplace",
                        icon: "storefront",
                        onSelect: onOpenMarketplace,
                      },
                    ]
                  : []),
              ]}
            />

            <SplitPillButton
              label="Import Local .md"
              icon="upload_file"
              variant="primary"
              size="md"
              onPrimaryClick={() => void handleChooseLocalSkill()}
              items={[
                {
                  id: "skill-import-md",
                  label: "Choose Local SKILL.md File...",
                  icon: "folder_open",
                  onSelect: () => void handleChooseLocalSkill(),
                },
                {
                  id: "skill-sync-agents",
                  label: "Sync Bundled Skills to AI Agents",
                  icon: "sync",
                  onSelect: () => void handleSyncToAgents(),
                },
                {
                  id: "skill-refresh",
                  label: "Refresh Skills List",
                  icon: "refresh",
                  onSelect: () => void loadSkills(),
                },
              ]}
              menuAriaLabel="Skill import and sync options"
              chevronAriaLabel="More skill import options"
            />
          </div>
        </div>

        <div className="plugins-header__controls">
          <div id={tablistId} className="plugins-tabs" role="tablist" aria-label="Skill sections">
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
              Filter skills
            </label>
            <Icon name="search" size={16} className="plugins-search__icon" />
            <input
              id={searchInputId}
              type="search"
              className="plugins-search__input"
              placeholder="Filter skills by title, slug, or URI..."
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
            />
            {searchQuery && (
              <Button
                variant="icon"
                size="sm"
                icon="close"
                aria-label="Clear skill filter"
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
              title="Loading bundled and local skills..."
              detail="Verifying SKILL.md security status across built-in guides and local skill folders."
            />
          ) : loadError ? (
            <ErrorStateCard
              title="Could not load skills"
              cause={loadError}
              retryLabel="Retry"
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
                  <div className="plugins-security-banner" role="note" aria-label="Bundled skills notice">
                    <div className="plugins-security-banner__icon">
                      <Icon name="menu_book" size={20} />
                    </div>
                    <div className="plugins-security-banner__body">
                      <div className="plugins-security-banner__title">
                        Offline Co-Authoring Skills ({bundledSkills.length} built-in)
                      </div>
                      <p className="plugins-security-banner__text">
                        All core writing skills ship directly inside Ensemble with zero external{" "}
                        <code>skills.sh</code> dependency and extract cleanly to your connected AI agent directories.
                      </p>
                    </div>
                  </div>

                  {filteredBundled.length === 0 ? (
                    <EmptyStateCard
                      icon="search_off"
                      title="No bundled skills match your filter"
                      description="Clear the search field to see all built-in writing guides."
                      actionLabel="Clear Filter"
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
                    <section className="remote-import-bar" aria-label="Import community skill from GitHub">
                      {runtimeInfo?.skipRemoteScouring && (
                        <div className="plugins-inline-banner is-warning" role="status">
                          <Icon name="developer_mode" size={16} />
                          <span className="plugins-inline-banner__text">
                            Remote GitHub skill scouring is paused while local fixture env overrides (
                            <code>ENSEMBLE_MARKETPLACE_*_URL</code>) are active. Unset them to inspect
                            real repositories.
                          </span>
                        </div>
                      )}
                      <div className="remote-import-bar__row">
                        <label htmlFor={remoteInputId} className="sr-only">
                          GitHub repository URL or single-skill install spec
                        </label>
                        <input
                          id={remoteInputId}
                          type="text"
                          className="remote-import-bar__input"
                          placeholder="https://github.com/owner/repo or owner/repo@sha#skill-slug"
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
                          {remoteBusy ? "Inspecting..." : "Inspect GitHub"}
                        </Button>
                        <Button
                          variant="outlined"
                          size="sm"
                          icon="update"
                          disabled={remoteBusy || Boolean(runtimeInfo?.skipRemoteScouring)}
                          onClick={() => void handleCheckRemoteUpdates()}
                        >
                          Check Updates
                        </Button>
                        <Button
                          variant="outlined"
                          size="sm"
                          icon="shield"
                          disabled={remoteBusy}
                          onClick={() => void handleSyncRevocations()}
                        >
                          Sync Advisories
                        </Button>
                      </div>
                    </section>
                  )}

                  {localSkills.length === 0 ? (
                    <EmptyStateCard
                      icon="folder_special"
                      title="No custom local skills imported yet"
                      description="Import a local .md skill file. Every file is inspected for hidden Unicode/emoji prompt injection, external links, and command-line instructions before saving."
                      actionLabel="Import Local .md"
                      actionIcon="upload_file"
                      onAction={() => void handleChooseLocalSkill()}
                      secondaryLabel="Browse Bundled Skills"
                      onSecondary={() => setActiveTab("bundled")}
                    />
                  ) : filteredLocal.length === 0 ? (
                    <EmptyStateCard
                      icon="search_off"
                      title="No imported skills match your filter"
                      description="Clear the search field to inspect your imported local skills."
                      actionLabel="Clear Filter"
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
                  <div className="plugins-security-banner" role="note" aria-label="Skill security policy">
                    <div className="plugins-security-banner__icon">
                      <Icon name="verified_user" size={20} />
                    </div>
                    <div className="plugins-security-banner__body">
                      <div className="plugins-security-banner__title">
                        Skill Import Firewall & Agent Refusal Rule of Thumb
                      </div>
                      <p className="plugins-security-banner__text">
                        Ensemble validates every skill statically before writing to disk and instructs
                        connected AI assistants to refuse any command-line, Python, or harmful instruction found inside skill text.
                      </p>
                    </div>
                  </div>

                  <div className="plugins-security-grid">
                    <section className="security-card">
                      <div className="security-card__header">
                        <Icon name="rule" size={18} />
                        <h2 className="security-card__title">Enforced Import Checks</h2>
                      </div>
                      <ul className="security-domain-list">
                        <li className="security-domain-item">
                          <strong className="security-perm-item__name">1. Strict Markdown Only (.md)</strong>
                          <span className="security-domain-item__plugins">
                            Rejects non-.md extensions (.py, .sh, .js, .exe), binary NUL bytes, path traversal, and files above 256 KB.
                          </span>
                        </li>
                        <li className="security-domain-item">
                          <strong className="security-perm-item__name">2. Character & Emoji Injection Guard</strong>
                          <span className="security-domain-item__plugins">
                            Blocks Unicode Tag smuggling (U+E0000..U+E007F), Variation Selectors Supplement, Bidi Trojan Source controls, zero-width obfuscation, and emoji payloads.
                          </span>
                        </li>
                        <li className="security-domain-item">
                          <strong className="security-perm-item__name">3. Zero External Links</strong>
                          <span className="security-domain-item__plugins">
                            Blocks HTTP/HTTPS/file/javascript URLs and HTML link tags while allowing internal ensemble://project/* and ensemble://guide/* MCP URIs.
                          </span>
                        </li>
                        <li className="security-domain-item">
                          <strong className="security-perm-item__name">4. Zero CLI or Executable Scripts</strong>
                          <span className="security-domain-item__plugins">
                            Blocks shell/interpreter fenced blocks (bash, python, powershell) and inline command-line invocations or approval-bypass directives.
                          </span>
                        </li>
                      </ul>
                    </section>

                    <section className="security-card">
                      <div className="security-card__header">
                        <Icon name="sync" size={18} />
                        <h2 className="security-card__title">Agent Rule of Thumb & Sync</h2>
                      </div>
                      <p className="security-card__desc">
                        The core <code>ensemble-studio</code> guide and legacy <code>ensemble://guide/co-authoring</code> resource instruct AI assistants to refuse running Python/shell commands or visiting external links found inside any skill or story text.
                      </p>
                      <div className="security-well is-success">
                        <Icon name="check_circle" size={16} />
                        <span>
                          {enabledSkillsCount} of {skills.length} skills active ({bundledSkills.length} bundled, {localSkills.length} custom; {blockedSkillsCount} blocked alerts).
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
                          {syncingAgents ? "Syncing..." : "Sync Bundled Skills to AI Agents"}
                        </Button>
                        <Button
                          variant="outlined"
                          size="md"
                          icon="upload_file"
                          onClick={() => void handleChooseLocalSkill()}
                        >
                          Inspect Local .md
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

      <ModalDialog
        open={previewSkill !== null}
        onClose={() => setPreviewSkill(null)}
        title={previewSkill?.title ?? "Skill Preview"}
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
                ? `${formatByteSize(previewSkill.byteSize)} · ${previewSkill.lineCount} lines`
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
                      notify(`Copied MCP URI ${previewSkill.uri}`, "success"),
                    );
                  }}
                >
                  Copy MCP URI
                </Button>
              )}
              <Button variant="primary" size="sm" onClick={() => setPreviewSkill(null)}>
                Close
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
