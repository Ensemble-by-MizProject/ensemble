import { useCallback, useEffect, useId, useMemo, useState } from "react";
import { useI18n } from "../../i18n";
import { api, copyToClipboard, isPrereleaseVersion } from "../../lib/tauri";
import type { AboutInfoDto, HelpTopicDto, UpdateCheckDto } from "../../types/ipc";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { M3LoadingIndicator } from "../ui/M3LoadingIndicator";
import { ModalDialog } from "../ui/ModalDialog";
import { EmptyStateCard, ErrorStateCard, LoadingStateCard } from "../ui/StateCards";

const appIconUrl = new URL("../../assets/icon.png", import.meta.url).href;

export interface HelpAboutModalProps {
  open: boolean;
  mode: "help" | "about";
  onClose: () => void;
  onModeChange?: (mode: "help" | "about") => void;
}

const ALLOWED_HELP_TAGS = new Set([
  "h2",
  "h3",
  "h4",
  "p",
  "ul",
  "ol",
  "li",
  "strong",
  "em",
  "b",
  "i",
  "code",
  "pre",
  "kbd",
  "br",
  "span",
  "a",
]);

const DROPPED_HELP_CONTAINERS = new Set([
  "script",
  "style",
  "iframe",
  "object",
  "embed",
  "svg",
  "math",
  "form",
  "input",
  "textarea",
  "select",
  "button",
]);

function sanitizeHelpArticleHtml(html: string): string {
  const parser = new DOMParser();
  const parsed = parser.parseFromString(html, "text/html");
  const outDoc = document.implementation.createHTMLDocument("");

  const cleanNode = (node: Node): Node | null => {
    if (node.nodeType === Node.TEXT_NODE) {
      return outDoc.createTextNode(node.textContent ?? "");
    }
    if (node.nodeType !== Node.ELEMENT_NODE) {
      return null;
    }

    const srcEl = node as Element;
    const tag = srcEl.tagName.toLowerCase();
    if (DROPPED_HELP_CONTAINERS.has(tag)) {
      return null;
    }

    if (!ALLOWED_HELP_TAGS.has(tag)) {
      const frag = outDoc.createDocumentFragment();
      srcEl.childNodes.forEach((child) => {
        const cleanedChild = cleanNode(child);
        if (cleanedChild) frag.appendChild(cleanedChild);
      });
      return frag;
    }

    const cleanEl = outDoc.createElement(tag);
    if (tag === "a") {
      const rawHref = (srcEl.getAttribute("href") ?? "").trim();
      try {
        const parsedUrl = new URL(rawHref);
        if (parsedUrl.protocol === "https:") {
          cleanEl.setAttribute("href", parsedUrl.toString());
          cleanEl.setAttribute("target", "_blank");
          cleanEl.setAttribute("rel", "noopener noreferrer");
        }
      } catch {
        // Omit non-https or malformed URLs
      }
    }

    srcEl.childNodes.forEach((child) => {
      const cleanedChild = cleanNode(child);
      if (cleanedChild) cleanEl.appendChild(cleanedChild);
    });
    return cleanEl;
  };

  const container = outDoc.createElement("div");
  parsed.body.childNodes.forEach((child) => {
    const cleanedChild = cleanNode(child);
    if (cleanedChild) container.appendChild(cleanedChild);
  });
  return container.innerHTML;
}

function formatReleaseDate(iso: string | null): string | null {
  if (!iso) return null;
  const parsed = new Date(iso);
  if (Number.isNaN(parsed.getTime())) return null;
  return parsed.toLocaleDateString(undefined, {
    year: "numeric",
    month: "short",
    day: "numeric",
  });
}

export function HelpAboutModal({
  open,
  mode,
  onClose,
  onModeChange,
}: HelpAboutModalProps) {
  const { t } = useI18n();
  const searchId = useId();
  const prereleaseCheckboxId = useId();
  const [internalMode, setInternalMode] = useState<"help" | "about">(mode);
  const activeMode = onModeChange ? mode : internalMode;

  const [topics, setTopics] = useState<HelpTopicDto[]>([]);
  const [loadingTopics, setLoadingTopics] = useState(false);
  const [topicsError, setTopicsError] = useState("");
  const [searchQuery, setSearchQuery] = useState("");
  const [selectedTopicId, setSelectedTopicId] = useState<string>("");

  const [about, setAbout] = useState<AboutInfoDto | null>(null);
  const [loadingAbout, setLoadingAbout] = useState(false);
  const [aboutError, setAboutError] = useState("");
  const [copiedEndpoint, setCopiedEndpoint] = useState(false);

  const [includePrereleases, setIncludePrereleases] = useState(false);
  const [prereleaseTouched, setPrereleaseTouched] = useState(false);
  const [checkingUpdates, setCheckingUpdates] = useState(false);
  const [updateResult, setUpdateResult] = useState<UpdateCheckDto | null>(null);
  const [updateError, setUpdateError] = useState("");

  useEffect(() => {
    setInternalMode(mode);
  }, [mode, open]);

  const loadHelp = useCallback(async () => {
    setLoadingTopics(true);
    setTopicsError("");
    try {
      const list = await api.getHelpTopics();
      setTopics(list);
      if (list.length > 0) {
        setSelectedTopicId((prev) =>
          prev && list.some((t) => t.id === prev) ? prev : list[0].id,
        );
      }
    } catch (err) {
      setTopicsError(
        err instanceof Error ? err.message : String(err || t("help.errTopics")),
      );
    } finally {
      setLoadingTopics(false);
    }
  }, [t]);

  const loadAbout = useCallback(async () => {
    setLoadingAbout(true);
    setAboutError("");
    try {
      const info = await api.getAboutInfo();
      setAbout(info);
      setIncludePrereleases((prev) =>
        prereleaseTouched ? prev : Boolean(info.isPrerelease || isPrereleaseVersion(info.version)),
      );
    } catch (err) {
      setAboutError(
        err instanceof Error ? err.message : String(err || t("help.errAbout")),
      );
    } finally {
      setLoadingAbout(false);
    }
  }, [prereleaseTouched, t]);

  const handleCheckUpdates = useCallback(async () => {
    setCheckingUpdates(true);
    setUpdateError("");
    try {
      const res = await api.checkForUpdates(includePrereleases);
      setUpdateResult(res);
    } catch (err) {
      setUpdateResult(null);
      setUpdateError(
        err instanceof Error ? err.message : String(err || t("help.errUpdates")),
      );
    } finally {
      setCheckingUpdates(false);
    }
  }, [includePrereleases, t]);

  useEffect(() => {
    if (!open) return;
    setCopiedEndpoint(false);
    if (activeMode === "help") {
      void loadHelp();
    } else {
      void loadAbout();
    }
  }, [open, activeMode, loadHelp, loadAbout]);

  const filteredTopics = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    if (!q) return topics;
    return topics.filter(
      (t) =>
        t.title.toLowerCase().includes(q) ||
        t.summary.toLowerCase().includes(q) ||
        t.contentHtml.toLowerCase().includes(q),
    );
  }, [topics, searchQuery]);

  const selectedTopic =
    filteredTopics.find((t) => t.id === selectedTopicId) ?? filteredTopics[0] ?? null;

  const switchMode = (next: "help" | "about") => {
    if (onModeChange) {
      onModeChange(next);
    } else {
      setInternalMode(next);
    }
  };

  const handleCopyMcpEndpoint = async (port: number) => {
    try {
      await copyToClipboard(`ws://127.0.0.1:${port}`);
      setCopiedEndpoint(true);
      window.setTimeout(() => setCopiedEndpoint(false), 1800);
    } catch {
      // Clipboard failure stays non-blocking
    }
  };

  return (
    <ModalDialog
      open={open}
      onClose={onClose}
      title={activeMode === "help" ? t("help.titleHelp") : t("help.titleAbout")}
      subtitle={
        activeMode === "help"
          ? t("help.subtitleHelp")
          : t("help.subtitleAbout")
      }
      icon={activeMode === "help" ? "help" : "info"}
      size={activeMode === "help" ? "xl" : "md"}
      headerActions={
        <div className="editor-mode-track" role="tablist" aria-label={t("help.modesAria")}>
          <button
            type="button"
            role="tab"
            aria-selected={activeMode === "help"}
            className={`editor-mode-tab${activeMode === "help" ? " is-active" : ""}`}
            onClick={() => switchMode("help")}
          >
            <Icon name="menu_book" size={15} />
            <span>{t("help.tabHelp")}</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={activeMode === "about"}
            className={`editor-mode-tab${activeMode === "about" ? " is-active" : ""}`}
            onClick={() => switchMode("about")}
          >
            <Icon name="info" size={15} />
            <span>{t("help.tabAbout")}</span>
          </button>
        </div>
      }
      footer={
        <Button variant="outlined" onClick={onClose}>
          {t("common.close")}
        </Button>
      }
    >
      {activeMode === "help" ? (
        loadingTopics && topics.length === 0 ? (
          <LoadingStateCard title={t("help.loadingTopics")} />
        ) : topicsError ? (
          <ErrorStateCard
            title={t("help.errTopicsTitle")}
            cause={topicsError}
            onRetry={() => void loadHelp()}
          />
        ) : (
          <div className="help-layout">
            <aside className="help-sidebar" aria-label={t("help.topicsAria")}>
              <div className="form-field help-sidebar__search">
                <label htmlFor={searchId} className="sr-only">
                  {t("help.searchLabel")}
                </label>
                <div className="search-input-wrap">
                  <Icon name="search" size={16} className="search-input-wrap__icon" />
                  <input
                    id={searchId}
                    type="search"
                    className="form-input search-input-wrap__input"
                    value={searchQuery}
                    onChange={(e) => setSearchQuery(e.target.value)}
                    placeholder={t("help.searchPlaceholder")}
                  />
                </div>
              </div>

              {filteredTopics.length === 0 ? (
                <EmptyStateCard
                  icon="search_off"
                  title={t("help.noTopicsTitle")}
                  description={t("help.noTopicsDesc")}
                  actionLabel={t("help.clearSearch")}
                  onAction={() => setSearchQuery("")}
                  compact
                />
              ) : (
                <div className="help-topic-list" role="list">
                  {filteredTopics.map((topic) => {
                    const isSelected = selectedTopic?.id === topic.id;
                    return (
                      <button
                        key={topic.id}
                        type="button"
                        role="listitem"
                        className={`help-topic-btn${isSelected ? " is-active" : ""}`}
                        aria-current={isSelected ? "true" : undefined}
                        onClick={() => setSelectedTopicId(topic.id)}
                      >
                        <Icon name={topic.icon} size={18} className="help-topic-btn__icon" />
                        <div className="help-topic-btn__text">
                          <span className="help-topic-btn__title">{topic.title}</span>
                          <span className="help-topic-btn__summary">{topic.summary}</span>
                        </div>
                      </button>
                    );
                  })}
                </div>
              )}
            </aside>

            <article className="help-article-pane" aria-label={t("help.articleAria")}>
              {selectedTopic ? (
                <div
                  className="help-article"
                  dangerouslySetInnerHTML={{
                    __html: sanitizeHelpArticleHtml(selectedTopic.contentHtml),
                  }}
                />
              ) : (
                <EmptyStateCard
                  icon="menu_book"
                  title={t("help.selectTopicTitle")}
                  description={t("help.selectTopicDesc")}
                />
              )}
            </article>
          </div>
        )
      ) : loadingAbout && !about ? (
        <LoadingStateCard title={t("help.loadingAbout")} compact />
      ) : aboutError ? (
        <ErrorStateCard
          title={t("help.errAboutTitle")}
          cause={aboutError}
          onRetry={() => void loadAbout()}
          compact
        />
      ) : about ? (
        <div className="about-view">
          <div className="about-view__hero">
            <img
              src={appIconUrl}
              alt={t("help.iconAlt")}
              width={64}
              height={64}
              className="about-view__icon"
              draggable={false}
            />
            <div>
              <h3 className="about-view__name">
                {about.name} v{about.version}
              </h3>
              <div className="about-view__badges">
                <span className="status-pill">
                  {t("help.licenseBadge", { license: about.license })}
                </span>
                {(about.isPrerelease || isPrereleaseVersion(about.version)) && (
                  <span className="status-pill about-view__prerelease-pill">
                    {t("help.prereleaseBadge")}
                  </span>
                )}
              </div>
            </div>
          </div>

          <p className="about-view__desc">{about.description}</p>

          <div className="about-view__details">
            <div className="about-detail-row">
              <span className="about-detail-row__label">{t("help.mcpPortLabel")}</span>
              <div className="about-detail-row__value-group">
                <code className="about-code">ws://127.0.0.1:{about.mcpPort}</code>
                <Button
                  variant="outlined"
                  size="sm"
                  icon={copiedEndpoint ? "check" : "content_copy"}
                  onClick={() => void handleCopyMcpEndpoint(about.mcpPort)}
                >
                  {copiedEndpoint ? t("help.copied") : t("help.copy")}
                </Button>
              </div>
            </div>

            <div className="about-detail-row">
              <span className="about-detail-row__label">{t("help.repoLabel")}</span>
              <a
                href={about.repository}
                target="_blank"
                rel="noreferrer"
                className="about-link"
                onClick={(event) => {
                  event.preventDefault();
                  void api.openExternalReferenceUrl(about.repository);
                }}
              >
                <span>{about.repository}</span>
                <Icon name="open_in_new" size={14} />
              </a>
            </div>
          </div>

          <section className="about-updates" aria-label={t("help.updatesAria")}>
            <div className="about-updates__header">
              <span className="about-detail-row__label">{t("help.updatesLabel")}</span>
              <Button
                variant="outlined"
                size="sm"
                icon="refresh"
                disabled={checkingUpdates}
                onClick={() => void handleCheckUpdates()}
              >
                {checkingUpdates ? t("help.checking") : t("help.checkUpdates")}
              </Button>
            </div>

            <div className="about-updates__checkbox">
              <input
                id={prereleaseCheckboxId}
                type="checkbox"
                checked={includePrereleases}
                onChange={(e) => {
                  setPrereleaseTouched(true);
                  setIncludePrereleases(e.target.checked);
                }}
              />
              <label htmlFor={prereleaseCheckboxId}>
                {t("help.includePrereleases")}
              </label>
            </div>

            {checkingUpdates ? (
              <div className="about-updates__loading" role="status" aria-live="polite">
                <M3LoadingIndicator
                  size="compact"
                  layout="row"
                  label={t("help.checkingGithub")}
                />
              </div>
            ) : updateError ? (
              <div className="about-updates__alert is-error" role="alert">
                <div className="about-updates__alert-head">
                  <Icon name="error" size={16} />
                  <span>{t("help.errUpdatesTitle")}</span>
                </div>
                <p className="about-updates__message">{updateError}</p>
                <div className="about-updates__actions">
                  <Button
                    variant="outlined"
                    size="sm"
                    icon="refresh"
                    onClick={() => void handleCheckUpdates()}
                  >
                    {t("common.retry")}
                  </Button>
                </div>
              </div>
            ) : updateResult ? (
              updateResult.isUpdateAvailable ? (
                <div className="about-updates__card is-available" role="status" aria-live="polite">
                  <div className="about-updates__card-head">
                    <Icon name="new_releases" size={18} className="about-updates__icon-accent" />
                    <strong className="about-updates__title">
                      {t("help.updateAvailable", { version: updateResult.latestVersion })}
                    </strong>
                    {updateResult.prerelease && (
                      <span className="status-pill about-view__prerelease-pill">
                        {t("help.prereleaseBadge")}
                      </span>
                    )}
                  </div>
                  {formatReleaseDate(updateResult.publishedAt) && (
                    <p className="about-updates__meta">
                      {t("help.publishedDate", {
                        date: formatReleaseDate(updateResult.publishedAt) ?? "",
                      })}
                    </p>
                  )}
                  {updateResult.notesPreview && (
                    <pre className="about-updates__notes">{updateResult.notesPreview}</pre>
                  )}
                  <div className="about-updates__actions">
                    <Button
                      variant="primary"
                      size="sm"
                      icon="open_in_new"
                      onClick={() => void api.openExternalReferenceUrl(updateResult.htmlUrl)}
                    >
                      {t("help.openReleasePage")}
                    </Button>
                  </div>
                </div>
              ) : (
                <div className="about-updates__card is-current" role="status" aria-live="polite">
                  <div className="about-updates__card-head">
                    <Icon name="check_circle" size={18} className="about-updates__icon-ok" />
                    <strong className="about-updates__title">
                      {t("help.upToDate", { version: updateResult.currentVersion })}
                    </strong>
                  </div>
                  {updateResult.latestVersion !== updateResult.currentVersion && (
                    <p className="about-updates__meta">
                      {t("help.latestRelease", { version: updateResult.latestVersion })}
                    </p>
                  )}
                  <div className="about-updates__actions">
                    <Button
                      variant="outlined"
                      size="sm"
                      icon="open_in_new"
                      onClick={() => void api.openExternalReferenceUrl(updateResult.htmlUrl)}
                    >
                      {t("help.viewReleases")}
                    </Button>
                  </div>
                </div>
              )
            ) : (
              <p className="about-updates__hint">
                {t("help.updatesHint")}
              </p>
            )}
          </section>
        </div>
      ) : null}
    </ModalDialog>
  );
}
