import { useEffect, useRef, useState } from "react";
import type { Editor } from "@tiptap/react";
import { useI18n } from "../../i18n";
import type { PluginInfoDto } from "../../types/ipc";
import { PopoverMenu, type PopoverMenuItem } from "../ui/PopoverMenu";
import { WorkSkinClassPicker } from "./WorkSkinClassPicker";

export interface FormattingToolbarProps {
  editor: Editor | null;
  disabled?: boolean;
  workSkinCss: string;
  plugins?: PluginInfoDto[];
  pinnedPluginIds?: string[];
  onApplyWorkSkinClass: (className: string, mode: "span" | "div") => void;
  onAddCustomWorkSkinClass?: (className: string, mode: "span" | "div") => void;
  onInsertImageHtml: (html: string) => void;
  onInsertSceneBreak: () => void;
  onInsertLink: (url: string, label?: string) => void;
  onGenerateImageEmbed?: (
    url: string,
    alt: string,
    width?: number,
    height?: number,
  ) => Promise<string>;
  onRunPluginAction?: (pluginId: string, funcName: string) => void;
  onLaunchPluginSession?: (plugin: PluginInfoDto) => void;
  onTogglePinPlugin?: (pluginId: string) => void;
  onOpenPluginsManager?: () => void;
}

export function FormattingToolbar({
  editor,
  disabled = false,
  workSkinCss,
  plugins = [],
  pinnedPluginIds = [],
  onApplyWorkSkinClass,
  onAddCustomWorkSkinClass,
  onInsertImageHtml,
  onInsertSceneBreak,
  onInsertLink,
  onGenerateImageEmbed,
  onRunPluginAction,
  onLaunchPluginSession,
  onTogglePinPlugin,
  onOpenPluginsManager,
}: FormattingToolbarProps) {
  const { t } = useI18n();
  const toolbarRef = useRef<HTMLDivElement | null>(null);
  const workSkinTriggerRef = useRef<HTMLButtonElement | null>(null);
  const overflowTriggerRef = useRef<HTMLButtonElement | null>(null);
  const overflowMenuRef = useRef<HTMLDivElement | null>(null);
  const linkPopoverRef = useRef<HTMLDivElement | null>(null);
  const imagePopoverRef = useRef<HTMLDivElement | null>(null);
  const pluginPinBtnRef = useRef<HTMLButtonElement | null>(null);
  const pluginBtnRefs = useRef<Record<string, HTMLButtonElement | null>>({});

  const [toolbarWidth, setToolbarWidth] = useState(960);
  const [workSkinOpen, setWorkSkinOpen] = useState(false);
  const [overflowOpen, setOverflowOpen] = useState(false);
  const [linkPopoverOpen, setLinkPopoverOpen] = useState(false);
  const [imagePopoverOpen, setImagePopoverOpen] = useState(false);
  const [pluginPinsOpen, setPluginPinsOpen] = useState(false);
  const [openPluginMenuId, setOpenPluginMenuId] = useState<string | null>(null);

  const [linkUrl, setLinkUrl] = useState("");
  const [linkLabel, setLinkLabel] = useState("");
  const [linkError, setLinkError] = useState("");

  const [imageUrl, setImageUrl] = useState("");
  const [imageAlt, setImageAlt] = useState("");
  const [imageWidth, setImageWidth] = useState("");
  const [imageHeight, setImageHeight] = useState("");
  const [imageError, setImageError] = useState("");
  const [imageSubmitting, setImageSubmitting] = useState(false);

  useEffect(() => {
    const el = toolbarRef.current;
    if (!el) return;

    const updateWidth = () => {
      setToolbarWidth(el.clientWidth || 960);
    };
    updateWidth();

    if (typeof ResizeObserver !== "undefined") {
      const observer = new ResizeObserver(updateWidth);
      observer.observe(el);
      return () => observer.disconnect();
    }

    window.addEventListener("resize", updateWidth);
    return () => window.removeEventListener("resize", updateWidth);
  }, []);

  useEffect(() => {
    if (!overflowOpen) return;

    const handleDown = (e: MouseEvent) => {
      if (
        overflowMenuRef.current &&
        !overflowMenuRef.current.contains(e.target as globalThis.Node) &&
        !overflowTriggerRef.current?.contains(e.target as globalThis.Node)
      ) {
        setOverflowOpen(false);
      }
    };
    const handleKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setOverflowOpen(false);
        overflowTriggerRef.current?.focus();
      }
    };
    document.addEventListener("mousedown", handleDown);
    document.addEventListener("keydown", handleKey);
    return () => {
      document.removeEventListener("mousedown", handleDown);
      document.removeEventListener("keydown", handleKey);
    };
  }, [overflowOpen]);

  useEffect(() => {
    if (!linkPopoverOpen) return;
    const handleDown = (e: MouseEvent) => {
      if (
        linkPopoverRef.current &&
        !linkPopoverRef.current.contains(e.target as globalThis.Node)
      ) {
        setLinkPopoverOpen(false);
      }
    };
    const handleKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setLinkPopoverOpen(false);
    };
    document.addEventListener("mousedown", handleDown);
    document.addEventListener("keydown", handleKey);
    return () => {
      document.removeEventListener("mousedown", handleDown);
      document.removeEventListener("keydown", handleKey);
    };
  }, [linkPopoverOpen]);

  useEffect(() => {
    if (!imagePopoverOpen) return;
    const handleDown = (e: MouseEvent) => {
      if (
        imagePopoverRef.current &&
        !imagePopoverRef.current.contains(e.target as globalThis.Node)
      ) {
        setImagePopoverOpen(false);
      }
    };
    const handleKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setImagePopoverOpen(false);
    };
    document.addEventListener("mousedown", handleDown);
    document.addEventListener("keydown", handleKey);
    return () => {
      document.removeEventListener("mousedown", handleDown);
      document.removeEventListener("keydown", handleKey);
    };
  }, [imagePopoverOpen]);

  const canAct = Boolean(editor) && !disabled;

  const openLinkEditor = () => {
    if (!editor || disabled) return;
    const existingHref = editor.getAttributes("link").href as string | undefined;
    setLinkUrl(existingHref ?? "https://");
    setLinkLabel("");
    setLinkError("");
    setImagePopoverOpen(false);
    setWorkSkinOpen(false);
    setOverflowOpen(false);
    setLinkPopoverOpen(true);
  };

  const openImageEditor = () => {
    if (!editor || disabled) return;
    setImageUrl("https://");
    setImageAlt("");
    setImageWidth("");
    setImageHeight("");
    setImageError("");
    setLinkPopoverOpen(false);
    setWorkSkinOpen(false);
    setOverflowOpen(false);
    setImagePopoverOpen(true);
  };

  const submitLink = () => {
    const trimmed = linkUrl.trim();
    if (trimmed && !/^https?:\/\//i.test(trimmed) && !trimmed.startsWith("#")) {
      setLinkError(t("editor.toolbar.linkInvalidUrl"));
      return;
    }
    setLinkError("");
    onInsertLink(trimmed, linkLabel);
    setLinkPopoverOpen(false);
  };

  const submitImage = async () => {
    const trimmed = imageUrl.trim();
    if (!/^https?:\/\//i.test(trimmed)) {
      setImageError(t("editor.toolbar.imageInvalidUrl"));
      return;
    }
    const w = imageWidth.trim() ? Number.parseInt(imageWidth, 10) : undefined;
    const h = imageHeight.trim() ? Number.parseInt(imageHeight, 10) : undefined;
    setImageSubmitting(true);
    setImageError("");
    try {
      if (onGenerateImageEmbed) {
        const html = await onGenerateImageEmbed(trimmed, imageAlt.trim(), w, h);
        onInsertImageHtml(html);
      } else {
        const attrs = [
          `src="${trimmed.replace(/"/g, "&quot;")}"`,
          `alt="${imageAlt.trim().replace(/"/g, "&quot;")}"`,
        ];
        if (w && w > 0) attrs.push(`width="${w}"`);
        if (h && h > 0) attrs.push(`height="${h}"`);
        onInsertImageHtml(`<img ${attrs.join(" ")} />`);
      }
      setImagePopoverOpen(false);
    } catch (err) {
      setImageError(
        err instanceof Error
          ? err.message
          : t("editor.toolbar.imageInsertError"),
      );
    } finally {
      setImageSubmitting(false);
    }
  };

  const isBold = editor?.isActive("bold") ?? false;
  const isItalic = editor?.isActive("italic") ?? false;
  const isUnderline = editor?.isActive("underline") ?? false;
  const isStrike = editor?.isActive("strike") ?? false;
  const isH1 = editor?.isActive("heading", { level: 1 }) ?? false;
  const isH2 = editor?.isActive("heading", { level: 2 }) ?? false;
  const isBlockquote = editor?.isActive("blockquote") ?? false;
  const isBulletList = editor?.isActive("bulletList") ?? false;
  const isOrderedList = editor?.isActive("orderedList") ?? false;
  const isLink = editor?.isActive("link") ?? false;

  const secondaryItems = (
    <>
      <div className="toolbar-cluster">
        <button
          type="button"
          className={`toolbar-icon-btn${isH1 ? " is-active" : ""}`}
          disabled={!canAct}
          aria-pressed={isH1}
          aria-label={t("editor.toolbar.heading1")}
          title={t("editor.toolbar.heading1")}
          onClick={() =>
            editor?.chain().focus().toggleHeading({ level: 1 }).run()
          }
        >
          <span className="material-symbols-rounded" aria-hidden="true">
            format_h1
          </span>
        </button>
        <button
          type="button"
          className={`toolbar-icon-btn${isH2 ? " is-active" : ""}`}
          disabled={!canAct}
          aria-pressed={isH2}
          aria-label={t("editor.toolbar.heading2")}
          title={t("editor.toolbar.heading2")}
          onClick={() =>
            editor?.chain().focus().toggleHeading({ level: 2 }).run()
          }
        >
          <span className="material-symbols-rounded" aria-hidden="true">
            format_h2
          </span>
        </button>
        <button
          type="button"
          className={`toolbar-icon-btn${isBlockquote ? " is-active" : ""}`}
          disabled={!canAct}
          aria-pressed={isBlockquote}
          aria-label={t("editor.toolbar.blockquote")}
          title={t("editor.toolbar.blockquote")}
          onClick={() => editor?.chain().focus().toggleBlockquote().run()}
        >
          <span className="material-symbols-rounded" aria-hidden="true">
            format_quote
          </span>
        </button>
      </div>

      <span className="toolbar-divider" aria-hidden="true" />

      <div className="toolbar-cluster">
        <button
          type="button"
          className={`toolbar-icon-btn${isBulletList ? " is-active" : ""}`}
          disabled={!canAct}
          aria-pressed={isBulletList}
          aria-label={t("editor.toolbar.bulletList")}
          title={t("editor.toolbar.bulletList")}
          onClick={() => editor?.chain().focus().toggleBulletList().run()}
        >
          <span className="material-symbols-rounded" aria-hidden="true">
            format_list_bulleted
          </span>
        </button>
        <button
          type="button"
          className={`toolbar-icon-btn${isOrderedList ? " is-active" : ""}`}
          disabled={!canAct}
          aria-pressed={isOrderedList}
          aria-label={t("editor.toolbar.numberedList")}
          title={t("editor.toolbar.numberedList")}
          onClick={() => editor?.chain().focus().toggleOrderedList().run()}
        >
          <span className="material-symbols-rounded" aria-hidden="true">
            format_list_numbered
          </span>
        </button>
      </div>

      <span className="toolbar-divider" aria-hidden="true" />

      <div className="toolbar-cluster">
        <button
          type="button"
          className={`toolbar-icon-btn${isLink ? " is-active" : ""}`}
          disabled={!canAct}
          aria-pressed={isLink}
          aria-label={t("editor.toolbar.insertOrEditLink")}
          title={t("editor.toolbar.insertLink")}
          onClick={openLinkEditor}
        >
          <span className="material-symbols-rounded" aria-hidden="true">
            link
          </span>
        </button>
        <button
          type="button"
          className="toolbar-icon-btn"
          disabled={!canAct}
          aria-label={t("editor.toolbar.insertImage")}
          title={t("editor.toolbar.insertImage")}
          onClick={openImageEditor}
        >
          <span className="material-symbols-rounded" aria-hidden="true">
            image
          </span>
        </button>
        <button
          type="button"
          className="toolbar-icon-btn"
          disabled={!canAct}
          aria-label={t("editor.toolbar.insertSceneBreak")}
          title={t("editor.toolbar.sceneBreakTitle")}
          onClick={onInsertSceneBreak}
        >
          <span className="material-symbols-rounded" aria-hidden="true">
            horizontal_rule
          </span>
        </button>
      </div>
    </>
  );

  const enabledPlugins = plugins.filter((p) => p.enabled && !p.quarantined);
  const pinnedSet = new Set(pinnedPluginIds);
  const pinnedPlugins = enabledPlugins.filter((p) => pinnedSet.has(p.id));
  const isNarrow = toolbarWidth < 700;
  const hidePluginsInBar =
    enabledPlugins.length > 0 && toolbarWidth < 700 + pinnedPlugins.length * 155;
  const showOverflow = isNarrow || hidePluginsInBar;

  return (
    <div
      ref={toolbarRef}
      className="formatting-toolbar"
      role="toolbar"
      aria-label={t("editor.toolbar.ariaLabel")}
    >
      {/* Primary formatting cluster: B I U S */}
      <div className="toolbar-cluster">
        <button
          type="button"
          className={`toolbar-icon-btn${isBold ? " is-active" : ""}`}
          disabled={!canAct}
          aria-pressed={isBold}
          aria-label={t("editor.toolbar.bold")}
          title={t("editor.toolbar.bold")}
          onClick={() => editor?.chain().focus().toggleBold().run()}
        >
          <span className="material-symbols-rounded" aria-hidden="true">
            format_bold
          </span>
        </button>
        <button
          type="button"
          className={`toolbar-icon-btn${isItalic ? " is-active" : ""}`}
          disabled={!canAct}
          aria-pressed={isItalic}
          aria-label={t("editor.toolbar.italic")}
          title={t("editor.toolbar.italic")}
          onClick={() => editor?.chain().focus().toggleItalic().run()}
        >
          <span className="material-symbols-rounded" aria-hidden="true">
            format_italic
          </span>
        </button>
        <button
          type="button"
          className={`toolbar-icon-btn${isUnderline ? " is-active" : ""}`}
          disabled={!canAct}
          aria-pressed={isUnderline}
          aria-label={t("editor.toolbar.underline")}
          title={t("editor.toolbar.underline")}
          onClick={() => editor?.chain().focus().toggleUnderline().run()}
        >
          <span className="material-symbols-rounded" aria-hidden="true">
            format_underlined
          </span>
        </button>
        <button
          type="button"
          className={`toolbar-icon-btn${isStrike ? " is-active" : ""}`}
          disabled={!canAct}
          aria-pressed={isStrike}
          aria-label={t("editor.toolbar.strikethrough")}
          title={t("editor.toolbar.strikethrough")}
          onClick={() => editor?.chain().focus().toggleStrike().run()}
        >
          <span className="material-symbols-rounded" aria-hidden="true">
            strikethrough_s
          </span>
        </button>
      </div>

      <span className="toolbar-divider" aria-hidden="true" />

      {!isNarrow && (
        <>
          {secondaryItems}
          <span className="toolbar-divider" aria-hidden="true" />
        </>
      )}

      {/* Work Skin Picker */}
      <div className="toolbar-popover-anchor">
        <button
          ref={workSkinTriggerRef}
          type="button"
          className={`toolbar-pill-btn${workSkinOpen ? " is-active" : ""}`}
          disabled={!canAct}
          aria-haspopup="dialog"
          aria-expanded={workSkinOpen}
          onClick={() => {
            setLinkPopoverOpen(false);
            setImagePopoverOpen(false);
            setOverflowOpen(false);
            setWorkSkinOpen((prev) => !prev);
          }}
        >
          <span className="material-symbols-rounded" aria-hidden="true">
            palette
          </span>
          <span>{t("editor.toolbar.workSkin")}</span>
          <span className="material-symbols-rounded" aria-hidden="true">
            keyboard_arrow_down
          </span>
        </button>

        <WorkSkinClassPicker
          open={workSkinOpen}
          workSkinCss={workSkinCss}
          onSelectClass={(className, mode) => {
            onApplyWorkSkinClass(className, mode);
          }}
          onAddCustomClass={onAddCustomWorkSkinClass}
          onClose={(reason) => {
            setWorkSkinOpen(false);
            if (reason === "escape") {
              workSkinTriggerRef.current?.focus();
            }
          }}
        />
      </div>

      {!isNarrow && (
        <>
          <span className="toolbar-divider" aria-hidden="true" />
          <button
            type="button"
            className="toolbar-icon-btn"
            disabled={!canAct}
            aria-label={t("editor.toolbar.clearFormatting")}
            title={t("editor.toolbar.clearFormatting")}
            onClick={() =>
              editor?.chain().focus().unsetAllMarks().clearNodes().run()
            }
          >
            <span className="material-symbols-rounded" aria-hidden="true">
              format_clear
            </span>
          </button>
        </>
      )}

      {/* Pinned Plugin Tools + Overflow */}
      <div className="toolbar-cluster toolbar-cluster-end">
        {!isNarrow &&
          !hidePluginsInBar &&
          enabledPlugins.length > 0 &&
          (() => {
            const pinMenuItems: PopoverMenuItem[] = enabledPlugins.map((plugin) => ({
              id: `pin-plugin-${plugin.id}`,
              label: plugin.name,
              icon: pinnedSet.has(plugin.id) ? "keep" : "keep_off",
              checked: pinnedSet.has(plugin.id),
              onSelect: () => {
                onTogglePinPlugin?.(plugin.id);
                setPluginPinsOpen(false);
              },
            }));
            if (onOpenPluginsManager) {
              pinMenuItems.push(
                { type: "divider", id: "pin-plugin-div" },
                {
                  id: "pin-open-manager",
                  label: t("editor.ctx.managePlugins"),
                  icon: "extension",
                  onSelect: () => {
                    setPluginPinsOpen(false);
                    onOpenPluginsManager();
                  },
                },
              );
            }

            return (
              <div
                className="toolbar-plugin-strip"
                role="group"
                aria-label={t("editor.toolbar.pinnedPluginsAria")}
              >
                {pinnedPlugins.map((plugin) => {
                  const actions =
                    plugin.toolbarActions.length > 0
                      ? plugin.toolbarActions
                      : plugin.contextMenuActions;
                  const multiActions = actions.length > 1;
                  const buttonLabel =
                    actions.length === 1 ? actions[0].label : plugin.name;
                  const isMenuOpen = openPluginMenuId === plugin.id;

                  return (
                    <div key={plugin.id} className="toolbar-popover-anchor">
                      <button
                        ref={(el) => {
                          pluginBtnRefs.current[plugin.id] = el;
                        }}
                        type="button"
                        className={`toolbar-plugin-btn${isMenuOpen ? " is-active" : ""}`}
                        disabled={disabled}
                        aria-haspopup={multiActions ? "menu" : undefined}
                        aria-expanded={multiActions ? isMenuOpen : undefined}
                        title={`${plugin.name}${actions.length === 1 ? `: ${actions[0].label}` : ""}`}
                        onClick={() => {
                          setWorkSkinOpen(false);
                          setOverflowOpen(false);
                          setLinkPopoverOpen(false);
                          setImagePopoverOpen(false);
                          setPluginPinsOpen(false);
                          if (multiActions) {
                            setOpenPluginMenuId((prev) =>
                              prev === plugin.id ? null : plugin.id,
                            );
                          } else if (actions.length === 1) {
                            onRunPluginAction?.(plugin.id, actions[0].funcName);
                          } else {
                            onLaunchPluginSession?.(plugin);
                          }
                        }}
                      >
                        <span className="material-symbols-rounded" aria-hidden="true">
                          extension
                        </span>
                        <span className="toolbar-plugin-btn__label">{buttonLabel}</span>
                        {multiActions && (
                          <span className="material-symbols-rounded" aria-hidden="true">
                            expand_more
                          </span>
                        )}
                      </button>

                      {multiActions && (
                        <PopoverMenu
                          open={isMenuOpen}
                          onClose={() => setOpenPluginMenuId(null)}
                          anchorRef={{ current: pluginBtnRefs.current[plugin.id] ?? null }}
                          portal
                          width={228}
                          ariaLabel={t("editor.toolbar.pluginActionsAria", {
                            name: plugin.name,
                          })}
                          items={[
                            ...actions.map((act) => ({
                              id: `toolbar-act-${plugin.id}-${act.funcName}`,
                              label: act.label,
                              icon: "play_arrow",
                              onSelect: () => {
                                setOpenPluginMenuId(null);
                                onRunPluginAction?.(plugin.id, act.funcName);
                              },
                            })),
                            ...(onTogglePinPlugin
                              ? [
                                  { type: "divider" as const, id: `unpin-div-${plugin.id}` },
                                  {
                                    id: `unpin-${plugin.id}`,
                                    label: t("editor.toolbar.unpinPlugin"),
                                    icon: "keep_off",
                                    onSelect: () => {
                                      setOpenPluginMenuId(null);
                                      onTogglePinPlugin(plugin.id);
                                    },
                                  },
                                ]
                              : []),
                          ]}
                        />
                      )}
                    </div>
                  );
                })}

                <div className="toolbar-popover-anchor">
                  <button
                    ref={pluginPinBtnRef}
                    type="button"
                    className={`toolbar-icon-btn${pluginPinsOpen ? " is-active" : ""}`}
                    disabled={disabled}
                    aria-haspopup="menu"
                    aria-expanded={pluginPinsOpen}
                    aria-label={t("editor.toolbar.pinPluginsAria")}
                    title={t("editor.toolbar.pinPluginsAria")}
                    onClick={() => {
                      setWorkSkinOpen(false);
                      setOverflowOpen(false);
                      setLinkPopoverOpen(false);
                      setImagePopoverOpen(false);
                      setOpenPluginMenuId(null);
                      setPluginPinsOpen((prev) => !prev);
                    }}
                  >
                    <span className="material-symbols-rounded" aria-hidden="true">
                      keep
                    </span>
                  </button>
                  <PopoverMenu
                    open={pluginPinsOpen}
                    onClose={() => setPluginPinsOpen(false)}
                    anchorRef={pluginPinBtnRef}
                    portal
                    align="right"
                    width={256}
                    ariaLabel={t("editor.toolbar.pinPluginsAria")}
                    items={pinMenuItems}
                  />
                </div>
              </div>
            );
          })()}

        {showOverflow && (
          <div className="toolbar-popover-anchor">
            <button
              ref={overflowTriggerRef}
              type="button"
              className={`toolbar-icon-btn${overflowOpen ? " is-active" : ""}`}
              disabled={!canAct}
              aria-haspopup="menu"
              aria-expanded={overflowOpen}
              aria-label={t("editor.toolbar.moreOptions")}
              title={t("editor.toolbar.moreOptions")}
              onClick={() => {
                setWorkSkinOpen(false);
                setLinkPopoverOpen(false);
                setImagePopoverOpen(false);
                setPluginPinsOpen(false);
                setOverflowOpen((prev) => !prev);
              }}
            >
              <span className="material-symbols-rounded" aria-hidden="true">
                more_horiz
              </span>
            </button>

            {overflowOpen && (
              <div
                ref={overflowMenuRef}
                className="toolbar-overflow-popover"
                role="menu"
                aria-label={t("editor.toolbar.secondaryToolsAria")}
              >
                {isNarrow && (
                  <div className="toolbar-overflow-grid">
                    <button
                      type="button"
                      role="menuitem"
                      className={`toolbar-overflow-item${isH1 ? " is-active" : ""}`}
                      onClick={() => {
                        editor?.chain().focus().toggleHeading({ level: 1 }).run();
                        setOverflowOpen(false);
                      }}
                    >
                      <span className="material-symbols-rounded" aria-hidden="true">
                        format_h1
                      </span>
                      <span>{t("editor.toolbar.heading1")}</span>
                    </button>
                    <button
                      type="button"
                      role="menuitem"
                      className={`toolbar-overflow-item${isH2 ? " is-active" : ""}`}
                      onClick={() => {
                        editor?.chain().focus().toggleHeading({ level: 2 }).run();
                        setOverflowOpen(false);
                      }}
                    >
                      <span className="material-symbols-rounded" aria-hidden="true">
                        format_h2
                      </span>
                      <span>{t("editor.toolbar.heading2")}</span>
                    </button>
                    <button
                      type="button"
                      role="menuitem"
                      className={`toolbar-overflow-item${isBlockquote ? " is-active" : ""}`}
                      onClick={() => {
                        editor?.chain().focus().toggleBlockquote().run();
                        setOverflowOpen(false);
                      }}
                    >
                      <span className="material-symbols-rounded" aria-hidden="true">
                        format_quote
                      </span>
                      <span>{t("editor.toolbar.blockquote")}</span>
                    </button>
                    <button
                      type="button"
                      role="menuitem"
                      className={`toolbar-overflow-item${isBulletList ? " is-active" : ""}`}
                      onClick={() => {
                        editor?.chain().focus().toggleBulletList().run();
                        setOverflowOpen(false);
                      }}
                    >
                      <span className="material-symbols-rounded" aria-hidden="true">
                        format_list_bulleted
                      </span>
                      <span>{t("editor.toolbar.bulletList")}</span>
                    </button>
                    <button
                      type="button"
                      role="menuitem"
                      className={`toolbar-overflow-item${isOrderedList ? " is-active" : ""}`}
                      onClick={() => {
                        editor?.chain().focus().toggleOrderedList().run();
                        setOverflowOpen(false);
                      }}
                    >
                      <span className="material-symbols-rounded" aria-hidden="true">
                        format_list_numbered
                      </span>
                      <span>{t("editor.toolbar.numberedList")}</span>
                    </button>
                    <button
                      type="button"
                      role="menuitem"
                      className={`toolbar-overflow-item${isLink ? " is-active" : ""}`}
                      onClick={openLinkEditor}
                    >
                      <span className="material-symbols-rounded" aria-hidden="true">
                        link
                      </span>
                      <span>{t("editor.toolbar.insertLink")}</span>
                    </button>
                    <button
                      type="button"
                      role="menuitem"
                      className="toolbar-overflow-item"
                      onClick={openImageEditor}
                    >
                      <span className="material-symbols-rounded" aria-hidden="true">
                        image
                      </span>
                      <span>{t("editor.toolbar.insertImage")}</span>
                    </button>
                    <button
                      type="button"
                      role="menuitem"
                      className="toolbar-overflow-item"
                      onClick={() => {
                        onInsertSceneBreak();
                        setOverflowOpen(false);
                      }}
                    >
                      <span className="material-symbols-rounded" aria-hidden="true">
                        horizontal_rule
                      </span>
                      <span>{t("editor.toolbar.sceneBreak")}</span>
                    </button>
                    <button
                      type="button"
                      role="menuitem"
                      className="toolbar-overflow-item"
                      onClick={() => {
                        editor?.chain().focus().unsetAllMarks().clearNodes().run();
                        setOverflowOpen(false);
                      }}
                    >
                      <span className="material-symbols-rounded" aria-hidden="true">
                        format_clear
                      </span>
                      <span>{t("editor.toolbar.clearFormatShort")}</span>
                    </button>
                  </div>
                )}
                {(hidePluginsInBar || isNarrow) &&
                  (enabledPlugins.length > 0 || onOpenPluginsManager) && (
                    <>
                      {isNarrow && <div className="toolbar-overflow-divider" />}
                      <div className="toolbar-overflow-section-label">
                        {t("editor.ctx.pluginsCount", {
                          count: enabledPlugins.length,
                        })}
                      </div>
                      <div className="toolbar-overflow-grid">
                        {pinnedPlugins.map((plugin) => {
                          const act =
                            plugin.toolbarActions[0] ?? plugin.contextMenuActions[0];
                          return (
                            <button
                              key={plugin.id}
                              type="button"
                              role="menuitem"
                              className="toolbar-overflow-item"
                              onClick={() => {
                                setOverflowOpen(false);
                                if (act) {
                                  onRunPluginAction?.(plugin.id, act.funcName);
                                } else {
                                  onLaunchPluginSession?.(plugin);
                                }
                              }}
                            >
                              <span className="material-symbols-rounded" aria-hidden="true">
                                extension
                              </span>
                              <span>{act ? act.label : plugin.name}</span>
                            </button>
                          );
                        })}
                        {onOpenPluginsManager && (
                          <button
                            type="button"
                            role="menuitem"
                            className="toolbar-overflow-item"
                            onClick={() => {
                              setOverflowOpen(false);
                              onOpenPluginsManager();
                            }}
                          >
                            <span className="material-symbols-rounded" aria-hidden="true">
                              keep
                            </span>
                            <span>{t("editor.toolbar.managePins")}</span>
                          </button>
                        )}
                      </div>
                    </>
                  )}
              </div>
            )}
          </div>
        )}
      </div>

      {/* Inline Link Popover */}
      {linkPopoverOpen && (
        <div
          ref={linkPopoverRef}
          className="toolbar-inline-dialog"
          role="dialog"
          aria-label={t("editor.toolbar.linkDialogAria")}
        >
          <div className="toolbar-dialog-field">
            <label htmlFor="toolbar-link-url">
              {t("editor.toolbar.linkUrlLabel")}
            </label>
            <input
              id="toolbar-link-url"
              type="url"
              value={linkUrl}
              onChange={(e) => setLinkUrl(e.target.value)}
              placeholder="https://archiveofourown.org/..."
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  submitLink();
                }
              }}
            />
          </div>
          {editor?.state.selection.empty && (
            <div className="toolbar-dialog-field">
              <label htmlFor="toolbar-link-label">
                {t("editor.toolbar.linkTextLabel")}
              </label>
              <input
                id="toolbar-link-label"
                type="text"
                value={linkLabel}
                onChange={(e) => setLinkLabel(e.target.value)}
                placeholder={t("editor.toolbar.linkTextPlaceholder")}
              />
            </div>
          )}
          {linkError && (
            <p className="toolbar-dialog-error" role="alert">
              <span className="material-symbols-rounded" aria-hidden="true">
                error
              </span>
              <span>{linkError}</span>
            </p>
          )}
          <div className="toolbar-dialog-actions">
            {isLink && (
              <button
                type="button"
                className="editor-btn-text"
                onClick={() => {
                  onInsertLink("");
                  setLinkPopoverOpen(false);
                }}
              >
                {t("editor.toolbar.removeLink")}
              </button>
            )}
            <button
              type="button"
              className="editor-btn-text"
              onClick={() => setLinkPopoverOpen(false)}
            >
              {t("editor.toolbar.cancel")}
            </button>
            <button
              type="button"
              className="editor-btn-primary"
              onClick={submitLink}
            >
              {t("editor.toolbar.applyLink")}
            </button>
          </div>
        </div>
      )}

      {/* Inline Image Popover */}
      {imagePopoverOpen && (
        <div
          ref={imagePopoverRef}
          className="toolbar-inline-dialog"
          role="dialog"
          aria-label={t("editor.toolbar.imageDialogAria")}
        >
          <div className="toolbar-dialog-field">
            <label htmlFor="toolbar-image-url">
              {t("editor.toolbar.imageUrlLabel")}
            </label>
            <input
              id="toolbar-image-url"
              type="url"
              value={imageUrl}
              onChange={(e) => setImageUrl(e.target.value)}
              placeholder="https://example.com/illustration.png"
            />
          </div>
          <div className="toolbar-dialog-field">
            <label htmlFor="toolbar-image-alt">
              {t("editor.toolbar.imageAltLabel")}
            </label>
            <input
              id="toolbar-image-alt"
              type="text"
              value={imageAlt}
              onChange={(e) => setImageAlt(e.target.value)}
              placeholder={t("editor.toolbar.imageAltPlaceholder")}
            />
          </div>
          <div className="toolbar-dialog-row">
            <div className="toolbar-dialog-field">
              <label htmlFor="toolbar-image-width">
                {t("editor.toolbar.imageWidthLabel")}
              </label>
              <input
                id="toolbar-image-width"
                type="number"
                min={1}
                value={imageWidth}
                onChange={(e) => setImageWidth(e.target.value)}
                placeholder={t("editor.toolbar.imageAutoPlaceholder")}
              />
            </div>
            <div className="toolbar-dialog-field">
              <label htmlFor="toolbar-image-height">
                {t("editor.toolbar.imageHeightLabel")}
              </label>
              <input
                id="toolbar-image-height"
                type="number"
                min={1}
                value={imageHeight}
                onChange={(e) => setImageHeight(e.target.value)}
                placeholder={t("editor.toolbar.imageAutoPlaceholder")}
              />
            </div>
          </div>
          {imageError && (
            <p className="toolbar-dialog-error" role="alert">
              <span className="material-symbols-rounded" aria-hidden="true">
                error
              </span>
              <span>{imageError}</span>
            </p>
          )}
          <div className="toolbar-dialog-actions">
            <button
              type="button"
              className="editor-btn-text"
              onClick={() => setImagePopoverOpen(false)}
            >
              {t("editor.toolbar.cancel")}
            </button>
            <button
              type="button"
              className="editor-btn-primary"
              disabled={imageSubmitting}
              onClick={() => {
                void submitImage();
              }}
            >
              {imageSubmitting
                ? t("editor.toolbar.insertingImage")
                : t("editor.toolbar.insertImage")}
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
