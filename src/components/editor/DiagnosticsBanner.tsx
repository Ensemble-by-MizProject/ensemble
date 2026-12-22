import { useEffect, useMemo, useRef, useState } from "react";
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

  const summaryText = isClean
    ? "0 AO3 HTML, Work Skin CSS, or plugin problems found."
    : `${combined.length} ${combined.length === 1 ? "issue" : "issues"}: ${
        errorCount > 0 ? `${errorCount} ${errorCount === 1 ? "error" : "errors"}` : ""
      }${errorCount > 0 && warningCount > 0 ? ", " : ""}${
        warningCount > 0
          ? `${warningCount} ${warningCount === 1 ? "warning" : "warnings"}`
          : ""
      }`;

  const targetChipLabel = (target: "html" | "css" | "prose") => {
    if (target === "css") return "CSS";
    if (target === "prose") return "Prose";
    return "HTML";
  };

  return (
    <section
      ref={popupRef}
      className={`diagnostics-popup ${statusClass}`}
      role="dialog"
      aria-label="AO3 HTML, Work Skin CSS, and plugin diagnostics"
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
          aria-label="Close diagnostics popup"
          title="Close (Escape)"
          onClick={onClose}
        >
          <span className="material-symbols-rounded" aria-hidden="true">
            close
          </span>
        </button>
      </header>

      <div className="diagnostics-popup__filters" role="tablist" aria-label="Filter diagnostics source">
        <button
          type="button"
          role="tab"
          aria-selected={filter === "all"}
          className={`diagnostics-filter-pill${filter === "all" ? " is-active" : ""}`}
          onClick={() => setFilter("all")}
        >
          All ({combined.length})
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={filter === "html"}
          className={`diagnostics-filter-pill${filter === "html" ? " is-active" : ""}`}
          onClick={() => setFilter("html")}
        >
          HTML ({htmlIssues.length})
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={filter === "css"}
          className={`diagnostics-filter-pill${filter === "css" ? " is-active" : ""}`}
          onClick={() => setFilter("css")}
        >
          Work Skin CSS ({cssIssues.length})
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={filter === "plugins"}
          className={`diagnostics-filter-pill${filter === "plugins" ? " is-active" : ""}`}
          onClick={() => setFilter("plugins")}
        >
          Plugins ({pluginDiagnostics.length})
        </button>

        {pluginDiagnostics.length > 0 && onClearPluginDiagnostics && (
          <button
            type="button"
            className="diagnostics-clear-btn"
            onClick={() => onClearPluginDiagnostics()}
          >
            Clear plugins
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
              ? "Chapter HTML, Work Skin CSS, and plugins report no active issues."
              : filter === "html"
                ? "No HTML issues detected in this chapter."
                : filter === "css"
                  ? "No Work Skin CSS issues detected."
                  : "No plugin diagnostics reported."}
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
                        Plugin: {entry.pluginName}
                      </span>{" "}
                    </>
                  )}
                  <strong>
                    {entry.severity === "error" ? "Error" : "Warning"} at line {entry.line}, col{" "}
                    {entry.col}:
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
                  ? `Jump to paragraph ${entry.line}`
                  : `Jump to line ${entry.line}`}
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
