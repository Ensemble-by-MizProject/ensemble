import {
  useCallback,
  useEffect,
  useId,
  useMemo,
  useState,
  type KeyboardEvent,
} from "react";
import { useI18n } from "../i18n";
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
  initialSearch?: string;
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

function formatSourceLabel(source: string, t: ReturnType<typeof useI18n>["t"]): string {
  switch (source) {
    case "primary":
      return t("marketplace.source.primary");
    case "primary-304":
      return t("marketplace.source.primary304");
    case "fallback":
      return t("marketplace.source.fallback");
    case "fallback-304":
      return t("marketplace.source.fallback304");
    case "local":
      return t("marketplace.source.local");
    case "local-304":
      return t("marketplace.source.local304");
    case "cache":
      return t("marketplace.source.cache");
    default:
      return t("marketplace.source.unavailable");
  }
}

export function MarketplaceScreen({
  onBack,
  showHeaderBack = true,
  initialSearch = "",
  initialTab = "plugins",
  settings,
  onOpenPlugins,
  onOpenSkills,
  onOpenSettingsFlags,
  onNotify,
  accountStatus,
}: MarketplaceScreenProps) {
  const { t } = useI18n();
  const tablistId = useId();
  const pluginSearchId = useId();
  const pluginCategoryId = useId();
  const pluginAuthorId = useId();
  const pluginVerdictId = useId();
  const pluginSortId = useId();

  const searchInputId = useId();
  const skillCategorySelectId = useId();
  const skillSubcategorySelectId = useId();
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
  const [pluginSearch, setPluginSearch] = useState(initialTab === "plugins" ? initialSearch : "");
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
  const [searchQuery, setSearchQuery] = useState(initialTab === "skills" ? initialSearch : "");
  const [selectedSkillCategory, setSelectedSkillCategory] = useState("all");
  const [selectedSkillSubcategory, setSelectedSkillSubcategory] = useState("all");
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
      setPluginsLoadError(message || t("marketplace.err.pluginsIndex"));
    } finally {
      setPluginsLoading(false);
    }
  }, [t]);

  const loadCatalog = useCallback(async () => {
    if (!liveMarketplaceEnabled) return;
    setCatalogLoading(true);
    setCatalogLoadError(null);
    try {
      const data = await api.fetchSkillsMarketplaceCatalog(false);
      setCatalogData(data);
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setCatalogLoadError(message || t("marketplace.err.skillsCatalog"));
    } finally {
      setCatalogLoading(false);
    }
  }, [liveMarketplaceEnabled, t]);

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
  const skillCategoryOptions = useMemo(() => {
    const set = new Set<string>();
    for (const s of catalogData?.skills ?? []) {
      if (s.category) set.add(s.category);
    }
    return Array.from(set).sort();
  }, [catalogData]);

  const skillSubcategoryOptions = useMemo(() => {
    const set = new Set<string>();
    for (const s of catalogData?.skills ?? []) {
      if (selectedSkillCategory !== "all" && (s.category ?? "") !== selectedSkillCategory) {
        continue;
      }
      if (s.subcategory) set.add(s.subcategory);
    }
    return Array.from(set).sort();
  }, [catalogData, selectedSkillCategory]);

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
    if (selectedSkillCategory !== "all") count += 1;
    if (selectedSkillSubcategory !== "all") count += 1;
    if (selectedFandom !== "all") count += 1;
    if (selectedSkillAuthor !== "all") count += 1;
    if (selectedSkillStatus !== "all") count += 1;
    if (selectedTag !== null) count += 1;
    if (selectedSkillSort !== "title") count += 1;
    return count;
  }, [
    selectedSkillCategory,
    selectedSkillSubcategory,
    selectedFandom,
    selectedSkillAuthor,
    selectedSkillStatus,
    selectedTag,
    selectedSkillSort,
  ]);

  const clearSkillFilters = () => {
    setSearchQuery("");
    setSelectedSkillCategory("all");
    setSelectedSkillSubcategory("all");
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
      if (selectedSkillCategory !== "all" && (s.category ?? "") !== selectedSkillCategory) {
        return false;
      }
      if (
        selectedSkillSubcategory !== "all" &&
        (s.subcategory ?? "") !== selectedSkillSubcategory
      ) {
        return false;
      }
      if (selectedFandom !== "all" && (s.fandom ?? "") !== selectedFandom) return false;
      if (selectedSkillAuthor !== "all" && s.author !== selectedSkillAuthor) return false;
      if (selectedSkillStatus === "installed" && !s.installed) return false;
      if (selectedSkillStatus === "available" && s.installed) return false;
      if (selectedTag && !s.tags.includes(selectedTag)) return false;
      if (!q) return true;
      const hay = `${s.title} ${s.slug} ${s.author} ${s.repo} ${s.description} ${s.category ?? ""} ${s.subcategory ?? ""} ${s.tags.join(" ")} ${s.fandom ?? ""}`.toLowerCase();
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
    selectedSkillCategory,
    selectedSkillSubcategory,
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
        notify(
          t("marketplace.toast.installedRemote", { slugs: res.installedSlugs.join(", ") }),
          "success",
        );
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
    { id: "plugins", label: t("marketplace.tab.plugins"), icon: "extension" },
    { id: "skills", label: t("marketplace.tab.skills"), icon: "menu_book" },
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
    <section className="plugins-screen" aria-label={t("marketplace.ariaLabel")}>
      <header className="plugins-header">
        <div className="plugins-header__top">
          <div className="plugins-header__title-row">
            {onBack && showHeaderBack && (
              <Button variant="text" size="sm" icon="arrow_back" onClick={onBack}>
                {t("marketplace.back")}
              </Button>
            )}
            <div className="plugins-header__heading-group">
              <h1 className="plugins-header__title">{t("marketplace.title")}</h1>
              <p className="plugins-header__subtitle">
                {t("marketplace.subtitle")}
              </p>
            </div>
          </div>

          <div className="plugins-header__actions">
            {isAnyLoading && (
              <M3LoadingIndicator
                size="compact"
                contained={false}
                label={t("marketplace.syncing")}
              />
            )}

            <Button
              variant="outlined"
              size="sm"
              icon="extension"
              onClick={() => onOpenPlugins("installed")}
            >
              {t("marketplace.managePlugins")}
            </Button>

            <Button
              variant="outlined"
              size="sm"
              icon="menu_book"
              onClick={() => onOpenSkills("bundled")}
            >
              {t("marketplace.manageSkills")}
            </Button>

            <ContextualPillPopover
              icon="verified_user"
              label={
                activeTab === "plugins"
                  ? t("marketplace.popover.labelPlugins")
                  : t("marketplace.popover.labelSkills")
              }
              statusTone="success"
              title={
                activeTab === "plugins"
                  ? t("marketplace.popover.titlePlugins")
                  : t("marketplace.popover.titleSkills")
              }
              statusText={
                activeTab === "plugins"
                  ? t("marketplace.popover.textPlugins")
                  : t("marketplace.popover.textSkills")
              }
              statusSubtext={t("marketplace.popover.subtext")}
              actions={[
                {
                  id: "mkt-manage-plugins",
                  label: t("marketplace.popover.actionPlugins"),
                  icon: "extension",
                  onSelect: () => onOpenPlugins("installed"),
                },
                {
                  id: "mkt-manage-skills",
                  label: t("marketplace.popover.actionSkills"),
                  icon: "menu_book",
                  onSelect: () => onOpenSkills("bundled"),
                },
                {
                  id: "mkt-open-flags",
                  label: t("marketplace.popover.actionFlags"),
                  icon: "science",
                  onSelect: onOpenSettingsFlags,
                },
              ]}
            />
          </div>
        </div>

        <div className="plugins-header__controls">
          <div id={tablistId} className="plugins-tabs" role="tablist" aria-label={t("marketplace.tabsAria")}>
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
                  <div
                    className="plugins-security-banner"
                    role="note"
                    aria-label={t("marketplace.plugins.bannerAria")}
                  >
                    <div className="plugins-security-banner__icon">
                      <Icon name="shield" size={20} />
                    </div>
                    <div className="plugins-security-banner__body">
                      <div className="plugins-security-banner__title">
                        {t("marketplace.plugins.bannerTitle")}
                      </div>
                      <p className="plugins-security-banner__text">
                        {t("marketplace.plugins.bannerPrefix")} <code>.er</code>{" "}
                        {t("marketplace.plugins.bannerMid")}{" "}
                        <code>#![forbid(unsafe_code)]</code>{" "}
                        {t("marketplace.plugins.bannerSuffix")}
                      </p>
                    </div>
                  </div>

                  <div className="marketplace-toolbar">
                    <div className="marketplace-toolbar__left">
                      <div className="plugins-search">
                        <label htmlFor={pluginSearchId} className="sr-only">
                          {t("marketplace.plugins.searchLabel")}
                        </label>
                        <Icon name="search" size={16} className="plugins-search__icon" />
                        <input
                          id={pluginSearchId}
                          type="search"
                          className="plugins-search__input"
                          placeholder={t("marketplace.plugins.searchPlaceholder")}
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
                        {t("marketplace.filtersBtn")}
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
                        {t("marketplace.refreshBtn")}
                      </Button>
                      <Button
                        variant="outlined"
                        size="sm"
                        icon="open_in_new"
                        onClick={() => openPortalPath("/plugins/submit")}
                      >
                        {t("marketplace.submitPlugin")}
                      </Button>
                    </div>
                  </div>

                  {pluginFiltersOpen && (
                    <section
                      className="marketplace-filters-panel"
                      aria-label={t("marketplace.plugins.filtersAria")}
                    >
                      <div className="marketplace-filters-panel__head">
                        <span className="marketplace-filters-panel__title">
                          {t("marketplace.plugins.filtersTitle")}
                        </span>
                        {activePluginFilterCount > 0 && (
                          <Button variant="text" size="sm" icon="close" onClick={clearPluginFilters}>
                            {t("marketplace.resetFilters")}
                          </Button>
                        )}
                      </div>

                      {(pluginsCatalog?.plugins.length ?? 0) === 0 ? (
                        <p className="marketplace-filters-note">
                          {t("marketplace.plugins.noFacets")}
                        </p>
                      ) : (
                        <>
                          <div className="marketplace-filters-grid">
                            {pluginFacets.categories.length > 0 && (
                              <SelectField
                                id={pluginCategoryId}
                                label={t("marketplace.filter.category")}
                                value={pluginCategory}
                                onChange={setPluginCategory}
                                options={[
                                  { value: "all", label: t("marketplace.filter.allCategories") },
                                  ...pluginFacets.categories.map((c) => ({ value: c, label: c })),
                                ]}
                              />
                            )}
                            {pluginFacets.authors.length > 0 && (
                              <SelectField
                                id={pluginAuthorId}
                                label={t("marketplace.filter.author")}
                                value={pluginAuthor}
                                onChange={setPluginAuthor}
                                options={[
                                  { value: "all", label: t("marketplace.filter.allAuthors") },
                                  ...pluginFacets.authors.map((a) => ({ value: a, label: a })),
                                ]}
                              />
                            )}
                            {pluginFacets.verdicts.length > 0 && (
                              <SelectField
                                id={pluginVerdictId}
                                label={t("marketplace.filter.verdict")}
                                value={pluginVerdict}
                                onChange={setPluginVerdict}
                                options={[
                                  { value: "all", label: t("marketplace.filter.allVerdicts") },
                                  ...pluginFacets.verdicts.map((v) => ({ value: v, label: v })),
                                ]}
                              />
                            )}
                            <SelectField
                              id={pluginSortId}
                              label={t("marketplace.filter.sort")}
                              value={pluginSort}
                              onChange={(v) => setPluginSort(v as PluginSortMode)}
                              options={[
                                { value: "newest", label: t("marketplace.sort.newest") },
                                { value: "repo", label: t("marketplace.sort.repo") },
                                { value: "author", label: t("marketplace.sort.author") },
                              ]}
                            />
                          </div>

                          {pluginFacets.tags.length > 0 && (
                            <div
                              className="marketplace-tag-row"
                              role="group"
                              aria-label={t("marketplace.plugins.tagGroupAria")}
                            >
                              <button
                                type="button"
                                className={`marketplace-tag-chip${pluginTag === null ? " is-active" : ""}`}
                                onClick={() => setPluginTag(null)}
                              >
                                {t("marketplace.filter.allTags")}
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
                      title={t("marketplace.plugins.loadingTitle")}
                      detail={t("marketplace.plugins.loadingDetail")}
                    />
                  ) : pluginsLoadError && !pluginsCatalog ? (
                    <ErrorStateCard
                      title={t("marketplace.plugins.errorTitle")}
                      cause={pluginsLoadError}
                      retryLabel={t("marketplace.retry")}
                      onRetry={() => void loadPluginsCatalog()}
                    />
                  ) : pluginsCatalog?.error && pluginsCatalog.plugins.length === 0 ? (
                    <ErrorStateCard
                      title={t("marketplace.plugins.unavailableTitle")}
                      cause={pluginsCatalog.error}
                      retryLabel={t("marketplace.retry")}
                      onRetry={() => void loadPluginsCatalog()}
                    />
                  ) : (pluginsCatalog?.plugins.length ?? 0) === 0 ? (
                    <EmptyStateCard
                      icon="storefront"
                      title={t("marketplace.plugins.emptyTitle")}
                      description={t("marketplace.plugins.emptyDesc")}
                      actionLabel={t("marketplace.submitPlugin")}
                      actionIcon="open_in_new"
                      onAction={() => openPortalPath("/plugins/submit")}
                      secondaryLabel={t("marketplace.plugins.browseSamples")}
                      onSecondary={() => onOpenPlugins("samples")}
                    />
                  ) : filteredPlugins.length === 0 ? (
                    <EmptyStateCard
                      icon="filter_alt_off"
                      title={t("marketplace.plugins.filteredEmptyTitle")}
                      description={t("marketplace.plugins.filteredEmptyDesc")}
                      actionLabel={t("marketplace.clearFilters")}
                      actionIcon="close"
                      onAction={clearPluginFilters}
                      secondaryLabel={t("marketplace.submitPlugin")}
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
                                    <span>{t("marketplace.status.revoked")}</span>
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
                            {plugin.description || t("marketplace.plugins.cardDescFallback")}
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
                                {plugin.revocationAdvisoryId ?? t("marketplace.advisoryFallback")}:{" "}
                                {plugin.revocationReason ?? t("marketplace.blockedGlobally")}
                              </span>
                              {plugin.revocationAdvisoryId && (
                                <Button
                                  variant="outlined"
                                  size="sm"
                                  icon="open_in_new"
                                  onClick={() => openAdvisoryPage(plugin.revocationAdvisoryId!)}
                                >
                                  {t("marketplace.viewAdvisory")}
                                </Button>
                              )}
                            </div>
                          )}

                          <div className="plugin-card__footer">
                            <span className="plugin-card__filename">
                              {plugin.assets.length > 0
                                ? t("marketplace.plugins.assetsCount", { count: plugin.assets.length })
                                : t("marketplace.plugins.erPlugin")}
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
                                    notify(
                                      t("marketplace.plugins.copiedRepo", { repo: plugin.repo }),
                                      "success",
                                    ),
                                  )
                                }
                              >
                                {t("marketplace.plugins.copyRepoUrl")}
                              </Button>
                              <Button
                                variant="primary"
                                size="sm"
                                icon="open_in_new"
                                onClick={() => openPortalPath("/plugins")}
                              >
                                {t("marketplace.plugins.viewPortal")}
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
                  <div
                    className="plugins-security-banner"
                    role="note"
                    aria-label={t("marketplace.skills.firewallAria")}
                  >
                    <div className="plugins-security-banner__icon">
                      <Icon name="verified_user" size={20} />
                    </div>
                    <div className="plugins-security-banner__body">
                      <div className="plugins-security-banner__title">
                        {t("marketplace.skills.firewallTitle")}
                      </div>
                      <p className="plugins-security-banner__text">
                        {t("marketplace.skills.firewallBody")}
                      </p>
                    </div>
                  </div>

                  <EmptyStateCard
                    icon="science"
                    title={t("marketplace.skills.flagOffTitle")}
                    description={t("marketplace.skills.flagOffDesc")}
                    actionLabel={t("marketplace.skills.openFlags")}
                    actionIcon="science"
                    onAction={onOpenSettingsFlags}
                    secondaryLabel={t("marketplace.skills.viewBundled")}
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
                        {t("marketplace.skills.devFeedPrefix")}{" "}
                        <code>ENSEMBLE_MARKETPLACE_*_URL</code>{" "}
                        {t("marketplace.skills.devFeedSuffix")}
                      </span>
                    </div>
                  )}

                  {catalogData && catalogData.advisories.length > 0 && (
                    <div className="plugins-inline-banner is-danger" role="status">
                      <Icon name="gpp_bad" size={16} />
                      <span className="plugins-inline-banner__text">
                        {t("marketplace.skills.advisoriesBanner", {
                          count: catalogData.advisories.length,
                        })}
                      </span>
                      <Button
                        variant="outlined"
                        size="sm"
                        icon="open_in_new"
                        onClick={() => openPortalPath("/advisories")}
                      >
                        {t("marketplace.skills.viewAdvisories")}
                      </Button>
                    </div>
                  )}

                  <div className="marketplace-toolbar">
                    <div className="marketplace-toolbar__left">
                      <div
                        className="plugins-tabs"
                        role="tablist"
                        aria-label={t("marketplace.skills.viewModeAria")}
                      >
                        <button
                          type="button"
                          role="tab"
                          aria-selected={catalogViewMode === "skills"}
                          className={`plugins-tab${catalogViewMode === "skills" ? " is-active" : ""}`}
                          onClick={() => setCatalogViewMode("skills")}
                        >
                          <Icon name="menu_book" size={15} />
                          <span>
                            {t("marketplace.skills.viewSkills", {
                              count: catalogData?.skills.length ?? 0,
                            })}
                          </span>
                        </button>
                        <button
                          type="button"
                          role="tab"
                          aria-selected={catalogViewMode === "packs"}
                          className={`plugins-tab${catalogViewMode === "packs" ? " is-active" : ""}`}
                          onClick={() => setCatalogViewMode("packs")}
                        >
                          <Icon name="folder_zip" size={15} />
                          <span>
                            {t("marketplace.skills.viewPacks", {
                              count: catalogData?.packs.length ?? 0,
                            })}
                          </span>
                        </button>
                      </div>

                      <div className="plugins-search">
                        <label htmlFor={searchInputId} className="sr-only">
                          {t("marketplace.skills.searchLabel")}
                        </label>
                        <Icon name="search" size={16} className="plugins-search__icon" />
                        <input
                          id={searchInputId}
                          type="search"
                          className="plugins-search__input"
                          placeholder={t("marketplace.skills.searchPlaceholder")}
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
                        {t("marketplace.filtersBtn")}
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
                        {t("marketplace.refreshBtn")}
                      </Button>
                      <Button
                        variant="outlined"
                        size="sm"
                        icon="open_in_new"
                        onClick={() => openPortalPath("/submit")}
                      >
                        {t("marketplace.skills.submitRepo")}
                      </Button>
                    </div>
                  </div>

                  {skillFiltersOpen && (
                    <section
                      className="marketplace-filters-panel"
                      aria-label={t("marketplace.skills.filtersAria")}
                    >
                      <div className="marketplace-filters-panel__head">
                        <span className="marketplace-filters-panel__title">
                          {t("marketplace.skills.filtersTitle")}
                        </span>
                        {activeSkillFilterCount > 0 && (
                          <Button variant="text" size="sm" icon="close" onClick={clearSkillFilters}>
                            {t("marketplace.resetFilters")}
                          </Button>
                        )}
                      </div>

                      {(catalogData?.skills.length ?? 0) === 0 && (catalogData?.packs.length ?? 0) === 0 ? (
                        <p className="marketplace-filters-note">
                          {t("marketplace.skills.noFacets")}
                        </p>
                      ) : (
                        <>
                          <div className="marketplace-filters-grid">
                            {catalogViewMode === "skills" && skillCategoryOptions.length > 0 && (
                              <SelectField
                                id={skillCategorySelectId}
                                label={t("marketplace.filter.category")}
                                value={selectedSkillCategory}
                                onChange={(val) => {
                                  setSelectedSkillCategory(val);
                                  setSelectedSkillSubcategory("all");
                                }}
                                options={[
                                  { value: "all", label: t("marketplace.filter.allCategories") },
                                  ...skillCategoryOptions.map((cat) => ({ value: cat, label: cat })),
                                ]}
                              />
                            )}
                            {catalogViewMode === "skills" && skillSubcategoryOptions.length > 0 && (
                              <SelectField
                                id={skillSubcategorySelectId}
                                label={t("marketplace.filter.subcategory")}
                                value={selectedSkillSubcategory}
                                onChange={setSelectedSkillSubcategory}
                                options={[
                                  { value: "all", label: t("marketplace.filter.allSubcategories") },
                                  ...skillSubcategoryOptions.map((sub) => ({ value: sub, label: sub })),
                                ]}
                              />
                            )}
                            {catalogViewMode === "skills" && fandomOptions.length > 0 && (
                              <SelectField
                                id={fandomSelectId}
                                label={t("marketplace.filter.fandom")}
                                value={selectedFandom}
                                onChange={setSelectedFandom}
                                options={[
                                  { value: "all", label: t("marketplace.filter.allFandoms") },
                                  ...fandomOptions.map((fandom) => ({ value: fandom, label: fandom })),
                                ]}
                              />
                            )}
                            {skillAuthorOptions.length > 0 && (
                              <SelectField
                                id={skillAuthorSelectId}
                                label={t("marketplace.filter.author")}
                                value={selectedSkillAuthor}
                                onChange={setSelectedSkillAuthor}
                                options={[
                                  { value: "all", label: t("marketplace.filter.allAuthors") },
                                  ...skillAuthorOptions.map((a) => ({ value: a, label: a })),
                                ]}
                              />
                            )}
                            {catalogViewMode === "skills" && hasInstalledSkill && (
                              <SelectField
                                id={skillStatusSelectId}
                                label={t("marketplace.filter.status")}
                                value={selectedSkillStatus}
                                onChange={setSelectedSkillStatus}
                                options={[
                                  { value: "all", label: t("marketplace.filter.allStatuses") },
                                  { value: "installed", label: t("marketplace.status.installed") },
                                  { value: "available", label: t("marketplace.filter.notInstalled") },
                                ]}
                              />
                            )}
                            {catalogViewMode === "skills" && (
                              <SelectField
                                id={skillSortSelectId}
                                label={t("marketplace.filter.sort")}
                                value={selectedSkillSort}
                                onChange={(v) => setSelectedSkillSort(v as SkillSortMode)}
                                options={[
                                  { value: "title", label: t("marketplace.sort.title") },
                                  { value: "author", label: t("marketplace.sort.author") },
                                  { value: "size", label: t("marketplace.sort.size") },
                                ]}
                              />
                            )}
                          </div>

                          {catalogViewMode === "skills" && tagOptions.length > 0 && (
                            <div
                              className="marketplace-tag-row"
                              role="group"
                              aria-label={t("marketplace.skills.tagGroupAria")}
                            >
                              <button
                                type="button"
                                className={`marketplace-tag-chip${selectedTag === null ? " is-active" : ""}`}
                                onClick={() => setSelectedTag(null)}
                              >
                                {t("marketplace.filter.allTags")}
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
                      title={t("marketplace.skills.loadingTitle")}
                      detail={t("marketplace.skills.loadingDetail")}
                    />
                  ) : catalogLoadError && !catalogData ? (
                    <ErrorStateCard
                      title={t("marketplace.skills.errorTitle")}
                      cause={catalogLoadError}
                      retryLabel={t("marketplace.retry")}
                      onRetry={() => void loadCatalog()}
                    />
                  ) : catalogData?.catalogError && catalogData.skills.length === 0 ? (
                    <ErrorStateCard
                      title={t("marketplace.skills.unavailableTitle")}
                      cause={catalogData.catalogError}
                      retryLabel={t("marketplace.retry")}
                      onRetry={() => void loadCatalog()}
                    />
                  ) : catalogViewMode === "skills" ? (
                    (catalogData?.skills.length ?? 0) === 0 ? (
                      <EmptyStateCard
                        icon="menu_book"
                        title={t("marketplace.skills.emptyTitle")}
                        description={t("marketplace.skills.emptyDesc")}
                        actionLabel={t("marketplace.skills.submitSkillRepo")}
                        actionIcon="open_in_new"
                        onAction={() => openPortalPath("/submit")}
                        secondaryLabel={t("marketplace.skills.browseBundled")}
                        onSecondary={() => onOpenSkills("bundled")}
                      />
                    ) : filteredSkills.length === 0 ? (
                      <EmptyStateCard
                        icon="filter_alt_off"
                        title={t("marketplace.skills.filteredEmptyTitle")}
                        description={t("marketplace.skills.filteredEmptyDesc")}
                        actionLabel={t("marketplace.clearFilters")}
                        actionIcon="close"
                        onAction={clearSkillFilters}
                        secondaryLabel={t("marketplace.skills.submitSkillRepo")}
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
                                      {t("marketplace.skills.authorId", {
                                        author: skill.author,
                                        id: skill.ownerId,
                                      })}
                                    </span>
                                    {skill.revoked ? (
                                      <span className="plugin-status-pill is-danger">
                                        <Icon name="gpp_bad" size={12} />
                                        <span>{t("marketplace.status.revoked")}</span>
                                      </span>
                                    ) : skill.installed ? (
                                      <span className="plugin-status-pill is-success">
                                        <Icon name="check_circle" size={12} />
                                        <span>{t("marketplace.status.installed")}</span>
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
                                {skill.category && (
                                  <span className="plugin-scope-chip is-ui">
                                    <Icon name="category" size={13} />
                                    <span>
                                      {skill.subcategory
                                        ? `${skill.category}/${skill.subcategory}`
                                        : skill.category}
                                    </span>
                                  </span>
                                )}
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
                                    {skill.revocationAdvisoryId ?? t("marketplace.advisoryFallback")}:{" "}
                                    {skill.revocationReason ?? t("marketplace.blockedGlobally")}
                                  </span>
                                  {skill.revocationAdvisoryId && (
                                    <Button
                                      variant="outlined"
                                      size="sm"
                                      icon="open_in_new"
                                      onClick={() => openAdvisoryPage(skill.revocationAdvisoryId!)}
                                    >
                                      {t("marketplace.viewAdvisory")}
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
                                    {t("marketplace.skills.detailsComments")}
                                  </Button>
                                  <Button
                                    variant="outlined"
                                    size="sm"
                                    icon="content_copy"
                                    disabled={skill.revoked}
                                    onClick={() =>
                                      void copyToClipboard(skill.installSpec).then(() =>
                                        notify(
                                          t("marketplace.skills.copiedSpec", { slug: skill.slug }),
                                          "success",
                                        ),
                                      )
                                    }
                                  >
                                    {t("marketplace.skills.copySpec")}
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
                                        ? t("marketplace.skills.skippedFixture")
                                        : undefined
                                    }
                                    onClick={() => void handleInspectSingleSkill(skill)}
                                  >
                                    {catalogData?.skipRemoteScouring
                                      ? t("marketplace.skills.dummyFixture")
                                      : isBusy
                                        ? t("marketplace.skills.checking")
                                        : t("marketplace.skills.inspectInstall")}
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
                      title={t("marketplace.packs.emptyTitle")}
                      description={t("marketplace.packs.emptyDesc")}
                      actionLabel={t("marketplace.skills.submitSkillRepo")}
                      actionIcon="open_in_new"
                      onAction={() => openPortalPath("/submit")}
                      secondaryLabel={t("marketplace.skills.browseBundled")}
                      onSecondary={() => onOpenSkills("bundled")}
                    />
                  ) : filteredPacks.length === 0 ? (
                    <EmptyStateCard
                      icon="filter_alt_off"
                      title={t("marketplace.packs.filteredEmptyTitle")}
                      description={t("marketplace.packs.filteredEmptyDesc")}
                      actionLabel={t("marketplace.clearFilters")}
                      actionIcon="close"
                      onAction={clearSkillFilters}
                      secondaryLabel={t("marketplace.skills.submitSkillRepo")}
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
                                    {t("marketplace.packs.meta", {
                                      count: pack.skillCount,
                                      id: pack.ownerId,
                                    })}
                                  </span>
                                  {pack.revoked && (
                                    <span className="plugin-status-pill is-danger">
                                      <Icon name="gpp_bad" size={12} />
                                      <span>{t("marketplace.status.revoked")}</span>
                                    </span>
                                  )}
                                </div>
                              </div>
                            </div>

                            {pack.revoked ? (
                              <div className="plugins-inline-banner is-danger" role="alert">
                                <Icon name="gpp_bad" size={16} />
                                <span className="plugins-inline-banner__text">
                                  {pack.revocationAdvisoryId ?? t("marketplace.advisoryFallback")}:{" "}
                                  {pack.revocationReason ?? t("marketplace.packs.blockedGlobally")}
                                </span>
                                {pack.revocationAdvisoryId && (
                                  <Button
                                    variant="outlined"
                                    size="sm"
                                    icon="open_in_new"
                                    onClick={() => openAdvisoryPage(pack.revocationAdvisoryId!)}
                                  >
                                    {t("marketplace.viewAdvisory")}
                                  </Button>
                                )}
                              </div>
                            ) : pack.blockedSkillCount > 0 ? (
                              <div className="plugins-inline-banner is-warning" role="status">
                                <Icon name="warning" size={16} />
                                <span className="plugins-inline-banner__text">
                                  {t("marketplace.packs.blockedInside", {
                                    count: pack.blockedSkillCount,
                                  })}
                                </span>
                              </div>
                            ) : null}

                            <div className="plugin-card__footer">
                              <span className="plugin-card__filename">
                                {t("marketplace.packs.commit", { sha: pack.commitSha.slice(0, 7) })}
                              </span>
                              <div className="plugin-card__footer-actions">
                                <Button
                                  variant="outlined"
                                  size="sm"
                                  icon="forum"
                                  onClick={() => setSelectedDetail({ kind: "pack", repo: pack.repo })}
                                >
                                  {t("marketplace.skills.detailsComments")}
                                </Button>
                                <Button
                                  variant="outlined"
                                  size="sm"
                                  icon="content_copy"
                                  disabled={pack.revoked}
                                  onClick={() =>
                                    void copyToClipboard(`https://github.com/${pack.repo}`).then(() =>
                                      notify(
                                        t("marketplace.packs.copiedUrl", {
                                          url: `https://github.com/${pack.repo}`,
                                        }),
                                        "success",
                                      ),
                                    )
                                  }
                                >
                                  {t("marketplace.plugins.copyRepoUrl")}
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
                                    ? t("marketplace.skills.dummyFixture")
                                    : isBusy
                                      ? t("marketplace.packs.scanning")
                                      : t("marketplace.packs.inspectPack")}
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

      <footer className="plugins-telemetry-bar" aria-label={t("marketplace.footer.aria")}>
        <div className="plugins-telemetry-bar__left">
          <span className="plugins-telemetry-bar__metric">
            <Icon name="storefront" size={14} />
            <span>
              {activeTab === "plugins" && pluginsCatalog
                ? t("marketplace.footer.pluginsIndex", {
                    source: formatSourceLabel(pluginsCatalog.source, t),
                  })
                : activeTab === "skills" && liveMarketplaceEnabled && catalogData
                  ? t("marketplace.footer.skillsCatalog", {
                      catalog: formatSourceLabel(catalogData.catalogSource, t),
                      revocations: formatSourceLabel(catalogData.revocationsSource, t),
                    })
                  : t("marketplace.footer.default")}
            </span>
          </span>
        </div>
        <div className="plugins-telemetry-bar__right">
          <span className="plugins-telemetry-bar__ready">
            <Icon name="verified_user" size={14} />
            <span>{t("marketplace.footer.ready")}</span>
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
