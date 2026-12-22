import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import { Icon } from "./Icon";

export interface SelectOption {
  value: string;
  label: string;
  description?: string;
  disabled?: boolean;
}

export interface SelectFieldProps {
  id?: string;
  label: string;
  value: string;
  options: SelectOption[];
  onChange: (value: string) => void;
  placeholder?: string;
  helperText?: string;
  error?: string;
  disabled?: boolean;
  hideLabel?: boolean;
  className?: string;
}

export function SelectField({
  id,
  label,
  value,
  options,
  onChange,
  placeholder = "Select an option",
  helperText,
  error,
  disabled = false,
  hideLabel = false,
  className = "",
}: SelectFieldProps) {
  const autoId = useId();
  const fieldId = id ?? `select-${autoId}`;
  const labelId = `${fieldId}-label`;
  const listboxId = `${fieldId}-listbox`;
  const messageId = `${fieldId}-message`;

  const [open, setOpen] = useState(false);
  const [activeIndex, setActiveIndex] = useState<number>(() =>
    Math.max(
      0,
      options.findIndex((o) => o.value === value && !o.disabled),
    ),
  );

  const triggerRef = useRef<HTMLButtonElement>(null);
  const listRef = useRef<HTMLDivElement>(null);

  const selectedOption = options.find((o) => o.value === value);

  useEffect(() => {
    if (!open) return;

    const selectedIdx = options.findIndex((o) => o.value === value && !o.disabled);
    const firstEnabled = options.findIndex((o) => !o.disabled);
    setActiveIndex(selectedIdx >= 0 ? selectedIdx : Math.max(0, firstEnabled));

    const handlePointerDown = (event: MouseEvent) => {
      const target = event.target as Node;
      if (listRef.current?.contains(target) || triggerRef.current?.contains(target)) return;
      setOpen(false);
    };

    document.addEventListener("mousedown", handlePointerDown);
    return () => document.removeEventListener("mousedown", handlePointerDown);
  }, [open, options, value]);

  const moveFocus = (delta: number) => {
    if (options.length === 0) return;
    let next = activeIndex;
    for (let step = 0; step < options.length; step++) {
      next = (next + delta + options.length) % options.length;
      if (!options[next].disabled) {
        setActiveIndex(next);
        break;
      }
    }
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLButtonElement>) => {
    if (disabled) return;

    if (!open) {
      if (event.key === "ArrowDown" || event.key === "ArrowUp" || event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        setOpen(true);
      }
      return;
    }

    if (event.key === "Escape") {
      event.preventDefault();
      setOpen(false);
      triggerRef.current?.focus();
    } else if (event.key === "ArrowDown") {
      event.preventDefault();
      moveFocus(1);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      moveFocus(-1);
    } else if (event.key === "Home") {
      event.preventDefault();
      const first = options.findIndex((o) => !o.disabled);
      if (first >= 0) setActiveIndex(first);
    } else if (event.key === "End") {
      event.preventDefault();
      for (let i = options.length - 1; i >= 0; i--) {
        if (!options[i].disabled) {
          setActiveIndex(i);
          break;
        }
      }
    } else if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      const chosen = options[activeIndex];
      if (chosen && !chosen.disabled) {
        onChange(chosen.value);
        setOpen(false);
        triggerRef.current?.focus();
      }
    } else if (event.key === "Tab") {
      setOpen(false);
    }
  };

  const hasError = Boolean(error);

  return (
    <div className={`select-field${hasError ? " has-error" : ""}${disabled ? " is-disabled" : ""}${className ? ` ${className}` : ""}`}>
      <label
        id={labelId}
        htmlFor={fieldId}
        className={hideLabel ? "select-field__label sr-only" : "select-field__label"}
      >
        {label}
      </label>

      <div className="select-field__control">
        <button
          ref={triggerRef}
          id={fieldId}
          type="button"
          className={`select-field__trigger${open ? " is-open" : ""}`}
          disabled={disabled}
          aria-haspopup="listbox"
          aria-expanded={open}
          aria-labelledby={`${labelId} ${fieldId}`}
          aria-controls={open ? listboxId : undefined}
          aria-invalid={hasError || undefined}
          aria-describedby={hasError || helperText ? messageId : undefined}
          onClick={() => !disabled && setOpen((prev) => !prev)}
          onKeyDown={handleKeyDown}
        >
          <span className={`select-field__value${!selectedOption ? " is-placeholder" : ""}`}>
            {selectedOption ? selectedOption.label : placeholder}
          </span>
          <Icon
            name={open ? "keyboard_arrow_up" : "keyboard_arrow_down"}
            size={18}
            className="select-field__chevron"
          />
        </button>

        {open && (
          <div
            ref={listRef}
            id={listboxId}
            role="listbox"
            aria-labelledby={labelId}
            className="select-field__listbox"
          >
            {options.map((opt, idx) => {
              const isSelected = opt.value === value;
              const isActive = idx === activeIndex;
              return (
                <button
                  key={opt.value}
                  type="button"
                  role="option"
                  aria-selected={isSelected}
                  disabled={opt.disabled}
                  className={`select-field__option${isSelected ? " is-selected" : ""}${isActive ? " is-focused" : ""}`}
                  onMouseEnter={() => !opt.disabled && setActiveIndex(idx)}
                  onClick={() => {
                    if (opt.disabled) return;
                    onChange(opt.value);
                    setOpen(false);
                    triggerRef.current?.focus();
                  }}
                >
                  <span className="select-field__option-text">
                    <span className="select-field__option-label">{opt.label}</span>
                    {opt.description && (
                      <span className="select-field__option-desc">{opt.description}</span>
                    )}
                  </span>
                  {isSelected && <Icon name="check" size={16} className="select-field__option-check" />}
                </button>
              );
            })}
          </div>
        )}
      </div>

      {hasError ? (
        <div id={messageId} className="select-field__error" role="alert">
          <Icon name="error" size={15} className="select-field__error-icon" />
          <span>{error}</span>
        </div>
      ) : (
        helperText && (
          <div id={messageId} className="select-field__helper">
            {helperText}
          </div>
        )
      )}
    </div>
  );
}
