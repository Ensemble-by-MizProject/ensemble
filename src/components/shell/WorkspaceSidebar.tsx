import { useEffect, useMemo, useRef, useState, type ReactNode, type KeyboardEvent } from "react";
import { useI18n, type TranslationKey } from "../../i18n";
import type { ChapterSummaryDto, PluginInfoDto } from "../../types/ipc";
import { PaneDivider } from "./PaneDivider";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { PopoverMenu, type PopoverMenuItem } from "../ui/PopoverMenu";
import { EmptyStateCard, LoadingStateCard } from "../ui/StateCards";

export type WorkspaceDestination =
  | "chapters"
  | "search"
  | "lore"
  | "snapshots"
  | "plugins"
  | "skills"
  | "marketplace"
  | "settings";

export interface WorkspaceSidebarProps {
  children?: ReactNode;
  maximized: boolean;
  onExpand: () => void;
  onOpenPlugins: () => void;
  collapsed: boolean;
  onToggleCollapse: () => void;
  activeDestination: WorkspaceDestination;
  onSelectDestination: (dest: WorkspaceDestination) => void;
  chapters: ChapterSummaryDto[];
  activeChapterIndex: number;
  loadingChapters?: boolean;
  snapshotCount?: number;
  pluginCount?: number;
  plugins?: PluginInfoDto[];
  pinnedPluginIds?: string[];
  activePluginId?: string | null;
  activePluginIds?: string[];
  onLaunchPlugin?: (plugin: PluginInfoDto) => void;
  onTogglePinPlugin?: (pluginId: string) => void;
  onBrowsePluginSamples?: () => void;
  onSelectChapter: (index: number) => void;
  onAddChapter: () => void;
  onRenameChapter: (index: number, title: string) => void;
  onDeleteChapter: (index: number) => void;
  onDuplicateChapter?: (index: number) => void;
  onReorderChapter: (fromIndex: number, toIndex: number) => void;
}

function getPluginMonogram(name: string): string {
  const words = name
    .replace(/[^a-zA-Z0-9\s]/g, " ")
    .trim()
    .split(/\s+/)
    .filter(Boolean);
  if (words.length >= 2) {
    return `${words[0][0] ?? ""}${words[1][0] ?? ""}`.toUpperCase();
  }
  const compact = (words[0] || "PL").slice(0, 2);
  return compact.toUpperCase();
}

interface DestinationItem {
  id: WorkspaceDestination;
  labelKey: TranslationKey;
  icon: string;
  shortcut?: string;
}

const DESTINATION_ITEMS: DestinationItem[] = [
  { id: "chapters", labelKey: "nav.chapters", icon: "view_list" },
  { id: "search", labelKey: "nav.search", icon: "search", shortcut: "Ctrl+Shift+F" },
  { id: "lore", labelKey: "nav.lore", icon: "account_tree" },
  { id: "snapshots", labelKey: "nav.snapshots", icon: "history" },
  { id: "plugins", labelKey: "nav.plugins", icon: "extension" },
  { id: "skills", labelKey: "nav.skills", icon: "menu_book" },
  { id: "marketplace", labelKey: "nav.marketplace", icon: "storefront" },
  { id: "settings", labelKey: "nav.settings", icon: "tune", shortcut: "Ctrl+," },
];

export function WorkspaceSidebar({
  children,
  maximized,
  onExpand,
  onOpenPlugins,
  collapsed,
  onToggleCollapse,
  activeDestination,
  onSelectDestination,
  chapters,
  activeChapterIndex,
  loadingChapters = false,
  snapshotCount,
  pluginCount,
  plugins = [],
  pinnedPluginIds = [],
  activePluginId = null,
  activePluginIds = [],
  onLaunchPlugin,
  onTogglePinPlugin,
  onBrowsePluginSamples,
  onSelectChapter,
  onAddChapter,
  onRenameChapter,
  onDeleteChapter,
  onDuplicateChapter,
  onReorderChapter,
}: WorkspaceSidebarProps) {
  const { t } = useI18n();
  const panel = useRef<HTMLDivElement>(null);
  const [chaptersOpen, setChaptersOpen] = useState(true);
  const [pluginsOpen, setPluginsOpen] = useState(false);
  const [query, setQuery] = useState("");
  const activeChapterRef = useRef<HTMLButtonElement>(null);
  const filterRef = useRef<HTMLInputElement>(null);
  const [editingIndex, setEditingIndex] = useState<number | null>(null);
  const [draftTitle, setDraftTitle] = useState("");
  const [openMenuIndex, setOpenMenuIndex] = useState<number | null>(null);
  const [railPluginsMenuOpen, setRailPluginsMenuOpen] = useState(false);
  const menuAnchorRef = useRef<HTMLButtonElement | null>(null);
  const railMorePluginsRef = useRef<HTMLButtonElement | null>(null);

  const enabledPlugins = useMemo(
    () => plugins.filter((p) => p.enabled && !p.quarantined),
    [plugins],
  );

  const railPlugins = useMemo(
    () => [...enabledPlugins].sort((a, b) =>
      Number(pinnedPluginIds.includes(b.id)) - Number(pinnedPluginIds.includes(a.id))),
    [enabledPlugins, pinnedPluginIds],
  );
  const search = query.trim().toLocaleLowerCase();
  const matches = chapters.map((chapter, index) => ({ chapter, index })).filter(({ chapter, index }) =>
    /^#?\d+$/.test(search)
      ? index + 1 === Number(search.replace("#", ""))
      : chapter.title.toLocaleLowerCase().includes(search),
  );

  useEffect(() => {
    activeChapterRef.current?.scrollIntoView({ block: "nearest" });
  }, [activeChapterIndex, chaptersOpen, collapsed, search, activeDestination]);

  function handleRailKey(event: KeyboardEvent<HTMLElement>) {
    if (!["ArrowDown", "ArrowUp", "Home", "End"].includes(event.key)) return;
    if (!event.currentTarget.contains(event.target as Node)) return;
    const buttons = Array.from(event.currentTarget.querySelectorAll<HTMLButtonElement>("button"));
    const index = buttons.indexOf(event.target as HTMLButtonElement);
    if (index < 0) return;
    event.preventDefault();
    if (event.key === "Home") buttons[0].focus();
    else if (event.key === "End") buttons[buttons.length - 1].focus();
    else buttons[(index + (event.key === "ArrowDown" ? 1 : -1) + buttons.length) % buttons.length].focus();
  }

  const startRename = (index: number, currentTitle: string) => {
    setEditingIndex(index);
    setDraftTitle(currentTitle);
  };

  const commitRename = () => {
    if (editingIndex === null) return;
    const trimmed = draftTitle.trim();
    if (trimmed) {
      onRenameChapter(editingIndex, trimmed);
    }
    setEditingIndex(null);
  };

  const handleRenameKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Enter") {
      event.preventDefault();
      commitRename();
    } else if (event.key === "Escape") {
      event.preventDefault();
      setEditingIndex(null);
    }
  };

  const handleChapterKeyDown = (event: KeyboardEvent<HTMLButtonElement>, index: number) => {
    if (!event.altKey) return;
    if (event.key === "ArrowUp" && index > 0) {
      event.preventDefault();
      onReorderChapter(index, index - 1);
    } else if (event.key === "ArrowDown" && index < chapters.length - 1) {
      event.preventDefault();
      onReorderChapter(index, index + 1);
    }
  };

  const getBadge = (id: WorkspaceDestination): number | undefined => {
    if (id === "chapters") return chapters.length;
    if (id === "snapshots") return snapshotCount;
    if (id === "plugins") return pluginCount;
    return undefined;
  };

  const activeMenuChapter = openMenuIndex !== null ? chapters[openMenuIndex] : undefined;

  const chapterMenuItems: PopoverMenuItem[] = useMemo(() => {
    if (openMenuIndex === null || !activeMenuChapter) return [];
    const idx = openMenuIndex;
    const items: PopoverMenuItem[] = [
      {
        id: "rename-chapter",
        label: t("sidebar.rename"),
        icon: "edit",
        onSelect: () => startRename(idx, activeMenuChapter.title),
      },
      {
        id: "move-up",
        label: t("sidebar.moveUp"),
        icon: "arrow_upward",
        shortcut: "Alt+Up",
        disabled: idx === 0,
        onSelect: () => onReorderChapter(idx, idx - 1),
      },
      {
        id: "move-down",
        label: t("sidebar.moveDown"),
        icon: "arrow_downward",
        shortcut: "Alt+Down",
        disabled: idx === chapters.length - 1,
        onSelect: () => onReorderChapter(idx, idx + 1),
      },
    ];

    if (onDuplicateChapter) {
      items.push({
        id: "duplicate-chapter",
        label: t("sidebar.duplicate"),
        icon: "content_copy",
        onSelect: () => onDuplicateChapter(idx),
      });
    }

    items.push(
      { type: "divider", id: "chapter-menu-div" },
      {
        id: "delete-chapter",
        label: t("sidebar.delete"),
        icon: "delete",
        danger: true,
        onSelect: () => onDeleteChapter(idx),
      },
    );

    return items;
  }, [
    openMenuIndex,
    activeMenuChapter,
    chapters.length,
    onReorderChapter,
    onDuplicateChapter,
    onDeleteChapter,
    t,
  ]);

  function destination(item: DestinationItem) {
    const active = !collapsed && activeDestination === item.id;
    const badge = getBadge(item.id);
    const label = t(item.labelKey) + (badge !== undefined ? " (" + badge + ")" : "");
    return (
      <div key={item.id} className="workspace-rail__item-wrap">
        <button
          type="button"
          className={`workspace-rail__btn${active ? " is-active" : ""}`}
          aria-label={label}
          aria-expanded={active}
          aria-controls="workspace-pane"
          onClick={() => {
            setOpenMenuIndex(null);
            if (item.id === "chapters") setChaptersOpen(true);
            onSelectDestination(item.id);
          }}
        >
          {active && <span className="workspace-active-bar" aria-hidden="true" />}
          <Icon name={item.icon} size={22} filled={active} />
        </button>
        <span className="workspace-rail__tooltip" role="tooltip">
          <span>{label}</span>
          {item.shortcut && <kbd className="workspace-rail__kbd">{item.shortcut}</kbd>}
        </span>
      </div>
    );
  }

  return (
    <aside className={`workspace-sidebar ${collapsed ? "is-collapsed" : "is-expanded"}${maximized ? " is-maximized" : ""}${activeDestination !== "chapters" ? " has-tool" : ""}`}
      aria-label={t("sidebar.ariaLabel")}>
      <nav className="workspace-rail" aria-label={t("sidebar.destinationsAria")} onKeyDown={handleRailKey}>
        {DESTINATION_ITEMS.filter(item => item.id !== "settings").map(destination)}
        {enabledPlugins.length > 0 && onLaunchPlugin && (
          <>
            <span className="workspace-rail__divider" aria-hidden="true" />
            <div className="workspace-rail__plugins" aria-label={t("sidebar.activePluginSessionsAria")}>
              {railPlugins.slice(0, 3).map((plugin) => {
                const isSessionActive =
                  activePluginId === plugin.id ||
                  activePluginIds.includes(plugin.id);
                const isPinned = pinnedPluginIds.includes(plugin.id);
                const statusHint = isPinned ? t("sidebar.pinnedToToolbar") : t("sidebar.activePlugin");
                return (
                  <div key={plugin.id} className="workspace-rail__item-wrap">
                    <button
                      type="button"
                      className={`workspace-rail__plugin-btn${isSessionActive ? " is-active" : ""}`}
                      aria-label={`${plugin.name} (${statusHint})`}
                      aria-pressed={isSessionActive}
                      onClick={() => onLaunchPlugin(plugin)}
                    >
                      {isSessionActive && (
                        <span className="workspace-active-bar" aria-hidden="true" />
                      )}
                      <span className="workspace-rail__plugin-mono" aria-hidden="true">
                        {getPluginMonogram(plugin.name)}
                      </span>
                    </button>
                    <span className="workspace-rail__tooltip" role="tooltip">
                      <span>{plugin.name}</span>
                      <kbd className="workspace-rail__kbd">
                        {isPinned ? t("sidebar.pinnedBadge") : t("sidebar.sessionBadge")}
                      </kbd>
                    </span>
                  </div>
                );
              })}

              {railPlugins.length > 3 && (
                <div className="workspace-rail__item-wrap">
                  <button
                    ref={railMorePluginsRef}
                    type="button"
                    className="workspace-rail__btn"
                    aria-label={t("sidebar.allActivePlugins", { count: enabledPlugins.length })}
                    aria-haspopup="menu"
                    aria-expanded={railPluginsMenuOpen}
                    onClick={() => setRailPluginsMenuOpen((prev) => !prev)}
                  >
                    <Icon name="more_horiz" size={18} />
                  </button>
                  <span className="workspace-rail__tooltip" role="tooltip">
                    <span>{t("sidebar.allActivePlugins", { count: enabledPlugins.length })}</span>
                  </span>

                  <PopoverMenu
                    open={railPluginsMenuOpen}
                    onClose={() => setRailPluginsMenuOpen(false)}
                    anchorRef={railMorePluginsRef}
                    portal
                    align="left"
                    width={220}
                    ariaLabel={t("sidebar.activePluginSessionsAria")}
                    items={railPlugins.map((plugin) => ({
                      id: `rail-plug-${plugin.id}`,
                      label: plugin.name,
                      icon: "extension",
                      checked:
                        activePluginId === plugin.id ||
                        activePluginIds.includes(plugin.id),
                      onSelect: () => onLaunchPlugin(plugin),
                    }))}
                  />
                </div>
              )}
            </div>
          </>
        )}
        <div className="workspace-rail__bottom">
          {DESTINATION_ITEMS.filter(item => item.id === "settings").map(destination)}
        </div>
      </nav>
      <div ref={panel} id="workspace-pane" className="workspace-sidebar__panel" hidden={collapsed}>
        <div className="workspace-sidebar__header">
          <span className="workspace-sidebar__heading">{t(activeDestination === "chapters"
            ? "sidebar.manuscript" : DESTINATION_ITEMS.find(item => item.id === activeDestination)!.labelKey)}</span>
          <Button variant="icon" size="sm" icon={maximized ? "fullscreen_exit" : "fullscreen"}
            title={t(maximized ? "pane.dock" : "pane.expand")}
            aria-label={t(maximized ? "pane.dock" : "pane.expand")} onClick={onExpand} />
          <Button
            variant="icon"
            size="sm"
            icon="left_panel_close"
            aria-label={t("sidebar.collapse")}
            aria-expanded={true}
            onClick={() => {
              setOpenMenuIndex(null);
              onToggleCollapse();
            }}
          />
        </div>

        {children}
        {activeDestination === "chapters" && (
        <div className="workspace-sidebar__scroll">
          <section className="sidebar-accordion sidebar-chapters" aria-label={t("nav.chapters")}>
            <div className="sidebar-accordion__bar">
              <button
                type="button"
                className="sidebar-accordion__toggle"
                aria-expanded={chaptersOpen}
                onClick={() => setChaptersOpen((prev) => !prev)}
              >
                <Icon
                  name={chaptersOpen ? "keyboard_arrow_down" : "chevron_right"}
                  size={16}
                  className="sidebar-accordion__chevron"
                />
                <span className="sidebar-accordion__title">{t("sidebar.chaptersCount", { count: chapters.length })}</span>
              </button>
              <Button
                variant="icon"
                size="sm"
                icon="add"
                aria-label={t("sidebar.addChapter")}
                title={t("sidebar.addChapter")}
                onClick={() => {
                  setQuery("");
                  setChaptersOpen(true);
                  onAddChapter();
                }}
              />
            </div>

            {chaptersOpen && (
              <div className="sidebar-accordion__panel">
                {loadingChapters ? (
                  <LoadingStateCard title={t("sidebar.loadingChapters")} compact />
                ) : chapters.length === 0 ? (
                  <EmptyStateCard
                    compact
                    icon="article"
                    title={t("sidebar.noChaptersTitle")}
                    description={t("sidebar.noChaptersDesc")}
                    actionLabel={t("sidebar.createChapter1")}
                    actionIcon="add"
                    onAction={onAddChapter}
                  />
                ) : (
                  <>
                    <div className="chapter-filter">
                      <Icon name="search" size={17} />
                      <input
                        ref={filterRef}
                        type="text"
                        aria-label={t("sidebar.filterChapters")}
                        placeholder={t("sidebar.filterChapters")}
                        value={query}
                        onChange={(e) => setQuery(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.key === "Escape") setQuery("");
                          if (e.key === "Enter" && matches.length) {
                            e.preventDefault();
                            onSelectChapter(matches[0].index);
                            setQuery("");
                          }
                        }}
                      />
                      {query && (
                        <Button variant="icon" size="sm" icon="close" aria-label={t("common.clear")}
                          onClick={() => { setQuery(""); filterRef.current?.focus(); }} />
                      )}
                    </div>
                    {!matches.length && <p role="status" className="chapter-filter-empty">{t("sidebar.noMatches")}</p>}
                    <ul className="chapter-list" role="list">
                      {matches.map(({ chapter, index }) => {
                        const isActive =
                          activeDestination === "chapters" && index === activeChapterIndex;
                        const isEditing = editingIndex === index;
                        const isMenuOpen = openMenuIndex === index;

                        return (
                          <li
                            key={chapter.id}
                            className={`chapter-row${isActive ? " is-active" : ""}${isMenuOpen ? " is-menu-open" : ""}`}
                          >
                            {isActive && <span className="workspace-active-bar" aria-hidden="true" />}

                            {isEditing ? (
                              <div className="chapter-row__rename">
                                <input
                                  type="text"
                                  className="chapter-row__rename-input"
                                  value={draftTitle}
                                  aria-label={t("sidebar.chapterTitleAria")}
                                  autoFocus
                                  onChange={(e) => setDraftTitle(e.target.value)}
                                  onKeyDown={handleRenameKeyDown}
                                  onBlur={commitRename}
                                />
                              </div>
                            ) : (
                              <>
                                <button
                                  type="button"
                                  ref={isActive ? activeChapterRef : undefined}
                                  className="chapter-row__select"
                                  title={chapter.title}
                                  aria-current={isActive ? "true" : undefined}
                                  onClick={() => {
                                    onSelectChapter(index);
                                  }}
                                  onDoubleClick={() => startRename(index, chapter.title)}
                                  onKeyDown={(e) => handleChapterKeyDown(e, index)}
                                >
                                  <span className="chapter-row__main">
                                    <span className="chapter-row__title">{chapter.title}</span>
                                    {chapter.dirty && (
                                      <span
                                        className="chapter-row__dirty"
                                        title={t("sidebar.unsavedChapterEdits")}
                                        aria-label={t("sidebar.unsavedChapterEdits")}
                                      />
                                    )}
                                  </span>
                                  <span className="chapter-row__meta">
                                    {chapter.wordCount.toLocaleString()} {chapter.wordCount === 1 ? t("status.wordSingular") : t("status.wordPlural")}
                                    {chapter.unloaded ? ` · ${t("sidebar.offloaded")}` : ""}
                                  </span>
                                </button>

                                <div className="chapter-row__actions">
                                  <button
                                    ref={isMenuOpen ? menuAnchorRef : undefined}
                                    type="button"
                                    className="chapter-row__action-btn"
                                    aria-label={t("sidebar.chapterActionsFor", { title: chapter.title })}
                                    aria-haspopup="menu"
                                    aria-expanded={isMenuOpen}
                                    onClick={(e) => {
                                      e.stopPropagation();
                                      menuAnchorRef.current = e.currentTarget;
                                      setOpenMenuIndex((prev) => (prev === index ? null : index));
                                    }}
                                  >
                                    <Icon name="more_horiz" size={16} />
                                  </button>
                                </div>
                              </>
                            )}
                          </li>
                        );
                      })}
                    </ul>

                    <PopoverMenu
                      open={openMenuIndex !== null && activeMenuChapter !== undefined}
                      onClose={() => setOpenMenuIndex(null)}
                      anchorRef={menuAnchorRef}
                      portal
                      align="right"
                      width={188}
                      ariaLabel={
                        activeMenuChapter
                          ? t("sidebar.actionsFor", { title: activeMenuChapter.title })
                          : t("sidebar.chapterActions")
                      }
                      items={chapterMenuItems}
                    />
                  </>
                )}
              </div>
            )}
          </section>

          <section className="sidebar-accordion sidebar-plugins" aria-label={t("sidebar.activePlugins")}>
            <div className="sidebar-accordion__bar">
              <button
                type="button"
                className="sidebar-accordion__toggle"
                aria-expanded={pluginsOpen}
                onClick={() => setPluginsOpen((prev) => !prev)}
              >
                <Icon
                  name={pluginsOpen ? "keyboard_arrow_down" : "chevron_right"}
                  size={16}
                  className="sidebar-accordion__chevron"
                />
                <span className="sidebar-accordion__title">
                  {t("sidebar.activePluginsCount", { count: enabledPlugins.length })}
                </span>
              </button>
              <Button
                variant="icon"
                size="sm"
                icon="tune"
                aria-label={t("sidebar.openPluginManager")}
                title={t("sidebar.managePluginsTitle")}
                onClick={() => onOpenPlugins()}
              />
            </div>

            {pluginsOpen && (
              <div className="sidebar-accordion__panel">
                {enabledPlugins.length === 0 ? (
                  <div className="sidebar-plugin-empty">
                    <p className="sidebar-plugin-empty__text">{t("sidebar.noActivePlugins")}</p>
                    <Button
                      variant="outlined"
                      size="sm"
                      icon="science"
                      onClick={() =>
                        onBrowsePluginSamples
                          ? onBrowsePluginSamples()
                          : onOpenPlugins()
                      }
                    >
                      {t("sidebar.browseSamples")}
                    </Button>
                  </div>
                ) : (
                  <ul className="sidebar-plugin-list" role="list">
                    {enabledPlugins.map((plugin) => {
                      const isSessionActive =
                        activePluginId === plugin.id ||
                        activePluginIds.includes(plugin.id);
                      const isPinned = pinnedPluginIds.includes(plugin.id);
                      const primaryHint =
                        plugin.toolbarActions[0]?.label ||
                        plugin.contextMenuActions[0]?.label ||
                        t("sidebar.openSession");

                      return (
                        <li
                          key={plugin.id}
                          className={`sidebar-plugin-row${isSessionActive ? " is-active" : ""}`}
                        >
                          {isSessionActive && (
                            <span className="workspace-active-bar" aria-hidden="true" />
                          )}
                          <button
                            type="button"
                            className="sidebar-plugin-row__launch"
                            title={t("sidebar.runPluginTitle", { name: plugin.name, hint: primaryHint })}
                            onClick={() =>
                              onLaunchPlugin
                                ? onLaunchPlugin(plugin)
                                : onOpenPlugins()
                            }
                          >
                            <Icon name="extension" size={15} className="sidebar-plugin-row__icon" />
                            <span className="sidebar-plugin-row__text">
                              <span className="sidebar-plugin-row__name">{plugin.name}</span>
                              <span className="sidebar-plugin-row__meta">
                                {isPinned ? t("sidebar.pinnedToToolbar") : primaryHint}
                              </span>
                            </span>
                          </button>

                          {onTogglePinPlugin && (
                            <button
                              type="button"
                              className={`sidebar-plugin-row__pin${isPinned ? " is-pinned" : ""}`}
                              aria-pressed={isPinned}
                              aria-label={
                                isPinned
                                  ? t("sidebar.unpinPluginAria", { name: plugin.name })
                                  : t("sidebar.pinPluginAria", { name: plugin.name })
                              }
                              title={isPinned ? t("sidebar.unpinFromToolbar") : t("sidebar.pinToToolbar")}
                              onClick={(e) => {
                                e.stopPropagation();
                                onTogglePinPlugin(plugin.id);
                              }}
                            >
                              <Icon name="push_pin" size={14} filled={isPinned} />
                            </button>
                          )}
                        </li>
                      );
                    })}
                  </ul>
                )}
              </div>
            )}
          </section>
        </div>
        )}
      </div>
      {!collapsed && !maximized && <PaneDivider key={activeDestination} panel={panel} />}
    </aside>
  );
}
