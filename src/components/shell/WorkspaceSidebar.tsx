import { useMemo, useRef, useState, type KeyboardEvent } from "react";
import type { ChapterSummaryDto, PluginInfoDto } from "../../types/ipc";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { PopoverMenu, type PopoverMenuItem } from "../ui/PopoverMenu";
import { EmptyStateCard, LoadingStateCard } from "../ui/StateCards";

export type WorkspaceDestination =
  | "chapters"
  | "lore"
  | "snapshots"
  | "plugins"
  | "skills"
  | "marketplace"
  | "settings";

export interface WorkspaceSidebarProps {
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
  label: string;
  icon: string;
  shortcut?: string;
}

const DESTINATION_ITEMS: DestinationItem[] = [
  { id: "chapters", label: "Chapters", icon: "view_list" },
  { id: "lore", label: "Lore & Notes", icon: "account_tree" },
  { id: "snapshots", label: "Snapshots", icon: "history" },
  { id: "plugins", label: "Plugins", icon: "extension" },
  { id: "skills", label: "Skills", icon: "menu_book" },
  { id: "marketplace", label: "Marketplace", icon: "storefront" },
  { id: "settings", label: "Settings", icon: "tune", shortcut: "Ctrl+," },
];

export function WorkspaceSidebar({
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
  const [chaptersOpen, setChaptersOpen] = useState(true);
  const [pluginsOpen, setPluginsOpen] = useState(true);
  const [toolsOpen, setToolsOpen] = useState(true);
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
        label: "Rename",
        icon: "edit",
        onSelect: () => startRename(idx, activeMenuChapter.title),
      },
      {
        id: "move-up",
        label: "Move Up",
        icon: "arrow_upward",
        shortcut: "Alt+Up",
        disabled: idx === 0,
        onSelect: () => onReorderChapter(idx, idx - 1),
      },
      {
        id: "move-down",
        label: "Move Down",
        icon: "arrow_downward",
        shortcut: "Alt+Down",
        disabled: idx === chapters.length - 1,
        onSelect: () => onReorderChapter(idx, idx + 1),
      },
    ];

    if (onDuplicateChapter) {
      items.push({
        id: "duplicate-chapter",
        label: "Duplicate",
        icon: "content_copy",
        onSelect: () => onDuplicateChapter(idx),
      });
    }

    items.push(
      { type: "divider", id: "chapter-menu-div" },
      {
        id: "delete-chapter",
        label: "Delete",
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
  ]);

  if (collapsed) {
    return (
      <aside className="workspace-sidebar is-collapsed" aria-label="Workspace navigation rail">
        <div className="workspace-rail__top">
          <button
            type="button"
            className="workspace-rail__toggle"
            aria-label="Expand sidebar"
            aria-expanded={false}
            onClick={onToggleCollapse}
            title="Expand sidebar"
          >
            <Icon name="menu_open" size={18} />
          </button>
        </div>

        <nav className="workspace-rail__nav" aria-label="Workspace destinations">
          {DESTINATION_ITEMS.map((item) => {
            const isActive = activeDestination === item.id;
            const tooltip = item.shortcut ? `${item.label}  ${item.shortcut}` : item.label;
            return (
              <div key={item.id} className="workspace-rail__item-wrap">
                <button
                  type="button"
                  className={`workspace-rail__btn${isActive ? " is-active" : ""}`}
                  aria-label={tooltip}
                  aria-current={isActive ? "page" : undefined}
                  onClick={() => onSelectDestination(item.id)}
                >
                  {isActive && <span className="workspace-active-bar" aria-hidden="true" />}
                  <Icon name={item.icon} size={19} filled={isActive} />
                </button>
                <span className="workspace-rail__tooltip" role="tooltip">
                  <span>{item.label}</span>
                  {item.shortcut && <kbd className="workspace-rail__kbd">{item.shortcut}</kbd>}
                </span>
              </div>
            );
          })}
        </nav>

        {enabledPlugins.length > 0 && onLaunchPlugin && (
          <>
            <span className="workspace-rail__divider" aria-hidden="true" />
            <div className="workspace-rail__plugins" aria-label="Active plugin sessions">
              {enabledPlugins.slice(0, 4).map((plugin) => {
                const isSessionActive =
                  activePluginId === plugin.id ||
                  activePluginIds.includes(plugin.id);
                const isPinned = pinnedPluginIds.includes(plugin.id);
                const statusHint = isPinned ? "Pinned to toolbar" : "Active plugin";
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
                        {isPinned ? "Pinned" : "Session"}
                      </kbd>
                    </span>
                  </div>
                );
              })}

              {enabledPlugins.length > 4 && (
                <div className="workspace-rail__item-wrap">
                  <button
                    ref={railMorePluginsRef}
                    type="button"
                    className="workspace-rail__btn"
                    aria-label={`All active plugins (${enabledPlugins.length})`}
                    aria-haspopup="menu"
                    aria-expanded={railPluginsMenuOpen}
                    onClick={() => setRailPluginsMenuOpen((prev) => !prev)}
                  >
                    <Icon name="more_horiz" size={18} />
                  </button>
                  <span className="workspace-rail__tooltip" role="tooltip">
                    <span>All Active Plugins ({enabledPlugins.length})</span>
                  </span>

                  <PopoverMenu
                    open={railPluginsMenuOpen}
                    onClose={() => setRailPluginsMenuOpen(false)}
                    anchorRef={railMorePluginsRef}
                    portal
                    align="left"
                    width={220}
                    ariaLabel="Active plugin sessions"
                    items={enabledPlugins.map((plugin) => ({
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
      </aside>
    );
  }

  return (
    <aside className="workspace-sidebar is-expanded" aria-label="Workspace sidebar">
      <div className="workspace-sidebar__header">
        <span className="workspace-sidebar__heading">Manuscript</span>
        <Button
          variant="icon"
          size="sm"
          icon="left_panel_close"
          aria-label="Collapse sidebar"
          aria-expanded={true}
          onClick={onToggleCollapse}
        />
      </div>

      <div className="workspace-sidebar__scroll">
        {/* Chapters Accordion */}
        <section className="sidebar-accordion" aria-label="Chapters">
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
              <span className="sidebar-accordion__title">Chapters ({chapters.length})</span>
            </button>
            <Button
              variant="icon"
              size="sm"
              icon="add"
              aria-label="Add chapter"
              title="Add chapter"
              onClick={onAddChapter}
            />
          </div>

          {chaptersOpen && (
            <div className="sidebar-accordion__panel">
              {loadingChapters ? (
                <LoadingStateCard title="Loading chapters..." compact />
              ) : chapters.length === 0 ? (
                <EmptyStateCard
                  compact
                  icon="article"
                  title="No chapters in this work yet"
                  description="Start your draft by creating the first chapter."
                  actionLabel="Create Chapter 1"
                  actionIcon="add"
                  onAction={onAddChapter}
                />
              ) : (
                <>
                  <ul className="chapter-list" role="list">
                    {chapters.map((chapter, index) => {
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
                                aria-label="Chapter title"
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
                                className="chapter-row__select"
                                title={chapter.title}
                                aria-current={isActive ? "true" : undefined}
                                onClick={() => {
                                  onSelectDestination("chapters");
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
                                      title="Unsaved chapter edits"
                                      aria-label="Unsaved chapter edits"
                                    />
                                  )}
                                </span>
                                <span className="chapter-row__meta">
                                  {chapter.wordCount.toLocaleString()} words
                                  {chapter.unloaded ? " · offloaded" : ""}
                                </span>
                              </button>

                              <div className="chapter-row__actions">
                                <button
                                  ref={isMenuOpen ? menuAnchorRef : undefined}
                                  type="button"
                                  className="chapter-row__action-btn"
                                  aria-label={`Chapter actions for ${chapter.title}`}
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
                      activeMenuChapter ? `Actions for ${activeMenuChapter.title}` : "Chapter actions"
                    }
                    items={chapterMenuItems}
                  />
                </>
              )}
            </div>
          )}
        </section>

        {/* Active Plugins Accordion */}
        <section className="sidebar-accordion" aria-label="Active Plugins">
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
                Active Plugins ({enabledPlugins.length})
              </span>
            </button>
            <Button
              variant="icon"
              size="sm"
              icon="tune"
              aria-label="Open plugin manager"
              title="Manage plugins & samples"
              onClick={() => onSelectDestination("plugins")}
            />
          </div>

          {pluginsOpen && (
            <div className="sidebar-accordion__panel">
              {enabledPlugins.length === 0 ? (
                <div className="sidebar-plugin-empty">
                  <p className="sidebar-plugin-empty__text">No active plugins loaded.</p>
                  <Button
                    variant="outlined"
                    size="sm"
                    icon="science"
                    onClick={() =>
                      onBrowsePluginSamples
                        ? onBrowsePluginSamples()
                        : onSelectDestination("plugins")
                    }
                  >
                    Browse Samples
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
                      "Open session";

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
                          title={`Run ${plugin.name}: ${primaryHint}`}
                          onClick={() =>
                            onLaunchPlugin
                              ? onLaunchPlugin(plugin)
                              : onSelectDestination("plugins")
                          }
                        >
                          <Icon name="extension" size={15} className="sidebar-plugin-row__icon" />
                          <span className="sidebar-plugin-row__text">
                            <span className="sidebar-plugin-row__name">{plugin.name}</span>
                            <span className="sidebar-plugin-row__meta">
                              {isPinned ? "Pinned to toolbar" : primaryHint}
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
                                ? `Unpin ${plugin.name} from toolbar`
                                : `Pin ${plugin.name} to toolbar`
                            }
                            title={isPinned ? "Unpin from toolbar" : "Pin to toolbar"}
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

        {/* Workspace Destinations Accordion */}
        <section className="sidebar-accordion" aria-label="Workspace Tools">
          <div className="sidebar-accordion__bar">
            <button
              type="button"
              className="sidebar-accordion__toggle"
              aria-expanded={toolsOpen}
              onClick={() => setToolsOpen((prev) => !prev)}
            >
              <Icon
                name={toolsOpen ? "keyboard_arrow_down" : "chevron_right"}
                size={16}
                className="sidebar-accordion__chevron"
              />
              <span className="sidebar-accordion__title">Workspace</span>
            </button>
          </div>

          {toolsOpen && (
            <nav className="sidebar-nav-list" aria-label="Workspace views">
              {DESTINATION_ITEMS.filter((item) => item.id !== "chapters").map((item) => {
                const isActive = activeDestination === item.id;
                const badge = getBadge(item.id);

                return (
                  <button
                    key={item.id}
                    type="button"
                    className={`sidebar-nav-item${isActive ? " is-active" : ""}`}
                    aria-current={isActive ? "page" : undefined}
                    onClick={() => onSelectDestination(item.id)}
                  >
                    {isActive && <span className="workspace-active-bar" aria-hidden="true" />}
                    <span className="sidebar-nav-item__left">
                      <Icon name={item.icon} size={17} filled={isActive} />
                      <span>{item.label}</span>
                    </span>
                    {badge !== undefined && (
                      <span className="sidebar-nav-item__badge">{badge}</span>
                    )}
                  </button>
                );
              })}
            </nav>
          )}
        </section>
      </div>
    </aside>
  );
}
