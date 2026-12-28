import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
} from "react";
import { createPortal } from "react-dom";
import { useI18n } from "../../i18n";
import { Icon } from "./Icon";

export interface ContextMenuFormatAction {
  id: string;
  label: string;
  icon: string;
  active?: boolean;
  onSelect: () => void;
}

export interface ContextMenuSubmenuItem {
  id: string;
  label: string;
  submeta?: string;
  icon?: string;
  checked?: boolean;
  disabled?: boolean;
  onSelect: () => void;
}

export type ContextMenuItem =
  | {
      type: "divider";
      id?: string;
    }
  | {
      type?: "item";
      id: string;
      label: string;
      icon?: string;
      shortcut?: string;
      danger?: boolean;
      disabled?: boolean;
      checked?: boolean;
      onSelect: () => void;
    }
  | {
      type: "submenu";
      id: string;
      label: string;
      icon?: string;
      children: ContextMenuSubmenuItem[];
    };

export interface ContextMenuProps {
  open: boolean;
  x: number;
  y: number;
  onClose: () => void;
  quickActions?: ContextMenuFormatAction[];
  items: ContextMenuItem[];
  ariaLabel?: string;
  restoreFocusTo?: HTMLElement | null;
}

export function ContextMenu({
  open,
  x,
  y,
  onClose,
  quickActions,
  items,
  ariaLabel,
  restoreFocusTo,
}: ContextMenuProps) {
  const { t } = useI18n();
  const menuRef = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState<{ left: number; top: number }>({ left: x, top: y });
  const [expandedSubmenu, setExpandedSubmenu] = useState<string | null>(null);

  useEffect(() => {
    if (!open) {
      setExpandedSubmenu(null);
    }
  }, [open]);

  useLayoutEffect(() => {
    if (!open) return;
    const menuEl = menuRef.current;
    if (!menuEl) return;

    const rect = menuEl.getBoundingClientRect();
    const margin = 8;
    const width = rect.width || 244;
    const height = rect.height || 260;

    let nextLeft = x;
    if (nextLeft + width > window.innerWidth - margin) {
      nextLeft = Math.max(margin, window.innerWidth - width - margin);
    }
    nextLeft = Math.max(margin, nextLeft);

    let nextTop = y;
    if (nextTop + height > window.innerHeight - margin) {
      nextTop = Math.max(margin, y - height);
      if (nextTop + height > window.innerHeight - margin) {
        nextTop = Math.max(margin, window.innerHeight - height - margin);
      }
    }

    setPos({ left: nextLeft, top: nextTop });
  }, [open, x, y, items.length, expandedSubmenu, quickActions?.length]);

  useEffect(() => {
    if (!open) return;

    const frame = requestAnimationFrame(() => {
      const first = menuRef.current?.querySelector<HTMLButtonElement>(
        '[role="menuitem"]:not(:disabled), [role="menuitemcheckbox"]:not(:disabled)',
      );
      first?.focus();
    });

    const handlePointerDown = (event: MouseEvent) => {
      if (menuRef.current?.contains(event.target as Node)) return;
      onClose();
    };

    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        onClose();
        restoreFocusTo?.focus();
        return;
      }
      if (event.key === "Tab") {
        onClose();
        return;
      }

      const focusables = Array.from(
        menuRef.current?.querySelectorAll<HTMLButtonElement>(
          '[role="menuitem"]:not(:disabled), [role="menuitemcheckbox"]:not(:disabled)',
        ) ?? [],
      );
      if (focusables.length === 0) return;

      const currentIdx = focusables.findIndex((el) => el === document.activeElement);
      if (event.key === "ArrowDown") {
        event.preventDefault();
        const next = currentIdx < 0 ? 0 : (currentIdx + 1) % focusables.length;
        focusables[next]?.focus();
      } else if (event.key === "ArrowUp") {
        event.preventDefault();
        const prev = currentIdx <= 0 ? focusables.length - 1 : currentIdx - 1;
        focusables[prev]?.focus();
      } else if (event.key === "Home") {
        event.preventDefault();
        focusables[0]?.focus();
      } else if (event.key === "End") {
        event.preventDefault();
        focusables[focusables.length - 1]?.focus();
      }
    };

    const handleScrollOrResize = () => onClose();

    document.addEventListener("mousedown", handlePointerDown);
    document.addEventListener("keydown", handleKeyDown);
    window.addEventListener("blur", handleScrollOrResize);
    window.addEventListener("resize", handleScrollOrResize);
    return () => {
      cancelAnimationFrame(frame);
      document.removeEventListener("mousedown", handlePointerDown);
      document.removeEventListener("keydown", handleKeyDown);
      window.removeEventListener("blur", handleScrollOrResize);
      window.removeEventListener("resize", handleScrollOrResize);
    };
  }, [open, onClose, restoreFocusTo]);

  if (!open || typeof document === "undefined") return null;

  const menuStyle: CSSProperties = {
    left: `${pos.left}px`,
    top: `${pos.top}px`,
  };

  return createPortal(
    <div
      ref={menuRef}
      role="menu"
      aria-label={ariaLabel ?? t("ui.contextMenuAria")}
      className="m3-context-menu"
      style={menuStyle}
      onContextMenu={(e) => e.preventDefault()}
    >
      {quickActions && quickActions.length > 0 && (
        <div className="m3-context-menu__strip" role="group" aria-label={t("ui.quickFormattingAria")}>
          {quickActions.map((act) => (
            <button
              key={act.id}
              type="button"
              role="menuitemcheckbox"
              aria-checked={Boolean(act.active)}
              aria-label={act.label}
              title={act.label}
              className={`m3-context-menu__strip-btn${act.active ? " is-active" : ""}`}
              onClick={() => {
                act.onSelect();
                onClose();
              }}
            >
              <Icon name={act.icon} size={17} />
            </button>
          ))}
        </div>
      )}

      <div className="m3-context-menu__list">
        {items.map((item, idx) => {
          if (item.type === "divider") {
            return (
              <div
                key={item.id ?? `ctx-div-${idx}`}
                className="m3-context-menu__divider"
                role="separator"
              />
            );
          }

          if (item.type === "submenu") {
            const isOpen = expandedSubmenu === item.id;
            return (
              <div key={item.id} className="m3-context-menu__submenu-group">
                <button
                  type="button"
                  role="menuitem"
                  aria-expanded={isOpen}
                  className={`m3-context-menu__item${isOpen ? " is-expanded" : ""}`}
                  onClick={() => setExpandedSubmenu((prev) => (prev === item.id ? null : item.id))}
                >
                  <span className="m3-context-menu__item-left">
                    {item.icon && <Icon name={item.icon} size={17} className="m3-context-menu__icon" />}
                    <span className="m3-context-menu__label">{item.label}</span>
                  </span>
                  <span className="m3-context-menu__item-right">
                    <Icon
                      name={isOpen ? "keyboard_arrow_down" : "chevron_right"}
                      size={16}
                      className="m3-context-menu__chevron"
                    />
                  </span>
                </button>

                {isOpen && (
                  <div className="m3-context-menu__submenu-panel" role="group" aria-label={item.label}>
                    {item.children.map((sub) => (
                      <button
                        key={sub.id}
                        type="button"
                        role="menuitem"
                        disabled={sub.disabled}
                        className={`m3-context-menu__subitem${sub.checked ? " is-checked" : ""}`}
                        onClick={() => {
                          if (sub.disabled) return;
                          sub.onSelect();
                          onClose();
                        }}
                      >
                        <span className="m3-context-menu__item-left">
                          {sub.icon && <Icon name={sub.icon} size={15} className="m3-context-menu__icon" />}
                          <span className="m3-context-menu__label-stack">
                            <span className="m3-context-menu__label">{sub.label}</span>
                            {sub.submeta && (
                              <span className="m3-context-menu__submeta">{sub.submeta}</span>
                            )}
                          </span>
                        </span>
                        {sub.checked && (
                          <Icon name="check" size={15} className="m3-context-menu__check" />
                        )}
                      </button>
                    ))}
                  </div>
                )}
              </div>
            );
          }

          return (
            <button
              key={item.id}
              type="button"
              role="menuitem"
              disabled={item.disabled}
              className={`m3-context-menu__item${item.danger ? " is-danger" : ""}${item.checked ? " is-checked" : ""}`}
              onClick={() => {
                if (item.disabled) return;
                item.onSelect();
                onClose();
              }}
            >
              <span className="m3-context-menu__item-left">
                {item.icon && <Icon name={item.icon} size={17} className="m3-context-menu__icon" />}
                <span className="m3-context-menu__label">{item.label}</span>
              </span>
              <span className="m3-context-menu__item-right">
                {item.shortcut && <kbd className="m3-context-menu__shortcut">{item.shortcut}</kbd>}
                {item.checked && <Icon name="check" size={15} className="m3-context-menu__check" />}
              </span>
            </button>
          );
        })}
      </div>
    </div>,
    document.body,
  );
}
