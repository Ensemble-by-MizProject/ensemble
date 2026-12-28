import type { CSSProperties } from "react";

export interface IconProps {
  name: string;
  size?: number;
  filled?: boolean;
  ariaLabel?: string;
  className?: string;
}

export function Icon({ name, size = 18, filled = false, ariaLabel, className = "" }: IconProps) {
  const style: CSSProperties = {
    fontSize: `${size}px`,
    width: `${size}px`,
    height: `${size}px`,
    fontVariationSettings: `"FILL" ${filled ? 1 : 0}, "wght" 400, "GRAD" 0, "opsz" ${Math.max(20, Math.min(48, size))}`,
  };

  return (
    <span
      className={`material-symbols-rounded${filled ? " is-filled" : ""}${className ? ` ${className}` : ""}`}
      style={style}
      aria-hidden={ariaLabel ? undefined : true}
      aria-label={ariaLabel}
      role={ariaLabel ? "img" : undefined}
    >
      {name}
    </span>
  );
}
