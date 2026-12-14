import { useEffect, useId, useState, type KeyboardEvent } from "react";
import { Button } from "../components/ui/Button";
import { ContextualPillPopover } from "../components/ui/ContextualPillPopover";
import { Icon } from "../components/ui/Icon";
import type { PluginsScreenTab } from "./PluginsScreen";
import type { SkillsScreenTab } from "./SkillsScreen";
import "../styles/plugins.css";

export type MarketplaceTab = "plugins" | "skills";

export interface MarketplaceScreenProps {
  onBack?: () => void;
  showHeaderBack?: boolean;
  initialTab?: MarketplaceTab;
  onOpenPlugins: (tab?: PluginsScreenTab) => void;
  onOpenSkills: (tab?: SkillsScreenTab) => void;
}

export function MarketplaceScreen({
  onBack,
  showHeaderBack = true,
  initialTab = "plugins",
  onOpenPlugins,
  onOpenSkills,
}: MarketplaceScreenProps) {
  const tablistId = useId();
  const [activeTab, setActiveTab] = useState<MarketplaceTab>(initialTab);

  useEffect(() => {
    setActiveTab(initialTab);
  }, [initialTab]);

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
                  : "Every downloaded SKILL.md must pass strict static security checks"
              }
              statusSubtext="Browse and inspect locally today; community accounts are coming soon"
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
                  onClick={() => setActiveTab(tab.id)}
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
                  </p>
                </div>
              </div>

              <div className="marketplace-coming-soon">
                <div className="marketplace-coming-soon__icon" aria-hidden="true">
                  <Icon name="storefront" size={32} />
                </div>
                <h2 className="marketplace-coming-soon__title">
                  Online Plugin Marketplace: Coming soon
                </h2>
                <p className="marketplace-coming-soon__desc">
                  Remote GitHub-verified plugin browsing and account-gated community reviews are still
                  under construction. You can explore bundled <code>.er</code> samples, configure your
                  HTTPS repository URL, or load local scripts right now in Plugins.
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
            </div>
          )}

          {activeTab === "skills" && (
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
                    All community skills will pass Markdown-only enforcement, Unicode/emoji smuggling
                    checks, zero-external-link rules, and zero-CLI inspection prior to installation.
                  </p>
                </div>
              </div>

              <div className="marketplace-coming-soon">
                <div className="marketplace-coming-soon__icon" aria-hidden="true">
                  <Icon name="menu_book" size={32} />
                </div>
                <h2 className="marketplace-coming-soon__title">
                  Community Skills Marketplace: Coming soon
                </h2>
                <p className="marketplace-coming-soon__desc">
                  Curated online fanfiction writing skills and author reviews are coming soon.
                  Meanwhile, Ensemble bundles 12 offline co-authoring skills locally and validates
                  custom <code>SKILL.md</code> imports in Skills.
                </p>
                <div className="marketplace-coming-soon__actions">
                  <Button
                    variant="primary"
                    size="md"
                    icon="menu_book"
                    onClick={() => onOpenSkills("bundled")}
                  >
                    View Bundled Offline Skills
                  </Button>
                  <Button
                    variant="tonal"
                    size="md"
                    icon="folder_special"
                    onClick={() => onOpenSkills("local")}
                  >
                    Imported Local Skills
                  </Button>
                  <Button
                    variant="text"
                    size="md"
                    icon="verified_user"
                    onClick={() => onOpenSkills("security")}
                  >
                    Review Security Policy
                  </Button>
                </div>
              </div>
            </div>
          )}
        </div>
      </div>

      <footer className="plugins-telemetry-bar" aria-label="Marketplace status">
        <div className="plugins-telemetry-bar__left">
          <span className="plugins-telemetry-bar__metric">
            <Icon name="storefront" size={14} />
            <span>Marketplace · Browse freely once live · Sign in to post reviews (Coming soon)</span>
          </span>
        </div>
        <div className="plugins-telemetry-bar__right">
          <span className="plugins-telemetry-bar__ready">
            <Icon name="verified_user" size={14} />
            <span>Local Sandbox &amp; Skills Firewall Active</span>
          </span>
        </div>
      </footer>
    </section>
  );
}
