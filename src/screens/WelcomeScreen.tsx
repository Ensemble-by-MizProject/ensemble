import { useMemo, useState } from "react";
import { Button } from "../components/ui/Button";
import { Icon } from "../components/ui/Icon";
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
}

interface EditorialTip {
  title: string;
  body: string;
}

const EDITORIAL_TIPS: EditorialTip[] = [
  {
    title: "Keep styles AO3-ready with Work Skin classes",
    body: "AO3 strips inline style attributes on paste. Define reusable classes in the Work Skin CSS tab and apply them from the toolbar picker.",
  },
  {
    title: "Export clean HTML in one click",
    body: "Use Copy AO3 HTML in the titlebar to run the strict AO3 sanitizer and copy ready-to-paste chapter markup directly to your clipboard.",
  },
  {
    title: "Save revision snapshots before major rewrites",
    body: "Snapshots are stored inside your .ao3proj archive so you can inspect line diffs and branch scenes without creating duplicate files.",
  },
  {
    title: "Jump straight to tag diagnostics",
    body: "Click the diagnostics chip in the titlebar to review unclosed tags or disallowed attributes and jump directly to the offending line.",
  },
  {
    title: "Connect local assistants via MCP",
    body: "Enable the embedded WebSocket MCP server at ws://127.0.0.1:26303 in Settings to let local tools inspect chapters and Lore Graph entities.",
  },
];

function getTimeGreeting(now = new Date()): string {
  const hour = now.getHours();
  if (hour < 12) return "Good morning";
  if (hour < 18) return "Good afternoon";
  return "Good evening";
}

function formatRecentDate(iso: string): string {
  if (!iso) return "Recently opened";
  const parsed = new Date(iso);
  if (Number.isNaN(parsed.getTime())) return "Recently opened";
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
}: WelcomeScreenProps) {
  const [tipIndex, setTipIndex] = useState(0);
  const [tipDismissed, setTipDismissed] = useState(false);

  const greeting = useMemo(() => getTimeGreeting(), []);
  const activeTip = EDITORIAL_TIPS[tipIndex % EDITORIAL_TIPS.length];

  const handleNextTip = () => {
    setTipIndex((prev) => (prev + 1) % EDITORIAL_TIPS.length);
  };

  return (
    <div className="welcome-screen">
      <div className="welcome-shell">
        <div className="welcome-card">
          <section className="welcome-col welcome-col--primary" aria-labelledby="welcome-title">
            <header className="welcome-brand">
              <img
                src={appIconUrl}
                alt="Ensemble logo"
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
                  Local-first AO3 writing studio for chapters, Work Skins, and lore archives.
                </p>
              </div>
            </header>

            <div className="welcome-section">
              <div className="welcome-section__header">
                <h2 className="welcome-section__heading">Recent Projects</h2>
                {recentProjects.length > 0 && (
                  <span className="welcome-section__count">
                    {recentProjects.length} {recentProjects.length === 1 ? "archive" : "archives"}
                  </span>
                )}
              </div>

              {isLoading ? (
                <LoadingStateCard
                  compact
                  title="Loading recent projects..."
                  detail="Reading saved .ao3proj index entries."
                />
              ) : errorMessage ? (
                <ErrorStateCard
                  compact
                  title="Could not load recent projects"
                  cause={errorMessage}
                  retryLabel="Retry"
                  onRetry={onRetryRecent}
                />
              ) : recentProjects.length === 0 ? (
                <EmptyStateCard
                  compact
                  icon="folder_open"
                  title="No recent projects yet"
                  description="Create a new .ao3proj archive or open an existing manuscript from disk."
                  actionLabel="New Project"
                  actionIcon="note_add"
                  onAction={onNewProject}
                  secondaryLabel="Open Project..."
                  onSecondary={onOpenProject}
                />
              ) : (
                <ul className="welcome-recent-list" aria-label="Recent projects">
                  {recentProjects.map((entry) => {
                    const fileName = getFileNameFromPath(entry.path);
                    const chLabel = `${entry.chapterCount} ${entry.chapterCount === 1 ? "chapter" : "chapters"}`;
                    const wordLabel = `${entry.totalWords.toLocaleString()} ${entry.totalWords === 1 ? "word" : "words"}`;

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
                              {formatRecentDate(entry.lastOpened)}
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
              <aside className="welcome-tip" aria-label="Editorial tip">
                <div className="welcome-tip__header">
                  <span className="welcome-tip__badge">
                    <Icon name="lightbulb" size={16} />
                    <span>Editorial Tip</span>
                  </span>
                  <div className="welcome-tip__actions">
                    <Button variant="text" size="sm" onClick={handleNextTip}>
                      Next tip
                    </Button>
                    <Button
                      variant="text"
                      size="sm"
                      onClick={() => setTipDismissed(true)}
                      aria-label="Close editorial tip"
                    >
                      Close
                    </Button>
                  </div>
                </div>
                <p className="welcome-tip__title">{activeTip.title}</p>
                <p className="welcome-tip__body">{activeTip.body}</p>
              </aside>
            )}
          </section>

          <nav className="welcome-col welcome-col--actions" aria-label="Studio launchers">
            <div className="welcome-section__header">
              <h2 className="welcome-section__heading">Start Writing</h2>
            </div>

            <button
              type="button"
              className="welcome-launcher welcome-launcher--primary"
              onClick={onNewProject}
            >
              <span className="welcome-launcher__left">
                <Icon name="note_add" size={20} />
                <span className="welcome-launcher__text">
                  <span className="welcome-launcher__label">New Project</span>
                  <span className="welcome-launcher__hint">Create a blank .ao3proj archive</span>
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
                    <span className="welcome-launcher__label">Open Project...</span>
                    <span className="welcome-launcher__hint">Browse .ao3proj files on disk</span>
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
                    <span className="welcome-launcher__label">Import from AO3</span>
                    <span className="welcome-launcher__hint">Pull an existing work or draft</span>
                  </span>
                </span>
                <Icon name="chevron_right" size={18} className="welcome-launcher__arrow" />
              </button>
            </div>

            <div className="welcome-section__header welcome-section__header--spaced">
              <h2 className="welcome-section__heading">Workspace & Tools</h2>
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
                    <span className="welcome-launcher__label">Settings & Themes</span>
                    <span className="welcome-launcher__hint">Surfaces, fonts, and MCP</span>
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
                    <span className="welcome-launcher__label">Plugins</span>
                    <span className="welcome-launcher__hint">Manage installed .er extensions and samples</span>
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
                    <span className="welcome-launcher__label">Skills</span>
                    <span className="welcome-launcher__hint">Bundled offline guides and local SKILL.md imports</span>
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
                    <span className="welcome-launcher__label">Marketplace</span>
                    <span className="welcome-launcher__hint">Online plugins and skills registry (Coming soon)</span>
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
                    <span className="welcome-launcher__label">Help Guide</span>
                    <span className="welcome-launcher__hint">AO3 export, Work Skins, and shortcuts</span>
                  </span>
                </span>
                <kbd className="welcome-launcher__kbd">F1</kbd>
              </button>
            </div>
          </nav>
        </div>
      </div>
    </div>
  );
}
