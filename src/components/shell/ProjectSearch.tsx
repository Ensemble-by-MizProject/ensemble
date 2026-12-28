import { useCallback, useEffect, useRef, useState } from "react";
import { useI18n } from "../../i18n";
import { api } from "../../lib/tauri";
import { PAGE_SIZE, type SearchOptions, type SearchPage, type SearchTarget } from "../../lib/projectSearch";
import type { EditorMode, WorkspaceStateDto } from "../../types/ipc";
import { ReplaceReview } from "./ReplaceReview";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { M3LoadingIndicator } from "../ui/M3LoadingIndicator";

interface Group extends SearchPage {
  chapterId: string | null;
  title: string;
}

interface Props {
  visible: boolean;
  workspace: WorkspaceStateDto;
  onJump: (target: SearchTarget) => void;
  onApply: (payload: Uint8Array) => Promise<void>;
  focusRequest: { replace: boolean };
}

const scopeIcons = { all: "select_all", rich: "edit_note", html: "code", css: "brush" };
const scopes = ["all", "rich", "html", "css"] as const;
const scopeKeys = {
  all: "snapshots.filterAll",
  rich: "editor.tab.rich",
  html: "projectSearch.html",
  css: "projectSearch.css",
} as const;

function Results({ mode, groups, onJump, onPage, busy, replacement, onReplace }: {
  mode: EditorMode;
  groups: Group[];
  onJump: Props["onJump"];
  onPage: (group: Group, offset: number) => void;
  busy: boolean;
  replacement?: string;
  onReplace: Props["onJump"];
}) {
  const { t } = useI18n();
  const [limit, setLimit] = useState(20);
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});
  const subset = groups.filter(group => group.mode === mode);
  if (!subset.length) return null;
  const isOpen = (group: Group, index: number) => expanded[group.chapterId ?? "css"] ?? index < 2;
  return (
    <section className="search-section">
      <h3>{t(`editor.tab.${mode}`)} <span>{subset.reduce((sum, g) => sum + g.count, 0)}</span></h3>
      {subset.slice(0, limit).map((group, index) => (
        <details key={group.chapterId ?? "css"} open={isOpen(group, index)} onToggle={event => {
          const open = event.currentTarget.open;
          if (open !== isOpen(group, index)) {
            setExpanded(prev => ({ ...prev, [group.chapterId ?? "css"]: open }));
          }
        }}>
          <summary>
            <Icon name="chevron_right" size={17} />
            <span>{group.chapterId ? group.title : "workskin.css"}</span>
            <span className="search-count">{group.count}</span>
          </summary>
          {isOpen(group, index) && group.hits.map(hit => (
            <div className="search-hit-row" key={hit.line + "-" + hit.column}>
              <button className="search-hit" type="button"
                onClick={() => onJump({ chapterId: group.chapterId, mode, hit })}>
                <span className="search-line">{hit.line}</span>
                <span className="search-snippet">{hit.before}{replacement === undefined
                  ? <mark>{hit.match}</mark>
                  : <><del>{hit.match}</del><ins>{replacement}</ins></>}{hit.after}</span>
              </button>
              {replacement !== undefined && <Button variant="icon" size="sm" icon="find_replace"
                aria-label={t("projectSearch.replaceAt", { line: hit.line, column: hit.column })}
                title={t("editor.find.replaceBtn")} disabled={busy || replacement === hit.match}
                onClick={() => onReplace({ chapterId: group.chapterId, mode, hit })} />}
            </div>
          ))}
          {isOpen(group, index) && group.count > PAGE_SIZE && (
            <div className="search-pages">
              <Button variant="icon" size="sm" icon="chevron_left" aria-label={t("projectSearch.previous")}
                disabled={busy || !group.offset} onClick={() => onPage(group, group.offset - PAGE_SIZE)} />
              <span>{group.offset + 1}–{group.offset + group.hits.length} / {group.count}</span>
              <Button variant="icon" size="sm" icon="chevron_right" aria-label={t("common.next")}
                disabled={busy || group.offset + PAGE_SIZE >= group.count} onClick={() => onPage(group, group.offset + PAGE_SIZE)} />
            </div>
          )}
        </details>
      ))}
      {subset.length > limit && (
        <Button variant="text" size="sm" onClick={() => setLimit(n => n + 20)}>{t("projectSearch.more")}</Button>
      )}
    </section>
  );
}

export function ProjectSearch({ visible, workspace, onJump, onApply, focusRequest }: Props) {
  const { t } = useI18n();
  const [showReplace, setShowReplace] = useState(false);
  const [replacement, setReplacement] = useState("");
  const [review, setReview] = useState<SearchTarget | "all" | null>(null);
  const [replaced, setReplaced] = useState(0);
  const closeReview = useCallback(() => setReview(null), []);
  const replaceInput = useRef<HTMLInputElement>(null);
  const [query, setQuery] = useState("");
  const [scope, setScope] = useState<SearchOptions["scope"]>("all");
  const [matchCase, setMatchCase] = useState(false);
  const [wholeWord, setWholeWord] = useState(false);
  const [groups, setGroups] = useState<Group[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState(false);
  const [revision, setRevision] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  const source = useRef(workspace);
  const page = useRef<(group: Group, offset: number) => void>(null);
  const chapterList = visible && scope !== "css" ? JSON.stringify(workspace.chapters.map(ch => [ch.id, ch.title, ch.wordCount])) : "";
  const css = visible && (scope === "css" || scope === "all") ? workspace.metadata?.workSkinCss : undefined;

  useEffect(() => { setReplaced(0); }, [query, scope, wholeWord, matchCase, replacement, visible]);

  useEffect(() => {
    if (!visible) return;
    if (focusRequest.replace) setShowReplace(true);
    input.current?.focus();
    input.current?.select();
  }, [focusRequest, visible]);

  useEffect(() => {
    const before = source.current.activeChapter;
    const after = workspace.activeChapter;
    source.current = workspace;
    if (visible && scope !== "css" && before?.id === after?.id && before?.html !== after?.html) setRevision(n => n + 1);
  }, [workspace, visible, scope]);

  useEffect(() => {
    let active = true;
    let worker: Worker | undefined;
    setError(false);
    setGroups([]);
    setBusy(visible && !!query.trim());
    if (!visible || !query.trim()) return;

    async function read(chapterId: string | null, mode: SearchOptions["scope"], offset = 0) {
      const current = source.current;
      const body = chapterId === null ? current.metadata?.workSkinCss ?? ""
        : chapterId === current.activeChapter?.id ? current.activeChapter.html
        : await api.readSearchChapter(chapterId);
      if (!active) return [];
      const options = { query, scope: mode, matchCase, wholeWord };
      return new Promise<SearchPage[]>((resolve, reject) => {
        worker ??= new Worker(new URL("../../lib/projectSearch.worker.ts", import.meta.url), { type: "module" });
        worker.onmessage = event => resolve(event.data);
        worker.onerror = reject;
        worker.onmessageerror = reject;
        worker.postMessage({ body, options, offset }, body instanceof ArrayBuffer ? [body] : []);
      });
    }

    function failed() {
      if (!active) return;
      setBusy(false);
      setError(true);
      worker?.terminate();
      page.current = null;
    }

    // Pull one chapter at a time. The worker owns the transferred buffer and
    // the next cache read waits for its reply, including on slow machines.
    async function run() {
      const next: Group[] = [];
      const docs = scope === "css" ? [] : [...source.current.chapters];
      for (const chapter of docs) {
        const pages = await read(chapter.id, scope);
        if (!active) return;
        for (const result of pages) {
          if (result.count) next.push({ ...result, chapterId: chapter.id, title: chapter.title });
        }
      }
      if (scope === "all" || scope === "css") {
        const [result] = await read(null, "css");
        if (result?.count) next.push({ ...result, chapterId: null, title: "" });
      }
      if (!active) return;
      setGroups(next);
      setBusy(false);
      if (next.every(group => group.count <= PAGE_SIZE)) {
        worker?.terminate();
        return;
      }
      page.current = (group, offset) => {
        setBusy(true);
        void read(group.chapterId, group.mode, offset).then(([result]) => {
          if (!active) return;
          setGroups(items => items.map(item => item === group ? { ...item, ...result } : item));
          setBusy(false);
        }).catch(failed);
      };
    }
    const timer = window.setTimeout(() => { void run().catch(failed); }, 200);
    return () => {
      active = false;
      window.clearTimeout(timer);
      worker?.terminate();
      page.current = null;
    };
  }, [visible, query, scope, matchCase, wholeWord, chapterList, css, revision]);

  if (!visible) return null;
  const count = groups.reduce((sum, g) => sum + g.count, 0);
  return (
    <div className="project-search">
      <div className="search-form-heading">
        <label className="pane-label" htmlFor="project-search-query">{t("projectSearch.query")}</label>
        <Button variant="text" size="sm" icon={showReplace ? "expand_more" : "chevron_right"}
          aria-expanded={showReplace} aria-controls="project-replace"
          onClick={() => {
            setShowReplace(!showReplace);
            requestAnimationFrame(() => (showReplace ? input : replaceInput).current?.focus());
          }}>{t("editor.find.replaceBtn")}</Button>
      </div>
      <div className="project-search-input">
        <input type="text" ref={input} id="project-search-query" autoComplete="off" spellCheck={false}
          maxLength={256} value={query} onChange={event => setQuery(event.target.value)}
          onKeyDown={event => {
            if (event.key === "Escape" && query) {
              event.stopPropagation();
              setQuery("");
            }
          }} />
        {query && <Button variant="icon" size="sm" icon="close" aria-label={t("common.clear")}
          onClick={() => { setQuery(""); input.current?.focus(); }} />}
        <Button variant="icon" size="sm" icon="match_case" title={t("editor.find.matchCase")}
          aria-label={t("editor.find.matchCase")} aria-pressed={matchCase} onClick={() => setMatchCase(v => !v)} />
        <Button variant="icon" size="sm" icon="match_word" title={t("projectSearch.word")}
          aria-label={t("projectSearch.word")} aria-pressed={wholeWord} onClick={() => setWholeWord(v => !v)} />
      </div>
      <div id="project-replace" hidden={!showReplace}>
        <div className="project-search-input">
          <input type="text" ref={replaceInput} id="project-replace-input" autoComplete="off" spellCheck={false}
            maxLength={1024} aria-label={t("editor.find.replaceLabel")} placeholder={t("editor.find.replaceLabel")}
            value={replacement} onChange={event => setReplacement(event.target.value)}
            onKeyDown={event => {
              if (event.key === "Escape") {
                event.stopPropagation();
                setShowReplace(false);
                input.current?.focus();
              }
            }} />
          <Button className="replace-all" variant="text" size="sm" icon="find_replace" title={t("editor.find.replaceAllBtn")}
            aria-label={t("editor.find.replaceAllBtn")} disabled={!count || busy || error}
            onClick={() => setReview("all")}>{t("editor.find.replaceAllBtn")}</Button>
        </div>
      </div>
      <div className="pane-scopes" role="group" aria-label={t("projectSearch.scope")}>
        {scopes.map(id => <button type="button" key={id} aria-pressed={scope === id}
          aria-label={t(scopeKeys[id])} title={t(scopeKeys[id])} onClick={() => setScope(id)}>
          <Icon name={scopeIcons[id]} size={17} /><span>{t(scopeKeys[id])}</span>
        </button>)}
      </div>
      <div className="search-feedback" role="status">
        {!!replaced && <div>{t(replaced === 1 ? "editor.find.replacedOne" : "editor.find.replacedMany", { count: replaced })}</div>}
        {busy ? <M3LoadingIndicator size="compact" label={t("projectSearch.loading")} />
          : error ? <>{t("projectSearch.error")}<Button variant="text" size="sm"
              onClick={() => setRevision(n => n + 1)}>{t("common.retry")}</Button></>
          : !query.trim() ? t("projectSearch.hint")
          : !count ? t("projectSearch.empty")
          : t("projectSearch.count", { count })}
      </div>
      <div className="pane-scroll search-results" aria-busy={busy} key={[query, scope, matchCase, wholeWord].join("/")}>
        {scopes.slice(1).map(mode => mode !== "all" && <Results key={mode} mode={mode}
          replacement={showReplace ? replacement : undefined} onReplace={setReview}
          groups={groups} busy={busy || error} onJump={onJump} onPage={(group, offset) => page.current?.(group, offset)} />)}
      </div>
      {review && <ReplaceReview workspace={workspace} options={{ query, scope, wholeWord, matchCase }}
        replacement={replacement} target={review === "all" ? undefined : review}
        onApply={onApply} onCancel={closeReview} onDone={total => {
          closeReview();
          setReplaced(total);
          setRevision(n => n + 1);
        }} />}
    </div>
  );
}
