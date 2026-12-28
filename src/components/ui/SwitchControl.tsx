import { useId } from "react";
import { Icon } from "./Icon";

export interface SwitchControlProps {
  id?: string;
  label: string;
  description?: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
  disabled?: boolean;
  className?: string;
}

export function SwitchControl({
  id,
  label,
  description,
  checked,
  onChange,
  disabled = false,
  className = "",
}: SwitchControlProps) {
  const autoId = useId();
  const switchId = id ?? `switch-${autoId}`;
  const labelId = `${switchId}-label`;
  const descId = `${switchId}-desc`;

  return (
    <div className={`switch-control${disabled ? " is-disabled" : ""}${className ? ` ${className}` : ""}`}>
      <div className="switch-control__text">
        <label id={labelId} htmlFor={switchId} className="switch-control__label">
          {label}
        </label>
        {description && (
          <p id={descId} className="switch-control__desc">
            {description}
          </p>
        )}
      </div>

      <button
        id={switchId}
        type="button"
        role="switch"
        aria-checked={checked}
        aria-labelledby={labelId}
        aria-describedby={description ? descId : undefined}
        disabled={disabled}
        className={`m3-switch${checked ? " is-checked" : ""}`}
        onClick={() => !disabled && onChange(!checked)}
      >
        <span className="m3-switch__track" aria-hidden="true">
          <span className="m3-switch__thumb">
            {checked && <Icon name="check" size={12} className="m3-switch__icon" />}
          </span>
        </span>
      </button>
    </div>
  );
}
