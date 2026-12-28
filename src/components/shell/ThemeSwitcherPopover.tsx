import { useEffect, useRef, type RefObject } from "react";
import { useI18n, type TranslationKey } from "../../i18n";
import type { ThemePreference } from "../../types/ipc";
import { Icon } from "../ui/Icon";

export interface ThemeSwitcherPopoverProps {
  open: boolean;
  onClose: () => void;
  anchorRef: RefObject<HTMLElement | null>;
  activePreference: ThemePreference;
  onSelectPreference: (preference: ThemePreference) => void;
  materialYouAccentHex?: string;
}

interface ThemeOptionMeta {
  id: ThemePreference;
  labelKey: TranslationKey;
  hintKey: TranslationKey;
  swatchSurface: string;
  swatchAccent: string;
}

const THEME_OPTIONS: ThemeOptionMeta[] = [
  {
    id: "system",
    labelKey: "themeSwitcher.systemLabel",
    hintKey: "themeSwitcher.systemHint",
    swatchSurface: "#272325",
    swatchAccent: "#f07a7a",
  },
  {
    id: "paper-light",
    labelKey: "themeSwitcher.paperLightLabel",
    hintKey: "themeSwitcher.paperLightHint",
    swatchSurface: "#faf7f4",
    swatchAccent: "#990000",
  },
  {
    id: "reversi",
    labelKey: "themeSwitcher.reversiLabel",
    hintKey: "themeSwitcher.reversiHint",
    swatchSurface: "#141213",
    swatchAccent: "#990000",
  },
  {
    id: "darker",
    labelKey: "themeSwitcher.darkerLabel",
    hintKey: "themeSwitcher.darkerHint",
    swatchSurface: "#000000",
    swatchAccent: "#990000",
  },
  {
    id: "material-you",
    labelKey: "themeSwitcher.materialYouLabel",
    hintKey: "themeSwitcher.materialYouHint",
    swatchSurface: "#1e1b1c",
    swatchAccent: "#f07a7a",
  },
];

export function ThemeSwitcherPopover({
  open,
  onClose,
  anchorRef,
  activePreference,
  onSelectPreference,
  materialYouAccentHex,
}: ThemeSwitcherPopoverProps) {
  const { t } = useI18n();
  const popoverRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;

    const frame = requestAnimationFrame(() => {
      const checked = popoverRef.current?.querySelector<HTMLButtonElement>(
        '[role="radio"][aria-checked="true"]',
      );
      const first = popoverRef.current?.querySelector<HTMLButtonElement>('[role="radio"]');
      (checked ?? first)?.focus();
    });

    const handlePointerDown = (event: MouseEvent) => {
      const target = event.target as Node;
      if (popoverRef.current?.contains(target)) return;
      if (anchorRef.current?.contains(target)) return;
      onClose();
    };

    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        onClose();
        anchorRef.current?.focus();
        return;
      }

      if (event.key === "Tab") {
        onClose();
        return;
      }

      const radios = Array.from(
        popoverRef.current?.querySelectorAll<HTMLButtonElement>('[role="radio"]') ?? [],
      );
      if (radios.length === 0) return;

      const idx = radios.findIndex((el) => el === document.activeElement);
      if (event.key === "ArrowDown") {
        event.preventDefault();
        radios[idx < 0 ? 0 : (idx + 1) % radios.length]?.focus();
      } else if (event.key === "ArrowUp") {
        event.preventDefault();
        radios[idx <= 0 ? radios.length - 1 : idx - 1]?.focus();
      } else if (event.key === "Home") {
        event.preventDefault();
        radios[0]?.focus();
      } else if (event.key === "End") {
        event.preventDefault();
        radios[radios.length - 1]?.focus();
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

  return (
    <div
      ref={popoverRef}
      role="dialog"
      aria-label={t("themeSwitcher.dialogAria")}
      className="theme-switcher-popover"
    >
      <div className="theme-switcher-popover__header">{t("themeSwitcher.header")}</div>
      <div className="theme-switcher-popover__group" role="radiogroup" aria-label={t("themeSwitcher.groupAria")}>
        {THEME_OPTIONS.map((opt) => {
          const isSelected = opt.id === activePreference;
          const accentColor =
            opt.id === "material-you" && materialYouAccentHex
              ? materialYouAccentHex
              : opt.swatchAccent;

          return (
            <button
              key={opt.id}
              type="button"
              role="radio"
              aria-checked={isSelected}
              className={`theme-switcher-option${isSelected ? " is-selected" : ""}`}
              onClick={() => {
                onSelectPreference(opt.id);
                onClose();
                anchorRef.current?.focus();
              }}
            >
              <span
                className="theme-switcher-option__swatch"
                aria-hidden="true"
                style={{ backgroundColor: opt.swatchSurface }}
              >
                <span
                  className="theme-switcher-option__swatch-bar"
                  style={{ backgroundColor: accentColor }}
                />
              </span>
              <span className="theme-switcher-option__text">
                <span className="theme-switcher-option__label">{t(opt.labelKey)}</span>
                <span className="theme-switcher-option__hint">{t(opt.hintKey)}</span>
              </span>
              {isSelected && (
                <Icon
                  name="check_circle"
                  size={16}
                  filled
                  className="theme-switcher-option__check"
                />
              )}
            </button>
          );
        })}
      </div>
    </div>
  );
}
