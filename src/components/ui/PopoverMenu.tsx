import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
  type RefObject,
} from "react";
import { createPortal } from "react-dom";
import { Icon } from "./Icon";

export type PopoverMenuItem =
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
    };

export interface PopoverMenuProps {
  open: boolean;
  onClose: () => void;
  items: PopoverMenuItem[];
  anchorRef?: RefObject<HTMLElement | null>;
  footer?: ReactNode;
  align?: "left" | "right";
  width?: number;
  portal?: boolean;
  ariaLabel?: string;
  className?: string;
}

export function PopoverMenu({
  open,
  onClose,
  items,
  anchorRef,
  footer,
  align = "left",
  width,
  portal = false,
  ariaLabel = "Menu",
  className = "",
}: PopoverMenuProps) {
  const menuRef = useRef<HTMLDivElement>(null);
  const [portalPos, setPortalPos] = useState<{ top: number; left: number } | null>(null);

  useLayoutEffect(() => {
    if (!open || !portal) {
      setPortalPos(null);
      return;
    }

    const updatePosition = () => {
      const anchorEl = anchorRef?.current;
      const menuEl = menuRef.current;
      if (!anchorEl || !menuEl) return;

      const anchorRect = anchorEl.getBoundingClientRect();
      const menuRect = menuEl.getBoundingClientRect();
      const menuWidth = width ?? (menuRect.width || 210);
      const menuHeight = menuRect.height || 180;
      const margin = 8;

      let top = anchorRect.bottom + 6;
      if (top + menuHeight > window.innerHeight - margin) {
        top = Math.max(margin, anchorRect.top - menuHeight - 6);
      }

      const rawLeft = align === "right" ? anchorRect.right - menuWidth : anchorRect.left;
      const left = Math.min(
        window.innerWidth - menuWidth - margin,
        Math.max(margin, rawLeft),
      );

      setPortalPos({ top, left });
    };

    updatePosition();
    window.addEventListener("resize", updatePosition);
    window.addEventListener("scroll", updatePosition, true);
    return () => {
      window.removeEventListener("resize", updatePosition);
      window.removeEventListener("scroll", updatePosition, true);
    };
  }, [open, portal, anchorRef, align, width, items.length]);

  useEffect(() => {
    if (!open) return;

    const focusFirstItem = () => {
      const enabled = menuRef.current?.querySelectorAll<HTMLButtonElement>(
        '[role="menuitem"]:not(:disabled)',
      );
      enabled?.[0]?.focus();
    };

    const frame = requestAnimationFrame(focusFirstItem);

    const handlePointerDown = (event: MouseEvent) => {
      const target = event.target as Node;
      if (menuRef.current?.contains(target)) return;
      if (anchorRef?.current?.contains(target)) return;
      onClose();
    };

    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        onClose();
        anchorRef?.current?.focus();
        return;
      }
      if (event.key === "Tab") {
        onClose();
        return;
      }

      const enabled = Array.from(
        menuRef.current?.querySelectorAll<HTMLButtonElement>('[role="menuitem"]:not(:disabled)') ?? [],
      );
      if (enabled.length === 0) return;

      const currentIndex = enabled.findIndex((el) => el === document.activeElement);
      if (event.key === "ArrowDown") {
        event.preventDefault();
        const next = currentIndex < 0 ? 0 : (currentIndex + 1) % enabled.length;
        enabled[next]?.focus();
      } else if (event.key === "ArrowUp") {
        event.preventDefault();
        const prev = currentIndex <= 0 ? enabled.length - 1 : currentIndex - 1;
        enabled[prev]?.focus();
      } else if (event.key === "Home") {
        event.preventDefault();
        enabled[0]?.focus();
      } else if (event.key === "End") {
        event.preventDefault();
        enabled[enabled.length - 1]?.focus();
      }
    };

    document.addEventListener("mousedown", handlePointerDown);
    document.addEventListener("keydown", handleKeyDown);
    return () => {
      cancelAnimationFrame(frame);
      document.removeEventListener("mousedown", handlePointerDown);
      document.removeEventListener("keydown", handleKeyDown);
    };
  }, [open, onClose, anchorRef]);

  if (!open) return null;

  const menuStyle: CSSProperties | undefined = portal
    ? {
        top: `${portalPos?.top ?? -9999}px`,
        left: `${portalPos?.left ?? -9999}px`,
        ...(width ? { width: `${width}px`, minWidth: `${width}px` } : {}),
      }
    : width
      ? { width: `${width}px` }
      : undefined;

  const menuNode = (
    <div
      ref={menuRef}
      role="menu"
      aria-label={ariaLabel}
      className={`popover-menu ${portal ? "popover-menu--portal" : `popover-menu--${align}`}${className ? ` ${className}` : ""}`}
      style={menuStyle}
    >
      <div className="popover-menu__list">
        {items.map((item, idx) => {
          if (item.type === "divider") {
            return <div key={item.id ?? `div-${idx}`} className="popover-menu__divider" role="separator" />;
          }

          return (
            <button
              key={item.id}
              type="button"
              role="menuitem"
              disabled={item.disabled}
              className={`popover-menu__item${item.danger ? " is-danger" : ""}${item.checked ? " is-checked" : ""}`}
              onClick={() => {
                if (item.disabled) return;
                item.onSelect();
                onClose();
              }}
            >
              <span className="popover-menu__item-left">
                {item.icon && <Icon name={item.icon} size={16} className="popover-menu__icon" />}
                <span className="popover-menu__label">{item.label}</span>
              </span>
              <span className="popover-menu__item-right">
                {item.shortcut && <kbd className="popover-menu__shortcut">{item.shortcut}</kbd>}
                {item.checked && <Icon name="check" size={15} className="popover-menu__check" />}
              </span>
            </button>
          );
        })}
      </div>
      {footer && <div className="popover-menu__footer">{footer}</div>}
    </div>
  );

  if (portal && typeof document !== "undefined") {
    return createPortal(menuNode, document.body);
  }
  return menuNode;
}
