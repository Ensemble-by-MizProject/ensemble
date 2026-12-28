import { useEffect, useMemo, useRef, useState } from "react";
import { useI18n } from "../../i18n";
import type {
  DiagnosticItemDto,
  PluginDiagnosticDescriptorDto,
} from "../../types/ipc";

export interface DiagnosticsBannerProps {
  open: boolean;
  htmlIssues: DiagnosticItemDto[];
  cssIssues: DiagnosticItemDto[];
  pluginDiagnostics?: PluginDiagnosticDescriptorDto[];
  onClearPluginDiagnostics?: (pluginId?: string) => void;
  onClose: () => void;
  onJumpToLine: (target: "html" | "css" | "prose", line: number, col?: number) => void;
}

type DiagnosticsFilter = "all" | "html" | "css" | "plugins";

interface TaggedDiagnostic {
  id: string;
  source: "html" | "css" | "plugins";
  target: "html" | "css" | "prose";
  severity: "error" | "warning";
  line: number;
  col: number;
  message: string;
  fixHint: string;
  pluginName?: string;
}

export function DiagnosticsBanner({
  open,
  htmlIssues,
  cssIssues,
  pluginDiagnostics = [],
  onClearPluginDiagnostics,
  onClose,
  onJumpToLine,
}: DiagnosticsBannerProps) {
  const { t } = useI18n();
  const popupRef = useRef<HTMLElement | null>(null);
  const [filter, setFilter] = useState<DiagnosticsFilter>("all");

  useEffect(() => {
    if (!open) return;

    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        onClose();
      }
    };

    const handlePointerDown = (event: PointerEvent) => {
      const target = event.target as HTMLElement | null;
      if (!target) return;
      if (popupRef.current?.contains(target)) return;
      if (target.closest(".titlebar__diag-chip")) return;
      onClose();
    };

    window.addEventListener("keydown", handleKeyDown);
    window.addEventListener("pointerdown", handlePointerDown);
    return () => {
      window.removeEventListener("keydown", handleKeyDown);
      window.removeEventListener("pointerdown", handlePointerDown);
    };
  }, [open, onClose]);

  const combined: TaggedDiagnostic[] = useMemo(
    () => [
      ...htmlIssues.map((item, idx) => ({
        id: `html-${item.line}-${item.col}-${idx}`,
        source: "html" as const,
        target: "html" as const,
        severity: item.severity,
        line: item.line,
        col: item.col,
        message: item.message,
        fixHint: item.fixHint,
      })),
      ...cssIssues.map((item, idx) => ({
        id: `css-${item.line}-${item.col}-${idx}`,
        source: "css" as const,
        target: "css" as const,
        severity: item.severity,
        line: item.line,
        col: item.col,
        message: item.message,
        fixHint: item.fixHint,
      })),
      ...pluginDiagnostics.map((item) => ({
        id: `plugin-${item.id}`,
        source: "plugins" as const,
        target: item.target,
        severity: item.severity,
        line: item.line,
        col: item.col,
        message: item.message,
        fixHint: item.fixHint,
        pluginName: item.pluginName,
      })),
    ],
    [htmlIssues, cssIssues, pluginDiagnostics],
  );

  const visibleIssues = useMemo(() => {
    if (filter === "html") return combined.filter((d) => d.source === "html");
    if (filter === "css") return combined.filter((d) => d.source === "css");
    if (filter === "plugins") return combined.filter((d) => d.source === "plugins");
    return combined;
  }, [combined, filter]);

  if (!open) return null;

  const errorCount = combined.filter((d) => d.severity === "error").length;
  const warningCount = combined.filter((d) => d.severity === "warning").length;
  const isClean = combined.length === 0;
  const hasErrors = errorCount > 0;
  const statusClass = isClean ? "is-clean" : hasErrors ? "is-error" : "is-warning";

  const summaryParts: string[] = [];
  if (errorCount > 0) {
    summaryParts.push(
      errorCount === 1
        ? t("editor.diagnostics.errorOne", { count: errorCount })
        : t("editor.diagnostics.errorMany", { count: errorCount }),
    );
  }
  if (warningCount > 0) {
    summaryParts.push(
      warningCount === 1
        ? t("editor.diagnostics.warningOne", { count: warningCount })
        : t("editor.diagnostics.warningMany", { count: warningCount }),
    );
  }

  const summaryText = isClean
    ? t("editor.diagnostics.cleanSummary")
    : t("editor.diagnostics.summaryFormat", {
        total: combined.length,
        issueWord:
          combined.length === 1
            ? t("editor.diagnostics.issueOne")
            : t("editor.diagnostics.issueMany"),
        details: summaryParts.join(", "),
      });

  const targetChipLabel = (target: "html" | "css" | "prose") => {
    if (target === "css") return t("editor.diagnostics.chipCss");
    if (target === "prose") return t("editor.diagnostics.chipProse");
    return t("editor.diagnostics.chipHtml");
  };

  return (
    <section
      ref={popupRef}
      className={`diagnostics-popup ${statusClass}`}
      role="dialog"
      aria-label={t("editor.diagnostics.ariaLabel")}
    >
      <header className="diagnostics-popup__header">
        <div className="diagnostics-banner-summary">
          <span
            className="material-symbols-rounded diagnostics-status-icon"
            aria-hidden="true"
          >
            {isClean ? "check_circle" : hasErrors ? "error" : "warning"}
          </span>
          <span className="diagnostics-summary-text">{summaryText}</span>
        </div>

        <button
          type="button"
          className="diagnostics-dismiss-btn"
          aria-label={t("editor.diagnostics.closeAria")}
          title={t("editor.find.closeTitle")}
          onClick={onClose}
        >
          <span className="material-symbols-rounded" aria-hidden="true">
            close
          </span>
        </button>
      </header>

      <div
        className="diagnostics-popup__filters"
        role="tablist"
        aria-label={t("editor.diagnostics.filterAria")}
      >
        <button
          type="button"
          role="tab"
          aria-selected={filter === "all"}
          className={`diagnostics-filter-pill${filter === "all" ? " is-active" : ""}`}
          onClick={() => setFilter("all")}
        >
          {t("editor.diagnostics.filterAll", { count: combined.length })}
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={filter === "html"}
          className={`diagnostics-filter-pill${filter === "html" ? " is-active" : ""}`}
          onClick={() => setFilter("html")}
        >
          {t("editor.diagnostics.filterHtml", { count: htmlIssues.length })}
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={filter === "css"}
          className={`diagnostics-filter-pill${filter === "css" ? " is-active" : ""}`}
          onClick={() => setFilter("css")}
        >
          {t("editor.diagnostics.filterCss", { count: cssIssues.length })}
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={filter === "plugins"}
          className={`diagnostics-filter-pill${filter === "plugins" ? " is-active" : ""}`}
          onClick={() => setFilter("plugins")}
        >
          {t("editor.diagnostics.filterPlugins", {
            count: pluginDiagnostics.length,
          })}
        </button>

        {pluginDiagnostics.length > 0 && onClearPluginDiagnostics && (
          <button
            type="button"
            className="diagnostics-clear-btn"
            onClick={() => onClearPluginDiagnostics()}
          >
            {t("editor.diagnostics.clearPlugins")}
          </button>
        )}
      </div>

      {visibleIssues.length === 0 ? (
        <div className="diagnostics-popup__empty">
          <span className="material-symbols-rounded" aria-hidden="true">
            check_circle
          </span>
          <span>
            {filter === "all"
              ? t("editor.diagnostics.emptyAll")
              : filter === "html"
                ? t("editor.diagnostics.emptyHtml")
                : filter === "css"
                  ? t("editor.diagnostics.emptyCss")
                  : t("editor.diagnostics.emptyPlugins")}
          </span>
        </div>
      ) : (
        <ul className="diagnostics-issue-list">
          {visibleIssues.map((entry) => (
            <li
              key={entry.id}
              className={`diagnostics-issue-row is-${entry.severity}`}
            >
              <span
                className="material-symbols-rounded diagnostics-row-icon"
                aria-hidden="true"
              >
                {entry.severity === "error" ? "error" : "warning"}
              </span>
              <div className="diagnostics-row-body">
                <div className="diagnostics-row-msg">
                  <span className="diagnostics-source-chip">
                    {targetChipLabel(entry.target)}
                  </span>{" "}
                  {entry.pluginName && (
                    <>
                      <span className="diagnostics-plugin-chip">
                        {t("editor.diagnostics.pluginBadge", {
                          name: entry.pluginName,
                        })}
                      </span>{" "}
                    </>
                  )}
                  <strong>
                    {t("editor.diagnostics.location", {
                      severity:
                        entry.severity === "error"
                          ? t("editor.diagnostics.severityError")
                          : t("editor.diagnostics.severityWarning"),
                      line: entry.line,
                      col: entry.col,
                    })}
                  </strong>{" "}
                  <span>{entry.message}</span>
                </div>
                {entry.fixHint && <p className="diagnostics-row-hint">{entry.fixHint}</p>}
              </div>
              <button
                type="button"
                className="diagnostics-jump-btn"
                onClick={() => {
                  onJumpToLine(entry.target, entry.line, entry.col);
                  onClose();
                }}
              >
                {entry.target === "prose"
                  ? t("editor.diagnostics.jumpParagraph", { line: entry.line })
                  : t("editor.diagnostics.jumpLine", { line: entry.line })}
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
