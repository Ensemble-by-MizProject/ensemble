import { useMemo, useState } from "react";
import { useI18n, type UiLanguageCode } from "../i18n";
import { Button } from "../components/ui/Button";
import { Icon } from "../components/ui/Icon";
import { SelectField } from "../components/ui/SelectField";
import { EmptyStateCard, ErrorStateCard, LoadingStateCard } from "../components/ui/StateCards";
import type { RecentProjectEntry } from "../types/ipc";

const appIconUrl = new URL("../assets/icon.png", import.meta.url).href;

export interface WelcomeScreenProps {
  recentProjects: RecentProjectEntry[];
  isLoading?: boolean;
  errorMessage?: string | null;
  onRetryRecent?: () => void;
  onNewProject: () => void;
  onOpenProject: () => void;
  onOpenRecent: (path: string) => void;
  onImportAo3: () => void;
  onOpenSettings: () => void;
  onOpenPlugins: () => void;
  onOpenSkills: () => void;
  onOpenMarketplace: () => void;
  onOpenHelp: () => void;
  uiLanguage?: UiLanguageCode;
  onChangeLanguage?: (lang: UiLanguageCode) => void;
}

import type { TranslationKey } from "../i18n/locales/en";

interface EditorialTipKeys {
  titleKey: TranslationKey;
  bodyKey: TranslationKey;
}

const EDITORIAL_TIP_KEYS: EditorialTipKeys[] = [
  { titleKey: "welcome.tip1Title", bodyKey: "welcome.tip1Body" },
  { titleKey: "welcome.tip2Title", bodyKey: "welcome.tip2Body" },
  { titleKey: "welcome.tip3Title", bodyKey: "welcome.tip3Body" },
  { titleKey: "welcome.tip4Title", bodyKey: "welcome.tip4Body" },
  { titleKey: "welcome.tip5Title", bodyKey: "welcome.tip5Body" },
];

function formatRecentDate(iso: string, fallback: string): string {
  if (!iso) return fallback;
  const parsed = new Date(iso);
  if (Number.isNaN(parsed.getTime())) return fallback;
  return parsed.toLocaleDateString(undefined, {
    month: "short",
    day: "numeric",
  });
}

function getFileNameFromPath(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

export function WelcomeScreen({
  recentProjects,
  isLoading = false,
  errorMessage = null,
  onRetryRecent,
  onNewProject,
  onOpenProject,
  onOpenRecent,
  onImportAo3,
  onOpenSettings,
  onOpenPlugins,
  onOpenSkills,
  onOpenMarketplace,
  onOpenHelp,
  uiLanguage = "en",
  onChangeLanguage,
}: WelcomeScreenProps) {
  const { t, locales } = useI18n();
  const [tipIndex, setTipIndex] = useState(0);
  const [tipDismissed, setTipDismissed] = useState(false);

  const greeting = useMemo(() => {
    const hour = new Date().getHours();
    if (hour < 12) return t("welcome.morning");
    if (hour < 18) return t("welcome.afternoon");
    return t("welcome.evening");
  }, [t]);
  const activeTip = EDITORIAL_TIP_KEYS[tipIndex % EDITORIAL_TIP_KEYS.length];

  const handleNextTip = () => {
    setTipIndex((prev) => (prev + 1) % EDITORIAL_TIP_KEYS.length);
  };

  return (
    <div className="welcome-screen">
      <div className="welcome-shell">
        <div className="welcome-card">
          <section className="welcome-col welcome-col--primary" aria-labelledby="welcome-title">
            <header className="welcome-brand">
              <img
                src={appIconUrl}
                alt={t("welcome.logoAlt")}
                width={44}
                height={44}
                className="welcome-brand__logo"
              />
              <div className="welcome-brand__copy">
                <p className="welcome-brand__greeting">{greeting}</p>
                <h1 id="welcome-title" className="welcome-brand__title">
                  Ensemble
                </h1>
                <p className="welcome-brand__subtitle">
                  {t("welcome.subtitle")}
                </p>
              </div>
            </header>

            <div className="welcome-section">
              <div className="welcome-section__header">
                <h2 className="welcome-section__heading">{t("welcome.recentProjects")}</h2>
                {recentProjects.length > 0 && (
                  <span className="welcome-section__count">
                    {recentProjects.length} {recentProjects.length === 1 ? t("welcome.archiveSingular") : t("welcome.archivePlural")}
                  </span>
                )}
              </div>

              {isLoading ? (
                <LoadingStateCard
                  compact
                  title={t("welcome.loadingRecent")}
                  detail={t("welcome.loadingRecentDetail")}
                />
              ) : errorMessage ? (
                <ErrorStateCard
                  compact
                  title={t("welcome.loadError")}
                  cause={errorMessage}
                  retryLabel={t("common.retry")}
                  onRetry={onRetryRecent}
                />
              ) : recentProjects.length === 0 ? (
                <EmptyStateCard
                  compact
                  icon="folder_open"
                  title={t("welcome.emptyTitle")}
                  description={t("welcome.emptyDesc")}
                  actionLabel={t("welcome.newProject")}
                  actionIcon="note_add"
                  onAction={onNewProject}
                  secondaryLabel={t("welcome.openProject")}
                  onSecondary={onOpenProject}
                />
              ) : (
                <ul className="welcome-recent-list" aria-label={t("welcome.recentListAria")}>
                  {recentProjects.map((entry) => {
                    const fileName = getFileNameFromPath(entry.path);
                    const chLabel = `${entry.chapterCount} ${entry.chapterCount === 1 ? t("welcome.chapterSingular") : t("welcome.chapterPlural")}`;
                    const wordLabel = `${entry.totalWords.toLocaleString()} ${entry.totalWords === 1 ? t("status.wordSingular") : t("status.wordPlural")}`;

                    return (
                      <li key={entry.path} className="welcome-recent-list__item">
                        <button
                          type="button"
                          className="welcome-recent-row"
                          onClick={() => onOpenRecent(entry.path)}
                          title={entry.path}
                        >
                          <span className="welcome-recent-row__icon" aria-hidden="true">
                            <Icon name="description" size={18} />
                          </span>
                          <span className="welcome-recent-row__body">
                            <span className="welcome-recent-row__title">{entry.title || fileName}</span>
                            <span className="welcome-recent-row__path">{fileName}</span>
                          </span>
                          <span className="welcome-recent-row__meta">
                            <span className="welcome-recent-row__stat">
                              {chLabel}, {wordLabel}
                            </span>
                            <span className="welcome-recent-row__date">
                              {formatRecentDate(entry.lastOpened, t("welcome.recentlyOpened"))}
                            </span>
                          </span>
                        </button>
                      </li>
                    );
                  })}
                </ul>
              )}
            </div>

            {!tipDismissed && (
              <aside className="welcome-tip" aria-label={t("welcome.tipAria")}>
                <div className="welcome-tip__header">
                  <span className="welcome-tip__badge">
                    <Icon name="lightbulb" size={16} />
                    <span>{t("welcome.tipBadge")}</span>
                  </span>
                  <div className="welcome-tip__actions">
                    <Button variant="text" size="sm" onClick={handleNextTip}>
                      {t("welcome.nextTip")}
                    </Button>
                    <Button
                      variant="text"
                      size="sm"
                      onClick={() => setTipDismissed(true)}
                      aria-label={t("common.close")}
                    >
                      {t("common.close")}
                    </Button>
                  </div>
                </div>
                <p className="welcome-tip__title">{t(activeTip.titleKey)}</p>
                <p className="welcome-tip__body">{t(activeTip.bodyKey)}</p>
              </aside>
            )}
          </section>

          <nav className="welcome-col welcome-col--actions" aria-label={t("welcome.launchersAria")}>
            <div className="welcome-section__header">
              <h2 className="welcome-section__heading">{t("welcome.startWriting")}</h2>
            </div>

            <button
              type="button"
              className="welcome-launcher welcome-launcher--primary"
              onClick={onNewProject}
            >
              <span className="welcome-launcher__left">
                <Icon name="note_add" size={20} />
                <span className="welcome-launcher__text">
                  <span className="welcome-launcher__label">{t("welcome.newProject")}</span>
                  <span className="welcome-launcher__hint">{t("welcome.newProjectHint")}</span>
                </span>
              </span>
              <kbd className="welcome-launcher__kbd">Ctrl+N</kbd>
            </button>

            <div className="welcome-launcher-group">
              <button
                type="button"
                className="welcome-launcher welcome-launcher--tonal"
                onClick={onOpenProject}
              >
                <span className="welcome-launcher__left">
                  <Icon name="folder_open" size={18} />
                  <span className="welcome-launcher__text">
                    <span className="welcome-launcher__label">{t("welcome.openProject")}</span>
                    <span className="welcome-launcher__hint">{t("welcome.openProjectHint")}</span>
                  </span>
                </span>
                <kbd className="welcome-launcher__kbd">Ctrl+O</kbd>
              </button>

              <button
                type="button"
                className="welcome-launcher welcome-launcher--outlined"
                onClick={onImportAo3}
              >
                <span className="welcome-launcher__left">
                  <Icon name="cloud_download" size={18} />
                  <span className="welcome-launcher__text">
                    <span className="welcome-launcher__label">{t("welcome.importAo3")}</span>
                    <span className="welcome-launcher__hint">{t("welcome.importAo3Hint")}</span>
                  </span>
                </span>
                <Icon name="chevron_right" size={18} className="welcome-launcher__arrow" />
              </button>
            </div>

            <div className="welcome-section__header welcome-section__header--spaced">
              <h2 className="welcome-section__heading">{t("welcome.workspaceTools")}</h2>
            </div>

            <div className="welcome-launcher-group">
              <button
                type="button"
                className="welcome-launcher welcome-launcher--outlined"
                onClick={onOpenSettings}
              >
                <span className="welcome-launcher__left">
                  <Icon name="tune" size={18} />
                  <span className="welcome-launcher__text">
                    <span className="welcome-launcher__label">{t("welcome.settingsThemes")}</span>
                    <span className="welcome-launcher__hint">{t("welcome.settingsThemesHint")}</span>
                  </span>
                </span>
                <kbd className="welcome-launcher__kbd">Ctrl+,</kbd>
              </button>

              <button
                type="button"
                className="welcome-launcher welcome-launcher--outlined"
                onClick={onOpenPlugins}
              >
                <span className="welcome-launcher__left">
                  <Icon name="extension" size={18} />
                  <span className="welcome-launcher__text">
                    <span className="welcome-launcher__label">{t("nav.plugins")}</span>
                    <span className="welcome-launcher__hint">{t("welcome.pluginsHint")}</span>
                  </span>
                </span>
                <Icon name="chevron_right" size={18} className="welcome-launcher__arrow" />
              </button>

              <button
                type="button"
                className="welcome-launcher welcome-launcher--outlined"
                onClick={onOpenSkills}
              >
                <span className="welcome-launcher__left">
                  <Icon name="menu_book" size={18} />
                  <span className="welcome-launcher__text">
                    <span className="welcome-launcher__label">{t("nav.skills")}</span>
                    <span className="welcome-launcher__hint">{t("welcome.skillsHint")}</span>
                  </span>
                </span>
                <Icon name="chevron_right" size={18} className="welcome-launcher__arrow" />
              </button>

              <button
                type="button"
                className="welcome-launcher welcome-launcher--outlined"
                onClick={onOpenMarketplace}
              >
                <span className="welcome-launcher__left">
                  <Icon name="storefront" size={18} />
                  <span className="welcome-launcher__text">
                    <span className="welcome-launcher__label">{t("nav.marketplace")}</span>
                    <span className="welcome-launcher__hint">{t("welcome.marketplaceHint")}</span>
                  </span>
                </span>
                <Icon name="chevron_right" size={18} className="welcome-launcher__arrow" />
              </button>

              <button
                type="button"
                className="welcome-launcher welcome-launcher--outlined"
                onClick={onOpenHelp}
              >
                <span className="welcome-launcher__left">
                  <Icon name="help" size={18} />
                  <span className="welcome-launcher__text">
                    <span className="welcome-launcher__label">{t("menu.helpGuide")}</span>
                    <span className="welcome-launcher__hint">{t("welcome.helpHint")}</span>
                  </span>
                </span>
                <kbd className="welcome-launcher__kbd">F1</kbd>
              </button>
            </div>

            {onChangeLanguage && (
              <div className="welcome-lang-switcher">
                <span className="welcome-lang-switcher__meta">
                  <Icon name="translate" size={16} />
                  <span className="welcome-lang-switcher__label">{t("welcome.languageLabel")}</span>
                </span>
                <SelectField
                  id="welcome-language-select"
                  hideLabel
                  label={t("welcome.languageLabel")}
                  value={uiLanguage}
                  options={locales.map((loc) => ({
                    value: loc.code,
                    label: loc.label,
                  }))}
                  onChange={(val) => onChangeLanguage(val as UiLanguageCode)}
                  className="welcome-lang-switcher__select"
                />
              </div>
            )}
          </nav>
        </div>
      </div>
    </div>
  );
}
