import { useEffect, useRef, useState } from "react";
import { useI18n } from "../../i18n";
import type { EditorMode } from "../../types/ipc";
import type { SearchResultSummary } from "./RichTextEditor";

export interface FindReplaceBarProps {
  open: boolean;
  showReplace: boolean;
  mode: EditorMode;
  onClose: () => void;
  onToggleReplace: () => void;
  onQueryChange: (query: string, matchCase: boolean) => SearchResultSummary;
  onFindNext: (query: string, matchCase: boolean) => SearchResultSummary;
  onFindPrev: (query: string, matchCase: boolean) => SearchResultSummary;
  onReplaceCurrent: (
    query: string,
    replacement: string,
    matchCase: boolean,
  ) => SearchResultSummary;
  onReplaceAll: (
    query: string,
    replacement: string,
    matchCase: boolean,
  ) => number;
}

export function FindReplaceBar({
  open,
  showReplace,
  mode,
  onClose,
  onToggleReplace,
  onQueryChange,
  onFindNext,
  onFindPrev,
  onReplaceCurrent,
  onReplaceAll,
}: FindReplaceBarProps) {
  const { t } = useI18n();
  const [query, setQuery] = useState("");
  const [replacement, setReplacement] = useState("");
  const [matchCase, setMatchCase] = useState(false);
  const [summary, setSummary] = useState<SearchResultSummary>({
    count: 0,
    currentIndex: 0,
  });
  const [statusNote, setStatusNote] = useState("");

  const findInputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (open) {
      window.setTimeout(() => {
        findInputRef.current?.focus();
        findInputRef.current?.select();
      }, 0);
    }
  }, [open]);

  useEffect(() => {
    if (!open) return;
    setStatusNote("");
    setSummary(onQueryChange(query, matchCase));
  }, [open, query, matchCase, mode, onQueryChange]);

  if (!open) return null;

  const modeLabel =
    mode === "rich"
      ? t("editor.tab.rich")
      : mode === "html"
        ? t("editor.tab.html")
        : t("editor.tab.css");

  const countText = !query
    ? t("editor.find.zeroMatches")
    : summary.count === 0
      ? t("editor.find.noMatches")
      : t("editor.find.matchOf", {
          current: summary.currentIndex,
          total: summary.count,
        });

  return (
    <div
      className="find-replace-bar"
      role="search"
      aria-label={t("editor.find.barAria", { mode: modeLabel })}
      onKeyDown={(e) => {
        if (e.key === "Escape") {
          e.stopPropagation();
          onClose();
        }
      }}
    >
      <div className="find-replace-row">
        <button
          type="button"
          className="find-toggle-replace-btn"
          aria-expanded={showReplace}
          aria-label={
            showReplace
              ? t("editor.find.hideReplaceAria")
              : t("editor.find.showReplaceAria")
          }
          title={
            showReplace
              ? t("editor.find.hideReplaceTitle")
              : t("editor.find.showReplaceTitle")
          }
          onClick={onToggleReplace}
        >
          <span className="material-symbols-rounded" aria-hidden="true">
            {showReplace ? "keyboard_arrow_up" : "keyboard_arrow_down"}
          </span>
        </button>

        <div className="find-input-group">
          <label htmlFor="editor-find-input" className="sr-only">
            {t("editor.find.inputLabel", { mode: modeLabel })}
          </label>
          <input
            ref={findInputRef}
            id="editor-find-input"
            type="text"
            className="find-text-input"
            placeholder={t("editor.find.inputPlaceholder", { mode: modeLabel })}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                if (e.shiftKey) {
                  setSummary(onFindPrev(query, matchCase));
                } else {
                  setSummary(onFindNext(query, matchCase));
                }
              }
            }}
          />
          <button
            type="button"
            className={`find-case-btn${matchCase ? " is-active" : ""}`}
            aria-pressed={matchCase}
            aria-label={t("editor.find.matchCase")}
            title={t("editor.find.matchCase")}
            onClick={() => setMatchCase((prev) => !prev)}
          >
            Aa
          </button>
        </div>

        <span className="find-match-count" aria-live="polite">
          {statusNote || countText}
        </span>

        <div className="find-nav-actions">
          <button
            type="button"
            className="toolbar-icon-btn"
            disabled={!query || summary.count === 0}
            aria-label={t("editor.find.prevMatchAria")}
            title={t("editor.find.prevMatchTitle")}
            onClick={() => setSummary(onFindPrev(query, matchCase))}
          >
            <span className="material-symbols-rounded" aria-hidden="true">
              arrow_upward
            </span>
          </button>
          <button
            type="button"
            className="toolbar-icon-btn"
            disabled={!query || summary.count === 0}
            aria-label={t("editor.find.nextMatchAria")}
            title={t("editor.find.nextMatchTitle")}
            onClick={() => setSummary(onFindNext(query, matchCase))}
          >
            <span className="material-symbols-rounded" aria-hidden="true">
              arrow_downward
            </span>
          </button>
          <button
            type="button"
            className="toolbar-icon-btn"
            aria-label={t("editor.find.closeAria")}
            title={t("editor.find.closeTitle")}
            onClick={onClose}
          >
            <span className="material-symbols-rounded" aria-hidden="true">
              close
            </span>
          </button>
        </div>
      </div>

      {showReplace && (
        <div className="find-replace-row find-replace-secondary">
          <div className="find-input-group">
            <label htmlFor="editor-replace-input" className="sr-only">
              {t("editor.find.replaceLabel")}
            </label>
            <input
              id="editor-replace-input"
              type="text"
              className="find-text-input"
              placeholder={t("editor.find.replacePlaceholder")}
              value={replacement}
              onChange={(e) => setReplacement(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  setSummary(onReplaceCurrent(query, replacement, matchCase));
                }
              }}
            />
          </div>

          <div className="find-replace-actions">
            <button
              type="button"
              className="editor-btn-outlined"
              disabled={!query || summary.count === 0}
              onClick={() =>
                setSummary(onReplaceCurrent(query, replacement, matchCase))
              }
            >
              {t("editor.find.replaceBtn")}
            </button>
            <button
              type="button"
              className="editor-btn-tonal"
              disabled={!query || summary.count === 0}
              onClick={() => {
                const replaced = onReplaceAll(query, replacement, matchCase);
                setSummary({ count: 0, currentIndex: 0 });
                setStatusNote(
                  replaced === 1
                    ? t("editor.find.replacedOne")
                    : t("editor.find.replacedMany", { count: replaced }),
                );
              }}
            >
              {t("editor.find.replaceAllBtn")}
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
