import { useCallback, useEffect, useId, useMemo, useState } from "react";
import { api, copyToClipboard } from "../../lib/tauri";
import type { AboutInfoDto, HelpTopicDto } from "../../types/ipc";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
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

export function HelpAboutModal({
  open,
  mode,
  onClose,
  onModeChange,
}: HelpAboutModalProps) {
  const searchId = useId();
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
        err instanceof Error ? err.message : String(err || "Could not load help topics."),
      );
    } finally {
      setLoadingTopics(false);
    }
  }, []);

  const loadAbout = useCallback(async () => {
    setLoadingAbout(true);
    setAboutError("");
    try {
      const info = await api.getAboutInfo();
      setAbout(info);
    } catch (err) {
      setAboutError(
        err instanceof Error ? err.message : String(err || "Could not load application info."),
      );
    } finally {
      setLoadingAbout(false);
    }
  }, []);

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
      title={activeMode === "help" ? "Ensemble Help Guide" : "About Ensemble"}
      subtitle={
        activeMode === "help"
          ? "Documentation for AO3 workflows, Work Skins, Lore Graph, MCP, and plugins"
          : "Application version, license, repository, and embedded MCP details"
      }
      icon={activeMode === "help" ? "help" : "info"}
      size={activeMode === "help" ? "xl" : "sm"}
      headerActions={
        <div className="editor-mode-track" role="tablist" aria-label="Help and About modes">
          <button
            type="button"
            role="tab"
            aria-selected={activeMode === "help"}
            className={`editor-mode-tab${activeMode === "help" ? " is-active" : ""}`}
            onClick={() => switchMode("help")}
          >
            <Icon name="menu_book" size={15} />
            <span>Help Guide</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={activeMode === "about"}
            className={`editor-mode-tab${activeMode === "about" ? " is-active" : ""}`}
            onClick={() => switchMode("about")}
          >
            <Icon name="info" size={15} />
            <span>About</span>
          </button>
        </div>
      }
      footer={
        <Button variant="outlined" onClick={onClose}>
          Close
        </Button>
      }
    >
      {activeMode === "help" ? (
        loadingTopics && topics.length === 0 ? (
          <LoadingStateCard title="Loading help documentation..." />
        ) : topicsError ? (
          <ErrorStateCard
            title="Could not load help topics"
            cause={topicsError}
            onRetry={() => void loadHelp()}
          />
        ) : (
          <div className="help-layout">
            <aside className="help-sidebar" aria-label="Help topics">
              <div className="form-field help-sidebar__search">
                <label htmlFor={searchId} className="sr-only">
                  Search help topics
                </label>
                <div className="search-input-wrap">
                  <Icon name="search" size={16} className="search-input-wrap__icon" />
                  <input
                    id={searchId}
                    type="search"
                    className="form-input search-input-wrap__input"
                    value={searchQuery}
                    onChange={(e) => setSearchQuery(e.target.value)}
                    placeholder="Search help topics..."
                  />
                </div>
              </div>

              {filteredTopics.length === 0 ? (
                <EmptyStateCard
                  icon="search_off"
                  title="No matching topics"
                  description="Try a different keyword or clear the filter."
                  actionLabel="Clear Search"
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

            <article className="help-article-pane" aria-label="Help topic article">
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
                  title="Select a help topic"
                  description="Choose a topic from the sidebar to read its guide."
                />
              )}
            </article>
          </div>
        )
      ) : loadingAbout && !about ? (
        <LoadingStateCard title="Loading application info..." compact />
      ) : aboutError ? (
        <ErrorStateCard
          title="Could not load application info"
          cause={aboutError}
          onRetry={() => void loadAbout()}
          compact
        />
      ) : about ? (
        <div className="about-view">
          <div className="about-view__hero">
            <img
              src={appIconUrl}
              alt="Ensemble application icon"
              width={64}
              height={64}
              className="about-view__icon"
              draggable={false}
            />
            <div>
              <h3 className="about-view__name">
                {about.name} v{about.version}
              </h3>
              <span className="status-pill">{about.license} License</span>
            </div>
          </div>

          <p className="about-view__desc">{about.description}</p>

          <div className="about-view__details">
            <div className="about-detail-row">
              <span className="about-detail-row__label">Embedded MCP Port</span>
              <div className="about-detail-row__value-group">
                <code className="about-code">ws://127.0.0.1:{about.mcpPort}</code>
                <Button
                  variant="outlined"
                  size="sm"
                  icon={copiedEndpoint ? "check" : "content_copy"}
                  onClick={() => void handleCopyMcpEndpoint(about.mcpPort)}
                >
                  {copiedEndpoint ? "Copied" : "Copy"}
                </Button>
              </div>
            </div>

            <div className="about-detail-row">
              <span className="about-detail-row__label">Repository</span>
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
        </div>
      ) : null}
    </ModalDialog>
  );
}
