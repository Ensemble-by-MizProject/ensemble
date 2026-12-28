import { useEffect, useRef, useState, type ReactNode } from "react";
import { Icon } from "./Icon";

export interface ContextualActionItem {
  id: string;
  label: string;
  icon?: string;
  shortcut?: string;
  danger?: boolean;
  disabled?: boolean;
  onSelect: () => void;
}

export interface ContextualPillPopoverProps {
  icon: string;
  label: string;
  statusTone?: "success" | "warning" | "danger" | "neutral";
  title: string;
  statusText: string;
  statusSubtext?: string;
  statusIcon?: string;
  actions: ContextualActionItem[];
  footer?: ReactNode;
  align?: "left" | "right";
  placement?: "bottom" | "top";
  compact?: boolean;
  ariaLabel?: string;
  className?: string;
}

export function ContextualPillPopover({
  icon,
  label,
  statusTone = "neutral",
  title,
  statusText,
  statusSubtext,
  statusIcon,
  actions,
  footer,
  align = "right",
  placement = "bottom",
  compact = false,
  ariaLabel,
  className = "",
}: ContextualPillPopoverProps) {
  const [open, setOpen] = useState(false);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const cardRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;

    const frame = requestAnimationFrame(() => {
      const firstAction = cardRef.current?.querySelector<HTMLButtonElement>(
        ".ctx-popover__action:not(:disabled)",
      );
      firstAction?.focus();
    });

    const handlePointerDown = (event: MouseEvent) => {
      const target = event.target as Node;
      if (cardRef.current?.contains(target)) return;
      if (triggerRef.current?.contains(target)) return;
      setOpen(false);
    };

    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        setOpen(false);
        triggerRef.current?.focus();
        return;
      }

      const buttons = Array.from(
        cardRef.current?.querySelectorAll<HTMLButtonElement>(".ctx-popover__action:not(:disabled)") ?? [],
      );
      if (buttons.length === 0) return;

      const idx = buttons.findIndex((btn) => btn === document.activeElement);
      if (event.key === "ArrowDown") {
        event.preventDefault();
        buttons[idx < 0 ? 0 : (idx + 1) % buttons.length]?.focus();
      } else if (event.key === "ArrowUp") {
        event.preventDefault();
        buttons[idx <= 0 ? buttons.length - 1 : idx - 1]?.focus();
      }
    };

    document.addEventListener("mousedown", handlePointerDown);
    document.addEventListener("keydown", handleKeyDown);
    return () => {
      cancelAnimationFrame(frame);
      document.removeEventListener("mousedown", handlePointerDown);
      document.removeEventListener("keydown", handleKeyDown);
    };
  }, [open]);

  return (
    <div className={`ctx-pill-wrap${className ? ` ${className}` : ""}`}>
      <button
        ref={triggerRef}
        type="button"
        className={`ctx-pill-trigger ctx-pill-trigger--${statusTone}${compact ? " is-compact" : ""}${open ? " is-open" : ""}`}
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-label={ariaLabel ?? `${label} details`}
        onClick={() => setOpen((prev) => !prev)}
      >
        <Icon name={icon} size={compact ? 14 : 15} className="ctx-pill-trigger__icon" />
        <span className="ctx-pill-trigger__label">{label}</span>
        <Icon name="keyboard_arrow_down" size={compact ? 14 : 15} className="ctx-pill-trigger__caret" />
      </button>

      {open && (
        <div
          ref={cardRef}
          role="dialog"
          aria-label={title}
          className={`ctx-popover ctx-popover--${align} ctx-popover--${placement}`}
        >
          <div className="ctx-popover__header">
            <span className="ctx-popover__title">{title}</span>
          </div>

          <div className={`ctx-popover__well ctx-popover__well--${statusTone}`}>
            <Icon
              name={statusIcon ?? icon}
              size={18}
              className={`ctx-popover__well-icon is-${statusTone}`}
            />
            <div className="ctx-popover__well-body">
              <div className="ctx-popover__well-text">{statusText}</div>
              {statusSubtext && <div className="ctx-popover__well-subtext">{statusSubtext}</div>}
            </div>
          </div>

          {actions.length > 0 && <div className="ctx-popover__divider" role="separator" />}

          {actions.length > 0 && (
            <div className="ctx-popover__actions">
              {actions.map((action) => (
                <button
                  key={action.id}
                  type="button"
                  disabled={action.disabled}
                  className={`ctx-popover__action${action.danger ? " is-danger" : ""}`}
                  onClick={() => {
                    if (action.disabled) return;
                    action.onSelect();
                    setOpen(false);
                  }}
                >
                  <span className="ctx-popover__action-left">
                    {action.icon && <Icon name={action.icon} size={16} />}
                    <span>{action.label}</span>
                  </span>
                  {action.shortcut && <kbd className="ctx-popover__shortcut">{action.shortcut}</kbd>}
                </button>
              ))}
            </div>
          )}

          {footer && <div className="ctx-popover__footer">{footer}</div>}
        </div>
      )}
    </div>
  );
}
