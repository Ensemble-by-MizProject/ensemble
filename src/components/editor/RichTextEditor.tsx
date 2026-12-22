import {
  forwardRef,
  useEffect,
  useImperativeHandle,
  useRef,
  type CSSProperties,
  type MouseEvent as ReactMouseEvent,
} from "react";
import {
  useEditor,
  EditorContent,
  Extension,
  Mark,
  Node,
  mergeAttributes,
  type Editor,
} from "@tiptap/react";
import { Plugin, PluginKey } from "@tiptap/pm/state";
import { Decoration, DecorationSet } from "@tiptap/pm/view";
import type { Node as PmNode } from "@tiptap/pm/model";
import StarterKit from "@tiptap/starter-kit";
import Underline from "@tiptap/extension-underline";
import Link from "@tiptap/extension-link";
import Image from "@tiptap/extension-image";
import Placeholder from "@tiptap/extension-placeholder";
import CharacterCount from "@tiptap/extension-character-count";
import type { PluginOverlayDescriptorDto } from "../../types/ipc";
import type { EditorSyncAnchor } from "./Ao3LivePreview";

interface PluginOverlaysState {
  overlays: PluginOverlayDescriptorDto[];
  decorations: DecorationSet;
}

const pluginOverlaysKey = new PluginKey<PluginOverlaysState>("pluginOverlays");

function buildOverlayDecorations(
  doc: PmNode,
  overlays: PluginOverlayDescriptorDto[],
): DecorationSet {
  if (!overlays.length) {
    return DecorationSet.empty;
  }

  const blockRanges: { from: number; to: number }[] = [];
  let runningPos = 0;
  for (let i = 0; i < doc.childCount; i += 1) {
    const child = doc.child(i);
    blockRanges.push({ from: runningPos, to: runningPos + child.nodeSize });
    runningPos += child.nodeSize;
  }

  const decorations: Decoration[] = [];

  for (const overlay of overlays) {
    const tooltip = overlay.detail ? `${overlay.label}: ${overlay.detail}` : overlay.label;
    const matchText = overlay.matchText.trim();
    const scopedRange =
      overlay.paragraphIndex !== null &&
      overlay.paragraphIndex >= 0 &&
      overlay.paragraphIndex < blockRanges.length
        ? blockRanges[overlay.paragraphIndex]
        : null;

    if (overlay.kind === "callout" || !matchText) {
      const insertPos = scopedRange
        ? Math.max(scopedRange.from + 1, scopedRange.to - 1)
        : Math.min(doc.content.size, 1);
      const safePos = Math.max(0, Math.min(doc.content.size, insertPos));
      decorations.push(
        Decoration.widget(
          safePos,
          () => {
            const pill = document.createElement("span");
            pill.className = `rich-plugin-overlay-widget is-${overlay.tone}`;
            pill.setAttribute("contenteditable", "false");
            pill.setAttribute("data-overlay-id", overlay.id);
            pill.title = tooltip;
            const labelEl = document.createElement("span");
            labelEl.className = "rich-plugin-overlay-widget__label";
            labelEl.textContent = overlay.label || overlay.pluginName;
            pill.appendChild(labelEl);
            if (overlay.detail) {
              const detailEl = document.createElement("span");
              detailEl.className = "rich-plugin-overlay-widget__detail";
              detailEl.textContent = overlay.detail;
              pill.appendChild(detailEl);
            }
            return pill;
          },
          { side: 1, key: `overlay-widget-${overlay.id}` },
        ),
      );
      continue;
    }

    const searchFrom = scopedRange ? scopedRange.from : 0;
    const searchTo = scopedRange ? scopedRange.to : doc.content.size;

    const findTextRanges = (caseSensitive: boolean): TextMatchRange[] => {
      const needle = caseSensitive ? matchText : matchText.toLowerCase();
      const found: TextMatchRange[] = [];
      doc.nodesBetween(searchFrom, searchTo, (node, pos) => {
        if (!node.isText || !node.text) return;
        const haystack = caseSensitive ? node.text : node.text.toLowerCase();
        let offset = 0;
        while (offset <= haystack.length - needle.length) {
          const idx = haystack.indexOf(needle, offset);
          if (idx === -1) break;
          found.push({ from: pos + idx, to: pos + idx + needle.length });
          offset = idx + Math.max(1, needle.length);
        }
      });
      return found;
    };

    let matches = findTextRanges(true);
    if (matches.length === 0) {
      matches = findTextRanges(false);
    }

    for (const m of matches) {
      decorations.push(
        Decoration.inline(m.from, m.to, {
          class: `rich-plugin-overlay is-${overlay.tone}`,
          "data-overlay-id": overlay.id,
          "data-overlay-label": overlay.label,
          title: tooltip,
        }),
      );
    }

    if (overlay.kind === "badge" && matches.length > 0) {
      const first = matches[0];
      decorations.push(
        Decoration.widget(
          first.to,
          () => {
            const badge = document.createElement("span");
            badge.className = `rich-plugin-overlay-widget is-${overlay.tone} is-inline-badge`;
            badge.setAttribute("contenteditable", "false");
            badge.setAttribute("data-overlay-id", overlay.id);
            badge.title = tooltip;
            badge.textContent = overlay.label;
            return badge;
          },
          { side: 1, key: `overlay-badge-${overlay.id}` },
        ),
      );
    }
  }

  return DecorationSet.create(doc, decorations);
}

const PluginOverlaysExtension = Extension.create({
  name: "pluginOverlays",

  addProseMirrorPlugins() {
    return [
      new Plugin<PluginOverlaysState>({
        key: pluginOverlaysKey,
        state: {
          init() {
            return { overlays: [], decorations: DecorationSet.empty };
          },
          apply(tr, prev) {
            const nextOverlays = tr.getMeta(pluginOverlaysKey) as
              | PluginOverlayDescriptorDto[]
              | undefined;
            if (nextOverlays !== undefined) {
              return {
                overlays: nextOverlays,
                decorations: buildOverlayDecorations(tr.doc, nextOverlays),
              };
            }
            if (tr.docChanged && prev.overlays.length > 0) {
              return {
                overlays: prev.overlays,
                decorations: buildOverlayDecorations(tr.doc, prev.overlays),
              };
            }
            return prev;
          },
        },
        props: {
          decorations(state) {
            return pluginOverlaysKey.getState(state)?.decorations ?? DecorationSet.empty;
          },
        },
      }),
    ];
  },
});

const WorkSkinSpan = Mark.create({
  name: "workSkinSpan",
  inclusive: false,

  addAttributes() {
    return {
      class: {
        default: null,
        parseHTML: (element) => element.getAttribute("class"),
        renderHTML: (attributes) =>
          attributes.class ? { class: attributes.class } : {},
      },
    };
  },

  parseHTML() {
    return [{ tag: "span[class]" }];
  },

  renderHTML({ HTMLAttributes }) {
    return ["span", mergeAttributes(HTMLAttributes), 0];
  },
});

const WorkSkinDiv = Node.create({
  name: "workSkinDiv",
  group: "block",
  content: "block+",
  defining: true,

  addAttributes() {
    return {
      class: {
        default: null,
        parseHTML: (element) => element.getAttribute("class"),
        renderHTML: (attributes) =>
          attributes.class ? { class: attributes.class } : {},
      },
    };
  },

  parseHTML() {
    return [{ tag: "div[class]" }, { tag: "div" }];
  },

  renderHTML({ HTMLAttributes }) {
    return ["div", mergeAttributes(HTMLAttributes), 0];
  },
});

export interface SearchResultSummary {
  count: number;
  currentIndex: number;
}

export interface RichTextEditorHandle {
  getEditor: () => Editor | null;
  applyWorkSkinClass: (className: string, mode: "span" | "div") => void;
  removeWorkSkinClass: (kind?: "span" | "div" | "both") => void;
  getActiveWorkSkinInfo: () => { spanClass: string | null; divClass: string | null };
  insertImageHtml: (html: string) => void;
  insertSceneBreak: () => void;
  insertLink: (url: string, label?: string) => void;
  findMatches: (query: string, matchCase: boolean) => SearchResultSummary;
  findNext: (query: string, matchCase: boolean) => SearchResultSummary;
  findPrev: (query: string, matchCase: boolean) => SearchResultSummary;
  replaceCurrent: (
    query: string,
    replacement: string,
    matchCase: boolean,
  ) => SearchResultSummary;
  replaceAll: (
    query: string,
    replacement: string,
    matchCase: boolean,
  ) => number;
  focus: () => void;
  getScrollTop: () => number;
  setScrollTop: (top: number) => void;
  scrollToBlock: (blockIndex?: number, ratio?: number) => void;
}

export interface RichTextEditorProps {
  chapterId: string;
  html: string;
  proseFont?: string;
  proseFontSize?: number;
  active?: boolean;
  pluginOverlays?: PluginOverlayDescriptorDto[];
  onClearPluginOverlays?: (pluginId?: string) => void;
  onChange: (html: string) => void;
  onCursorChange?: (line: number, col: number) => void;
  onSyncAnchor?: (anchor: Omit<EditorSyncAnchor, "seq">) => void;
  onEditorReady?: (editor: Editor | null) => void;
  onTransaction?: () => void;
  onContextMenu?: (event: ReactMouseEvent<HTMLDivElement>) => void;
}

interface TextMatchRange {
  from: number;
  to: number;
}

function collectTextMatches(
  editor: Editor,
  query: string,
  matchCase: boolean,
): TextMatchRange[] {
  if (!query) return [];
  const needle = matchCase ? query : query.toLowerCase();
  const matches: TextMatchRange[] = [];

  editor.state.doc.descendants((node, pos) => {
    if (!node.isText || !node.text) return;
    const haystack = matchCase ? node.text : node.text.toLowerCase();
    let offset = 0;
    while (offset <= haystack.length - needle.length) {
      const idx = haystack.indexOf(needle, offset);
      if (idx === -1) break;
      matches.push({ from: pos + idx, to: pos + idx + needle.length });
      offset = idx + Math.max(1, needle.length);
    }
  });

  return matches;
}

function computeLineCol(editor: Editor): { line: number; col: number } {
  const { doc, selection } = editor.state;
  const pos = selection.from;
  let line = 0;
  let foundLine = 1;
  let foundCol = 1;

  doc.descendants((node, nodePos) => {
    if (node.isTextblock) {
      line += 1;
      const nodeEnd = nodePos + node.nodeSize;
      if (pos >= nodePos && pos <= nodeEnd) {
        foundLine = line;
        foundCol = Math.max(1, pos - nodePos);
        return false;
      }
    }
    return true;
  });

  return { line: foundLine, col: foundCol };
}

function findActiveBlockIndex(editor: Editor): number {
  const { doc, selection } = editor.state;
  const targetPos = selection.from;
  let running = 0;
  for (let i = 0; i < doc.childCount; i += 1) {
    const childSize = doc.child(i).nodeSize;
    if (targetPos <= running + childSize) {
      return i;
    }
    running += childSize;
  }
  return Math.max(0, doc.childCount - 1);
}

function resolveProseFontStack(proseFont?: string): string {
  switch (proseFont) {
    case "Georgia":
      return 'Georgia, "Times New Roman", serif';
    case "Plus Jakarta Sans":
      return "var(--font-ui)";
    case "IBM Plex Mono":
      return "var(--font-mono)";
    case "Literata":
    default:
      return "var(--font-prose)";
  }
}

export const RichTextEditor = forwardRef<
  RichTextEditorHandle,
  RichTextEditorProps
>(function RichTextEditor(
  {
    chapterId,
    html,
    proseFont,
    proseFontSize = 16,
    active = true,
    pluginOverlays = [],
    onClearPluginOverlays,
    onChange,
    onCursorChange,
    onSyncAnchor,
    onEditorReady,
    onTransaction,
    onContextMenu,
  },
  ref,
) {
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const savedScrollTopRef = useRef(0);
  const lastChapterIdRef = useRef<string>(chapterId);
  const lastEmittedHtmlRef = useRef<string>(html);
  const onChangeRef = useRef(onChange);
  const onCursorChangeRef = useRef(onCursorChange);
  const onSyncAnchorRef = useRef(onSyncAnchor);
  const onTransactionRef = useRef(onTransaction);
  const searchCursorIndexRef = useRef<number>(-1);
  const suppressScrollEmitUntilRef = useRef(0);
  const scrollRafRef = useRef<number | null>(null);

  onChangeRef.current = onChange;
  onCursorChangeRef.current = onCursorChange;
  onSyncAnchorRef.current = onSyncAnchor;
  onTransactionRef.current = onTransaction;

  const emitCaretAnchor = (instance: Editor, reason: "edit" | "cursor") => {
    if (Date.now() < suppressScrollEmitUntilRef.current) return;
    const blockIndex = findActiveBlockIndex(instance);
    const scrollEl = scrollRef.current;
    const maxScroll = scrollEl
      ? Math.max(0, scrollEl.scrollHeight - scrollEl.clientHeight)
      : 0;
    const ratio = scrollEl && maxScroll > 0 ? scrollEl.scrollTop / maxScroll : 0;
    let viewportOffsetY = 40;
    if (scrollEl) {
      const proseEl = scrollEl.querySelector(".rich-manuscript-prose");
      const blockEl = proseEl?.children[blockIndex] as HTMLElement | undefined;
      if (blockEl) {
        const diff =
          blockEl.getBoundingClientRect().top -
          scrollEl.getBoundingClientRect().top;
        viewportOffsetY = Math.max(
          12,
          Math.min(Math.max(40, scrollEl.clientHeight - 36), diff),
        );
      }
    }
    onSyncAnchorRef.current?.({
      source: "rich",
      reason,
      blockIndex,
      ratio,
      viewportOffsetY,
    });
  };

  const editor = useEditor({
    extensions: [
      StarterKit.configure({
        heading: { levels: [1, 2, 3, 4, 5, 6] },
      }),
      Underline,
      Link.configure({
        openOnClick: false,
        autolink: true,
        linkOnPaste: true,
        HTMLAttributes: {
          rel: "nofollow noreferrer",
        },
      }),
      Image.configure({
        inline: true,
        allowBase64: false,
      }),
      Placeholder.configure({
        placeholder: "Begin drafting your chapter...",
      }),
      CharacterCount,
      WorkSkinSpan,
      WorkSkinDiv,
      PluginOverlaysExtension,
    ],
    content: html || "<p></p>",
    editorProps: {
      attributes: {
        class: "rich-manuscript-prose",
        role: "textbox",
        "aria-multiline": "true",
        "aria-label": "Rich text chapter editor",
      },
    },
    onUpdate({ editor: instance }) {
      const nextHtml = instance.getHTML();
      lastEmittedHtmlRef.current = nextHtml;
      onChangeRef.current(nextHtml);
      const { line, col } = computeLineCol(instance);
      onCursorChangeRef.current?.(line, col);
      emitCaretAnchor(instance, "edit");
    },
    onSelectionUpdate({ editor: instance }) {
      const { line, col } = computeLineCol(instance);
      onCursorChangeRef.current?.(line, col);
      onTransactionRef.current?.();
      emitCaretAnchor(instance, "cursor");
    },
    onTransaction() {
      onTransactionRef.current?.();
    },
  });

  useEffect(() => {
    onEditorReady?.(editor);
    return () => {
      onEditorReady?.(null);
    };
  }, [editor, onEditorReady]);

  useEffect(() => {
    if (!editor) return;

    if (chapterId !== lastChapterIdRef.current) {
      lastChapterIdRef.current = chapterId;
      lastEmittedHtmlRef.current = html;
      searchCursorIndexRef.current = -1;
      editor.commands.setContent(html || "<p></p>", false);
      savedScrollTopRef.current = 0;
      if (scrollRef.current) {
        scrollRef.current.scrollTop = 0;
      }
      return;
    }

    if (html !== lastEmittedHtmlRef.current) {
      const currentEditorHtml = editor.getHTML();
      if (html !== currentEditorHtml) {
        editor.commands.setContent(html || "<p></p>", false);
        lastEmittedHtmlRef.current = editor.getHTML();
      } else {
        lastEmittedHtmlRef.current = html;
      }
    }
  }, [editor, chapterId, html]);

  useEffect(() => {
    if (active && scrollRef.current) {
      scrollRef.current.scrollTop = savedScrollTopRef.current;
    }
  }, [active]);

  useEffect(() => {
    if (!editor || editor.isDestroyed) return;
    editor.view.dispatch(editor.state.tr.setMeta(pluginOverlaysKey, pluginOverlays));
  }, [editor, pluginOverlays, chapterId]);

  const jumpToOverlay = (overlay: PluginOverlayDescriptorDto) => {
    const scrollEl = scrollRef.current;
    if (!scrollEl) return;
    const escapedId =
      typeof CSS !== "undefined" && typeof CSS.escape === "function"
        ? CSS.escape(overlay.id)
        : overlay.id.replace(/["\\]/g, "\\$&");
    const targetEl = scrollEl.querySelector(
      `[data-overlay-id="${escapedId}"]`,
    ) as HTMLElement | null;
    if (targetEl) {
      targetEl.scrollIntoView({ behavior: "smooth", block: "center" });
      return;
    }
    if (overlay.paragraphIndex !== null && overlay.paragraphIndex >= 0) {
      const proseEl = scrollEl.querySelector(".rich-manuscript-prose");
      const blockEl = proseEl?.children[overlay.paragraphIndex] as HTMLElement | undefined;
      if (blockEl) {
        blockEl.scrollIntoView({ behavior: "smooth", block: "center" });
      }
    }
  };

  useImperativeHandle(
    ref,
    () => ({
      getEditor: () => editor,

      applyWorkSkinClass(className: string, mode: "span" | "div") {
        if (!editor || !className.trim()) return;
        const cleanClass = className.trim();

        if (mode === "span") {
          if (editor.state.selection.empty) {
            const label = "styled text";
            const from = editor.state.selection.from;
            editor
              .chain()
              .focus()
              .insertContent(`<span class="${cleanClass}">${label}</span>`)
              .setTextSelection({ from, to: from + label.length })
              .run();
          } else {
            editor
              .chain()
              .focus()
              .setMark("workSkinSpan", { class: cleanClass })
              .run();
          }
          return;
        }

        if (editor.isActive("workSkinDiv")) {
          editor
            .chain()
            .focus()
            .updateAttributes("workSkinDiv", { class: cleanClass })
            .run();
        } else {
          editor
            .chain()
            .focus()
            .wrapIn("workSkinDiv", { class: cleanClass })
            .run();
        }
      },

      removeWorkSkinClass(kind: "span" | "div" | "both" = "both") {
        if (!editor) return;
        if ((kind === "span" || kind === "both") && editor.isActive("workSkinSpan")) {
          editor
            .chain()
            .focus()
            .extendMarkRange("workSkinSpan")
            .unsetMark("workSkinSpan")
            .run();
        }
        if ((kind === "div" || kind === "both") && editor.isActive("workSkinDiv")) {
          editor.chain().focus().lift("workSkinDiv").run();
        }
      },

      getActiveWorkSkinInfo() {
        if (!editor) return { spanClass: null, divClass: null };
        const spanAttrs = editor.getAttributes("workSkinSpan");
        const divAttrs = editor.getAttributes("workSkinDiv");
        return {
          spanClass: typeof spanAttrs?.class === "string" ? spanAttrs.class : null,
          divClass: typeof divAttrs?.class === "string" ? divAttrs.class : null,
        };
      },

      insertImageHtml(imgHtml: string) {
        if (!editor || !imgHtml.trim()) return;
        const srcMatch = imgHtml.match(/\bsrc\s*=\s*["']([^"']+)["']/i);
        const altMatch = imgHtml.match(/\balt\s*=\s*["']([^"']*)["']/i);
        if (srcMatch?.[1]) {
          editor
            .chain()
            .focus()
            .setImage({
              src: srcMatch[1],
              alt: altMatch?.[1] ?? "",
            })
            .run();
          return;
        }
        editor.chain().focus().insertContent(imgHtml).run();
      },

      insertSceneBreak() {
        if (!editor) return;
        editor.chain().focus().setHorizontalRule().run();
      },

      insertLink(url: string, label?: string) {
        if (!editor) return;
        const cleanUrl = url.trim();
        if (!cleanUrl) {
          editor.chain().focus().unsetLink().run();
          return;
        }
        if (editor.state.selection.empty && label?.trim()) {
          editor
            .chain()
            .focus()
            .insertContent({
              type: "text",
              text: label.trim(),
              marks: [{ type: "link", attrs: { href: cleanUrl } }],
            })
            .run();
          return;
        }
        editor
          .chain()
          .focus()
          .extendMarkRange("link")
          .setLink({ href: cleanUrl })
          .run();
      },

      findMatches(query: string, matchCase: boolean): SearchResultSummary {
        if (!editor || !query) {
          searchCursorIndexRef.current = -1;
          return { count: 0, currentIndex: 0 };
        }
        const matches = collectTextMatches(editor, query, matchCase);
        if (matches.length === 0) {
          searchCursorIndexRef.current = -1;
          return { count: 0, currentIndex: 0 };
        }
        const cursorFrom = editor.state.selection.from;
        let idx = matches.findIndex((m) => m.from >= cursorFrom);
        if (idx === -1) idx = 0;
        searchCursorIndexRef.current = idx;
        const match = matches[idx];
        editor.commands.setTextSelection({ from: match.from, to: match.to });
        editor.commands.scrollIntoView();
        return { count: matches.length, currentIndex: idx + 1 };
      },

      findNext(query: string, matchCase: boolean): SearchResultSummary {
        if (!editor || !query) return { count: 0, currentIndex: 0 };
        const matches = collectTextMatches(editor, query, matchCase);
        if (matches.length === 0) {
          searchCursorIndexRef.current = -1;
          return { count: 0, currentIndex: 0 };
        }
        const selTo = editor.state.selection.to;
        let nextIdx = matches.findIndex((m) => m.from >= selTo);
        if (nextIdx === -1) nextIdx = 0;
        searchCursorIndexRef.current = nextIdx;
        const match = matches[nextIdx];
        editor
          .chain()
          .focus()
          .setTextSelection({ from: match.from, to: match.to })
          .scrollIntoView()
          .run();
        return { count: matches.length, currentIndex: nextIdx + 1 };
      },

      findPrev(query: string, matchCase: boolean): SearchResultSummary {
        if (!editor || !query) return { count: 0, currentIndex: 0 };
        const matches = collectTextMatches(editor, query, matchCase);
        if (matches.length === 0) {
          searchCursorIndexRef.current = -1;
          return { count: 0, currentIndex: 0 };
        }
        const selFrom = editor.state.selection.from;
        let prevIdx = -1;
        for (let i = matches.length - 1; i >= 0; i -= 1) {
          if (matches[i].to <= selFrom) {
            prevIdx = i;
            break;
          }
        }
        if (prevIdx === -1) prevIdx = matches.length - 1;
        searchCursorIndexRef.current = prevIdx;
        const match = matches[prevIdx];
        editor
          .chain()
          .focus()
          .setTextSelection({ from: match.from, to: match.to })
          .scrollIntoView()
          .run();
        return { count: matches.length, currentIndex: prevIdx + 1 };
      },

      replaceCurrent(
        query: string,
        replacement: string,
        matchCase: boolean,
      ): SearchResultSummary {
        if (!editor || !query) return { count: 0, currentIndex: 0 };
        const matches = collectTextMatches(editor, query, matchCase);
        if (matches.length === 0) return { count: 0, currentIndex: 0 };

        const { from, to } = editor.state.selection;
        let target = matches.find((m) => m.from === from && m.to === to);
        if (!target) {
          const idx =
            searchCursorIndexRef.current >= 0 &&
            searchCursorIndexRef.current < matches.length
              ? searchCursorIndexRef.current
              : 0;
          target = matches[idx];
        }

        editor
          .chain()
          .focus()
          .insertContentAt({ from: target.from, to: target.to }, replacement)
          .run();

        const remaining = collectTextMatches(editor, query, matchCase);
        if (remaining.length === 0) {
          searchCursorIndexRef.current = -1;
          return { count: 0, currentIndex: 0 };
        }
        const afterPos = target.from + replacement.length;
        let nextIdx = remaining.findIndex((m) => m.from >= afterPos);
        if (nextIdx === -1) nextIdx = 0;
        searchCursorIndexRef.current = nextIdx;
        const nextMatch = remaining[nextIdx];
        editor
          .chain()
          .setTextSelection({ from: nextMatch.from, to: nextMatch.to })
          .scrollIntoView()
          .run();
        return { count: remaining.length, currentIndex: nextIdx + 1 };
      },

      replaceAll(
        query: string,
        replacement: string,
        matchCase: boolean,
      ): number {
        if (!editor || !query) return 0;
        const matches = collectTextMatches(editor, query, matchCase);
        if (matches.length === 0) return 0;

        const tr = editor.state.tr;
        for (let i = matches.length - 1; i >= 0; i -= 1) {
          const m = matches[i];
          tr.insertText(replacement, m.from, m.to);
        }
        editor.view.dispatch(tr);
        searchCursorIndexRef.current = -1;
        return matches.length;
      },

      focus() {
        editor?.commands.focus();
      },

      getScrollTop() {
        return scrollRef.current?.scrollTop ?? savedScrollTopRef.current;
      },

      setScrollTop(top: number) {
        savedScrollTopRef.current = top;
        if (scrollRef.current) {
          scrollRef.current.scrollTop = top;
        }
      },

      scrollToBlock(blockIndex?: number, ratio = 0) {
        const scrollEl = scrollRef.current;
        if (!scrollEl) return;
        suppressScrollEmitUntilRef.current = Date.now() + 220;
        const proseEl = scrollEl.querySelector(".rich-manuscript-prose");
        if (
          proseEl &&
          blockIndex !== undefined &&
          proseEl.children.length > 0
        ) {
          const idx = Math.max(
            0,
            Math.min(blockIndex, proseEl.children.length - 1),
          );
          const targetChild = proseEl.children[idx] as HTMLElement;
          const scrollRect = scrollEl.getBoundingClientRect();
          const targetTop =
            targetChild.getBoundingClientRect().top -
            scrollRect.top +
            scrollEl.scrollTop -
            24;
          const clamped = Math.max(0, targetTop);
          scrollEl.scrollTop = clamped;
          savedScrollTopRef.current = clamped;
          return;
        }
        const maxScroll = Math.max(
          0,
          scrollEl.scrollHeight - scrollEl.clientHeight,
        );
        const nextTop = Math.round(ratio * maxScroll);
        scrollEl.scrollTop = nextTop;
        savedScrollTopRef.current = nextTop;
      },
    }),
    [editor],
  );

  const canvasStyle = {
    "--editor-prose-font": resolveProseFontStack(proseFont),
    "--editor-prose-size": `${proseFontSize}px`,
    "--editor-prose-line": `${Math.round(proseFontSize * 1.625)}px`,
  } as CSSProperties;

  return (
    <div className="rich-editor-container">
      {pluginOverlays.length > 0 && (
        <div
          className="plugin-overlays-bar"
          role="region"
          aria-label="Active plugin overlays"
        >
          <div className="plugin-overlays-bar__title">
            <span className="material-symbols-rounded" aria-hidden="true">
              layers
            </span>
            <span>
              Overlays ({pluginOverlays.length})
            </span>
          </div>

          <div className="plugin-overlays-bar__chips">
            {pluginOverlays.map((overlay) => (
              <button
                key={overlay.id}
                type="button"
                className={`plugin-overlay-chip is-${overlay.tone}`}
                title={`${overlay.pluginName}${overlay.detail ? `: ${overlay.detail}` : ""}`}
                onClick={() => jumpToOverlay(overlay)}
              >
                <span className="plugin-overlay-chip__label">{overlay.label}</span>
                {overlay.paragraphIndex !== null && (
                  <span className="plugin-overlay-chip__meta">
                    P{overlay.paragraphIndex + 1}
                  </span>
                )}
              </button>
            ))}
          </div>

          {onClearPluginOverlays && (
            <button
              type="button"
              className="plugin-overlays-bar__clear"
              onClick={() => onClearPluginOverlays()}
            >
              <span className="material-symbols-rounded" aria-hidden="true">
                close
              </span>
              <span>Clear overlays</span>
            </button>
          )}
        </div>
      )}

      <div
        ref={scrollRef}
        className="rich-editor-scroll"
        style={canvasStyle}
        onScroll={(e) => {
          const scrollEl = e.currentTarget;
          savedScrollTopRef.current = scrollEl.scrollTop;
          if (Date.now() < suppressScrollEmitUntilRef.current) return;
          if (scrollRafRef.current !== null) return;
          scrollRafRef.current = window.requestAnimationFrame(() => {
            scrollRafRef.current = null;
            if (Date.now() < suppressScrollEmitUntilRef.current) return;
            const maxScroll = Math.max(
              0,
              scrollEl.scrollHeight - scrollEl.clientHeight,
            );
            const ratio = maxScroll > 0 ? scrollEl.scrollTop / maxScroll : 0;
            const proseEl = scrollEl.querySelector(".rich-manuscript-prose");
            const scrollRect = scrollEl.getBoundingClientRect();
            let topBlockIndex: number | undefined;
            let viewportOffsetY = 24;
            if (proseEl) {
              for (let i = 0; i < proseEl.children.length; i += 1) {
                const rect = proseEl.children[i].getBoundingClientRect();
                if (rect.bottom >= scrollRect.top + 16) {
                  topBlockIndex = i;
                  viewportOffsetY = Math.max(0, rect.top - scrollRect.top);
                  break;
                }
              }
            }
            onSyncAnchorRef.current?.({
              source: "rich",
              reason: "scroll",
              blockIndex: topBlockIndex,
              ratio,
              viewportOffsetY,
            });
          });
        }}
        onClick={(e) => {
          if (e.target === e.currentTarget) {
            editor?.commands.focus("end");
          }
        }}
        onContextMenu={(e) => {
          onContextMenu?.(e);
        }}
      >
        <div className="rich-editor-canvas">
          <EditorContent editor={editor} />
        </div>
      </div>
    </div>
  );
});
