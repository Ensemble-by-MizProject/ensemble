import { useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { Icon } from "./Icon";
import { PopoverMenu, type PopoverMenuItem } from "./PopoverMenu";

export interface SplitPillButtonProps {
  label: string;
  icon?: string;
  variant?: "primary" | "tonal" | "outlined";
  size?: "sm" | "md";
  onPrimaryClick: () => void;
  items: PopoverMenuItem[];
  footer?: ReactNode;
  menuAriaLabel?: string;
  chevronAriaLabel?: string;
  disabled?: boolean;
  align?: "left" | "right";
  className?: string;
}

export function SplitPillButton({
  label,
  icon,
  variant = "tonal",
  size = "md",
  onPrimaryClick,
  items,
  footer,
  menuAriaLabel,
  chevronAriaLabel,
  disabled = false,
  align = "right",
  className = "",
}: SplitPillButtonProps) {
  const [open, setOpen] = useState(false);
  const chevronRef = useRef<HTMLButtonElement>(null);

  const handleChevronKeyDown = (event: KeyboardEvent<HTMLButtonElement>) => {
    if (disabled) return;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      setOpen(true);
    }
  };

  return (
    <div
      className={`split-pill split-pill--${variant} split-pill--${size}${disabled ? " is-disabled" : ""}${className ? ` ${className}` : ""}`}
    >
      <button
        type="button"
        className="split-pill__primary"
        onClick={onPrimaryClick}
        disabled={disabled}
      >
        {icon && <Icon name={icon} size={size === "sm" ? 14 : 16} />}
        <span>{label}</span>
      </button>
      <span className="split-pill__divider" aria-hidden="true" />
      <button
        ref={chevronRef}
        type="button"
        className="split-pill__chevron"
        aria-haspopup="menu"
        aria-expanded={open}
        aria-label={chevronAriaLabel ?? `${label} options`}
        disabled={disabled}
        onClick={() => setOpen((prev) => !prev)}
        onKeyDown={handleChevronKeyDown}
      >
        <Icon name="keyboard_arrow_down" size={size === "sm" ? 15 : 16} />
      </button>
      <PopoverMenu
        open={open}
        onClose={() => setOpen(false)}
        items={items}
        anchorRef={chevronRef}
        footer={footer}
        align={align}
        ariaLabel={menuAriaLabel ?? `${label} actions`}
      />
    </div>
  );
}
