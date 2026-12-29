import {
  forwardRef,
  useCallback,
  useEffect,
  useImperativeHandle,
  useMemo,
  useRef,
  useState,
} from "react";
import { useI18n } from "../../i18n";
import { copyToClipboard } from "../../lib/tauri";
import { ContextMenu, type ContextMenuItem } from "../ui/ContextMenu";

export type Ao3PreviewTheme = "default" | "reversi";

export interface EditorSyncAnchor {
  source: "rich" | "html";
  reason: "scroll" | "cursor" | "edit";
  line?: number;
  blockIndex?: number;
  ratio: number;
  viewportOffsetY?: number;
  scrollTop?: number;
  topInset?: number;
  seq: number;
}

export interface PreviewScrollPayload {
  line?: number;
  blockIndex?: number;
  ratio: number;
}

export interface Ao3LivePreviewHandle {
  openFind: () => void;
  closeFind: () => void;
  focusPreview: () => void;
}

export interface Ao3LivePreviewProps {
  chapterTitle: string;
  chapterHtml: string;
  workSkinCss: string;
  initialPreviewTheme?: Ao3PreviewTheme;
  syncAnchor?: EditorSyncAnchor | null;
  syncEnabled?: boolean;
  onToggleSync?: () => void;
  onPreviewScrollSync?: (payload: PreviewScrollPayload) => void;
}

const PREVIEW_DROPPED_TAGS = new Set([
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

const PREVIEW_ALLOWED_ATTRS = new Set([
  "class",
  "id",
  "title",
  "alt",
  "href",
  "src",
  "width",
  "height",
  "colspan",
  "rowspan",
  "align",
  "name",
  "rel",
  "target",
  "cite",
  "start",
  "reversed",
]);

function isSafePreviewUrl(attr: "href" | "src", rawVal: string): boolean {
  const normalized = rawVal
    .replace(/[\u0000-\u0020]+/g, "")
    .trim()
    .toLowerCase();
  if (!normalized) {
    return attr === "href";
  }
  if (attr === "src") {
    return normalized.startsWith("https://");
  }
  // href: reject protocol-relative URLs (`//example.org`, `\\example.org`, `/\...`, `\/...`)
  if (
    normalized.startsWith("//") ||
    normalized.startsWith("\\\\") ||
    normalized.startsWith("/\\") ||
    normalized.startsWith("\\/")
  ) {
    return false;
  }
  if (
    normalized.startsWith("#") ||
    normalized.startsWith("https://") ||
    normalized.startsWith("http://") ||
    normalized.startsWith("mailto:")
  ) {
    return true;
  }
  const beforeDelim = normalized.split(/[/?#]/)[0] ?? "";
  return !beforeDelim.includes(":");
}

function sanitizePreviewChapterHtml(
  rawHtml: string,
  allowRemoteMedia: boolean,
): { html: string; blockedImageCount: number } {
  const parser = new DOMParser();
  const parsed = parser.parseFromString(rawHtml, "text/html");
  const outDoc = document.implementation.createHTMLDocument("");
  let blockedImageCount = 0;

  const cleanNode = (node: Node): Node | null => {
    if (node.nodeType === Node.TEXT_NODE) {
      return outDoc.createTextNode(node.textContent ?? "");
    }
    if (node.nodeType !== Node.ELEMENT_NODE) {
      return null;
    }

    const srcEl = node as Element;
    const tag = srcEl.tagName.toLowerCase();
    if (PREVIEW_DROPPED_TAGS.has(tag)) {
      return null;
    }

    const cleanEl = outDoc.createElement(tag);
    for (const attr of Array.from(srcEl.attributes)) {
      const name = attr.name.toLowerCase();
      if (name.startsWith("on") || name === "style" || !PREVIEW_ALLOWED_ATTRS.has(name)) {
        continue;
      }
      if ((name === "href" || name === "src") && !isSafePreviewUrl(name, attr.value)) {
        continue;
      }
      if (tag === "img" && name === "src" && !allowRemoteMedia) {
        blockedImageCount += 1;
        cleanEl.setAttribute("data-remote-blocked", "true");
        cleanEl.setAttribute("data-blocked-src", attr.value);
        continue;
      }
      cleanEl.setAttribute(name, attr.value);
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
  return { html: container.innerHTML, blockedImageCount };
}

function decodeCssEscapesForInspection(rawCss: string): string {
  // Strip CSS comments first (`/* ... */`), then decode CSS hex (`\XX `) and backslash escapes
  // so obfuscated directives like `\75\72\6c(...)` or `url(\68 ttps://...)` are normalized cleanly.
  const withoutComments = rawCss.replace(/\/\*[\s\S]*?\*\//g, "");
  return withoutComments
    .replace(/\\([0-9a-fA-F]{1,6})\s?/g, (_m, hex: string) => {
      const code = Number.parseInt(hex, 16);
      if (code <= 0 || code > 0x10ffff || (code >= 0xd800 && code <= 0xdfff)) {
        return "";
      }
      const ch = String.fromCodePoint(code);
      return ch === "\n" || ch === "\r" || ch === "\f" ? " " : ch;
    })
    .replace(/\\([^\r\n\f0-9a-fA-F])/g, "$1");
}

function sanitizePreviewWorkSkinCss(
  rawCss: string,
  allowRemoteMedia: boolean,
): { css: string; externalCount: number } {
  let externalCount = 0;
  const decoded = decodeCssEscapesForInspection(rawCss);
  const blockedDirectiveRe =
    /@import\s+[^;]+;|(?:url|image-set|-webkit-image-set|src)\s*\([^)]*\)/gi;

  if (allowRemoteMedia) {
    decoded.replace(blockedDirectiveRe, (match) => {
      externalCount += 1;
      return match;
    });
    return { css: rawCss, externalCount };
  }

  // Deny-by-default on decoded tokens so CSS escapes cannot smuggle url()/import fetches.
  const next = decoded.replace(blockedDirectiveRe, (match) => {
    externalCount += 1;
    return match.toLowerCase().startsWith("@import")
      ? "/* @import blocked in preview */"
      : "none";
  });

  return { css: next, externalCount };
}

const SYNC_TAGS = new Set([
  "p",
  "h1",
  "h2",
  "h3",
  "h4",
  "h5",
  "h6",
  "blockquote",
  "div",
  "hr",
  "ul",
  "ol",
  "pre",
  "figure",
  "table",
]);

function annotateHtmlWithSourceLines(safeHtml: string): string {
  let out = "";
  let line = 1;
  let i = 0;
  const len = safeHtml.length;

  while (i < len) {
    if (safeHtml.startsWith("<!--", i)) {
      const end = safeHtml.indexOf("-->", i + 4);
      const sliceEnd = end === -1 ? len : end + 3;
      const commentSlice = safeHtml.slice(i, sliceEnd);
      for (let k = 0; k < commentSlice.length; k += 1) {
        if (commentSlice[k] === "\n") line += 1;
      }
      out += commentSlice;
      i = sliceEnd;
      continue;
    }

    if (safeHtml[i] === "<") {
      const tagLine = line;
      let j = i + 1;
      let isClosing = false;
      if (j < len && safeHtml[j] === "/") {
        isClosing = true;
        j += 1;
      }
      const nameStart = j;
      while (j < len && /[a-zA-Z0-9-]/.test(safeHtml[j])) {
        j += 1;
      }
      const tagName = safeHtml.slice(nameStart, j).toLowerCase();
      const hasBoundary =
        j < len &&
        (safeHtml[j] === ">" ||
          safeHtml[j] === "/" ||
          /\s/.test(safeHtml[j]));

      if (!isClosing && hasBoundary && SYNC_TAGS.has(tagName)) {
        out += safeHtml.slice(i, j) + ` data-src-line="${tagLine}"`;
        i = j;
        continue;
      }
    }

    if (safeHtml[i] === "\n") line += 1;
    out += safeHtml[i];
    i += 1;
  }

  return out;
}

const PREVIEW_SHADOW_CSS = `
@layer ao3-base, workskin, reversi-override, preview-tools;

@layer ao3-base {
  :host {
    all: initial;
    display: block;
    min-height: 100%;
    color-scheme: light dark;
  }

  #ao3-preview-surface {
    --ao3-bg: #ffffff;
    --ao3-fg: #2a2a2a;
    --ao3-muted: #595959;
    --ao3-border: #d4d4d4;
    --ao3-heading: #1a1a1a;
    --ao3-link: #990000;
    --ao3-code-bg: #f3f3f3;
    --ao3-find-bg: #fde68a;
    --ao3-find-fg: #1a1a1a;
    --ao3-find-curr-bg: #990000;
    --ao3-find-curr-fg: #fff8f7;
    --ao3-sync-bar: #990000;
    margin: 0;
    padding: 0;
    min-height: 100%;
    background-color: var(--ao3-bg);
    color: var(--ao3-fg);
    font-family: "Lucida Grande", "Lucida Sans Unicode", Verdana, Helvetica, sans-serif;
    font-size: 16px;
    line-height: 1.55;
  }

  #workskin {
    box-sizing: border-box;
    max-width: 52rem;
    margin: 0 auto;
    padding: 1.25rem 2rem 2.5rem;
    background-color: var(--ao3-bg);
    color: var(--ao3-fg);
    min-height: 100%;
  }

  #workskin *, #workskin *::before, #workskin *::after {
    box-sizing: border-box;
  }

  #chapter-title {
    font-family: Georgia, "Times New Roman", serif;
    font-size: 1.5rem;
    font-weight: 700;
    color: var(--ao3-heading);
    margin: 0 0 1.25rem 0;
    padding-bottom: 0.5rem;
    border-bottom: 1px solid var(--ao3-border);
  }

  #chapter-content {
    font-family: Georgia, "Times New Roman", serif;
    font-size: 1rem;
    line-height: 1.65;
  }

  #chapter-content p {
    margin: 0 0 0.9em 0;
    text-indent: 0;
  }

  #chapter-content h1,
  #chapter-content h2,
  #chapter-content h3,
  #chapter-content h4,
  #chapter-content h5,
  #chapter-content h6 {
    color: var(--ao3-heading);
    margin: 1.35em 0 0.5em 0;
    line-height: 1.3;
  }

  #chapter-content a {
    color: var(--ao3-link);
    text-decoration: underline;
    cursor: pointer;
  }

  #chapter-content blockquote {
    margin: 1em 1.75em;
    padding-left: 1em;
    border-left: 3px solid var(--ao3-border);
    font-style: italic;
  }

  #chapter-content hr {
    border: 0;
    border-top: 1px solid var(--ao3-border);
    margin: 1.5em auto;
    width: 45%;
  }

  #chapter-content pre {
    white-space: pre-wrap;
    font-family: monospace;
    background: var(--ao3-code-bg);
    padding: 0.75em;
    border-radius: 4px;
  }

  #chapter-content img {
    max-width: 100%;
    height: auto;
  }

  #workskin span[class*="box"],
  #workskin span[class*="-box"],
  #workskin span[class*="card"] {
    display: inline-block;
    width: 100%;
  }

  .preview-empty-hint {
    color: var(--ao3-muted);
    font-style: italic;
  }
}

@layer workskin {}

@layer reversi-override {
  #ao3-preview-surface[data-ao3-preview="reversi"] {
    --ao3-bg: #272727;
    --ao3-fg: #eaeaea;
    --ao3-muted: #b8b8b8;
    --ao3-border: #4a4a4a;
    --ao3-heading: #ffffff;
    --ao3-link: #f07a7a;
    --ao3-code-bg: #1e1e1e;
    --ao3-find-bg: #5c4314;
    --ao3-find-fg: #fef3c7;
    --ao3-find-curr-bg: #990000;
    --ao3-find-curr-fg: #fff8f7;
    --ao3-sync-bar: #f07a7a;
  }
}

@layer preview-tools {
  mark.ao3-find-match {
    background-color: var(--ao3-find-bg);
    color: var(--ao3-find-fg);
    border-radius: 2px;
    padding: 0 1px;
  }

  mark.ao3-find-match.is-current {
    background-color: var(--ao3-find-curr-bg);
    color: var(--ao3-find-curr-fg);
    outline: 2px solid var(--ao3-find-curr-bg);
  }

  #chapter-content > .ao3-sync-active {
    box-shadow: inset 3px 0 0 var(--ao3-sync-bar);
    padding-left: 8px;
    margin-left: -8px;
    border-radius: 2px;
  }
}
`;

export const Ao3LivePreview = forwardRef<Ao3LivePreviewHandle, Ao3LivePreviewProps>(
  function Ao3LivePreview(
    {
      chapterTitle,
      chapterHtml,
      workSkinCss,
      initialPreviewTheme = "reversi",
      syncAnchor,
      syncEnabled = true,
      onToggleSync,
      onPreviewScrollSync,
    },
    ref,
  ) {
    const { t } = useI18n();
    const scrollContainerRef = useRef<HTMLDivElement | null>(null);
    const shadowHostRef = useRef<HTMLDivElement | null>(null);
    const shadowRootRef = useRef<ShadowRoot | null>(null);
    const findInputRef = useRef<HTMLInputElement | null>(null);
    const matchMarksRef = useRef<HTMLElement[]>([]);
    const lastAppliedAnchorRef = useRef<EditorSyncAnchor | null>(null);
    const suppressReverseSyncUntilRef = useRef(0);
    const suppressForwardSyncUntilRef = useRef(0);
    const scrollRafRef = useRef<number | null>(null);
    const onPreviewScrollSyncRef = useRef(onPreviewScrollSync);
    onPreviewScrollSyncRef.current = onPreviewScrollSync;

    const [previewTheme, setPreviewTheme] =
      useState<Ao3PreviewTheme>(initialPreviewTheme);
    const [shadowReady, setShadowReady] = useState(false);
    const [allowRemoteMedia, setAllowRemoteMedia] = useState(false);
    const [previewCtxMenu, setPreviewCtxMenu] = useState<{
      open: boolean;
      x: number;
      y: number;
      selectedText: string;
      linkHref: string | null;
    }>({ open: false, x: 0, y: 0, selectedText: "", linkHref: null });

    const closePreviewCtxMenu = useCallback(() => {
      setPreviewCtxMenu((prev) => (prev.open ? { ...prev, open: false } : prev));
    }, []);

    const filteredWorkSkin = useMemo(
      () => sanitizePreviewWorkSkinCss(workSkinCss, allowRemoteMedia),
      [workSkinCss, allowRemoteMedia],
    );

    const filteredChapter = useMemo(
      () => sanitizePreviewChapterHtml(chapterHtml, allowRemoteMedia),
      [chapterHtml, allowRemoteMedia],
    );

    const totalRemoteMediaCount =
      filteredWorkSkin.externalCount + filteredChapter.blockedImageCount;

    // Preview Find state
    const [findOpen, setFindOpen] = useState(false);
    const [findQuery, setFindQuery] = useState("");
    const [matchCase, setMatchCase] = useState(false);
    const [matchSummary, setMatchSummary] = useState<{ count: number; currentIndex: number }>({
      count: 0,
      currentIndex: 0,
    });

    // Initialize isolated open Shadow DOM once (avoids WebKitGTK blocking events on script-disabled iframes)
    useEffect(() => {
      const host = shadowHostRef.current;
      if (!host) return;
      const root = host.shadowRoot ?? host.attachShadow({ mode: "open" });
      if (!root.getElementById("ao3-preview-surface")) {
        root.innerHTML = "";
        const baseStyle = document.createElement("style");
        baseStyle.id = "ao3-base-css";
        baseStyle.textContent = PREVIEW_SHADOW_CSS;
        const liveStyle = document.createElement("style");
        liveStyle.id = "workskin-live";
        const surface = document.createElement("div");
        surface.id = "ao3-preview-surface";
        surface.setAttribute("data-ao3-preview", initialPreviewTheme);
        const workskin = document.createElement("div");
        workskin.id = "workskin";
        const titleEl = document.createElement("h2");
        titleEl.id = "chapter-title";
        const contentEl = document.createElement("div");
        contentEl.id = "chapter-content";
        workskin.appendChild(titleEl);
        workskin.appendChild(contentEl);
        surface.appendChild(workskin);
        root.appendChild(baseStyle);
        root.appendChild(liveStyle);
        root.appendChild(surface);
      }
      shadowRootRef.current = root;
      setShadowReady(true);
    }, [initialPreviewTheme]);

    useEffect(() => {
      setPreviewTheme(initialPreviewTheme);
    }, [initialPreviewTheme]);

    const clearHighlights = useCallback(() => {
      const root = shadowRootRef.current;
      matchMarksRef.current = [];
      if (!root) return;
      const existing = root.querySelectorAll("mark.ao3-find-match");
      existing.forEach((mark) => {
        const parent = mark.parentNode;
        if (!parent) return;
        parent.replaceChild(document.createTextNode(mark.textContent ?? ""), mark);
        parent.normalize();
      });
    }, []);

    const focusMatchAt = useCallback((index: number) => {
      const marks = matchMarksRef.current;
      if (marks.length === 0) return;
      const clamped = ((index % marks.length) + marks.length) % marks.length;
      marks.forEach((m, i) => {
        m.classList.toggle("is-current", i === clamped);
      });
      suppressForwardSyncUntilRef.current = Date.now() + 260;
      suppressReverseSyncUntilRef.current = Date.now() + 260;
      marks[clamped]?.scrollIntoView({ block: "center", behavior: "auto" });
      setMatchSummary({ count: marks.length, currentIndex: clamped + 1 });
    }, []);

    const applyFindHighlights = useCallback(
      (query: string, caseSensitive: boolean, scrollToFirst = true) => {
        clearHighlights();
        const root = shadowRootRef.current?.getElementById("workskin");
        if (!root || !query) {
          setMatchSummary({ count: 0, currentIndex: 0 });
          return;
        }

        const needle = caseSensitive ? query : query.toLowerCase();
        const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
        const textNodes: Text[] = [];
        let node: globalThis.Node | null;
        while ((node = walker.nextNode()) !== null) {
          if (
            node.nodeType === Node.TEXT_NODE &&
            node.textContent &&
            node.parentElement?.tagName !== "STYLE"
          ) {
            textNodes.push(node as Text);
          }
        }

        const createdMarks: HTMLElement[] = [];
        for (const textNode of textNodes) {
          const raw = textNode.nodeValue ?? "";
          const hay = caseSensitive ? raw : raw.toLowerCase();
          if (!hay.includes(needle)) continue;

          const frag = document.createDocumentFragment();
          let cursor = 0;
          while (cursor <= hay.length - needle.length) {
            const idx = hay.indexOf(needle, cursor);
            if (idx === -1) break;
            if (idx > cursor) {
              frag.appendChild(document.createTextNode(raw.slice(cursor, idx)));
            }
            const mark = document.createElement("mark");
            mark.className = "ao3-find-match";
            mark.textContent = raw.slice(idx, idx + query.length);
            frag.appendChild(mark);
            createdMarks.push(mark);
            cursor = idx + Math.max(1, query.length);
          }
          if (cursor < raw.length) {
            frag.appendChild(document.createTextNode(raw.slice(cursor)));
          }
          textNode.parentNode?.replaceChild(frag, textNode);
        }

        matchMarksRef.current = createdMarks;
        if (createdMarks.length === 0) {
          setMatchSummary({ count: 0, currentIndex: 0 });
          return;
        }

        if (scrollToFirst) {
          focusMatchAt(0);
        } else {
          createdMarks[0].classList.add("is-current");
          setMatchSummary({ count: createdMarks.length, currentIndex: 1 });
        }
      },
      [clearHighlights, focusMatchAt],
    );

    const applyAnchorAlignment = useCallback(
      (anchor: EditorSyncAnchor | null) => {
        if (!anchor || !syncEnabled) return;
        if (Date.now() < suppressForwardSyncUntilRef.current) return;

        const root = shadowRootRef.current;
        const scrollEl = scrollContainerRef.current;
        const contentEl = root?.getElementById("chapter-content");
        if (!root || !scrollEl || !contentEl) return;

        let targetEl: HTMLElement | null = null;
        if (anchor.source === "rich" && anchor.blockIndex !== undefined) {
          const children = contentEl.children;
          if (children.length > 0) {
            const idx = Math.max(0, Math.min(anchor.blockIndex, children.length - 1));
            targetEl = children[idx] as HTMLElement;
          }
        } else if (anchor.source === "html" && anchor.line !== undefined) {
          const candidates = contentEl.querySelectorAll<HTMLElement>("[data-src-line]");
          let best: HTMLElement | null = null;
          for (let i = 0; i < candidates.length; i += 1) {
            const el = candidates[i];
            const srcLine = Number(el.getAttribute("data-src-line") ?? "1");
            if (srcLine <= anchor.line) {
              best = el;
            } else {
              break;
            }
          }
          targetEl = best ?? (contentEl.firstElementChild as HTMLElement | null);
        }

        root
          .querySelectorAll("#chapter-content > .ao3-sync-active")
          .forEach((el) => el.classList.remove("ao3-sync-active"));

        // The preview renders its own chapter title above chapter-content; map
        // editor top padding onto that header so scrolling to the top reveals it.
        if (
          anchor.source === "rich" &&
          anchor.blockIndex === 0 &&
          targetEl !== null &&
          targetEl === contentEl.firstElementChild &&
          anchor.topInset &&
          anchor.topInset > 0 &&
          anchor.scrollTop !== undefined &&
          anchor.scrollTop < anchor.topInset
        ) {
          const scrollRect = scrollEl.getBoundingClientRect();
          const contentTop =
            targetEl.getBoundingClientRect().top -
            scrollRect.top +
            scrollEl.scrollTop;
          const progress = Math.max(
            0,
            Math.min(1, anchor.scrollTop / anchor.topInset),
          );
          suppressReverseSyncUntilRef.current = Date.now() + 220;
          scrollEl.scrollTo({
            top: Math.round(progress * contentTop),
            behavior: "auto",
          });
          return;
        }

        if (targetEl) {
          let topBlock: HTMLElement | null = targetEl;
          while (topBlock && topBlock.parentElement !== contentEl) {
            topBlock = topBlock.parentElement;
          }
          if (
            topBlock &&
            (anchor.reason === "edit" || anchor.reason === "cursor")
          ) {
            topBlock.classList.add("ao3-sync-active");
          }

          const offset = anchor.viewportOffsetY ?? 40;
          const scrollRect = scrollEl.getBoundingClientRect();
          const docTop =
            targetEl.getBoundingClientRect().top - scrollRect.top + scrollEl.scrollTop;
          suppressReverseSyncUntilRef.current = Date.now() + 220;
          scrollEl.scrollTo({
            top: Math.max(0, docTop - offset),
            behavior: "auto",
          });
          return;
        }

        const maxScroll = Math.max(0, scrollEl.scrollHeight - scrollEl.clientHeight);
        suppressReverseSyncUntilRef.current = Date.now() + 220;
        scrollEl.scrollTo({ top: Math.round(anchor.ratio * maxScroll), behavior: "auto" });
      },
      [syncEnabled],
    );

    const openPreviewFind = useCallback(() => {
      setFindOpen(true);
      window.setTimeout(() => {
        findInputRef.current?.focus();
        findInputRef.current?.select();
      }, 0);
    }, []);

    const closePreviewFind = useCallback(() => {
      setFindOpen(false);
      clearHighlights();
      setMatchSummary({ count: 0, currentIndex: 0 });
    }, [clearHighlights]);

    useImperativeHandle(
      ref,
      () => ({
        openFind: openPreviewFind,
        closeFind: closePreviewFind,
        focusPreview() {
          scrollContainerRef.current?.focus();
        },
      }),
      [closePreviewFind, openPreviewFind],
    );

    // Update theme in-place
    useEffect(() => {
      if (!shadowReady) return;
      const surface = shadowRootRef.current?.getElementById("ao3-preview-surface");
      if (surface) {
        surface.setAttribute("data-ao3-preview", previewTheme);
      }
    }, [shadowReady, previewTheme]);

    // Update Work Skin CSS in-place (keeps scroll position intact)
    useEffect(() => {
      if (!shadowReady) return;
      const styleEl = shadowRootRef.current?.getElementById("workskin-live");
      if (styleEl) {
        styleEl.textContent = filteredWorkSkin.css;
      }
    }, [shadowReady, filteredWorkSkin.css]);

    // Update chapter title + body HTML in-place, re-run Find + anchor alignment
    useEffect(() => {
      if (!shadowReady) return;
      const root = shadowRootRef.current;
      if (!root) return;

      const titleEl = root.getElementById("chapter-title");
      if (titleEl) {
        titleEl.textContent = chapterTitle || t("editor.preview.untitledChapter");
      }

      const contentEl = root.getElementById("chapter-content");
      if (contentEl) {
        const safeChapterHtml = filteredChapter.html;
        const hasVisibleBody =
          safeChapterHtml.replace(/<[^>]*>/g, "").trim().length > 0 ||
          safeChapterHtml.includes("<img");

        if (hasVisibleBody) {
          contentEl.innerHTML = annotateHtmlWithSourceLines(safeChapterHtml);
          Array.from(contentEl.children).forEach((child, idx) => {
            child.setAttribute("data-block-idx", String(idx));
          });
        } else {
          contentEl.innerHTML = "";
          const hintEl = document.createElement("p");
          hintEl.className = "preview-empty-hint";
          hintEl.textContent = t("editor.preview.emptyHint");
          contentEl.appendChild(hintEl);
        }
      }

      if (findOpen && findQuery) {
        applyFindHighlights(findQuery, matchCase, false);
      }

      if (syncEnabled && lastAppliedAnchorRef.current) {
        applyAnchorAlignment(lastAppliedAnchorRef.current);
      }
    }, [
      shadowReady,
      chapterTitle,
      filteredChapter.html,
      findOpen,
      findQuery,
      matchCase,
      syncEnabled,
      applyFindHighlights,
      applyAnchorAlignment,
      t,
    ]);

    // Respond to editor scroll/cursor/edit anchors
    useEffect(() => {
      if (!shadowReady || !syncAnchor) return;
      lastAppliedAnchorRef.current = syncAnchor;
      applyAnchorAlignment(syncAnchor);
    }, [shadowReady, syncAnchor, applyAnchorAlignment]);

    // Update Preview Find highlights when query/case changes
    useEffect(() => {
      if (!findOpen) return;
      applyFindHighlights(findQuery, matchCase, true);
    }, [findOpen, findQuery, matchCase, applyFindHighlights]);

    useEffect(() => {
      return () => {
        if (scrollRafRef.current !== null) {
          window.cancelAnimationFrame(scrollRafRef.current);
          scrollRafRef.current = null;
        }
      };
    }, []);

    const handlePreviewScroll = useCallback(() => {
      if (!syncEnabled || Date.now() < suppressReverseSyncUntilRef.current) {
        return;
      }
      if (scrollRafRef.current !== null) return;
      scrollRafRef.current = window.requestAnimationFrame(() => {
        scrollRafRef.current = null;
        if (!syncEnabled || Date.now() < suppressReverseSyncUntilRef.current) {
          return;
        }
        const scrollEl = scrollContainerRef.current;
        const contentEl = shadowRootRef.current?.getElementById("chapter-content");
        if (!scrollEl) return;

        const maxScroll = Math.max(0, scrollEl.scrollHeight - scrollEl.clientHeight);
        const ratio = maxScroll > 0 ? scrollEl.scrollTop / maxScroll : 0;
        const scrollTopEdge = scrollEl.getBoundingClientRect().top;

        let topBlock: HTMLElement | null = null;
        if (contentEl) {
          const children = Array.from(contentEl.children) as HTMLElement[];
          for (const child of children) {
            const rect = child.getBoundingClientRect();
            if (rect.bottom - scrollTopEdge >= 16) {
              topBlock = child;
              break;
            }
          }
        }

        const lineAttr = topBlock?.getAttribute("data-src-line");
        const blockAttr = topBlock?.getAttribute("data-block-idx");
        onPreviewScrollSyncRef.current?.({
          line: lineAttr ? Number(lineAttr) : undefined,
          blockIndex: blockAttr ? Number(blockAttr) : undefined,
          ratio,
        });
      });
    }, [syncEnabled]);

    const previewMenuItems = useMemo<ContextMenuItem[]>(() => {
      const hasSelection = previewCtxMenu.selectedText.trim().length > 0;
      const items: ContextMenuItem[] = [
        {
          id: "preview-copy-selection",
          label: t("editor.preview.ctxCopySelection"),
          icon: "content_copy",
          shortcut: "Ctrl+C",
          disabled: !hasSelection,
          onSelect: () => {
            if (hasSelection) {
              void copyToClipboard(previewCtxMenu.selectedText);
            }
          },
        },
        {
          id: "preview-select-all",
          label: t("editor.preview.ctxSelectAll"),
          icon: "select_all",
          onSelect: () => {
            const contentEl = shadowRootRef.current?.getElementById("chapter-content");
            if (!contentEl) return;
            const range = document.createRange();
            range.selectNodeContents(contentEl);
            const sel = window.getSelection();
            sel?.removeAllRanges();
            sel?.addRange(range);
          },
        },
      ];

      if (previewCtxMenu.linkHref) {
        const href = previewCtxMenu.linkHref;
        items.push({
          id: "preview-copy-link",
          label: t("editor.preview.ctxCopyLink"),
          icon: "link",
          onSelect: () => {
            void copyToClipboard(href);
          },
        });
      }

      items.push(
        { type: "divider", id: "preview-div-1" },
        {
          id: "preview-find",
          label: t("editor.preview.ctxFind"),
          icon: "search",
          shortcut: "Ctrl+F",
          onSelect: () => openPreviewFind(),
        },
        {
          id: "preview-copy-html",
          label: t("editor.preview.ctxCopyHtml"),
          icon: "code",
          onSelect: () => {
            void copyToClipboard(chapterHtml);
          },
        },
        { type: "divider", id: "preview-div-2" },
        {
          id: "preview-theme-default",
          label: t("editor.preview.ctxThemeDefault"),
          icon: "light_mode",
          checked: previewTheme === "default",
          onSelect: () => setPreviewTheme("default"),
        },
        {
          id: "preview-theme-reversi",
          label: t("editor.preview.ctxThemeReversi"),
          icon: "dark_mode",
          checked: previewTheme === "reversi",
          onSelect: () => setPreviewTheme("reversi"),
        },
      );

      if (onToggleSync) {
        items.push({
          id: "preview-scroll-sync",
          label: t("editor.preview.ctxScrollSync"),
          icon: "sync",
          checked: syncEnabled,
          onSelect: () => onToggleSync(),
        });
      }

      if (totalRemoteMediaCount > 0 || allowRemoteMedia) {
        items.push({
          id: "preview-toggle-remote",
          label: allowRemoteMedia
            ? t("editor.preview.ctxBlockRemote")
            : t("editor.preview.ctxAllowRemote"),
          icon: "shield",
          checked: allowRemoteMedia,
          onSelect: () => setAllowRemoteMedia((prev) => !prev),
        });
      }

      items.push(
        { type: "divider", id: "preview-div-3" },
        {
          id: "preview-scroll-top",
          label: t("editor.preview.ctxScrollTop"),
          icon: "vertical_align_top",
          onSelect: () => {
            const scrollEl = scrollContainerRef.current;
            if (!scrollEl) return;
            const prefersReduced = window.matchMedia?.(
              "(prefers-reduced-motion: reduce)",
            ).matches;
            scrollEl.scrollTo({ top: 0, behavior: prefersReduced ? "auto" : "smooth" });
          },
        },
      );

      return items;
    }, [
      previewCtxMenu.selectedText,
      previewCtxMenu.linkHref,
      chapterHtml,
      previewTheme,
      syncEnabled,
      onToggleSync,
      totalRemoteMediaCount,
      allowRemoteMedia,
      openPreviewFind,
      t,
    ]);

    return (
      <aside
        className="ao3-preview-pane"
        aria-label={t("editor.preview.ariaLabel")}
        onContextMenu={(e) => {
          e.preventDefault();
        }}
      >
        <div className="ao3-preview-header">
          <div className="ao3-preview-note">
            <span className="material-symbols-rounded" aria-hidden="true">
              info
            </span>
            <span>
              <strong>{t("editor.preview.headerLabel")}</strong>{" "}
              {t("editor.preview.renderedInside")} <code>#workskin</code>
            </span>
          </div>

          <div className="ao3-preview-header-controls">
            <button
              type="button"
              className={`ao3-preview-icon-btn${findOpen ? " is-active" : ""}`}
              aria-pressed={findOpen}
              aria-label={t("editor.preview.findTitle")}
              title={t("editor.preview.findTitle")}
              onClick={() => (findOpen ? closePreviewFind() : openPreviewFind())}
            >
              <span className="material-symbols-rounded" aria-hidden="true">
                search
              </span>
            </button>

            {onToggleSync && (
              <button
                type="button"
                className={`ao3-preview-icon-btn${syncEnabled ? " is-active" : ""}`}
                aria-pressed={syncEnabled}
                aria-label={
                  syncEnabled
                    ? t("editor.preview.syncDisableAria")
                    : t("editor.preview.syncEnableAria")
                }
                title={
                  syncEnabled
                    ? t("editor.preview.syncEnabledTitle")
                    : t("editor.preview.syncPausedTitle")
                }
                onClick={onToggleSync}
              >
                <span className="material-symbols-rounded" aria-hidden="true">
                  {syncEnabled ? "sync" : "sync_disabled"}
                </span>
              </button>
            )}

            <div
              className="ao3-preview-theme-toggle"
              role="radiogroup"
              aria-label={t("editor.preview.themeGroupAria")}
            >
              <button
                type="button"
                role="radio"
                aria-checked={previewTheme === "default"}
                aria-label={t("editor.preview.themeDefault")} title={t("editor.preview.themeDefault")}
                className={`ao3-preview-theme-btn${
                  previewTheme === "default" ? " is-active" : ""
                }`}
                onClick={() => setPreviewTheme("default")}
              >
                <span className="material-symbols-rounded" aria-hidden="true">
                  light_mode
                </span>
                <span>{t("editor.preview.themeDefault")}</span>
              </button>
              <button
                type="button"
                role="radio"
                aria-checked={previewTheme === "reversi"}
                aria-label={t("editor.preview.themeReversi")} title={t("editor.preview.themeReversi")}
                className={`ao3-preview-theme-btn${
                  previewTheme === "reversi" ? " is-active" : ""
                }`}
                onClick={() => setPreviewTheme("reversi")}
              >
                <span className="material-symbols-rounded" aria-hidden="true">
                  dark_mode
                </span>
                <span>{t("editor.preview.themeReversi")}</span>
              </button>
            </div>
          </div>
        </div>

        {(totalRemoteMediaCount > 0 || allowRemoteMedia) && (
          <div className="ao3-preview-asset-banner" role="status">
            <span className="material-symbols-rounded" aria-hidden="true">
              shield
            </span>
            <span className="ao3-preview-asset-banner__text">
              {allowRemoteMedia
                ? t("editor.preview.remoteAllowed")
                : totalRemoteMediaCount === 1
                  ? t("editor.preview.remoteBlockedOne", {
                      count: totalRemoteMediaCount,
                    })
                  : t("editor.preview.remoteBlockedMany", {
                      count: totalRemoteMediaCount,
                    })}
            </span>
            <button
              type="button"
              className="ao3-preview-asset-banner__btn"
              onClick={() => setAllowRemoteMedia((prev) => !prev)}
            >
              {allowRemoteMedia
                ? t("editor.preview.blockRemoteBtn")
                : t("editor.preview.allowRemoteBtn")}
            </button>
          </div>
        )}

        {findOpen && (
          <div
            className="ao3-preview-find-bar"
            role="search"
            aria-label={t("editor.preview.findBarAria")}
            onKeyDown={(e) => {
              if (e.key === "Escape") {
                e.stopPropagation();
                closePreviewFind();
              }
            }}
          >
            <div className="find-input-group">
              <label htmlFor="preview-find-input" className="sr-only">
                {t("editor.preview.findLabel")}
              </label>
              <input
                ref={findInputRef}
                id="preview-find-input"
                type="text"
                className="find-text-input"
                placeholder={t("editor.preview.findPlaceholder")}
                value={findQuery}
                onChange={(e) => setFindQuery(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && matchMarksRef.current.length > 0) {
                    e.preventDefault();
                    const cur = matchSummary.currentIndex - 1;
                    focusMatchAt(e.shiftKey ? cur - 1 : cur + 1);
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
              {!findQuery
                ? t("editor.find.zeroMatches")
                : matchSummary.count === 0
                  ? t("editor.find.noMatches")
                  : t("editor.find.matchOf", {
                      current: matchSummary.currentIndex,
                      total: matchSummary.count,
                    })}
            </span>

            <div className="find-nav-actions">
              <button
                type="button"
                className="toolbar-icon-btn"
                disabled={!findQuery || matchSummary.count === 0}
                aria-label={t("editor.preview.prevMatchAria")}
                title={t("editor.find.prevMatchTitle")}
                onClick={() => focusMatchAt(matchSummary.currentIndex - 2)}
              >
                <span className="material-symbols-rounded" aria-hidden="true">
                  arrow_upward
                </span>
              </button>
              <button
                type="button"
                className="toolbar-icon-btn"
                disabled={!findQuery || matchSummary.count === 0}
                aria-label={t("editor.preview.nextMatchAria")}
                title={t("editor.find.nextMatchTitle")}
                onClick={() => focusMatchAt(matchSummary.currentIndex)}
              >
                <span className="material-symbols-rounded" aria-hidden="true">
                  arrow_downward
                </span>
              </button>
              <button
                type="button"
                className="toolbar-icon-btn"
                aria-label={t("editor.preview.closeFindAria")}
                title={t("editor.find.closeTitle")}
                onClick={closePreviewFind}
              >
                <span className="material-symbols-rounded" aria-hidden="true">
                  close
                </span>
              </button>
            </div>
          </div>
        )}

        <div className="ao3-preview-frame-wrap">
          <div
            ref={scrollContainerRef}
            className="ao3-preview-scroll"
            data-ao3-preview={previewTheme}
            tabIndex={0}
            role="document"
            aria-label={t("editor.preview.iframeTitle")}
            onScroll={handlePreviewScroll}
            onMouseDown={closePreviewCtxMenu}
            onKeyDown={(event) => {
              const mod = event.ctrlKey || event.metaKey;
              if (mod && event.key.toLowerCase() === "f") {
                event.preventDefault();
                closePreviewCtxMenu();
                openPreviewFind();
              } else if (event.key === "Escape") {
                if (findOpen) {
                  event.preventDefault();
                  closePreviewFind();
                }
                closePreviewCtxMenu();
              }
            }}
            onClick={(event) => {
              for (const node of event.nativeEvent.composedPath()) {
                if (node instanceof HTMLAnchorElement && node.hasAttribute("href")) {
                  event.preventDefault();
                  const href = node.getAttribute("href")?.trim() ?? "";
                  if (href.startsWith("#") && href.length > 1) {
                    const target = shadowRootRef.current?.getElementById(href.slice(1));
                    target?.scrollIntoView({ behavior: "auto", block: "start" });
                  }
                  break;
                }
              }
            }}
            onContextMenu={(event) => {
              event.preventDefault();
              event.stopPropagation();
              const sr = shadowRootRef.current as
                | (ShadowRoot & { getSelection?: () => Selection | null })
                | null;
              const selectedText =
                sr?.getSelection?.()?.toString() || window.getSelection()?.toString() || "";
              let rawHref: string | null = null;
              for (const node of event.nativeEvent.composedPath()) {
                if (node instanceof HTMLAnchorElement && node.hasAttribute("href")) {
                  rawHref = node.getAttribute("href")?.trim() || null;
                  break;
                }
              }
              setPreviewCtxMenu({
                open: true,
                x: event.clientX,
                y: event.clientY,
                selectedText,
                linkHref: rawHref,
              });
            }}
          >
            <div ref={shadowHostRef} className="ao3-preview-shadow-host" />
          </div>
        </div>

        <ContextMenu
          open={previewCtxMenu.open}
          x={previewCtxMenu.x}
          y={previewCtxMenu.y}
          onClose={closePreviewCtxMenu}
          items={previewMenuItems}
          ariaLabel={t("editor.preview.ctxAria")}
        />
      </aside>
    );
  },
);
