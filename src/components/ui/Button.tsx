import type { ButtonHTMLAttributes, ReactNode, Ref } from "react";
import { Icon } from "./Icon";

export type ButtonVariant = "primary" | "tonal" | "outlined" | "text" | "icon";
export type ButtonSize = "sm" | "md";

export interface ButtonProps extends Omit<ButtonHTMLAttributes<HTMLButtonElement>, "type"> {
  ref?: Ref<HTMLButtonElement>;
  variant?: ButtonVariant;
  size?: ButtonSize;
  type?: "button" | "submit" | "reset";
  icon?: string;
  iconPosition?: "left" | "right";
  iconFilled?: boolean;
  iconSize?: number;
  active?: boolean;
  fullWidth?: boolean;
  children?: ReactNode;
}

export function Button({
  ref,
  variant = "outlined",
  size = "md",
  type = "button",
  icon,
  iconPosition = "left",
  iconFilled = false,
  iconSize,
  active = false,
  fullWidth = false,
  disabled = false,
  className = "",
  children,
  ...rest
}: ButtonProps) {
  const resolvedIconSize = iconSize ?? (variant === "icon" ? 18 : size === "sm" ? 15 : 17);
  const classes = [
    "m3-btn",
    `m3-btn--${variant}`,
    `m3-btn--${size}`,
    active ? "is-active" : "",
    fullWidth ? "is-full-width" : "",
    className,
  ]
    .filter(Boolean)
    .join(" ");

  return (
    <button ref={ref} type={type} className={classes} disabled={disabled} {...rest}>
      {icon && iconPosition === "left" && <Icon name={icon} size={resolvedIconSize} filled={iconFilled} />}
      {children !== undefined && children !== null && <span className="m3-btn__label">{children}</span>}
      {icon && iconPosition === "right" && <Icon name={icon} size={resolvedIconSize} filled={iconFilled} />}
    </button>
  );
}
