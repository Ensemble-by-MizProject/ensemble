import {
  forwardRef,
  useCallback,
  useEffect,
  useImperativeHandle,
  useMemo,
  useRef,
  useState,
} from "react";

export type Ao3PreviewTheme = "default" | "reversi";

export interface EditorSyncAnchor {
  source: "rich" | "html";
  reason: "scroll" | "cursor" | "edit";
  line?: number;
  blockIndex?: number;
  ratio: number;
  viewportOffsetY?: number;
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

const STATIC_SHELL_SRCDOC = `<!DOCTYPE html>
<html lang="en" data-ao3-preview="reversi">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>AO3 Preview</title>
<style>
@layer ao3-base, workskin, reversi-override, preview-tools;

@layer ao3-base {
  :root {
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
  }

  html, body {
    margin: 0;
    padding: 0;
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
    min-height: 100vh;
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
  :root[data-ao3-preview="reversi"] {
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
</style>
<style id="workskin-live"></style>
</head>
<body>
<div id="workskin">
  <h2 id="chapter-title">Untitled Chapter</h2>
  <div id="chapter-content"></div>
</div>
</body>
</html>`;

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
    const iframeRef = useRef<HTMLIFrameElement | null>(null);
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
    const [iframeReady, setIframeReady] = useState(false);
    const [allowRemoteMedia, setAllowRemoteMedia] = useState(false);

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

    useEffect(() => {
      setPreviewTheme(initialPreviewTheme);
    }, [initialPreviewTheme]);

    const clearHighlights = useCallback(() => {
      const doc = iframeRef.current?.contentDocument;
      matchMarksRef.current = [];
      if (!doc) return;
      const existing = doc.querySelectorAll("mark.ao3-find-match");
      existing.forEach((mark) => {
        const parent = mark.parentNode;
        if (!parent) return;
        parent.replaceChild(doc.createTextNode(mark.textContent ?? ""), mark);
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
        const doc = iframeRef.current?.contentDocument;
        const root = doc?.getElementById("workskin");
        if (!doc || !root || !query) {
          setMatchSummary({ count: 0, currentIndex: 0 });
          return;
        }

        const needle = caseSensitive ? query : query.toLowerCase();
        const walker = doc.createTreeWalker(root, NodeFilter.SHOW_TEXT);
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

          const frag = doc.createDocumentFragment();
          let cursor = 0;
          while (cursor <= hay.length - needle.length) {
            const idx = hay.indexOf(needle, cursor);
            if (idx === -1) break;
            if (idx > cursor) {
              frag.appendChild(doc.createTextNode(raw.slice(cursor, idx)));
            }
            const mark = doc.createElement("mark");
            mark.className = "ao3-find-match";
            mark.textContent = raw.slice(idx, idx + query.length);
            frag.appendChild(mark);
            createdMarks.push(mark);
            cursor = idx + Math.max(1, query.length);
          }
          if (cursor < raw.length) {
            frag.appendChild(doc.createTextNode(raw.slice(cursor)));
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

        const doc = iframeRef.current?.contentDocument;
        const win = iframeRef.current?.contentWindow;
        const contentEl = doc?.getElementById("chapter-content");
        if (!doc || !win || !contentEl) return;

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

        doc
          .querySelectorAll("#chapter-content > .ao3-sync-active")
          .forEach((el) => el.classList.remove("ao3-sync-active"));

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
          const docTop = targetEl.getBoundingClientRect().top + win.scrollY;
          suppressReverseSyncUntilRef.current = Date.now() + 220;
          win.scrollTo({
            top: Math.max(0, docTop - offset),
            behavior: "auto",
          });
          return;
        }

        const maxScroll = Math.max(
          0,
          doc.documentElement.scrollHeight - win.innerHeight,
        );
        suppressReverseSyncUntilRef.current = Date.now() + 220;
        win.scrollTo({ top: Math.round(anchor.ratio * maxScroll), behavior: "auto" });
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
          iframeRef.current?.focus();
          iframeRef.current?.contentWindow?.focus();
        },
      }),
      [closePreviewFind, openPreviewFind],
    );

    // Update theme in-place
    useEffect(() => {
      if (!iframeReady) return;
      const doc = iframeRef.current?.contentDocument;
      if (doc) {
        doc.documentElement.setAttribute("data-ao3-preview", previewTheme);
      }
    }, [iframeReady, previewTheme]);

    // Update Work Skin CSS in-place (keeps scroll position intact)
    useEffect(() => {
      if (!iframeReady) return;
      const doc = iframeRef.current?.contentDocument;
      const styleEl = doc?.getElementById("workskin-live");
      if (styleEl) {
        styleEl.textContent = filteredWorkSkin.css;
      }
    }, [iframeReady, filteredWorkSkin.css]);

    // Update chapter title + body HTML in-place, re-run Find + anchor alignment
    useEffect(() => {
      if (!iframeReady) return;
      const doc = iframeRef.current?.contentDocument;
      if (!doc) return;

      const titleEl = doc.getElementById("chapter-title");
      if (titleEl) {
        titleEl.textContent = chapterTitle || "Untitled Chapter";
      }

      const contentEl = doc.getElementById("chapter-content");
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
          contentEl.innerHTML =
            '<p class="preview-empty-hint">Start drafting your chapter to inspect live AO3 typography and Work Skin rules.</p>';
        }
      }

      if (findOpen && findQuery) {
        applyFindHighlights(findQuery, matchCase, false);
      }

      if (syncEnabled && lastAppliedAnchorRef.current) {
        applyAnchorAlignment(lastAppliedAnchorRef.current);
      }
    }, [
      iframeReady,
      chapterTitle,
      filteredChapter.html,
      findOpen,
      findQuery,
      matchCase,
      syncEnabled,
      applyFindHighlights,
      applyAnchorAlignment,
    ]);

    // Respond to editor scroll/cursor/edit anchors
    useEffect(() => {
      if (!iframeReady || !syncAnchor) return;
      lastAppliedAnchorRef.current = syncAnchor;
      applyAnchorAlignment(syncAnchor);
    }, [iframeReady, syncAnchor, applyAnchorAlignment]);

    // Update Preview Find highlights when query/case changes
    useEffect(() => {
      if (!findOpen) return;
      applyFindHighlights(findQuery, matchCase, true);
    }, [findOpen, findQuery, matchCase, applyFindHighlights]);

    // Attach Ctrl+F keydown + scroll listeners inside the preview document
    useEffect(() => {
      if (!iframeReady) return;
      const doc = iframeRef.current?.contentDocument;
      const win = iframeRef.current?.contentWindow;
      if (!doc || !win) return;

      const handleDocKeyDown = (event: KeyboardEvent) => {
        const mod = event.ctrlKey || event.metaKey;
        if (mod && event.key.toLowerCase() === "f") {
          event.preventDefault();
          openPreviewFind();
        } else if (event.key === "Escape" && findOpen) {
          event.preventDefault();
          closePreviewFind();
        }
      };

      const handleWinScroll = () => {
        if (!syncEnabled || Date.now() < suppressReverseSyncUntilRef.current) {
          return;
        }
        if (scrollRafRef.current !== null) return;
        scrollRafRef.current = window.requestAnimationFrame(() => {
          scrollRafRef.current = null;
          if (!syncEnabled || Date.now() < suppressReverseSyncUntilRef.current) {
            return;
          }
          const contentEl = doc.getElementById("chapter-content");
          const maxScroll = Math.max(
            0,
            doc.documentElement.scrollHeight - win.innerHeight,
          );
          const ratio = maxScroll > 0 ? win.scrollY / maxScroll : 0;

          let topBlock: HTMLElement | null = null;
          if (contentEl) {
            const children = Array.from(contentEl.children) as HTMLElement[];
            for (const child of children) {
              const rect = child.getBoundingClientRect();
              if (rect.bottom >= 16) {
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
      };

      doc.addEventListener("keydown", handleDocKeyDown);
      win.addEventListener("scroll", handleWinScroll, { passive: true });
      return () => {
        doc.removeEventListener("keydown", handleDocKeyDown);
        win.removeEventListener("scroll", handleWinScroll);
        if (scrollRafRef.current !== null) {
          window.cancelAnimationFrame(scrollRafRef.current);
          scrollRafRef.current = null;
        }
      };
    }, [iframeReady, findOpen, syncEnabled, openPreviewFind, closePreviewFind]);

    return (
      <aside className="ao3-preview-pane" aria-label="AO3 Live Preview">
        <div className="ao3-preview-header">
          <div className="ao3-preview-note">
            <span className="material-symbols-rounded" aria-hidden="true">
              info
            </span>
            <span>
              <strong>Preview:</strong> Rendered inside <code>#workskin</code>
            </span>
          </div>

          <div className="ao3-preview-header-controls">
            <button
              type="button"
              className={`ao3-preview-icon-btn${findOpen ? " is-active" : ""}`}
              aria-pressed={findOpen}
              aria-label="Find in preview (Ctrl+F)"
              title="Find in preview (Ctrl+F)"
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
                    ? "Disable editor and preview scroll sync"
                    : "Enable editor and preview scroll sync"
                }
                title={syncEnabled ? "Scroll sync enabled" : "Scroll sync paused"}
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
              aria-label="AO3 preview color theme"
            >
              <button
                type="button"
                role="radio"
                aria-checked={previewTheme === "default"}
                className={`ao3-preview-theme-btn${
                  previewTheme === "default" ? " is-active" : ""
                }`}
                onClick={() => setPreviewTheme("default")}
              >
                <span className="material-symbols-rounded" aria-hidden="true">
                  light_mode
                </span>
                <span>Default</span>
              </button>
              <button
                type="button"
                role="radio"
                aria-checked={previewTheme === "reversi"}
                className={`ao3-preview-theme-btn${
                  previewTheme === "reversi" ? " is-active" : ""
                }`}
                onClick={() => setPreviewTheme("reversi")}
              >
                <span className="material-symbols-rounded" aria-hidden="true">
                  dark_mode
                </span>
                <span>Reversi</span>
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
                ? "Remote chapter images and Work Skin asset URLs are enabled for this preview session."
                : `Blocked ${totalRemoteMediaCount} remote image or Work Skin URL ${totalRemoteMediaCount === 1 ? "reference" : "references"} in preview to prevent outbound requests.`}
            </span>
            <button
              type="button"
              className="ao3-preview-asset-banner__btn"
              onClick={() => setAllowRemoteMedia((prev) => !prev)}
            >
              {allowRemoteMedia ? "Block remote media" : "Allow remote media for session"}
            </button>
          </div>
        )}

        {findOpen && (
          <div
            className="ao3-preview-find-bar"
            role="search"
            aria-label="Find in AO3 Live Preview"
            onKeyDown={(e) => {
              if (e.key === "Escape") {
                e.stopPropagation();
                closePreviewFind();
              }
            }}
          >
            <div className="find-input-group">
              <label htmlFor="preview-find-input" className="sr-only">
                Find in preview
              </label>
              <input
                ref={findInputRef}
                id="preview-find-input"
                type="text"
                className="find-text-input"
                placeholder="Find in preview..."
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
                aria-label="Match case"
                title="Match case"
                onClick={() => setMatchCase((prev) => !prev)}
              >
                Aa
              </button>
            </div>

            <span className="find-match-count" aria-live="polite">
              {!findQuery
                ? "0 matches"
                : matchSummary.count === 0
                  ? "No matches"
                  : `${matchSummary.currentIndex} of ${matchSummary.count}`}
            </span>

            <div className="find-nav-actions">
              <button
                type="button"
                className="toolbar-icon-btn"
                disabled={!findQuery || matchSummary.count === 0}
                aria-label="Previous preview match"
                title="Previous match (Shift+Enter)"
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
                aria-label="Next preview match"
                title="Next match (Enter)"
                onClick={() => focusMatchAt(matchSummary.currentIndex)}
              >
                <span className="material-symbols-rounded" aria-hidden="true">
                  arrow_downward
                </span>
              </button>
              <button
                type="button"
                className="toolbar-icon-btn"
                aria-label="Close preview find"
                title="Close (Escape)"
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
          <iframe
            ref={iframeRef}
            className="ao3-preview-iframe"
            title="AO3 Live Work Skin Preview"
            sandbox="allow-same-origin"
            srcDoc={STATIC_SHELL_SRCDOC}
            onLoad={() => setIframeReady(true)}
          />
        </div>
      </aside>
    );
  },
);
