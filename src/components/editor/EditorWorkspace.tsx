import type { SearchTarget } from "../../lib/projectSearch";
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
  type MouseEvent as ReactMouseEvent,
  type MutableRefObject,
} from "react";
import type { Editor } from "@tiptap/react";
import { useI18n, type TranslationKey } from "../../i18n";
import { copyToClipboard, readFromClipboard } from "../../lib/tauri";
import type {
  ChapterSummaryDto,
  ContextMenuStyle,
  DiagnosticItemDto,
  EditorMode,
  PluginDiagnosticDescriptorDto,
  PluginInfoDto,
  PluginOverlayDescriptorDto,
} from "../../types/ipc";
import {
  ContextMenu,
  type ContextMenuFormatAction,
  type ContextMenuItem,
  type ContextMenuSubmenuItem,
} from "../ui/ContextMenu";
import {
  RichTextEditor,
  type RichTextEditorHandle,
  type SearchResultSummary,
} from "./RichTextEditor";
import { CodeEditorPane, type CodeEditorPaneHandle } from "./CodeEditorPane";
import { FormattingToolbar } from "./FormattingToolbar";
import { DiagnosticsBanner } from "./DiagnosticsBanner";
import { FindReplaceBar } from "./FindReplaceBar";
import { PreviewCaptures } from "./PreviewCaptures";
import {
  Ao3LivePreview,
  type Ao3LivePreviewHandle,
  type EditorSyncAnchor,
  type PreviewScrollPayload,
} from "./Ao3LivePreview";

export interface EditorWorkspaceProps {
  searchTarget?: SearchTarget | null;
  onSearchHandled?: (selected: boolean) => void;
  chapterId: string;
  chapters: ChapterSummaryDto[];
  chapterTitle: string;
  chapterHtml: string;
  workSkinCss: string;
  activeMode: EditorMode;
  showPreview: boolean;
  diagnostics: DiagnosticItemDto[];
  cssDiagnostics?: DiagnosticItemDto[];
  pluginOverlays?: PluginOverlayDescriptorDto[];
  pluginDiagnostics?: PluginDiagnosticDescriptorDto[];
  onClearPluginOverlays?: (pluginId?: string) => void;
  onClearPluginDiagnostics?: (pluginId?: string) => void;
  diagnosticsSummary?: string;
  diagnosticsExpanded?: boolean;
  proseFont?: string;
  codeFont?: string;
  proseFontSize?: number;
  appTheme?: "reversi" | "paper-light" | "darker";
  contextMenuStyle?: ContextMenuStyle;
  plugins?: PluginInfoDto[];
  pinnedPluginIds?: string[];
  onChangeMenuStyle?: (style: ContextMenuStyle) => void;
  onModeChange: (mode: EditorMode) => void;
  onChapterHtmlChange: (html: string) => void;
  onWorkSkinCssChange: (css: string) => void;
  onCursorChange?: (line: number, col: number) => void;
  onToggleDiagnosticsExpanded?: () => void;
  onGenerateImageEmbed?: (
    url: string,
    alt: string,
    width?: number,
    height?: number,
  ) => Promise<string>;
  onFormatHtml?: () => void;
  onRunPluginAction?: (pluginId: string, funcName: string, selectedText?: string) => void;
  selectionBridgeRef?: MutableRefObject<{
    getSelectedText: () => string;
    replaceSelection: (text: string) => boolean;
  } | null>;
  onLaunchPluginSession?: (plugin: PluginInfoDto) => void;
  onTogglePinPlugin?: (pluginId: string) => void;
  onOpenPluginsManager?: () => void;
}

const MODE_TABS: { id: EditorMode; labelKey: TranslationKey; icon: string }[] = [
  { id: "rich", labelKey: "editor.tab.rich", icon: "edit_note" },
  { id: "html", labelKey: "editor.tab.html", icon: "code" },
  { id: "css", labelKey: "editor.tab.css", icon: "brush" },
];

export function EditorWorkspace({
  chapters,
  searchTarget,
  onSearchHandled,
  chapterId,
  chapterTitle,
  chapterHtml,
  workSkinCss,
  activeMode,
  showPreview,
  diagnostics,
  cssDiagnostics = [],
  pluginOverlays = [],
  pluginDiagnostics = [],
  onClearPluginOverlays,
  onClearPluginDiagnostics,
  diagnosticsExpanded,
  proseFont,
  codeFont,
  proseFontSize,
  appTheme = "reversi",
  contextMenuStyle = "material-expressive",
  plugins = [],
  pinnedPluginIds = [],
  onChangeMenuStyle,
  onModeChange,
  onChapterHtmlChange,
  onWorkSkinCssChange,
  onCursorChange,
  onToggleDiagnosticsExpanded,
  onGenerateImageEmbed,
  onFormatHtml,
  onRunPluginAction,
  selectionBridgeRef,
  onLaunchPluginSession,
  onTogglePinPlugin,
  onOpenPluginsManager,
}: EditorWorkspaceProps) {
  const { t } = useI18n();
  const workspaceRef = useRef<HTMLDivElement | null>(null);
  const splitContainerRef = useRef<HTMLDivElement | null>(null);
  const richEditorRef = useRef<RichTextEditorHandle | null>(null);
  const htmlEditorRef = useRef<CodeEditorPaneHandle | null>(null);
  const cssEditorRef = useRef<CodeEditorPaneHandle | null>(null);
  const previewPaneRef = useRef<HTMLDivElement | null>(null);
  const previewHandleRef = useRef<Ao3LivePreviewHandle | null>(null);
  const tabButtonRefs = useRef<(HTMLButtonElement | null)[]>([]);
  const syncSeqRef = useRef(0);

  const [richEditorInstance, setRichEditorInstance] = useState<Editor | null>(
    null,
  );
  const [, setToolbarTick] = useState(0);
  const [internalDiagExpanded, setInternalDiagExpanded] = useState(false);

  const [findOpen, setFindOpen] = useState(false);
  const [showReplace, setShowReplace] = useState(false);
  const [splitPercent, setSplitPercent] = useState(56);
  const [isDraggingSplit, setIsDraggingSplit] = useState(false);
  const [syncEnabled, setSyncEnabled] = useState(true);
  const [syncAnchor, setSyncAnchor] = useState<EditorSyncAnchor | null>(null);
  const [ctxMenu, setCtxMenu] = useState<{
    open: boolean;
    x: number;
    y: number;
    targetMode: EditorMode;
    selectedText: string;
  }>({ open: false, x: 0, y: 0, targetMode: "rich", selectedText: "" });

  const detectedWorkSkinClasses = useMemo(() => {
    const found = new Set<string>();
    const regex = /\.([a-zA-Z_-][a-zA-Z0-9_-]*)/g;
    let match: RegExpExecArray | null;
    while ((match = regex.exec(workSkinCss)) !== null) {
      const cls = match[1];
      if (cls !== "chapter-content" && cls !== "workskin") {
        found.add(cls);
      }
    }
    if (found.size === 0) {
      return ["notice-card", "whisper", "letter-block", "chapter-epigraph"];
    }
    return Array.from(found).slice(0, 12);
  }, [workSkinCss]);

  const getActiveSelectedText = useCallback((): string => {
    if (activeMode === "rich" && richEditorInstance) {
      const { from, to } = richEditorInstance.state.selection;
      if (to > from) {
        return richEditorInstance.state.doc.textBetween(from, to, "\n");
      }
      return "";
    }
    if (activeMode === "html") {
      return htmlEditorRef.current?.getSelectedText() ?? "";
    }
    if (activeMode === "css") {
      return cssEditorRef.current?.getSelectedText() ?? "";
    }
    return "";
  }, [activeMode, richEditorInstance]);

  const replaceActiveSelection = useCallback(
    (text: string): boolean => {
      if (activeMode === "rich" && richEditorInstance) {
        const { from, to } = richEditorInstance.state.selection;
        if (to > from) {
          richEditorInstance.chain().focus().insertContent(text).run();
          return true;
        }
        return false;
      }
      if (activeMode === "html" && htmlEditorRef.current?.hasSelection()) {
        htmlEditorRef.current.pasteText(text);
        return true;
      }
      if (activeMode === "css" && cssEditorRef.current?.hasSelection()) {
        cssEditorRef.current.pasteText(text);
        return true;
      }
      return false;
    },
    [activeMode, richEditorInstance],
  );

  useEffect(() => {
    if (!selectionBridgeRef) return;
    selectionBridgeRef.current = {
      getSelectedText: getActiveSelectedText,
      replaceSelection: replaceActiveSelection,
    };
    return () => {
      selectionBridgeRef.current = null;
    };
  }, [selectionBridgeRef, getActiveSelectedText, replaceActiveSelection]);

  const handleOpenContextMenu = useCallback(
    (targetMode: EditorMode) => (event: ReactMouseEvent<HTMLDivElement>) => {
      event.preventDefault();
      event.stopPropagation();

      let selectedText = "";
      if (targetMode === "rich" && richEditorInstance) {
        const { from, to } = richEditorInstance.state.selection;
        if (to > from) {
          selectedText = richEditorInstance.state.doc.textBetween(from, to, "\n");
        }
      } else if (targetMode === "html") {
        selectedText = htmlEditorRef.current?.getSelectedText() ?? "";
      } else if (targetMode === "css") {
        selectedText = cssEditorRef.current?.getSelectedText() ?? "";
      }

      setCtxMenu({
        open: true,
        x: event.clientX,
        y: event.clientY,
        targetMode,
        selectedText,
      });
    },
    [richEditorInstance],
  );

  const closeContextMenu = useCallback(() => {
    setCtxMenu((prev) => ({ ...prev, open: false }));
  }, []);

  const pluginsSubmenuItem: ContextMenuItem | null = useMemo(() => {
    const enabledPlugins = plugins.filter((p) => p.enabled && !p.quarantined);
    if (!onRunPluginAction && !onLaunchPluginSession && !onOpenPluginsManager) {
      return null;
    }

    const pluginChildren: ContextMenuSubmenuItem[] = [];
    for (const plugin of enabledPlugins) {
      const actions =
        plugin.contextMenuActions.length > 0
          ? plugin.contextMenuActions
          : plugin.toolbarActions;

      if (actions.length > 0) {
        for (const act of actions) {
          pluginChildren.push({
            id: `ctx-plugin-${plugin.id}-${act.funcName}`,
            label: act.label,
            icon: "extension",
            submeta: plugin.name,
            onSelect: () => {
              onRunPluginAction?.(
                plugin.id,
                act.funcName,
                ctxMenu.selectedText || undefined,
              );
            },
          });
        }
      } else if (onLaunchPluginSession) {
        pluginChildren.push({
          id: `ctx-plugin-open-${plugin.id}`,
          label: t("editor.ctx.openPlugin", { name: plugin.name }),
          icon: "open_in_new",
          onSelect: () => onLaunchPluginSession(plugin),
        });
      }
    }

    if (pluginChildren.length === 0) {
      pluginChildren.push({
        id: "ctx-plugins-empty",
        label: t("editor.ctx.noPlugins"),
        icon: "info",
        disabled: true,
        onSelect: () => {},
      });
    }

    if (onOpenPluginsManager) {
      pluginChildren.push({
        id: "ctx-plugins-manage",
        label: t("editor.ctx.managePlugins"),
        submeta: t("editor.ctx.settingsMeta"),
        icon: "tune",
        onSelect: onOpenPluginsManager,
      });
    }

    return {
      type: "submenu",
      id: "ctx-plugins-root",
      label:
        enabledPlugins.length > 0
          ? t("editor.ctx.pluginsCount", { count: enabledPlugins.length })
          : t("editor.ctx.plugins"),
      icon: "extension",
      children: pluginChildren,
    };
  }, [
    ctxMenu.selectedText,
    onLaunchPluginSession,
    onOpenPluginsManager,
    onRunPluginAction,
    plugins,
    t,
  ]);

  const menuStyleSubmenuItem: ContextMenuItem | null = useMemo(
    () =>
      onChangeMenuStyle
        ? {
            type: "submenu",
            id: "ctx-menu-style",
            label: t("editor.ctx.menuStyle"),
            icon: "palette",
            children: [
              {
                id: "style-expressive",
                label: t("editor.ctx.styleExpressive"),
                icon: "auto_awesome_mosaic",
                checked: contextMenuStyle === "material-expressive",
                onSelect: () => onChangeMenuStyle("material-expressive"),
              },
              {
                id: "style-compact",
                label: t("editor.ctx.styleCompact"),
                icon: "density_small",
                checked: contextMenuStyle === "material-compact",
                onSelect: () => onChangeMenuStyle("material-compact"),
              },
              {
                id: "style-tonal",
                label: t("editor.ctx.styleTonal"),
                icon: "contrast",
                checked: contextMenuStyle === "material-tonal",
                onSelect: () => onChangeMenuStyle("material-tonal"),
              },
            ],
          }
        : null,
    [contextMenuStyle, onChangeMenuStyle, t],
  );

  const quickFormatActions: ContextMenuFormatAction[] | undefined =
    ctxMenu.open && ctxMenu.targetMode === "rich" && richEditorInstance
      ? [
          {
            id: "fmt-bold",
            label: t("editor.toolbar.bold"),
            icon: "format_bold",
            active: richEditorInstance.isActive("bold"),
            onSelect: () => richEditorInstance.chain().focus().toggleBold().run(),
          },
          {
            id: "fmt-italic",
            label: t("editor.toolbar.italic"),
            icon: "format_italic",
            active: richEditorInstance.isActive("italic"),
            onSelect: () => richEditorInstance.chain().focus().toggleItalic().run(),
          },
          {
            id: "fmt-underline",
            label: t("editor.toolbar.underline"),
            icon: "format_underlined",
            active: richEditorInstance.isActive("underline"),
            onSelect: () => richEditorInstance.chain().focus().toggleUnderline().run(),
          },
          {
            id: "fmt-strike",
            label: t("editor.toolbar.strikethrough"),
            icon: "strikethrough_s",
            active: richEditorInstance.isActive("strike"),
            onSelect: () => richEditorInstance.chain().focus().toggleStrike().run(),
          },
          {
            id: "fmt-clear",
            label: t("editor.toolbar.clearFormatting"),
            icon: "format_clear",
            onSelect: () => {
              richEditorInstance.chain().focus().unsetAllMarks().clearNodes().run();
            },
          },
        ]
      : undefined;

  const contextMenuItems: ContextMenuItem[] = useMemo(() => {
    if (!ctxMenu.open) return [];

    if (ctxMenu.targetMode === "rich") {
      const editor = richEditorInstance;
      const sel = editor?.state.selection;
      const hasSel = Boolean(editor && sel && !sel.empty);
      const selectedText =
        editor && sel && !sel.empty
          ? editor.state.doc.textBetween(sel.from, sel.to, "\n")
          : "";
      const activeSkin = richEditorRef.current?.getActiveWorkSkinInfo() ?? {
        spanClass: null,
        divClass: null,
      };

      const skinChildren: ContextMenuItem & { type: "submenu" } = {
        type: "submenu",
        id: "ctx-workskin",
        label: t("editor.ctx.workSkinStyle"),
        icon: "brush",
        children: [
          ...detectedWorkSkinClasses.map((cls) => ({
            id: `apply-span-${cls}`,
            label: t("editor.ctx.inlineClass", { name: cls }),
            icon: "code",
            checked: activeSkin.spanClass === cls,
            onSelect: () => richEditorRef.current?.applyWorkSkinClass(cls, "span"),
          })),
          ...detectedWorkSkinClasses.slice(0, 6).map((cls) => ({
            id: `apply-div-${cls}`,
            label: t("editor.ctx.blockClass", { name: cls }),
            icon: "view_agenda",
            checked: activeSkin.divClass === cls,
            onSelect: () => richEditorRef.current?.applyWorkSkinClass(cls, "div"),
          })),
          ...(activeSkin.spanClass
            ? [
                {
                  id: "remove-span-skin",
                  label: t("editor.ctx.removeClass", {
                    name: activeSkin.spanClass,
                  }),
                  icon: "format_clear",
                  onSelect: () => richEditorRef.current?.removeWorkSkinClass("span"),
                },
              ]
            : []),
          ...(activeSkin.divClass
            ? [
                {
                  id: "remove-div-skin",
                  label: t("editor.ctx.unwrapClass", {
                    name: activeSkin.divClass,
                  }),
                  icon: "format_clear",
                  onSelect: () => richEditorRef.current?.removeWorkSkinClass("div"),
                },
              ]
            : []),
        ],
      };

      const items: ContextMenuItem[] = [
        {
          id: "ctx-cut",
          label: t("editor.ctx.cut"),
          icon: "content_cut",
          shortcut: "Ctrl+X",
          disabled: !hasSel,
          onSelect: () => {
            if (!editor || !hasSel) return;
            void copyToClipboard(selectedText);
            editor.chain().focus().deleteSelection().run();
          },
        },
        {
          id: "ctx-copy",
          label: t("editor.ctx.copy"),
          icon: "content_copy",
          shortcut: "Ctrl+C",
          disabled: !hasSel,
          onSelect: () => {
            if (selectedText) void copyToClipboard(selectedText);
          },
        },
        {
          id: "ctx-paste",
          label: t("editor.ctx.paste"),
          icon: "content_paste",
          shortcut: "Ctrl+V",
          onSelect: () => {
            void readFromClipboard().then((txt) => {
              if (!editor || !txt) return;
              editor.chain().focus().insertContent(txt).run();
            });
          },
        },
        {
          id: "ctx-paste-plain",
          label: t("editor.ctx.pastePlain"),
          icon: "content_paste_go",
          shortcut: "Ctrl+Shift+V",
          onSelect: () => {
            void readFromClipboard().then((txt) => {
              if (!editor || !txt) return;
              const { from, to } = editor.state.selection;
              const tr = editor.state.tr.insertText(txt, from, to);
              editor.view.dispatch(tr);
              editor.commands.focus();
            });
          },
        },
        {
          id: "ctx-delete",
          label: t("editor.ctx.delete"),
          icon: "backspace",
          disabled: !hasSel,
          onSelect: () => editor?.chain().focus().deleteSelection().run(),
        },
        { type: "divider", id: "ctx-rich-div-1" },
        {
          id: "ctx-select-all",
          label: t("editor.ctx.selectAll"),
          icon: "select_all",
          shortcut: "Ctrl+A",
          onSelect: () => editor?.chain().focus().selectAll().run(),
        },
        skinChildren,
        {
          id: "ctx-find",
          label: t("editor.ctx.findReplace"),
          icon: "find_in_page",
          shortcut: "Ctrl+F",
          onSelect: () => {
            setFindOpen(true);
            setShowReplace(false);
          },
        },
      ];

      if (pluginsSubmenuItem) {
        items.push({ type: "divider", id: "ctx-rich-div-plugins" }, pluginsSubmenuItem);
      }

      if (menuStyleSubmenuItem) {
        items.push({ type: "divider", id: "ctx-rich-div-2" }, menuStyleSubmenuItem);
      }
      return items;
    }

    const codeHandle =
      ctxMenu.targetMode === "html" ? htmlEditorRef.current : cssEditorRef.current;
    const hasSel = codeHandle?.hasSelection() ?? false;

    const codeItems: ContextMenuItem[] = [
      {
        id: "ctx-code-cut",
        label: t("editor.ctx.cut"),
        icon: "content_cut",
        shortcut: "Ctrl+X",
        disabled: !hasSel,
        onSelect: () => {
          const cut = codeHandle?.cutSelection() ?? "";
          if (cut) void copyToClipboard(cut);
        },
      },
      {
        id: "ctx-code-copy",
        label: t("editor.ctx.copy"),
        icon: "content_copy",
        shortcut: "Ctrl+C",
        disabled: !hasSel,
        onSelect: () => {
          const sel = codeHandle?.getSelectedText() ?? "";
          if (sel) void copyToClipboard(sel);
        },
      },
      {
        id: "ctx-code-paste",
        label: t("editor.ctx.paste"),
        icon: "content_paste",
        shortcut: "Ctrl+V",
        onSelect: () => {
          void readFromClipboard().then((txt) => {
            if (txt) codeHandle?.pasteText(txt);
          });
        },
      },
      {
        id: "ctx-code-delete",
        label: t("editor.ctx.delete"),
        icon: "backspace",
        disabled: !hasSel,
        onSelect: () => codeHandle?.deleteSelection(),
      },
      { type: "divider", id: "ctx-code-div-1" },
      {
        id: "ctx-code-select-all",
        label: t("editor.ctx.selectAll"),
        icon: "select_all",
        shortcut: "Ctrl+A",
        onSelect: () => codeHandle?.selectAll(),
      },
      ...(ctxMenu.targetMode === "html" && onFormatHtml
        ? [
            {
              id: "ctx-code-format",
              label: t("editor.ctx.formatHtml"),
              icon: "auto_fix_high",
              onSelect: onFormatHtml,
            },
          ]
        : []),
      {
        id: "ctx-code-find",
        label: t("editor.ctx.findReplace"),
        icon: "find_in_page",
        shortcut: "Ctrl+F",
        onSelect: () => {
          setFindOpen(true);
          setShowReplace(true);
        },
      },
    ];

    if (pluginsSubmenuItem) {
      codeItems.push({ type: "divider", id: "ctx-code-div-plugins" }, pluginsSubmenuItem);
    }

    if (menuStyleSubmenuItem) {
      codeItems.push({ type: "divider", id: "ctx-code-div-2" }, menuStyleSubmenuItem);
    }
    return codeItems;
  }, [
    ctxMenu.open,
    ctxMenu.targetMode,
    richEditorInstance,
    detectedWorkSkinClasses,
    pluginsSubmenuItem,
    menuStyleSubmenuItem,
    onFormatHtml,
    t,
  ]);

  const effectiveDiagExpanded = diagnosticsExpanded ?? internalDiagExpanded;

  useEffect(() => {
    const handleGlobalKeyDown = (event: KeyboardEvent) => {
      const mod = event.ctrlKey || event.metaKey;
      if (!mod) return;
      const key = event.key.toLowerCase();

      if (!workspaceRef.current?.getClientRects().length || document.querySelector(".search-review")) return;
      if (key === "f" && !event.shiftKey) {
        event.preventDefault();
        if (
          showPreview &&
          previewPaneRef.current?.contains(document.activeElement)
        ) {
          previewHandleRef.current?.openFind();
          return;
        }
        setFindOpen(true);
        setShowReplace(false);
      } else if (key === "r" || (key === "h" && !event.shiftKey)) {
        event.preventDefault();
        setFindOpen(true);
        setShowReplace(true);
      } else if (key === "1") {
        event.preventDefault();
        onModeChange("rich");
      } else if (key === "2") {
        event.preventDefault();
        onModeChange("html");
      } else if (key === "3") {
        event.preventDefault();
        onModeChange("css");
      }
    };

    window.addEventListener("keydown", handleGlobalKeyDown);
    return () => window.removeEventListener("keydown", handleGlobalKeyDown);
  }, [onModeChange, showPreview]);

  useEffect(() => {
    if (!isDraggingSplit) return;

    const handlePointerMove = (e: PointerEvent) => {
      const container = splitContainerRef.current;
      if (!container) return;
      const rect = container.getBoundingClientRect();
      if (rect.width <= 0) return;
      const next = ((e.clientX - rect.left) / rect.width) * 100;
      setSplitPercent(Math.min(75, Math.max(30, Math.round(next))));
    };

    const handlePointerUp = () => {
      setIsDraggingSplit(false);
    };

    window.addEventListener("pointermove", handlePointerMove);
    window.addEventListener("pointerup", handlePointerUp);
    return () => {
      window.removeEventListener("pointermove", handlePointerMove);
      window.removeEventListener("pointerup", handlePointerUp);
    };
  }, [isDraggingSplit]);

  const getActiveSearchTarget = useCallback(() => {
    if (activeMode === "rich") return richEditorRef.current;
    if (activeMode === "html") return htmlEditorRef.current;
    return cssEditorRef.current;
  }, [activeMode]);

  useEffect(() => {
    if (!searchTarget || activeMode !== searchTarget.mode) return;
    if (searchTarget.chapterId && chapterId !== searchTarget.chapterId) return;
    if (activeMode === "rich" && !richEditorInstance) return;
    const frame = requestAnimationFrame(() => {
      const selected = getActiveSearchTarget()?.selectSearchHit(searchTarget.hit);
      onSearchHandled?.(!!selected);
    });
    return () => cancelAnimationFrame(frame);
  }, [activeMode, chapterId, getActiveSearchTarget, onSearchHandled, richEditorInstance, searchTarget]);

  const handleFindQueryChange = useCallback(
    (query: string, matchCase: boolean): SearchResultSummary => {
      return (
        getActiveSearchTarget()?.findMatches(query, matchCase) ?? {
          count: 0,
          currentIndex: 0,
        }
      );
    },
    [getActiveSearchTarget],
  );

  const handleFindNext = useCallback(
    (query: string, matchCase: boolean): SearchResultSummary => {
      return (
        getActiveSearchTarget()?.findNext(query, matchCase) ?? {
          count: 0,
          currentIndex: 0,
        }
      );
    },
    [getActiveSearchTarget],
  );

  const handleFindPrev = useCallback(
    (query: string, matchCase: boolean): SearchResultSummary => {
      return (
        getActiveSearchTarget()?.findPrev(query, matchCase) ?? {
          count: 0,
          currentIndex: 0,
        }
      );
    },
    [getActiveSearchTarget],
  );

  const handleReplaceCurrent = useCallback(
    (
      query: string,
      replacement: string,
      matchCase: boolean,
    ): SearchResultSummary => {
      return (
        getActiveSearchTarget()?.replaceCurrent(
          query,
          replacement,
          matchCase,
        ) ?? {
          count: 0,
          currentIndex: 0,
        }
      );
    },
    [getActiveSearchTarget],
  );

  const handleReplaceAll = useCallback(
    (query: string, replacement: string, matchCase: boolean): number => {
      return (
        getActiveSearchTarget()?.replaceAll(query, replacement, matchCase) ?? 0
      );
    },
    [getActiveSearchTarget],
  );

  const handleTabKeyDown = (
    event: ReactKeyboardEvent<HTMLButtonElement>,
    idx: number,
  ) => {
    let nextIndex = idx;
    if (event.key === "ArrowRight") {
      nextIndex = (idx + 1) % MODE_TABS.length;
    } else if (event.key === "ArrowLeft") {
      nextIndex = (idx - 1 + MODE_TABS.length) % MODE_TABS.length;
    } else if (event.key === "Home") {
      nextIndex = 0;
    } else if (event.key === "End") {
      nextIndex = MODE_TABS.length - 1;
    } else {
      return;
    }

    event.preventDefault();
    onModeChange(MODE_TABS[nextIndex].id);
    tabButtonRefs.current[nextIndex]?.focus();
  };

  const htmlCodeDiagnostics = useMemo<DiagnosticItemDto[]>(() => {
    const fromPlugins = pluginDiagnostics
      .filter((d) => d.target === "html")
      .map((d) => ({
        startPos: 0,
        length: 0,
        line: Math.max(1, d.line),
        col: Math.max(1, d.col),
        severity: d.severity,
        message: t("editor.diagnostics.pluginMessage", {
          name: d.pluginName,
          message: d.message,
        }),
        fixHint: d.fixHint,
      }));
    return fromPlugins.length > 0 ? [...diagnostics, ...fromPlugins] : diagnostics;
  }, [diagnostics, pluginDiagnostics, t]);

  const cssCodeDiagnostics = useMemo<DiagnosticItemDto[]>(() => {
    const fromPlugins = pluginDiagnostics
      .filter((d) => d.target === "css")
      .map((d) => ({
        startPos: 0,
        length: 0,
        line: Math.max(1, d.line),
        col: Math.max(1, d.col),
        severity: d.severity,
        message: t("editor.diagnostics.pluginMessage", {
          name: d.pluginName,
          message: d.message,
        }),
        fixHint: d.fixHint,
      }));
    return fromPlugins.length > 0 ? [...cssDiagnostics, ...fromPlugins] : cssDiagnostics;
  }, [cssDiagnostics, pluginDiagnostics, t]);

  const handleJumpToDiagnostic = useCallback(
    (target: "html" | "css" | "prose", line: number, col = 1) => {
      if (target === "prose") {
        if (activeMode !== "rich") {
          onModeChange("rich");
        }
        window.setTimeout(() => {
          richEditorRef.current?.scrollToBlock(Math.max(0, line - 1));
          richEditorRef.current?.focus();
        }, 0);
        return;
      }
      if (activeMode !== target) {
        onModeChange(target);
      }
      window.setTimeout(() => {
        if (target === "css") {
          cssEditorRef.current?.jumpToLine(line, col);
        } else {
          htmlEditorRef.current?.jumpToLine(line, col);
        }
      }, 0);
    },
    [activeMode, onModeChange],
  );

  const handleEditorSyncAnchor = useCallback(
    (anchor: Omit<EditorSyncAnchor, "seq">) => {
      if (!syncEnabled || !showPreview) return;
      if (anchor.source !== activeMode) return;
      syncSeqRef.current += 1;
      setSyncAnchor({ ...anchor, seq: syncSeqRef.current });
    },
    [activeMode, showPreview, syncEnabled],
  );

  const handlePreviewScrollSync = useCallback(
    (payload: PreviewScrollPayload) => {
      if (!syncEnabled) return;
      if (activeMode === "rich") {
        richEditorRef.current?.scrollToBlock(payload.blockIndex, payload.ratio);
      } else if (activeMode === "html") {
        htmlEditorRef.current?.scrollToLine(payload.line, payload.ratio);
      }
    },
    [activeMode, syncEnabled],
  );

  const handleCloseDiagnostics = useCallback(() => {
    if (!effectiveDiagExpanded) return;
    if (onToggleDiagnosticsExpanded) {
      onToggleDiagnosticsExpanded();
    } else {
      setInternalDiagExpanded(false);
    }
  }, [effectiveDiagExpanded, onToggleDiagnosticsExpanded]);

  const handleAddCustomWorkSkinClass = useCallback(
    (className: string, mode: "span" | "div") => {
      const existingPattern = new RegExp(`\\.${className}\\b`);
      if (existingPattern.test(workSkinCss)) return;
      const stub =
        mode === "span"
          ? `\n\n/* Custom inline Work Skin class */\n.${className} {\n  font-style: italic;\n}\n`
          : `\n\n/* Custom block Work Skin class */\n.${className} {\n  border: 1px solid #888;\n  padding: 0.75rem 1rem;\n  margin: 1rem 0;\n}\n`;
      onWorkSkinCssChange(`${workSkinCss.trimEnd()}${stub}`);
    },
    [workSkinCss, onWorkSkinCssChange],
  );

  const activeModeLabel =
    activeMode === "rich"
      ? t("editor.tab.rich")
      : activeMode === "html"
        ? t("editor.tab.html")
        : t("editor.tab.css");

  const editorPaneStyle = showPreview
    ? { flexBasis: `${splitPercent}%`, flexGrow: 0, flexShrink: 0 }
    : { flex: 1 };

  return (
    <div ref={workspaceRef} className="editor-workspace">
      {/* Mode bar: Segmented tabs + Find Ctrl+F */}
      <div className="editor-mode-bar">
        <div
          className="editor-mode-track"
          role="tablist"
          aria-label={t("editor.tab.ariaLabel")}
        >
          {MODE_TABS.map((tab, idx) => {
            const isSelected = activeMode === tab.id;
            return (
              <button
                key={tab.id}
                ref={(el) => {
                  tabButtonRefs.current[idx] = el;
                }}
                type="button"
                role="tab"
                id={`editor-tab-${tab.id}`}
                aria-selected={isSelected}
                aria-controls={`editor-panel-${tab.id}`}
                tabIndex={isSelected ? 0 : -1}
                className={`editor-mode-tab${isSelected ? " is-active" : ""}`}
                onClick={() => onModeChange(tab.id)}
                onKeyDown={(e) => handleTabKeyDown(e, idx)}
              >
                <span className="material-symbols-rounded" aria-hidden="true">
                  {tab.icon}
                </span>
                <span>{t(tab.labelKey)}</span>
              </button>
            );
          })}
        </div>

        <div className="editor-mode-bar-actions">
          <PreviewCaptures chapters={chapters} />
          {activeMode === "html" && onFormatHtml && (
            <button
              type="button"
              className="editor-bar-chip"
              onClick={onFormatHtml}
            >
              <span className="material-symbols-rounded" aria-hidden="true">
                code
              </span>
              <span>{t("editor.bar.formatHtml")}</span>
            </button>
          )}
          <button
            type="button"
            className={`editor-bar-chip${findOpen ? " is-active" : ""}`}
            aria-pressed={findOpen}
            onClick={() => {
              if (findOpen) {
                setFindOpen(false);
                getActiveSearchTarget()?.focus();
              } else {
                setFindOpen(true);
              }
            }}
          >
            <span className="material-symbols-rounded" aria-hidden="true">
              find_in_page
            </span>
            <span>{t("editor.bar.find")}</span>
            <kbd className="editor-shortcut-kbd">Ctrl+F</kbd>
          </button>
        </div>
      </div>

      {/* Formatting Toolbar (Rich Text mode) */}
      {activeMode === "rich" && (
        <FormattingToolbar
          editor={richEditorInstance}
          workSkinCss={workSkinCss}
          plugins={plugins}
          pinnedPluginIds={pinnedPluginIds}
          onApplyWorkSkinClass={(className, mode) =>
            richEditorRef.current?.applyWorkSkinClass(className, mode)
          }
          onAddCustomWorkSkinClass={handleAddCustomWorkSkinClass}
          onInsertImageHtml={(imgHtml) =>
            richEditorRef.current?.insertImageHtml(imgHtml)
          }
          onInsertSceneBreak={() => richEditorRef.current?.insertSceneBreak()}
          onInsertLink={(url, label) =>
            richEditorRef.current?.insertLink(url, label)
          }
          onGenerateImageEmbed={onGenerateImageEmbed}
          onRunPluginAction={(pid, fn) =>
            onRunPluginAction?.(pid, fn, getActiveSelectedText() || undefined)
          }
          onLaunchPluginSession={onLaunchPluginSession}
          onTogglePinPlugin={onTogglePinPlugin}
          onOpenPluginsManager={onOpenPluginsManager}
        />
      )}

      {/* Inline Find & Replace Bar */}
      <FindReplaceBar
        open={findOpen}
        showReplace={showReplace}
        mode={activeMode}
        onClose={() => {
          setFindOpen(false);
          getActiveSearchTarget()?.focus();
        }}
        onToggleReplace={() => setShowReplace((prev) => !prev)}
        onQueryChange={handleFindQueryChange}
        onFindNext={handleFindNext}
        onFindPrev={handleFindPrev}
        onReplaceCurrent={handleReplaceCurrent}
        onReplaceAll={handleReplaceAll}
      />

      {/* Floating AO3 HTML, CSS & Plugin Diagnostics Popup */}
      <DiagnosticsBanner
        open={effectiveDiagExpanded}
        htmlIssues={diagnostics}
        cssIssues={cssDiagnostics}
        pluginDiagnostics={pluginDiagnostics}
        onClearPluginDiagnostics={onClearPluginDiagnostics}
        onClose={handleCloseDiagnostics}
        onJumpToLine={handleJumpToDiagnostic}
      />

      {/* Split Workspace: Mounted Editor Panes + Resizable AO3 Live Preview */}
      <div
        ref={splitContainerRef}
        className={`editor-split-container${
          isDraggingSplit ? " is-resizing" : ""
        }${showPreview ? " has-preview" : ""}`}
      >
        <div className="editor-panes-column" style={editorPaneStyle}>
          {showPreview && (
            <div className="editor-pane-subheader">
              <div className="editor-pane-subheader__label">
                <span className="material-symbols-rounded" aria-hidden="true">
                  edit
                </span>
                <span>{activeModeLabel}</span>
              </div>
              {activeMode !== "css" && (
                <span className="editor-pane-subheader__meta">
                  {syncEnabled
                    ? t("editor.pane.syncActive")
                    : t("editor.pane.syncPaused")}
                </span>
              )}
            </div>
          )}

          <div
            id="editor-panel-rich"
            role="tabpanel"
            aria-labelledby="editor-tab-rich"
            className={`editor-tab-panel${
              activeMode === "rich" ? " is-active" : " is-hidden"
            }`}
          >
            <RichTextEditor
              ref={richEditorRef}
              chapterId={chapterId}
              html={chapterHtml}
              proseFont={proseFont}
              proseFontSize={proseFontSize}
              active={activeMode === "rich"}
              pluginOverlays={pluginOverlays}
              onClearPluginOverlays={onClearPluginOverlays}
              onChange={onChapterHtmlChange}
              onCursorChange={onCursorChange}
              onSyncAnchor={handleEditorSyncAnchor}
              onEditorReady={setRichEditorInstance}
              onTransaction={() => setToolbarTick((n) => n + 1)}
              onContextMenu={handleOpenContextMenu("rich")}
            />
          </div>

          <div
            id="editor-panel-html"
            role="tabpanel"
            aria-labelledby="editor-tab-html"
            className={`editor-tab-panel${
              activeMode === "html" ? " is-active" : " is-hidden"
            }`}
          >
            <CodeEditorPane
              ref={htmlEditorRef}
              language="html"
              documentKey={chapterId}
              value={chapterHtml}
              diagnostics={htmlCodeDiagnostics}
              codeFont={codeFont}
              active={activeMode === "html"}
              ariaLabel={t("editor.code.htmlAriaLabel")}
              onChange={onChapterHtmlChange}
              onCursorChange={onCursorChange}
              onSyncAnchor={handleEditorSyncAnchor}
              onOpenFindReplace={(withReplace) => {
                setFindOpen(true);
                setShowReplace(withReplace);
              }}
              onContextMenu={handleOpenContextMenu("html")}
            />
          </div>

          <div
            id="editor-panel-css"
            role="tabpanel"
            aria-labelledby="editor-tab-css"
            className={`editor-tab-panel${
              activeMode === "css" ? " is-active" : " is-hidden"
            }`}
          >
            <CodeEditorPane
              ref={cssEditorRef}
              language="css"
              documentKey={`workskin:${chapterId.split(":")[0] || "project"}`}
              value={workSkinCss}
              diagnostics={cssCodeDiagnostics}
              codeFont={codeFont}
              active={activeMode === "css"}
              ariaLabel={t("editor.code.cssAriaLabel")}
              onChange={onWorkSkinCssChange}
              onCursorChange={onCursorChange}
              onOpenFindReplace={(withReplace) => {
                setFindOpen(true);
                setShowReplace(withReplace);
              }}
              onContextMenu={handleOpenContextMenu("css")}
            />
          </div>
        </div>

        {showPreview && (
          <>
            <div
              role="separator"
              tabIndex={0}
              aria-orientation="vertical"
              aria-label={t("editor.split.resizeAria")}
              aria-valuenow={splitPercent}
              aria-valuemin={30}
              aria-valuemax={75}
              className="editor-split-handle"
              onPointerDown={() => setIsDraggingSplit(true)}
              onKeyDown={(e) => {
                if (e.key === "ArrowLeft") {
                  e.preventDefault();
                  setSplitPercent((p) => Math.max(30, p - 3));
                } else if (e.key === "ArrowRight") {
                  e.preventDefault();
                  setSplitPercent((p) => Math.min(75, p + 3));
                }
              }}
            />

            <div ref={previewPaneRef} className="editor-preview-column">
              <Ao3LivePreview
                ref={previewHandleRef}
                chapterTitle={chapterTitle}
                chapterHtml={chapterHtml}
                workSkinCss={workSkinCss}
                initialPreviewTheme={
                  appTheme === "paper-light" ? "default" : "reversi"
                }
                syncAnchor={syncAnchor}
                syncEnabled={syncEnabled}
                onToggleSync={() => setSyncEnabled((prev) => !prev)}
                onPreviewScrollSync={handlePreviewScrollSync}
              />
            </div>
          </>
        )}
      </div>

      <ContextMenu
        open={ctxMenu.open}
        x={ctxMenu.x}
        y={ctxMenu.y}
        onClose={closeContextMenu}
        quickActions={quickFormatActions}
        items={contextMenuItems}
        ariaLabel={t("editor.ctx.ariaLabel")}
      />
    </div>
  );
}
