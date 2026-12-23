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
  MarketplacePluginEntryDto,
  MizProjectAccountStatusDto,
  PluginsMarketplaceCatalogDto,
  RemoteSkillInspectionDto,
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
import { SelectField } from "../components/ui/SelectField";
import { EmptyStateCard, ErrorStateCard, LoadingStateCard } from "../components/ui/StateCards";
import type { PluginsScreenTab } from "./PluginsScreen";
import type { SkillsScreenTab } from "./SkillsScreen";
import "../styles/plugins.css";

export type MarketplaceTab = "plugins" | "skills";
type SkillsCatalogViewMode = "skills" | "packs";
type PluginSortMode = "newest" | "repo" | "author";
type SkillSortMode = "title" | "author" | "size";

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
  const pluginSearchId = useId();
  const pluginCategoryId = useId();
  const pluginAuthorId = useId();
  const pluginVerdictId = useId();
  const pluginSortId = useId();

  const searchInputId = useId();
  const fandomSelectId = useId();
  const skillAuthorSelectId = useId();
  const skillStatusSelectId = useId();
  const skillSortSelectId = useId();

  const [activeTab, setActiveTab] = useState<MarketplaceTab>(initialTab);

  // Plugins catalog & adaptive filters
  const [pluginsCatalog, setPluginsCatalog] = useState<PluginsMarketplaceCatalogDto | null>(null);
  const [pluginsLoading, setPluginsLoading] = useState(false);
  const [pluginsLoadError, setPluginsLoadError] = useState<string | null>(null);
  const [pluginFiltersOpen, setPluginFiltersOpen] = useState(false);
  const [pluginSearch, setPluginSearch] = useState("");
  const [pluginCategory, setPluginCategory] = useState("all");
  const [pluginAuthor, setPluginAuthor] = useState("all");
  const [pluginVerdict, setPluginVerdict] = useState("all");
  const [pluginTag, setPluginTag] = useState<string | null>(null);
  const [pluginSort, setPluginSort] = useState<PluginSortMode>("newest");

  // Skills catalog & adaptive filters
  const [catalogViewMode, setCatalogViewMode] = useState<SkillsCatalogViewMode>("skills");
  const [catalogData, setCatalogData] = useState<SkillsMarketplaceCatalogDto | null>(null);
  const [catalogLoading, setCatalogLoading] = useState(false);
  const [catalogLoadError, setCatalogLoadError] = useState<string | null>(null);
  const [skillFiltersOpen, setSkillFiltersOpen] = useState(false);
  const [selectedDetail, setSelectedDetail] = useState<
    | { kind: "skill"; id: string }
    | { kind: "pack"; repo: string }
    | null
  >(null);
  const [searchQuery, setSearchQuery] = useState("");
  const [selectedFandom, setSelectedFandom] = useState("all");
  const [selectedSkillAuthor, setSelectedSkillAuthor] = useState("all");
  const [selectedSkillStatus, setSelectedSkillStatus] = useState("all");
  const [selectedSkillSort, setSelectedSkillSort] = useState<SkillSortMode>("title");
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

  const loadPluginsCatalog = useCallback(async () => {
    setPluginsLoading(true);
    setPluginsLoadError(null);
    try {
      const data = await api.fetchPluginsMarketplaceCatalog();
      setPluginsCatalog(data);
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setPluginsLoadError(message || "Failed loading plugins marketplace index.");
    } finally {
      setPluginsLoading(false);
    }
  }, []);

  const loadCatalog = useCallback(async () => {
    if (!liveMarketplaceEnabled) return;
    setCatalogLoading(true);
    setCatalogLoadError(null);
    try {
      const data = await api.fetchSkillsMarketplaceCatalog(false);
      setCatalogData(data);
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setCatalogLoadError(message || "Failed loading marketplace catalog.");
    } finally {
      setCatalogLoading(false);
    }
  }, [liveMarketplaceEnabled]);

  useEffect(() => {
    if (activeTab === "plugins") {
      void loadPluginsCatalog();
    } else if (activeTab === "skills" && liveMarketplaceEnabled) {
      void loadCatalog();
    }
  }, [activeTab, liveMarketplaceEnabled, loadPluginsCatalog, loadCatalog]);

  const openPortalPath = useCallback(
    (path: string) => {
      void api.openMarketplacePortalUrl(path).catch((err) => {
        const message = err instanceof Error ? err.message : String(err);
        notify(message, "warning");
      });
    },
    [notify],
  );

  const openAdvisoryPage = useCallback(
    (advisoryId: string) => {
      openPortalPath(`/advisories/${encodeURIComponent(advisoryId)}`);
    },
    [openPortalPath],
  );

  // Plugin adaptive filter facets derived strictly from fetched index data
  const pluginFacets = useMemo(() => {
    const list = pluginsCatalog?.plugins ?? [];
    const categories = new Set<string>();
    const authors = new Set<string>();
    const verdicts = new Set<string>();
    const tags = new Set<string>();
    for (const p of list) {
      if (p.category) categories.add(p.category);
      if (p.submitterLogin) authors.add(p.submitterLogin);
      if (p.auditVerdict) verdicts.add(p.auditVerdict);
      for (const t of p.tags ?? []) {
        if (t) tags.add(t);
      }
    }
    return {
      categories: Array.from(categories).sort(),
      authors: Array.from(authors).sort((a, b) => a.localeCompare(b)),
      verdicts: Array.from(verdicts).sort(),
      tags: Array.from(tags).sort(),
    };
  }, [pluginsCatalog]);

  const activePluginFilterCount = useMemo(() => {
    let count = 0;
    if (pluginCategory !== "all") count += 1;
    if (pluginAuthor !== "all") count += 1;
    if (pluginVerdict !== "all") count += 1;
    if (pluginTag !== null) count += 1;
    if (pluginSort !== "newest") count += 1;
    return count;
  }, [pluginCategory, pluginAuthor, pluginVerdict, pluginTag, pluginSort]);

  const filteredPlugins = useMemo<MarketplacePluginEntryDto[]>(() => {
    const list = pluginsCatalog?.plugins ?? [];
    const q = pluginSearch.trim().toLowerCase();
    const filtered = list.filter((p) => {
      if (pluginCategory !== "all" && p.category !== pluginCategory) return false;
      if (pluginAuthor !== "all" && p.submitterLogin !== pluginAuthor) return false;
      if (pluginVerdict !== "all" && p.auditVerdict !== pluginVerdict) return false;
      if (pluginTag && !(p.tags ?? []).includes(pluginTag)) return false;
      if (!q) return true;
      const hay = `${p.repo} ${p.submitterLogin} ${p.category} ${p.description} ${p.releaseTag} ${(p.tags ?? []).join(" ")}`.toLowerCase();
      return hay.includes(q);
    });
    const sorted = [...filtered];
    if (pluginSort === "repo") {
      sorted.sort((a, b) => a.repo.localeCompare(b.repo));
    } else if (pluginSort === "author") {
      sorted.sort((a, b) => a.submitterLogin.localeCompare(b.submitterLogin));
    } else {
      sorted.sort((a, b) => (b.submittedAt || "").localeCompare(a.submittedAt || ""));
    }
    return sorted;
  }, [pluginsCatalog, pluginSearch, pluginCategory, pluginAuthor, pluginVerdict, pluginTag, pluginSort]);

  const clearPluginFilters = () => {
    setPluginSearch("");
    setPluginCategory("all");
    setPluginAuthor("all");
    setPluginVerdict("all");
    setPluginTag(null);
    setPluginSort("newest");
  };

  // Skills adaptive filter facets derived strictly from fetched catalog data
  const fandomOptions = useMemo(() => {
    const set = new Set<string>();
    for (const s of catalogData?.skills ?? []) {
      if (s.fandom) set.add(s.fandom);
    }
    return Array.from(set).sort();
  }, [catalogData]);

  const skillAuthorOptions = useMemo(() => {
    const set = new Set<string>();
    for (const s of catalogData?.skills ?? []) {
      if (s.author) set.add(s.author);
    }
    for (const p of catalogData?.packs ?? []) {
      if (p.owner) set.add(p.owner);
    }
    return Array.from(set).sort((a, b) => a.localeCompare(b));
  }, [catalogData]);

  const hasInstalledSkill = useMemo(
    () => (catalogData?.skills ?? []).some((s) => s.installed),
    [catalogData],
  );

  const tagOptions = useMemo(() => {
    const set = new Set<string>();
    for (const s of catalogData?.skills ?? []) {
      for (const tag of s.tags) {
        if (tag) set.add(tag);
      }
    }
    return Array.from(set).sort();
  }, [catalogData]);

  const activeSkillFilterCount = useMemo(() => {
    let count = 0;
    if (selectedFandom !== "all") count += 1;
    if (selectedSkillAuthor !== "all") count += 1;
    if (selectedSkillStatus !== "all") count += 1;
    if (selectedTag !== null) count += 1;
    if (selectedSkillSort !== "title") count += 1;
    return count;
  }, [selectedFandom, selectedSkillAuthor, selectedSkillStatus, selectedTag, selectedSkillSort]);

  const clearSkillFilters = () => {
    setSearchQuery("");
    setSelectedFandom("all");
    setSelectedSkillAuthor("all");
    setSelectedSkillStatus("all");
    setSelectedSkillSort("title");
    setSelectedTag(null);
  };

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
    return null;
  }, [selectedDetail, catalogData]);

  const filteredSkills = useMemo(() => {
    const list = catalogData?.skills ?? [];
    const q = searchQuery.trim().toLowerCase();
    const filtered = list.filter((s) => {
      if (selectedFandom !== "all" && (s.fandom ?? "") !== selectedFandom) return false;
      if (selectedSkillAuthor !== "all" && s.author !== selectedSkillAuthor) return false;
      if (selectedSkillStatus === "installed" && !s.installed) return false;
      if (selectedSkillStatus === "available" && s.installed) return false;
      if (selectedTag && !s.tags.includes(selectedTag)) return false;
      if (!q) return true;
      const hay = `${s.title} ${s.slug} ${s.author} ${s.repo} ${s.description} ${s.tags.join(" ")} ${s.fandom ?? ""}`.toLowerCase();
      return hay.includes(q);
    });
    const sorted = [...filtered];
    if (selectedSkillSort === "author") {
      sorted.sort((a, b) => a.author.localeCompare(b.author) || a.title.localeCompare(b.title));
    } else if (selectedSkillSort === "size") {
      sorted.sort((a, b) => a.byteSize - b.byteSize);
    } else {
      sorted.sort((a, b) => a.title.localeCompare(b.title));
    }
    return sorted;
  }, [
    catalogData,
    searchQuery,
    selectedFandom,
    selectedSkillAuthor,
    selectedSkillStatus,
    selectedSkillSort,
    selectedTag,
  ]);

  const filteredPacks = useMemo(() => {
    const list = catalogData?.packs ?? [];
    const q = searchQuery.trim().toLowerCase();
    return list.filter((p) => {
      if (selectedSkillAuthor !== "all" && p.owner !== selectedSkillAuthor) return false;
      if (!q) return true;
      const hay = `${p.repo} ${p.owner} ${p.releaseTag || p.branch} ${p.skillIds.join(" ")}`.toLowerCase();
      return hay.includes(q);
    });
  }, [catalogData, searchQuery, selectedSkillAuthor]);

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

  const isAnyLoading = activeTab === "plugins" ? pluginsLoading : catalogLoading;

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
            {isAnyLoading && (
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
              portalUrl={catalogData?.webPortalUrl ?? "https://mizproject.bluepearl394.workers.dev"}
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
                        Bundled sample plugins live under Plugins &gt; Samples rather than the online Marketplace.
                      </p>
                    </div>
                  </div>

                  <div className="marketplace-toolbar">
                    <div className="marketplace-toolbar__left">
                      <div className="plugins-search">
                        <label htmlFor={pluginSearchId} className="sr-only">
                          Search plugins
                        </label>
                        <Icon name="search" size={16} className="plugins-search__icon" />
                        <input
                          id={pluginSearchId}
                          type="search"
                          className="plugins-search__input"
                          placeholder="Search plugins, authors, categories, or tags..."
                          value={pluginSearch}
                          onChange={(e) => setPluginSearch(e.target.value)}
                        />
                      </div>

                      <Button
                        variant={pluginFiltersOpen || activePluginFilterCount > 0 ? "tonal" : "outlined"}
                        size="sm"
                        icon="tune"
                        aria-expanded={pluginFiltersOpen}
                        onClick={() => setPluginFiltersOpen((prev) => !prev)}
                      >
                        Filters
                        {activePluginFilterCount > 0 && (
                          <span className="marketplace-filter-badge">{activePluginFilterCount}</span>
                        )}
                      </Button>
                    </div>

                    <div className="marketplace-toolbar__actions">
                      <Button
                        variant="outlined"
                        size="sm"
                        icon="refresh"
                        disabled={pluginsLoading}
                        onClick={() => void loadPluginsCatalog()}
                      >
                        Refresh
                      </Button>
                      <Button
                        variant="outlined"
                        size="sm"
                        icon="open_in_new"
                        onClick={() => openPortalPath("/plugins/submit")}
                      >
                        Submit Plugin
                      </Button>
                    </div>
                  </div>

                  {pluginFiltersOpen && (
                    <section
                      className="marketplace-filters-panel"
                      aria-label="Plugin marketplace filters"
                    >
                      <div className="marketplace-filters-panel__head">
                        <span className="marketplace-filters-panel__title">
                          Adaptive Plugin Filters
                        </span>
                        {activePluginFilterCount > 0 && (
                          <Button variant="text" size="sm" icon="close" onClick={clearPluginFilters}>
                            Reset Filters
                          </Button>
                        )}
                      </div>

                      {(pluginsCatalog?.plugins.length ?? 0) === 0 ? (
                        <p className="marketplace-filters-note">
                          No filter facets available yet. Filters adapt automatically as plugins are published to the index.
                        </p>
                      ) : (
                        <>
                          <div className="marketplace-filters-grid">
                            {pluginFacets.categories.length > 0 && (
                              <SelectField
                                id={pluginCategoryId}
                                label="Category"
                                value={pluginCategory}
                                onChange={setPluginCategory}
                                options={[
                                  { value: "all", label: "All categories" },
                                  ...pluginFacets.categories.map((c) => ({ value: c, label: c })),
                                ]}
                              />
                            )}
                            {pluginFacets.authors.length > 0 && (
                              <SelectField
                                id={pluginAuthorId}
                                label="Author"
                                value={pluginAuthor}
                                onChange={setPluginAuthor}
                                options={[
                                  { value: "all", label: "All authors" },
                                  ...pluginFacets.authors.map((a) => ({ value: a, label: a })),
                                ]}
                              />
                            )}
                            {pluginFacets.verdicts.length > 0 && (
                              <SelectField
                                id={pluginVerdictId}
                                label="Audit Verdict"
                                value={pluginVerdict}
                                onChange={setPluginVerdict}
                                options={[
                                  { value: "all", label: "All verdicts" },
                                  ...pluginFacets.verdicts.map((v) => ({ value: v, label: v })),
                                ]}
                              />
                            )}
                            <SelectField
                              id={pluginSortId}
                              label="Sort"
                              value={pluginSort}
                              onChange={(v) => setPluginSort(v as PluginSortMode)}
                              options={[
                                { value: "newest", label: "Newest" },
                                { value: "repo", label: "Repository A-Z" },
                                { value: "author", label: "Author A-Z" },
                              ]}
                            />
                          </div>

                          {pluginFacets.tags.length > 0 && (
                            <div className="marketplace-tag-row" role="group" aria-label="Filter plugins by tag">
                              <button
                                type="button"
                                className={`marketplace-tag-chip${pluginTag === null ? " is-active" : ""}`}
                                onClick={() => setPluginTag(null)}
                              >
                                All tags
                              </button>
                              {pluginFacets.tags.map((tag) => (
                                <button
                                  key={tag}
                                  type="button"
                                  className={`marketplace-tag-chip${pluginTag === tag ? " is-active" : ""}`}
                                  onClick={() => setPluginTag((prev) => (prev === tag ? null : tag))}
                                >
                                  {tag}
                                </button>
                              ))}
                            </div>
                          )}
                        </>
                      )}
                    </section>
                  )}

                  {pluginsLoading && !pluginsCatalog ? (
                    <LoadingStateCard
                      title="Loading Plugins Marketplace index..."
                      detail="Fetching verified plugins.json metadata and revocation advisories."
                    />
                  ) : pluginsLoadError && !pluginsCatalog ? (
                    <ErrorStateCard
                      title="Could not load plugins index"
                      cause={pluginsLoadError}
                      retryLabel="Retry"
                      onRetry={() => void loadPluginsCatalog()}
                    />
                  ) : pluginsCatalog?.error && pluginsCatalog.plugins.length === 0 ? (
                    <ErrorStateCard
                      title="Plugins index unavailable"
                      cause={pluginsCatalog.error}
                      retryLabel="Retry"
                      onRetry={() => void loadPluginsCatalog()}
                    />
                  ) : (pluginsCatalog?.plugins.length ?? 0) === 0 ? (
                    <EmptyStateCard
                      icon="storefront"
                      title="No plugins available yet"
                      description="There are no published .er plugins in the marketplace index yet. Browse bundled samples in Plugins > Samples, manage installed plugins, or submit a verified plugin repository."
                      actionLabel="Submit Plugin"
                      actionIcon="open_in_new"
                      onAction={() => openPortalPath("/plugins/submit")}
                      secondaryLabel="Browse Bundled Samples"
                      onSecondary={() => onOpenPlugins("samples")}
                    />
                  ) : filteredPlugins.length === 0 ? (
                    <EmptyStateCard
                      icon="filter_alt_off"
                      title="No plugins match your filters"
                      description="Clear your search or filter selections to browse all published plugins, or submit a new plugin repository."
                      actionLabel="Clear Filters"
                      actionIcon="close"
                      onAction={clearPluginFilters}
                      secondaryLabel="Submit Plugin"
                      onSecondary={() => openPortalPath("/plugins/submit")}
                    />
                  ) : (
                    <div className="plugins-catalog-grid">
                      {filteredPlugins.map((plugin) => (
                        <article key={plugin.repo} className="plugin-card">
                          <div className="plugin-card__header">
                            <div className="plugin-card__title-wrap">
                              <h2 className="plugin-card__name">{plugin.repo}</h2>
                              <div className="plugin-card__meta">
                                {plugin.releaseTag && (
                                  <code className="plugin-card__version">{plugin.releaseTag}</code>
                                )}
                                {plugin.submitterLogin && (
                                  <>
                                    <span className="plugin-card__dot" aria-hidden="true">
                                      ·
                                    </span>
                                    <span className="plugin-card__author">
                                      @{plugin.submitterLogin}
                                    </span>
                                  </>
                                )}
                                {plugin.revoked ? (
                                  <span className="plugin-status-pill is-danger">
                                    <Icon name="gpp_bad" size={12} />
                                    <span>Revoked</span>
                                  </span>
                                ) : plugin.auditVerdict ? (
                                  <span className="plugin-status-pill is-success">
                                    <Icon name="verified_user" size={12} />
                                    <span>{plugin.auditVerdict}</span>
                                  </span>
                                ) : null}
                              </div>
                            </div>
                          </div>

                          <p className="plugin-card__description">
                            {plugin.description || "Community-submitted Ensemble .er plugin repository."}
                          </p>

                          <div className="plugin-card__scopes">
                            {plugin.category && (
                              <span className="plugin-scope-chip is-ui">
                                <Icon name="category" size={13} />
                                <span>{plugin.category}</span>
                              </span>
                            )}
                            {(plugin.tags ?? []).map((tag) => (
                              <span key={tag} className="plugin-scope-chip is-chapter">
                                <span>{tag}</span>
                              </span>
                            ))}
                          </div>

                          {plugin.revoked && (
                            <div className="plugins-inline-banner is-danger" role="alert">
                              <Icon name="gpp_bad" size={16} />
                              <span className="plugins-inline-banner__text">
                                {plugin.revocationAdvisoryId ?? "Advisory"}:{" "}
                                {plugin.revocationReason ?? "Blocked globally."}
                              </span>
                              {plugin.revocationAdvisoryId && (
                                <Button
                                  variant="outlined"
                                  size="sm"
                                  icon="open_in_new"
                                  onClick={() => openAdvisoryPage(plugin.revocationAdvisoryId!)}
                                >
                                  View Advisory
                                </Button>
                              )}
                            </div>
                          )}

                          <div className="plugin-card__footer">
                            <span className="plugin-card__filename">
                              {plugin.assets.length > 0 ? `${plugin.assets.length} release asset(s)` : ".er plugin"}
                            </span>
                            <div className="plugin-card__footer-actions">
                              <Button
                                variant="outlined"
                                size="sm"
                                icon="content_copy"
                                disabled={plugin.revoked}
                                onClick={() =>
                                  void copyToClipboard(
                                    plugin.repoUrl || `https://github.com/${plugin.repo}`,
                                  ).then(() =>
                                    notify(`Copied repository link for ${plugin.repo}.`, "success"),
                                  )
                                }
                              >
                                Copy Repo URL
                              </Button>
                              <Button
                                variant="primary"
                                size="sm"
                                icon="open_in_new"
                                onClick={() => openPortalPath("/plugins")}
                              >
                                View on Portal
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

                  <EmptyStateCard
                    icon="science"
                    title="Live Skills Marketplace is behind Experimental Flags"
                    description="Enable Live Skills Marketplace Catalog inside Settings > Flags to browse catalog.json and revocations.json feeds. Bundled offline skills remain available right now."
                    actionLabel="Open Settings > Flags"
                    actionIcon="science"
                    onAction={onOpenSettingsFlags}
                    secondaryLabel="View Bundled Offline Skills"
                    onSecondary={() => onOpenSkills("bundled")}
                  />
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
                        onClick={() => openPortalPath("/advisories")}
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

                      <Button
                        variant={skillFiltersOpen || activeSkillFilterCount > 0 ? "tonal" : "outlined"}
                        size="sm"
                        icon="tune"
                        aria-expanded={skillFiltersOpen}
                        onClick={() => setSkillFiltersOpen((prev) => !prev)}
                      >
                        Filters
                        {activeSkillFilterCount > 0 && (
                          <span className="marketplace-filter-badge">{activeSkillFilterCount}</span>
                        )}
                      </Button>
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
                        onClick={() => openPortalPath("/submit")}
                      >
                        Submit Repo
                      </Button>
                    </div>
                  </div>

                  {skillFiltersOpen && (
                    <section
                      className="marketplace-filters-panel"
                      aria-label="Skills marketplace filters"
                    >
                      <div className="marketplace-filters-panel__head">
                        <span className="marketplace-filters-panel__title">
                          Adaptive Skills Filters
                        </span>
                        {activeSkillFilterCount > 0 && (
                          <Button variant="text" size="sm" icon="close" onClick={clearSkillFilters}>
                            Reset Filters
                          </Button>
                        )}
                      </div>

                      {(catalogData?.skills.length ?? 0) === 0 && (catalogData?.packs.length ?? 0) === 0 ? (
                        <p className="marketplace-filters-note">
                          No filter facets available yet. Filters adapt automatically once community skills are published.
                        </p>
                      ) : (
                        <>
                          <div className="marketplace-filters-grid">
                            {catalogViewMode === "skills" && fandomOptions.length > 0 && (
                              <SelectField
                                id={fandomSelectId}
                                label="Fandom"
                                value={selectedFandom}
                                onChange={setSelectedFandom}
                                options={[
                                  { value: "all", label: "All fandoms" },
                                  ...fandomOptions.map((fandom) => ({ value: fandom, label: fandom })),
                                ]}
                              />
                            )}
                            {skillAuthorOptions.length > 0 && (
                              <SelectField
                                id={skillAuthorSelectId}
                                label="Author"
                                value={selectedSkillAuthor}
                                onChange={setSelectedSkillAuthor}
                                options={[
                                  { value: "all", label: "All authors" },
                                  ...skillAuthorOptions.map((a) => ({ value: a, label: a })),
                                ]}
                              />
                            )}
                            {catalogViewMode === "skills" && hasInstalledSkill && (
                              <SelectField
                                id={skillStatusSelectId}
                                label="Status"
                                value={selectedSkillStatus}
                                onChange={setSelectedSkillStatus}
                                options={[
                                  { value: "all", label: "All statuses" },
                                  { value: "installed", label: "Installed" },
                                  { value: "available", label: "Not installed" },
                                ]}
                              />
                            )}
                            {catalogViewMode === "skills" && (
                              <SelectField
                                id={skillSortSelectId}
                                label="Sort"
                                value={selectedSkillSort}
                                onChange={(v) => setSelectedSkillSort(v as SkillSortMode)}
                                options={[
                                  { value: "title", label: "Title A-Z" },
                                  { value: "author", label: "Author A-Z" },
                                  { value: "size", label: "Size (smallest first)" },
                                ]}
                              />
                            )}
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
                        </>
                      )}
                    </section>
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
                    (catalogData?.skills.length ?? 0) === 0 ? (
                      <EmptyStateCard
                        icon="menu_book"
                        title="No skills available yet"
                        description="There are no community skills published in the marketplace index yet. Browse bundled offline skills or submit a verified skill repository on the web portal."
                        actionLabel="Submit Skill Repository"
                        actionIcon="open_in_new"
                        onAction={() => openPortalPath("/submit")}
                        secondaryLabel="Browse Bundled Skills"
                        onSecondary={() => onOpenSkills("bundled")}
                      />
                    ) : filteredSkills.length === 0 ? (
                      <EmptyStateCard
                        icon="filter_alt_off"
                        title="No skills match your filters"
                        description="Clear the search box, fandom, author, or tag filters to inspect all indexed entries."
                        actionLabel="Clear Filters"
                        actionIcon="close"
                        onAction={clearSkillFilters}
                        secondaryLabel="Submit Skill Repository"
                        onSecondary={() => openPortalPath("/submit")}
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
                  ) : (catalogData?.packs.length ?? 0) === 0 ? (
                    <EmptyStateCard
                      icon="folder_zip"
                      title="No skill packs available yet"
                      description="There are no repository packs published in the marketplace index yet. Submit a verified skill repository to list a pack."
                      actionLabel="Submit Skill Repository"
                      actionIcon="open_in_new"
                      onAction={() => openPortalPath("/submit")}
                      secondaryLabel="Browse Bundled Skills"
                      onSecondary={() => onOpenSkills("bundled")}
                    />
                  ) : filteredPacks.length === 0 ? (
                    <EmptyStateCard
                      icon="filter_alt_off"
                      title="No packs match your filters"
                      description="Clear the search or author filter to browse all indexed repository packs."
                      actionLabel="Clear Filters"
                      actionIcon="close"
                      onAction={clearSkillFilters}
                      secondaryLabel="Submit Skill Repository"
                      onSecondary={() => openPortalPath("/submit")}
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
              {activeTab === "plugins" && pluginsCatalog
                ? `Plugins index: ${formatSourceLabel(pluginsCatalog.source)}`
                : activeTab === "skills" && liveMarketplaceEnabled && catalogData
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
