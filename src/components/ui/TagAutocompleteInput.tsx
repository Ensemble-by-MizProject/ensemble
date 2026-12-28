import {
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent,
} from "react";
import { createPortal } from "react-dom";
import { useI18n } from "../../i18n";
import { api } from "../../lib/tauri";
import type { WranglingSuggestionDto, WranglingTagKind } from "../../types/ipc";
import { Icon } from "./Icon";

export interface TagAutocompleteInputProps {
  id?: string;
  label: string;
  kind: WranglingTagKind;
  values: string[];
  onChange: (next: string[]) => void;
  fandomContext?: string[];
  characterContext?: string[];
  autocompleteEnabled?: boolean;
  placeholder?: string;
  hint?: string;
  disabled?: boolean;
}

interface MenuCoords {
  left: number;
  width: number;
  top?: number;
  bottom?: number;
  maxHeight: number;
}

function renderHighlighted(text: string, query: string) {
  const q = query.trim();
  if (!q) return text;
  const idx = text.toLowerCase().indexOf(q.toLowerCase());
  if (idx === -1) return text;
  return (
    <>
      {text.slice(0, idx)}
      <strong className="tag-ac__match">{text.slice(idx, idx + q.length)}</strong>
      {text.slice(idx + q.length)}
    </>
  );
}

export function TagAutocompleteInput({
  id,
  label,
  kind,
  values,
  onChange,
  fandomContext = [],
  characterContext = [],
  autocompleteEnabled = true,
  placeholder,
  hint,
  disabled = false,
}: TagAutocompleteInputProps) {
  const { t } = useI18n();
  const resolvedPlaceholder = placeholder ?? t("ui.tagPlaceholder");
  const generatedId = useId();
  const inputId = id ?? `${generatedId}-input`;
  const listboxId = `${inputId}-listbox`;
  const hintId = hint ? `${inputId}-hint` : undefined;

  const containerRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const selectingPrefixRef = useRef(false);

  const [query, setQuery] = useState("");
  const [open, setOpen] = useState(false);
  const [suggestions, setSuggestions] = useState<WranglingSuggestionDto[]>([]);
  const [loading, setLoading] = useState(false);
  const [activeIndex, setActiveIndex] = useState(0);
  const [coords, setCoords] = useState<MenuCoords | null>(null);

  const fandomKey = fandomContext.join("\u001f");
  const characterKey = characterContext.join("\u001f");

  const updateCoords = useCallback(() => {
    const el = containerRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const spaceBelow = window.innerHeight - rect.bottom - 12;
    const spaceAbove = rect.top - 12;
    const preferUp = spaceBelow < 180 && spaceAbove > spaceBelow;
    const maxHeight = Math.max(120, Math.min(260, preferUp ? spaceAbove : spaceBelow));
    if (preferUp) {
      setCoords({
        left: Math.max(8, rect.left),
        width: Math.min(rect.width, window.innerWidth - 16),
        bottom: window.innerHeight - rect.top + 6,
        maxHeight,
      });
    } else {
      setCoords({
        left: Math.max(8, rect.left),
        width: Math.min(rect.width, window.innerWidth - 16),
        top: rect.bottom + 6,
        maxHeight,
      });
    }
  }, []);

  useLayoutEffect(() => {
    if (!open) return;
    updateCoords();
    const onResizeOrScroll = () => updateCoords();
    window.addEventListener("resize", onResizeOrScroll);
    window.addEventListener("scroll", onResizeOrScroll, true);
    return () => {
      window.removeEventListener("resize", onResizeOrScroll);
      window.removeEventListener("scroll", onResizeOrScroll, true);
    };
  }, [open, updateCoords, values.length, suggestions.length]);

  useEffect(() => {
    if (!open || !autocompleteEnabled) return;
    let cancelled = false;
    const timer = window.setTimeout(() => {
      setLoading(true);
      void api
        .searchWranglingTags(kind, query, fandomContext, 12, characterContext)
        .then((items) => {
          if (cancelled) return;
          const lowerSelected = new Set(values.map((v) => v.trim().toLowerCase()));
          setSuggestions(
            items.filter(
              (item) => item.completionPrefix || !lowerSelected.has(item.name.toLowerCase()),
            ),
          );
          setActiveIndex(0);
        })
        .catch(() => {
          if (!cancelled) setSuggestions([]);
        })
        .finally(() => {
          if (!cancelled) setLoading(false);
        });
    }, 80);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, autocompleteEnabled, kind, query, fandomKey, characterKey, values]);

  useEffect(() => {
    if (!open) return;
    const onMouseDown = (event: MouseEvent) => {
      const target = event.target as Node;
      if (containerRef.current?.contains(target)) return;
      if (menuRef.current?.contains(target)) return;
      setOpen(false);
    };
    document.addEventListener("mousedown", onMouseDown);
    return () => document.removeEventListener("mousedown", onMouseDown);
  }, [open]);

  const addTag = (raw: string, refocus = true) => {
    const clean = raw.trim();
    if (!clean) return;
    if (!values.some((v) => v.trim().toLowerCase() === clean.toLowerCase())) {
      onChange([...values, clean]);
    }
    setQuery("");
    setActiveIndex(0);
    if (refocus) {
      inputRef.current?.focus();
    }
  };

  const selectSuggestion = (item: WranglingSuggestionDto) => {
    if (item.completionPrefix) {
      selectingPrefixRef.current = true;
      setQuery(item.completionPrefix);
      setOpen(true);
      setActiveIndex(0);
      window.requestAnimationFrame(() => {
        const input = inputRef.current;
        if (input) {
          input.focus();
          const len = item.completionPrefix?.length ?? input.value.length;
          input.setSelectionRange(len, len);
        }
        selectingPrefixRef.current = false;
      });
      return;
    }
    addTag(item.name);
  };

  const removeTag = (target: string) => {
    onChange(values.filter((v) => v !== target));
    inputRef.current?.focus();
  };

  const trimmedQuery = query.trim();
  const alreadySelected =
    trimmedQuery.length > 0 &&
    values.some((v) => v.trim().toLowerCase() === trimmedQuery.toLowerCase());
  const exactSuggestionMatch =
    trimmedQuery.length > 0 &&
    suggestions.some(
      (s) => !s.completionPrefix && s.name.toLowerCase() === trimmedQuery.toLowerCase(),
    );
  const showAddCustomOption =
    trimmedQuery.length > 0 && !alreadySelected && !exactSuggestionMatch;
  const totalOptions = suggestions.length + (showAddCustomOption ? 1 : 0);

  const handleKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    const isPlainComma =
      (event.key === "," || event.code === "Comma") &&
      !event.shiftKey &&
      !event.ctrlKey &&
      !event.altKey &&
      !event.metaKey;

    if (event.key === "ArrowDown") {
      if (!open && autocompleteEnabled) {
        setOpen(true);
        return;
      }
      if (totalOptions > 0) {
        event.preventDefault();
        setActiveIndex((prev) => (prev + 1) % totalOptions);
      }
    } else if (event.key === "ArrowUp") {
      if (open && totalOptions > 0) {
        event.preventDefault();
        setActiveIndex((prev) => (prev - 1 + totalOptions) % totalOptions);
      }
    } else if (isPlainComma) {
      event.preventDefault();
      if (!trimmedQuery) return;
      if (alreadySelected) {
        setQuery("");
        setActiveIndex(0);
      } else {
        addTag(trimmedQuery);
      }
    } else if (event.key === "Enter") {
      if (trimmedQuery) {
        event.preventDefault();
        if (open && suggestions.length > 0 && activeIndex < suggestions.length) {
          selectSuggestion(suggestions[activeIndex]);
        } else if (alreadySelected) {
          setQuery("");
          setActiveIndex(0);
        } else {
          addTag(trimmedQuery);
        }
      } else if (open && suggestions.length > 0 && activeIndex < suggestions.length) {
        event.preventDefault();
        selectSuggestion(suggestions[activeIndex]);
      }
    } else if (event.key === "Backspace" && !query && values.length > 0) {
      onChange(values.slice(0, -1));
    } else if (event.key === "Escape" && open) {
      event.preventDefault();
      event.stopPropagation();
      setOpen(false);
    }
  };

  const handleInputChange = (nextVal: string) => {
    if (nextVal.includes(",")) {
      const parts = nextVal.split(",");
      const trailing = parts.pop() ?? "";
      const additions: string[] = [];
      const seen = new Set(values.map((v) => v.toLowerCase()));
      for (const part of parts) {
        const clean = part.trim();
        if (clean && !seen.has(clean.toLowerCase())) {
          seen.add(clean.toLowerCase());
          additions.push(clean);
        }
      }
      if (additions.length > 0) {
        onChange([...values, ...additions]);
      }
      setQuery(trailing);
    } else {
      setQuery(nextVal);
    }
    if (autocompleteEnabled && !open) {
      setOpen(true);
    }
  };

  const portalMenu =
    open && autocompleteEnabled && coords && (totalOptions > 0 || loading || alreadySelected)
      ? createPortal(
          <div
            ref={menuRef}
            id={listboxId}
            role="listbox"
            aria-label={t("ui.suggestionsAria", { label })}
            className="tag-ac__menu"
            style={{
              left: coords.left,
              width: coords.width,
              top: coords.top,
              bottom: coords.bottom,
              maxHeight: coords.maxHeight,
            }}
          >
            {loading && suggestions.length === 0 && !alreadySelected ? (
              <div className="tag-ac__empty">{t("ui.searchingWrangling")}</div>
            ) : (
              <>
                {suggestions.map((item, idx) => {
                  const isActive = idx === activeIndex;
                  const isExact =
                    trimmedQuery.length > 0 &&
                    item.name.toLowerCase() === trimmedQuery.toLowerCase();
                  return (
                    <button
                      key={`${item.kind}-${item.name}`}
                      type="button"
                      role="option"
                      aria-selected={isActive}
                      className={`tag-ac__option${isActive ? " is-active" : ""}`}
                      onMouseEnter={() => setActiveIndex(idx)}
                      onMouseDown={(e) => {
                        e.preventDefault();
                        if (item.completionPrefix) {
                          selectingPrefixRef.current = true;
                        }
                        selectSuggestion(item);
                      }}
                    >
                      <span className="tag-ac__option-main">
                        <span className="tag-ac__option-name">
                          {renderHighlighted(item.name, query)}
                        </span>
                        {item.matchedAlias && (
                          <span className="tag-ac__option-alias">
                            {t("ui.tagAlias", { alias: item.matchedAlias })}
                          </span>
                        )}
                      </span>
                      <span className="tag-ac__option-badges">
                        {item.synthesized && (
                          <span
                            className={`tag-ac__synth-badge${item.completionPrefix ? " is-prefix" : ""}`}
                          >
                            {item.completionPrefix ? t("ui.pickSecondChar") : t("ui.fromCharacters")}
                          </span>
                        )}
                        {item.fandoms.length > 0 && (
                          <span
                            className={`tag-ac__fandom-pill${item.fandomMatched ? " is-matched" : ""}`}
                          >
                            {item.fandoms[0]}
                          </span>
                        )}
                        {isExact && !item.completionPrefix && (
                          <span className="tag-ac__add-badge">{t("ui.addPlus")}</span>
                        )}
                      </span>
                    </button>
                  );
                })}
                {alreadySelected && (
                  <div className="tag-ac__already-added" role="status">
                    <Icon name="check_circle" size={16} />
                    <span>{t("ui.alreadyAdded", { tag: trimmedQuery })}</span>
                  </div>
                )}
                {showAddCustomOption && (
                  <button
                    type="button"
                    role="option"
                    aria-selected={activeIndex === suggestions.length}
                    className={`tag-ac__option is-custom${activeIndex === suggestions.length ? " is-active" : ""}`}
                    onMouseEnter={() => setActiveIndex(suggestions.length)}
                    onMouseDown={(e) => {
                      e.preventDefault();
                      addTag(trimmedQuery);
                    }}
                  >
                    <Icon name="add" size={16} />
                    <span>{t("ui.addQuoted", { tag: trimmedQuery })}</span>
                  </button>
                )}
              </>
            )}
          </div>,
          document.body,
        )
      : null;

  return (
    <div className="form-field tag-ac-field">
      <label htmlFor={inputId} className="form-field__label">
        {label}
      </label>
      <div
        ref={containerRef}
        className={`tag-ac__control${open ? " is-open" : ""}${disabled ? " is-disabled" : ""}`}
        onClick={() => inputRef.current?.focus()}
      >
        {values.map((tag) => (
          <span key={tag} className="tag-ac__chip">
            <span className="tag-ac__chip-text">{tag}</span>
            <button
              type="button"
              className="tag-ac__chip-remove"
              aria-label={t("ui.removeItem", { tag })}
              disabled={disabled}
              onClick={(e) => {
                e.stopPropagation();
                removeTag(tag);
              }}
            >
              <Icon name="close" size={13} />
            </button>
          </span>
        ))}
        <input
          ref={inputRef}
          id={inputId}
          type="text"
          role="combobox"
          aria-autocomplete="list"
          aria-expanded={open && autocompleteEnabled}
          aria-controls={open && autocompleteEnabled ? listboxId : undefined}
          aria-describedby={hintId}
          className="tag-ac__input"
          value={query}
          placeholder={values.length === 0 ? resolvedPlaceholder : t("ui.tagAddAnother")}
          disabled={disabled}
          onFocus={() => {
            if (autocompleteEnabled) setOpen(true);
          }}
          onBlur={(e) => {
            if (selectingPrefixRef.current) {
              return;
            }
            const next = e.relatedTarget as Node | null;
            if (next && (menuRef.current?.contains(next) || containerRef.current?.contains(next))) {
              return;
            }
            if (trimmedQuery && !alreadySelected) {
              addTag(trimmedQuery, false);
            }
            setOpen(false);
          }}
          onChange={(e) => handleInputChange(e.target.value)}
          onKeyDown={handleKeyDown}
        />
        {trimmedQuery.length > 0 && !alreadySelected && !disabled && (
          <button
            type="button"
            className="tag-ac__inline-add"
            aria-label={t("ui.addItem", { tag: trimmedQuery })}
            onMouseDown={(e) => {
              e.preventDefault();
              addTag(trimmedQuery);
            }}
          >
            <Icon name="add" size={14} />
            <span>{t("ui.add")}</span>
          </button>
        )}
      </div>
      {hint && (
        <span id={hintId} className="form-field__hint">
          {hint}
        </span>
      )}
      {portalMenu}
    </div>
  );
}
