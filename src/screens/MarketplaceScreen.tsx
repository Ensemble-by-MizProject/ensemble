import {
  useCallback,
  useEffect,
  useId,
  useMemo,
  useState,
  type KeyboardEvent,
} from "react";
import { api, copyToClipboard } from "../lib/tauri";
import type {
  AppSettingsDto,
  EnrichedCatalogSkillDto,
  MizProjectAccountStatusDto,
  RemoteSkillInspectionDto,
  SamplePluginCatalogItemDto,
  SkillsMarketplaceCatalogDto,
} from "../types/ipc";
import {
  MarketplaceItemDetailView,
  type MarketplaceItemDetailTarget,
} from "../components/marketplace/MarketplaceItemDetailView";
import { RemoteSkillReviewModal } from "../components/skills/RemoteSkillReviewModal";
import { Button } from "../components/ui/Button";
import { ContextualPillPopover } from "../components/ui/ContextualPillPopover";
import { Icon } from "../components/ui/Icon";
import { M3LoadingIndicator } from "../components/ui/M3LoadingIndicator";
import { EmptyStateCard, ErrorStateCard, LoadingStateCard } from "../components/ui/StateCards";
import type { PluginsScreenTab } from "./PluginsScreen";
import type { SkillsScreenTab } from "./SkillsScreen";
import "../styles/plugins.css";

export type MarketplaceTab = "plugins" | "skills";
type SkillsCatalogViewMode = "skills" | "packs";

export interface MarketplaceScreenProps {
  onBack?: () => void;
  showHeaderBack?: boolean;
  initialTab?: MarketplaceTab;
  settings: AppSettingsDto;
  onOpenPlugins: (tab?: PluginsScreenTab) => void;
  onOpenSkills: (tab?: SkillsScreenTab) => void;
  onOpenSettingsFlags: () => void;
  onNotify?: (message: string, tone?: "info" | "success" | "warning" | "danger") => void;
  accountStatus?: MizProjectAccountStatusDto | null;
}

function formatByteSize(bytes: number): string {
  if (!bytes || bytes < 1024) return `${bytes || 0} B`;
  return `${(bytes / 1024).toFixed(1)} KB`;
}

function formatSourceLabel(source: string): string {
  switch (source) {
    case "primary":
      return "GitHub Raw";
    case "primary-304":
      return "GitHub Raw (304 cached)";
    case "fallback":
      return "jsDelivr CDN fallback";
    case "fallback-304":
      return "jsDelivr CDN (304 cached)";
    case "local":
      return "Local Dev Feed";
    case "local-304":
      return "Local Dev Feed (304 cached)";
    case "cache":
      return "Offline cache (stale)";
    default:
      return "Unavailable";
  }
}

export function MarketplaceScreen({
  onBack,
  showHeaderBack = true,
  initialTab = "plugins",
  settings,
  onOpenPlugins,
  onOpenSkills,
  onOpenSettingsFlags,
  onNotify,
  accountStatus,
}: MarketplaceScreenProps) {
  const tablistId = useId();
  const searchInputId = useId();
  const fandomSelectId = useId();

  const [activeTab, setActiveTab] = useState<MarketplaceTab>(initialTab);
  const [catalogViewMode, setCatalogViewMode] = useState<SkillsCatalogViewMode>("skills");
  const [catalogData, setCatalogData] = useState<SkillsMarketplaceCatalogDto | null>(null);
  const [catalogLoading, setCatalogLoading] = useState(false);
  const [catalogLoadError, setCatalogLoadError] = useState<string | null>(null);
  const [samplePlugins, setSamplePlugins] = useState<SamplePluginCatalogItemDto[]>([]);
  const [samplePluginsLoading, setSamplePluginsLoading] = useState(false);
  const [selectedDetail, setSelectedDetail] = useState<
    | { kind: "skill"; id: string }
    | { kind: "pack"; repo: string }
    | { kind: "plugin"; id: string }
    | null
  >(null);
  const [searchQuery, setSearchQuery] = useState("");
  const [selectedFandom, setSelectedFandom] = useState("all");
  const [selectedTag, setSelectedTag] = useState<string | null>(null);

  const [inspectingKey, setInspectingKey] = useState<string | null>(null);
  const [remoteInspection, setRemoteInspection] = useState<RemoteSkillInspectionDto | null>(null);
  const [installingRemote, setInstallingRemote] = useState(false);

  const liveMarketplaceEnabled = settings.flagSkillsMarketplaceLive;

  useEffect(() => {
    setActiveTab(initialTab);
  }, [initialTab]);

  const notify = useCallback(
    (message: string, tone: "info" | "success" | "warning" | "danger" = "info") => {
      onNotify?.(message, tone);
    },
    [onNotify],
  );

  const loadCatalog = useCallback(async () => {
    if (!liveMarketplaceEnabled) return;
    setCatalogLoading(true);
    setCatalogLoadError(null);
    try {
      const data = await api.fetchSkillsMarketplaceCatalog(settings.flagMarketplacePortalHandshake);
      setCatalogData(data);
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setCatalogLoadError(message || "Failed loading marketplace catalog.");
    } finally {
      setCatalogLoading(false);
    }
  }, [liveMarketplaceEnabled, settings.flagMarketplacePortalHandshake]);

  useEffect(() => {
    if (activeTab === "skills" && liveMarketplaceEnabled) {
      void loadCatalog();
    }
  }, [activeTab, liveMarketplaceEnabled, loadCatalog]);

  useEffect(() => {
    if (activeTab !== "plugins") return;
    let active = true;
    setSamplePluginsLoading(true);
    void api
      .listSamplePluginCatalog()
      .then((items) => {
        if (active) setSamplePlugins(items);
      })
      .catch(() => {
        if (active) setSamplePlugins([]);
      })
      .finally(() => {
        if (active) setSamplePluginsLoading(false);
      });
    return () => {
      active = false;
    };
  }, [activeTab]);

  const openAdvisoryPage = useCallback(
    (advisoryId: string) => {
      void api
        .openMarketplacePortalUrl(`/advisories/${encodeURIComponent(advisoryId)}`)
        .catch((err) => {
          const message = err instanceof Error ? err.message : String(err);
          notify(message, "warning");
        });
    },
    [notify],
  );

  const detailTarget = useMemo<MarketplaceItemDetailTarget | null>(() => {
    if (!selectedDetail) return null;
    const advisories = catalogData?.advisories ?? [];
    if (selectedDetail.kind === "skill") {
      const skill = (catalogData?.skills ?? []).find((s) => s.id === selectedDetail.id);
      if (!skill) return null;
      const pack =
        (catalogData?.packs ?? []).find((p) => p.repo.toLowerCase() === skill.repo.toLowerCase()) ??
        null;
      const advisory = skill.revocationAdvisoryId
        ? advisories.find((a) => a.advisoryId === skill.revocationAdvisoryId) ?? null
        : null;
      return { kind: "skill", skill, pack, advisory };
    }
    if (selectedDetail.kind === "pack") {
      const pack = (catalogData?.packs ?? []).find(
        (p) => p.repo.toLowerCase() === selectedDetail.repo.toLowerCase(),
      );
      if (!pack) return null;
      const skills = (catalogData?.skills ?? []).filter(
        (s) => s.repo.toLowerCase() === pack.repo.toLowerCase(),
      );
      const advisory = pack.revocationAdvisoryId
        ? advisories.find((a) => a.advisoryId === pack.revocationAdvisoryId) ?? null
        : null;
      return { kind: "pack", pack, skills, advisory };
    }
    const plugin = samplePlugins.find((p) => p.id === selectedDetail.id);
    if (!plugin) return null;
    return { kind: "plugin", plugin, advisory: null };
  }, [selectedDetail, catalogData, samplePlugins]);

  const fandomOptions = useMemo(() => {
    const set = new Set<string>();
    for (const s of catalogData?.skills ?? []) {
      if (s.fandom) set.add(s.fandom);
    }
    return Array.from(set).sort();
  }, [catalogData]);

  const tagOptions = useMemo(() => {
    const set = new Set<string>();
    for (const s of catalogData?.skills ?? []) {
      for (const tag of s.tags) {
        if (tag) set.add(tag);
      }
    }
    return Array.from(set).sort().slice(0, 12);
  }, [catalogData]);

  const filteredSkills = useMemo(() => {
    const list = catalogData?.skills ?? [];
    const q = searchQuery.trim().toLowerCase();
    return list.filter((s) => {
      if (selectedFandom !== "all" && (s.fandom ?? "") !== selectedFandom) return false;
      if (selectedTag && !s.tags.includes(selectedTag)) return false;
      if (!q) return true;
      const hay = `${s.title} ${s.slug} ${s.author} ${s.repo} ${s.description} ${s.tags.join(" ")} ${s.fandom ?? ""}`.toLowerCase();
      return hay.includes(q);
    });
  }, [catalogData, searchQuery, selectedFandom, selectedTag]);

  const filteredPacks = useMemo(() => {
    const list = catalogData?.packs ?? [];
    const q = searchQuery.trim().toLowerCase();
    if (!q) return list;
    return list.filter((p) => {
      const hay = `${p.repo} ${p.owner} ${p.releaseTag || p.branch} ${p.skillIds.join(" ")}`.toLowerCase();
      return hay.includes(q);
    });
  }, [catalogData, searchQuery]);

  const handleInspectSingleSkill = async (skill: EnrichedCatalogSkillDto) => {
    setInspectingKey(skill.id);
    try {
      const inspection = await api.inspectCommunitySkillSource(
        skill.installSpec || `${skill.repo}@${skill.commitSha}#${skill.slug}`,
        skill.sha256,
        skill.ownerId,
      );
      setRemoteInspection(inspection);
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      notify(message, "warning");
    } finally {
      setInspectingKey(null);
    }
  };

  const handleInspectPack = async (repo: string, ownerId: number) => {
    setInspectingKey(repo);
    try {
      const inspection = await api.inspectCommunitySkillSource(
        `https://github.com/${repo}`,
        null,
        ownerId,
      );
      setRemoteInspection(inspection);
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      notify(message, "warning");
    } finally {
      setInspectingKey(null);
    }
  };

  const handleInstallStaged = async (
    inspectionId: string,
    selectedSlugs: string[],
    allowOverwrite: boolean,
  ) => {
    setInstallingRemote(true);
    try {
      const res = await api.installStagedCommunitySkills(
        inspectionId,
        selectedSlugs,
        allowOverwrite,
      );
      if (res.installedSlugs.length > 0) {
        notify(`Installed ${res.installedSlugs.join(", ")} into Community Skills.`, "success");
        setRemoteInspection(null);
        void loadCatalog();
      } else if (res.skippedMessages.length > 0) {
        notify(res.skippedMessages[0], "warning");
      }
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      notify(message, "danger");
    } finally {
      setInstallingRemote(false);
    }
  };

  const tabs: { id: MarketplaceTab; label: string; icon: string }[] = [
    { id: "plugins", label: "Plugins (.er)", icon: "extension" },
    { id: "skills", label: "Skills (SKILL.md)", icon: "menu_book" },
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
    <section className="plugins-screen" aria-label="Marketplace">
      <header className="plugins-header">
        <div className="plugins-header__top">
          <div className="plugins-header__title-row">
            {onBack && showHeaderBack && (
              <Button variant="text" size="sm" icon="arrow_back" onClick={onBack}>
                Back
              </Button>
            )}
            <div className="plugins-header__heading-group">
              <h1 className="plugins-header__title">Marketplace</h1>
              <p className="plugins-header__subtitle">
                Download-only community directory for sandboxed .er plugins and offline SKILL.md guides
              </p>
            </div>
          </div>

          <div className="plugins-header__actions">
            {catalogLoading && (
              <M3LoadingIndicator size="compact" contained={false} label="Syncing catalog..." />
            )}

            <Button
              variant="outlined"
              size="sm"
              icon="extension"
              onClick={() => onOpenPlugins("installed")}
            >
              Manage Plugins
            </Button>

            <Button
              variant="outlined"
              size="sm"
              icon="menu_book"
              onClick={() => onOpenSkills("bundled")}
            >
              Manage Skills
            </Button>

            <ContextualPillPopover
              icon="verified_user"
              label={activeTab === "plugins" ? "Sandbox Active" : "Skills Guard Active"}
              statusTone="success"
              title={activeTab === "plugins" ? "Plugin AST Sandbox" : "Skill Import Firewall"}
              statusText={
                activeTab === "plugins"
                  ? "Marketplace downloads run inside #![forbid(unsafe_code)]"
                  : "Every downloaded SKILL.md passes strict static security and revocation checks"
              }
              statusSubtext="Browse and inspect with zero GitHub login required"
              actions={[
                {
                  id: "mkt-manage-plugins",
                  label: "Open Installed Plugins",
                  icon: "extension",
                  onSelect: () => onOpenPlugins("installed"),
                },
                {
                  id: "mkt-manage-skills",
                  label: "Open Bundled & Local Skills",
                  icon: "menu_book",
                  onSelect: () => onOpenSkills("bundled"),
                },
                {
                  id: "mkt-open-flags",
                  label: "Experimental Flags Settings",
                  icon: "science",
                  onSelect: onOpenSettingsFlags,
                },
              ]}
            />
          </div>
        </div>

        <div className="plugins-header__controls">
          <div id={tablistId} className="plugins-tabs" role="tablist" aria-label="Marketplace categories">
            {tabs.map((tab, idx) => {
              const selected = activeTab === tab.id;
              return (
                <button
                  key={tab.id}
                  id={`marketplace-tab-${tab.id}`}
                  type="button"
                  role="tab"
                  aria-selected={selected}
                  aria-controls={`marketplace-panel-${tab.id}`}
                  tabIndex={selected ? 0 : -1}
                  className={`plugins-tab${selected ? " is-active" : ""}`}
                  onClick={() => {
                    setSelectedDetail(null);
                    setActiveTab(tab.id);
                  }}
                  onKeyDown={(e) => handleTabKeyDown(e, idx)}
                >
                  <Icon name={tab.icon} size={16} />
                  <span>{tab.label}</span>
                </button>
              );
            })}
          </div>
        </div>
      </header>

      <div className="plugins-scroll">
        <div className="plugins-content">
          {detailTarget ? (
            <MarketplaceItemDetailView
              target={detailTarget}
              portalUrl={catalogData?.webPortalUrl ?? "https://mizproject.org"}
              skipRemoteScouring={Boolean(catalogData?.skipRemoteScouring)}
              inspectingKey={inspectingKey}
              onBack={() => setSelectedDetail(null)}
              onSelectSkill={(id) => setSelectedDetail({ kind: "skill", id })}
              onSelectPack={(repo) => setSelectedDetail({ kind: "pack", repo })}
              onInspectSkill={(skill) => void handleInspectSingleSkill(skill)}
              onInspectPack={(repo, ownerId) => void handleInspectPack(repo, ownerId)}
              onManagePlugins={() => onOpenPlugins("installed")}
              onNotify={notify}
              accountStatus={accountStatus}
            />
          ) : (
            <>
              {activeTab === "plugins" && (
            <div
              id="marketplace-panel-plugins"
              role="tabpanel"
              aria-labelledby="marketplace-tab-plugins"
              className="plugins-panel"
            >
              <div className="plugins-security-banner" role="note" aria-label="Sandbox security notice">
                <div className="plugins-security-banner__icon">
                  <Icon name="shield" size={20} />
                </div>
                <div className="plugins-security-banner__body">
                  <div className="plugins-security-banner__title">
                    Sandboxed .er Runtime Active
                  </div>
                  <p className="plugins-security-banner__text">
                    Marketplace plugins are download-only <code>.er</code> scripts executed under{" "}
                    <code>#![forbid(unsafe_code)]</code> with explicit HTTPS domain quarantine and a 64 MB memory limit.
                    Remote third-party plugin feeds are still coming soon; bundled catalog plugins can be inspected and discussed below.
                  </p>
                </div>
              </div>

              {samplePluginsLoading ? (
                <LoadingStateCard
                  title="Loading plugin catalog..."
                  detail="Fetching bundled .er plugin entries for inspection and discussion."
                />
              ) : samplePlugins.length === 0 ? (
                <div className="marketplace-coming-soon">
                  <div className="marketplace-coming-soon__icon" aria-hidden="true">
                    <Icon name="storefront" size={32} />
                  </div>
                  <h2 className="marketplace-coming-soon__title">
                    Online Plugin Marketplace: Coming soon
                  </h2>
                  <p className="marketplace-coming-soon__desc">
                    Remote GitHub-verified plugin browsing and account-gated community reviews are still
                    under construction. Configure your HTTPS repository URL or manage installed plugins right now.
                  </p>
                  <div className="marketplace-coming-soon__actions">
                    <Button
                      variant="primary"
                      size="md"
                      icon="science"
                      onClick={() => onOpenPlugins("samples")}
                    >
                      Browse Bundled Samples
                    </Button>
                    <Button
                      variant="tonal"
                      size="md"
                      icon="extension"
                      onClick={() => onOpenPlugins("installed")}
                    >
                      Manage Installed Plugins
                    </Button>
                    <Button
                      variant="text"
                      size="md"
                      icon="link"
                      onClick={() => onOpenPlugins("security")}
                    >
                      Configure Repo URL
                    </Button>
                  </div>
                </div>
              ) : (
                <div className="plugins-catalog-grid">
                  {samplePlugins.map((plugin) => (
                    <article key={plugin.id} className="plugin-card">
                      <div className="plugin-card__header">
                        <div className="plugin-card__title-wrap">
                          <h2 className="plugin-card__name">
                            <button
                              type="button"
                              className="plugin-card__name-btn"
                              onClick={() => setSelectedDetail({ kind: "plugin", id: plugin.id })}
                            >
                              {plugin.name}
                            </button>
                          </h2>
                          <div className="plugin-card__meta">
                            <code className="plugin-card__version">v{plugin.version}</code>
                            <span className="plugin-card__dot" aria-hidden="true">
                              ·
                            </span>
                            <span className="plugin-card__author">{plugin.author}</span>
                            <span className="plugin-status-pill">Sample Catalog</span>
                          </div>
                        </div>
                      </div>

                      <p className="plugin-card__description">{plugin.description}</p>

                      <div className="plugin-card__scopes">
                        {plugin.scopes.map((scope) => (
                          <span key={scope.label} className={`plugin-scope-chip is-${scope.kind}`}>
                            <Icon name={scope.kind === "network" ? "public" : "shield_lock"} size={13} />
                            <span>{scope.label}</span>
                          </span>
                        ))}
                      </div>

                      <div className="plugin-card__footer">
                        <span className="plugin-card__filename">{plugin.filename}</span>
                        <div className="plugin-card__footer-actions">
                          <Button
                            variant="outlined"
                            size="sm"
                            icon="forum"
                            onClick={() => setSelectedDetail({ kind: "plugin", id: plugin.id })}
                          >
                            Details &amp; Comments
                          </Button>
                          <Button
                            variant="primary"
                            size="sm"
                            icon="extension"
                            onClick={() => onOpenPlugins("samples")}
                          >
                            Open in Plugins
                          </Button>
                        </div>
                      </div>
                    </article>
                  ))}
                </div>
              )}
            </div>
          )}

          {activeTab === "skills" && !liveMarketplaceEnabled && (
            <div
              id="marketplace-panel-skills"
              role="tabpanel"
              aria-labelledby="marketplace-tab-skills"
              className="plugins-panel"
            >
              <div className="plugins-security-banner" role="note" aria-label="Skill firewall notice">
                <div className="plugins-security-banner__icon">
                  <Icon name="verified_user" size={20} />
                </div>
                <div className="plugins-security-banner__body">
                  <div className="plugins-security-banner__title">
                    Strict .md Skill Security Active
                  </div>
                  <p className="plugins-security-banner__text">
                    All community skills pass Markdown-only enforcement, Unicode/emoji smuggling
                    checks, zero-external-link rules, zero-CLI inspection, and revocation checks before install.
                  </p>
                </div>
              </div>

              <div className="marketplace-coming-soon">
                <div className="marketplace-coming-soon__icon" aria-hidden="true">
                  <Icon name="science" size={32} />
                </div>
                <h2 className="marketplace-coming-soon__title">
                  Live Skills Marketplace is behind Experimental Flags
                </h2>
                <p className="marketplace-coming-soon__desc">
                  Enable <strong>Live Skills Marketplace Catalog</strong> inside Settings &gt; Flags
                  to test <code>catalog.json</code>, <code>revocations.json</code>, and optional
                  localhost feeds. Bundled offline skills remain available right now.
                </p>
                <div className="marketplace-coming-soon__actions">
                  <Button
                    variant="primary"
                    size="md"
                    icon="science"
                    onClick={onOpenSettingsFlags}
                  >
                    Open Settings &gt; Flags
                  </Button>
                  <Button
                    variant="tonal"
                    size="md"
                    icon="menu_book"
                    onClick={() => onOpenSkills("bundled")}
                  >
                    View Bundled Offline Skills
                  </Button>
                  <Button
                    variant="text"
                    size="md"
                    icon="folder_special"
                    onClick={() => onOpenSkills("local")}
                  >
                    Imported Local Skills
                  </Button>
                </div>
              </div>
            </div>
          )}

          {activeTab === "skills" && liveMarketplaceEnabled && (
            <div
              id="marketplace-panel-skills"
              role="tabpanel"
              aria-labelledby="marketplace-tab-skills"
              className="plugins-panel"
            >
              {catalogData?.devOverrideActive && (
                <div className="plugins-inline-banner is-warning" role="status">
                  <Icon name="developer_mode" size={16} />
                  <span className="plugins-inline-banner__text">
                    Local Dev Feed active. Remote GitHub file scouring is paused while{" "}
                    <code>ENSEMBLE_MARKETPLACE_*_URL</code> fixture overrides are set.
                  </span>
                </div>
              )}

              {catalogData?.portalHealth && (
                <div
                  className={`plugins-inline-banner ${catalogData.portalHealth.reachable ? "is-success" : "is-warning"}`}
                  role="status"
                >
                  <Icon
                    name={catalogData.portalHealth.reachable ? "cloud_done" : "cloud_off"}
                    size={16}
                  />
                  <span className="plugins-inline-banner__text">
                    Portal ({catalogData.portalHealth.url}):{" "}
                    {catalogData.portalHealth.reachable
                      ? `Operational (${catalogData.portalHealth.status})`
                      : `Offline (${catalogData.portalHealth.error ?? catalogData.portalHealth.status})`}
                  </span>
                </div>
              )}

              {catalogData && catalogData.advisories.length > 0 && (
                <div className="plugins-inline-banner is-danger" role="status">
                  <Icon name="gpp_bad" size={16} />
                  <span className="plugins-inline-banner__text">
                    {catalogData.advisories.length} active revocation advisory item(s) enforced.
                    Matching skills and packs are blocked from installation.
                  </span>
                  <Button
                    variant="outlined"
                    size="sm"
                    icon="open_in_new"
                    onClick={() => void api.openMarketplacePortalUrl("/advisories")}
                  >
                    View Advisories
                  </Button>
                </div>
              )}

              <div className="marketplace-toolbar">
                <div className="marketplace-toolbar__left">
                  <div className="plugins-tabs" role="tablist" aria-label="Catalog view mode">
                    <button
                      type="button"
                      role="tab"
                      aria-selected={catalogViewMode === "skills"}
                      className={`plugins-tab${catalogViewMode === "skills" ? " is-active" : ""}`}
                      onClick={() => setCatalogViewMode("skills")}
                    >
                      <Icon name="menu_book" size={15} />
                      <span>Skills ({catalogData?.skills.length ?? 0})</span>
                    </button>
                    <button
                      type="button"
                      role="tab"
                      aria-selected={catalogViewMode === "packs"}
                      className={`plugins-tab${catalogViewMode === "packs" ? " is-active" : ""}`}
                      onClick={() => setCatalogViewMode("packs")}
                    >
                      <Icon name="folder_zip" size={15} />
                      <span>Packs ({catalogData?.packs.length ?? 0})</span>
                    </button>
                  </div>

                  <div className="plugins-search">
                    <label htmlFor={searchInputId} className="sr-only">
                      Search catalog
                    </label>
                    <Icon name="search" size={16} className="plugins-search__icon" />
                    <input
                      id={searchInputId}
                      type="search"
                      className="plugins-search__input"
                      placeholder="Search skills, authors, tags, or repos..."
                      value={searchQuery}
                      onChange={(e) => setSearchQuery(e.target.value)}
                    />
                  </div>

                  {catalogViewMode === "skills" && fandomOptions.length > 0 && (
                    <div className="marketplace-filter-group">
                      <label htmlFor={fandomSelectId} className="sr-only">
                        Filter by fandom
                      </label>
                      <select
                        id={fandomSelectId}
                        className="marketplace-select"
                        value={selectedFandom}
                        onChange={(e) => setSelectedFandom(e.target.value)}
                      >
                        <option value="all">All fandoms</option>
                        {fandomOptions.map((fandom) => (
                          <option key={fandom} value={fandom}>
                            {fandom}
                          </option>
                        ))}
                      </select>
                    </div>
                  )}
                </div>

                <div className="marketplace-toolbar__actions">
                  <Button
                    variant="outlined"
                    size="sm"
                    icon="refresh"
                    disabled={catalogLoading}
                    onClick={() => void loadCatalog()}
                  >
                    Refresh
                  </Button>
                  <Button
                    variant="outlined"
                    size="sm"
                    icon="open_in_new"
                    onClick={() => void api.openMarketplacePortalUrl("/submit")}
                  >
                    Submit Repo
                  </Button>
                </div>
              </div>

              {catalogViewMode === "skills" && tagOptions.length > 0 && (
                <div className="marketplace-tag-row" role="group" aria-label="Filter by tag">
                  <button
                    type="button"
                    className={`marketplace-tag-chip${selectedTag === null ? " is-active" : ""}`}
                    onClick={() => setSelectedTag(null)}
                  >
                    All tags
                  </button>
                  {tagOptions.map((tag) => (
                    <button
                      key={tag}
                      type="button"
                      className={`marketplace-tag-chip${selectedTag === tag ? " is-active" : ""}`}
                      onClick={() => setSelectedTag((prev) => (prev === tag ? null : tag))}
                    >
                      {tag}
                    </button>
                  ))}
                </div>
              )}

              {catalogLoading && !catalogData ? (
                <LoadingStateCard
                  title="Loading Skills Marketplace catalog..."
                  detail="Checking revocations.json first, then fetching catalog.json with conditional 304 caching."
                />
              ) : catalogLoadError && !catalogData ? (
                <ErrorStateCard
                  title="Could not load marketplace catalog"
                  cause={catalogLoadError}
                  retryLabel="Retry"
                  onRetry={() => void loadCatalog()}
                />
              ) : catalogData?.catalogError && catalogData.skills.length === 0 ? (
                <ErrorStateCard
                  title="Catalog feed unavailable"
                  cause={catalogData.catalogError}
                  retryLabel="Retry"
                  onRetry={() => void loadCatalog()}
                />
              ) : catalogViewMode === "skills" ? (
                filteredSkills.length === 0 ? (
                  <EmptyStateCard
                    icon="menu_book"
                    title={
                      (catalogData?.skills.length ?? 0) === 0
                        ? "No skills indexed yet"
                        : "No skills match your filters"
                    }
                    description={
                      (catalogData?.skills.length ?? 0) === 0
                        ? "The connected catalog returned zero skills."
                        : "Clear the search box, fandom, or tag filters to inspect all indexed entries."
                    }
                    actionLabel="Clear Filters"
                    actionIcon="close"
                    onAction={() => {
                      setSearchQuery("");
                      setSelectedFandom("all");
                      setSelectedTag(null);
                    }}
                  />
                ) : (
                  <div className="plugins-catalog-grid">
                    {filteredSkills.map((skill) => {
                      const isBusy = inspectingKey === skill.id;
                      return (
                        <article key={skill.id} className="plugin-card">
                          <div className="plugin-card__header">
                            <div className="plugin-card__title-wrap">
                              <h2 className="plugin-card__name">
                                <button
                                  type="button"
                                  className="plugin-card__name-btn"
                                  onClick={() => setSelectedDetail({ kind: "skill", id: skill.id })}
                                >
                                  {skill.title}
                                </button>
                              </h2>
                              <div className="plugin-card__meta">
                                <code className="plugin-card__version">v{skill.version}</code>
                                <span className="plugin-card__dot" aria-hidden="true">
                                  ·
                                </span>
                                <span className="plugin-card__author">
                                  {skill.author} (ID {skill.ownerId})
                                </span>
                                {skill.revoked ? (
                                  <span className="plugin-status-pill is-danger">
                                    <Icon name="gpp_bad" size={12} />
                                    <span>Revoked</span>
                                  </span>
                                ) : skill.installed ? (
                                  <span className="plugin-status-pill is-success">
                                    <Icon name="check_circle" size={12} />
                                    <span>Installed</span>
                                  </span>
                                ) : null}
                              </div>
                            </div>
                          </div>

                          <p className="plugin-card__description">{skill.description}</p>

                          <div className="plugin-card__scopes">
                            <span className="plugin-scope-chip is-chapter">
                              <Icon name="source" size={13} />
                              <span>{skill.repo}</span>
                            </span>
                            <span className="plugin-scope-chip is-ui">
                              <Icon name="straighten" size={13} />
                              <span>{formatByteSize(skill.byteSize)}</span>
                            </span>
                            <span className="plugin-scope-chip is-sandbox">
                              <Icon name="commit" size={13} />
                              <span>{skill.commitSha.slice(0, 7)}</span>
                            </span>
                            {skill.fandom && (
                              <span className="plugin-scope-chip is-ui">
                                <Icon name="auto_stories" size={13} />
                                <span>{skill.fandom}</span>
                              </span>
                            )}
                          </div>

                          {skill.revoked && (
                            <div className="plugins-inline-banner is-danger" role="alert">
                              <Icon name="gpp_bad" size={16} />
                              <span className="plugins-inline-banner__text">
                                {skill.revocationAdvisoryId ?? "Advisory"}:{" "}
                                {skill.revocationReason ?? "Blocked globally."}
                              </span>
                              {skill.revocationAdvisoryId && (
                                <Button
                                  variant="outlined"
                                  size="sm"
                                  icon="open_in_new"
                                  onClick={() => openAdvisoryPage(skill.revocationAdvisoryId!)}
                                >
                                  View Advisory
                                </Button>
                              )}
                            </div>
                          )}

                          <div className="plugin-card__footer">
                            <span className="plugin-card__filename" title={skill.sha256}>
                              sha256: {skill.sha256.slice(0, 12)}
                            </span>
                            <div className="plugin-card__footer-actions">
                              <Button
                                variant="outlined"
                                size="sm"
                                icon="forum"
                                onClick={() => setSelectedDetail({ kind: "skill", id: skill.id })}
                              >
                                Details &amp; Comments
                              </Button>
                              <Button
                                variant="outlined"
                                size="sm"
                                icon="content_copy"
                                disabled={skill.revoked}
                                onClick={() =>
                                  void copyToClipboard(skill.installSpec).then(() =>
                                    notify(`Copied install spec for ${skill.slug}.`, "success"),
                                  )
                                }
                              >
                                Copy Spec
                              </Button>
                              <Button
                                variant="primary"
                                size="sm"
                                icon="verified_user"
                                disabled={
                                  skill.revoked ||
                                  catalogData?.skipRemoteScouring ||
                                  isBusy
                                }
                                title={
                                  catalogData?.skipRemoteScouring
                                    ? "Skipped in local fixture mode"
                                    : undefined
                                }
                                onClick={() => void handleInspectSingleSkill(skill)}
                              >
                                {catalogData?.skipRemoteScouring
                                  ? "Dummy Fixture"
                                  : isBusy
                                    ? "Checking..."
                                    : "Inspect & Install"}
                              </Button>
                            </div>
                          </div>
                        </article>
                      );
                    })}
                  </div>
                )
              ) : filteredPacks.length === 0 ? (
                <EmptyStateCard
                  icon="folder_zip"
                  title="No packs match your search"
                  description="Clear the search filter to browse indexed repository packs."
                  actionLabel="Clear Search"
                  actionIcon="close"
                  onAction={() => setSearchQuery("")}
                />
              ) : (
                <div className="plugins-catalog-grid">
                  {filteredPacks.map((pack) => {
                    const isBusy = inspectingKey === pack.repo;
                    return (
                      <article key={pack.repo} className="plugin-card">
                        <div className="plugin-card__header">
                          <div className="plugin-card__title-wrap">
                            <h2 className="plugin-card__name">
                              <button
                                type="button"
                                className="plugin-card__name-btn"
                                onClick={() => setSelectedDetail({ kind: "pack", repo: pack.repo })}
                              >
                                {pack.repo}
                              </button>
                            </h2>
                            <div className="plugin-card__meta">
                              <code className="plugin-card__version">{pack.releaseTag || pack.branch}</code>
                              <span className="plugin-card__dot" aria-hidden="true">
                                ·
                              </span>
                              <span className="plugin-card__author">
                                {pack.skillCount} skill(s) · ID {pack.ownerId}
                              </span>
                              {pack.revoked && (
                                <span className="plugin-status-pill is-danger">
                                  <Icon name="gpp_bad" size={12} />
                                  <span>Revoked</span>
                                </span>
                              )}
                            </div>
                          </div>
                        </div>

                        {pack.revoked ? (
                          <div className="plugins-inline-banner is-danger" role="alert">
                            <Icon name="gpp_bad" size={16} />
                            <span className="plugins-inline-banner__text">
                              {pack.revocationAdvisoryId ?? "Advisory"}:{" "}
                              {pack.revocationReason ?? "Pack blocked globally."}
                            </span>
                            {pack.revocationAdvisoryId && (
                              <Button
                                variant="outlined"
                                size="sm"
                                icon="open_in_new"
                                onClick={() => openAdvisoryPage(pack.revocationAdvisoryId!)}
                              >
                                View Advisory
                              </Button>
                            )}
                          </div>
                        ) : pack.blockedSkillCount > 0 ? (
                          <div className="plugins-inline-banner is-warning" role="status">
                            <Icon name="warning" size={16} />
                            <span className="plugins-inline-banner__text">
                              {pack.blockedSkillCount} skill(s) inside this pack are revoked.
                            </span>
                          </div>
                        ) : null}

                        <div className="plugin-card__footer">
                          <span className="plugin-card__filename">
                            Commit {pack.commitSha.slice(0, 7)}
                          </span>
                          <div className="plugin-card__footer-actions">
                            <Button
                              variant="outlined"
                              size="sm"
                              icon="forum"
                              onClick={() => setSelectedDetail({ kind: "pack", repo: pack.repo })}
                            >
                              Details &amp; Comments
                            </Button>
                            <Button
                              variant="outlined"
                              size="sm"
                              icon="content_copy"
                              disabled={pack.revoked}
                              onClick={() =>
                                void copyToClipboard(`https://github.com/${pack.repo}`).then(() =>
                                  notify(`Copied https://github.com/${pack.repo}`, "success"),
                                )
                              }
                            >
                              Copy Repo URL
                            </Button>
                            <Button
                              variant="primary"
                              size="sm"
                              icon="verified_user"
                              disabled={
                                pack.revoked ||
                                catalogData?.skipRemoteScouring ||
                                isBusy
                              }
                              onClick={() => void handleInspectPack(pack.repo, pack.ownerId)}
                            >
                              {catalogData?.skipRemoteScouring
                                ? "Dummy Fixture"
                                : isBusy
                                  ? "Scanning..."
                                  : "Inspect Pack"}
                            </Button>
                          </div>
                        </div>
                      </article>
                    );
                  })}
                </div>
              )}
            </div>
          )}
            </>
          )}
        </div>
      </div>

      <footer className="plugins-telemetry-bar" aria-label="Marketplace status">
        <div className="plugins-telemetry-bar__left">
          <span className="plugins-telemetry-bar__metric">
            <Icon name="storefront" size={14} />
            <span>
              {activeTab === "skills" && liveMarketplaceEnabled && catalogData
                ? `Catalog: ${formatSourceLabel(catalogData.catalogSource)} · Revocations: ${formatSourceLabel(catalogData.revocationsSource)}`
                : "Marketplace · Zero GitHub login needed to browse or install"}
            </span>
          </span>
        </div>
        <div className="plugins-telemetry-bar__right">
          <span className="plugins-telemetry-bar__ready">
            <Icon name="verified_user" size={14} />
            <span>Local Sandbox &amp; Skills Firewall Active</span>
          </span>
        </div>
      </footer>

      <RemoteSkillReviewModal
        open={remoteInspection !== null}
        inspection={remoteInspection}
        submitting={installingRemote}
        onClose={() => {
          if (!installingRemote) setRemoteInspection(null);
        }}
        onConfirm={(id, slugs, overwrite) => void handleInstallStaged(id, slugs, overwrite)}
      />
    </section>
  );
}
