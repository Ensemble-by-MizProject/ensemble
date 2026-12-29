import { useEffect, useState } from "react";
import { useI18n } from "../../i18n";
import { api } from "../../lib/tauri";
import { CATEGORIES, catLabelKey, type SettingsCategoryId } from "../../screens/SettingsScreen";
import { LORE_TAB_DEFS, type LoreTabId } from "../../screens/LoreScreen";
import type { MarketplaceTab } from "../../screens/MarketplaceScreen";
import type { SkillsScreenTab } from "../../screens/SkillsScreen";
import type { PluginInfoDto } from "../../types/ipc";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { ErrorStateCard, LoadingStateCard } from "../ui/StateCards";
import type { WorkspaceDestination } from "./WorkspaceSidebar";

export interface ToolSelection {
  hash?: string;
  category?: SettingsCategoryId;
  lore?: LoreTabId;
  skill?: SkillsScreenTab;
  catalog?: MarketplaceTab;
  search?: string;
}

interface Row {
  key: string;
  title: string;
  detail: string;
  icon: string;
  selection: ToolSelection;
  plugin?: PluginInfoDto;
}

interface Props {
  tool: Exclude<WorkspaceDestination, "chapters" | "search">;
  plugins: PluginInfoDto[];
  snapshotCount: number;
  liveSkills: boolean;
  catalog: MarketplaceTab;
  onCatalog: (catalog: MarketplaceTab) => void;
  onOpen: (selection: ToolSelection) => void;
  onLaunch: (plugin: PluginInfoDto) => void;
  onBrowseSamples: () => void;
}

export function WorkspaceTools({ tool, plugins, snapshotCount, liveSkills, catalog, onCatalog,
  onOpen, onLaunch, onBrowseSamples }: Props) {
  const { t } = useI18n();
  const [query, setQuery] = useState("");
  const [refresh, setRefresh] = useState(0);
  const [items, setItems] = useState<Row[]>([]);
  const [loading, setLoading] = useState(true);
  const [failed, setFailed] = useState(false);
  const [limit, setLimit] = useState(60);
  const catalogOff = tool === "marketplace" && catalog === "skills" && !liveSkills;
  const historyVersion = tool === "snapshots" ? snapshotCount : 0;
  const pluginList = tool === "plugins" ? plugins : null;

  useEffect(() => {
    let active = true;
    async function load(): Promise<Row[]> {
      switch (tool) {
        case "settings":
          return CATEGORIES.map(cat => ({
            key: cat.id, title: t(catLabelKey[cat.id]), icon: cat.icon, detail: "", selection: { category: cat.id },
          }));
        case "snapshots":
          return (await api.listSnapshots()).map(item => ({
            key: item.hash, icon: "history", title: item.message || t("snapshots.defaultMessage"),
            detail: item.hash.slice(0, 8) + " · " + item.author, selection: { hash: item.hash },
          }));
        case "lore": {
          const lore = await api.getLoreWorkspace();
          const rows: Row[] = [];
          const titles = {
            entities: lore.entities.map(item => item.name),
            timeline: lore.historyEvents.map(item => item.title),
            conflicts: lore.conflicts.map(item => item.title),
            graph: lore.graphs.map(item => item.fileName),
            notes: lore.agenticNotes.map(item => item.path),
          };
          for (const tab of LORE_TAB_DEFS) {
            const records = titles[tab.id];
            rows.push({
              key: tab.id, title: t(`lore.tab.${tab.id}`) + " (" + records.length + ")",
              detail: records.join(" · "), icon: tab.icon, selection: { lore: tab.id },
            });
          }
          return rows;
        }
        case "plugins":
          return (pluginList ?? []).map(plugin => ({
            key: plugin.id, icon: "extension", title: plugin.name, plugin,
            detail: t(plugin.quarantined ? "plugins.installed.statusQuarantined" :
              plugin.enabled ? "plugins.installed.statusEnabled" : "plugins.installed.statusDisabled") + " · " + plugin.version,
            selection: { search: plugin.name },
          }));
        case "skills":
          return (await api.listInstalledSkills()).map(skill => ({
            key: skill.uri, title: skill.title, icon: "menu_book",
            detail: t(skill.enabled ? "skills.card.enabled" : "skills.card.disabled") + " · " + skill.author,
            selection: { skill: skill.source === "bundled" ? "bundled" : "local", search: skill.title },
          }));
        case "marketplace": {
          if (catalogOff) return [];
          if (catalog === "skills") {
            const data = await api.fetchSkillsMarketplaceCatalog(false);
            if (data.catalogError && !data.skills.length) throw new Error(data.catalogError);
            return data.skills.map(skill => ({
              key: skill.id, title: skill.title, detail: skill.description, icon: "menu_book",
              selection: { catalog, search: skill.title },
            }));
          }
          const data = await api.fetchPluginsMarketplaceCatalog();
          if (data.error && !data.plugins.length) throw new Error(data.error);
          return data.plugins.map(plugin => ({
            key: plugin.repo, title: plugin.repo, detail: plugin.description, icon: "extension",
            selection: { catalog, search: plugin.repo },
          }));
        }
      }
    }
    setLoading(true);
    setFailed(false);
    void load().then(rows => {
      if (active) setItems(rows);
    }).catch(() => {
      if (active) setFailed(true);
    }).finally(() => {
      if (active) setLoading(false);
    });
    return () => { active = false; };
  }, [tool, pluginList, historyVersion, refresh, catalog, catalogOff, t]);

  const normalized = query.trim().toLocaleLowerCase();
  const filtered = items.filter(row => !normalized || (row.title + " " + row.detail).toLocaleLowerCase().includes(normalized));
  return (
    <div className="tool-pane">
      {tool === "marketplace" && (
        <div className="pane-scopes" role="group" aria-label={t("marketplace.tabsAria")}>
          {(["plugins", "skills"] as const).map(tab => (
            <button key={tab} type="button" aria-pressed={catalog === tab}
              onClick={() => { setQuery(""); onCatalog(tab); }}>{t(`nav.${tab}`)}</button>
          ))}
        </div>
      )}
      {!catalogOff && <div className="pane-filter">
        <input type="search" className="form-input" value={query} aria-label={t("pane.filter")}
          placeholder={t("pane.filter")} onChange={event => { setQuery(event.target.value); setLimit(60); }} />
        {tool !== "settings" && tool !== "plugins" && (
          <Button variant="icon" size="sm" disabled={loading} icon="refresh"
            aria-label={t("common.refresh")} title={t("common.refresh")} onClick={() => setRefresh(n => n + 1)} />
        )}
      </div>}
      <div className="pane-scroll" aria-busy={loading}>
        {catalogOff ? (
          <p>{t("marketplace.skills.flagOffDesc")}</p>
        ) : loading ? (
          <LoadingStateCard compact title={t("pane.loading")} />
        ) : failed ? (
          <ErrorStateCard compact title={t("pane.failed")} cause={t("pane.retryHint")}
            onRetry={() => setRefresh(n => n + 1)} />
        ) : !filtered.length ? (
          <p role="status">{t(normalized ? "pane.noMatches" : "pane.empty")}</p>
        ) : filtered.slice(0, limit).map(row => {
          const plugin = row.plugin;
          return (
            <div className="tool-entry" key={row.key}>
              <button type="button" title={row.title} className="tool-entry__open" onClick={() => onOpen(row.selection)}>
                <Icon name={row.icon} size={17} />
                <span>{row.title}{row.detail && <small>{row.detail}</small>}</span>
                <Icon name="chevron_right" size={16} />
              </button>
              {plugin?.enabled && !plugin.quarantined && (
                <Button variant="icon" size="sm" icon="play_arrow" title={t("sidebar.openSession")}
                  aria-label={t("sidebar.runPluginTitle", { name: plugin.name, hint: t("sidebar.openSession") })}
                  onClick={() => onLaunch(plugin)} />
              )}
            </div>
          );
        })}
        {!loading && !failed && !catalogOff && filtered.length > limit && (
          <Button variant="text" size="sm" onClick={() => setLimit(n => n + 60)}>{t("pane.more")}</Button>
        )}
      </div>
      {tool === "plugins" && (
        <Button variant="text" size="sm" icon="science" onClick={onBrowseSamples}>{t("sidebar.browseSamples")}</Button>
      )}
      {tool === "snapshots" && (
        <Button variant="tonal" icon="history" onClick={() => onOpen({})}>{t("snapshots.modalTitle")}</Button>
      )}
    </div>
  );
}
