import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { useI18n } from "../../i18n";
import type { AgentModelInfoDto } from "../../types/ipc";
import { Icon } from "../ui/Icon";

export interface AgentModelPickerProps {
  label?: string;
  value: string;
  models: AgentModelInfoDto[];
  onChange: (modelId: string, providerId?: string) => void;
  onRefresh?: () => void;
  onViewUsage?: () => void;
  align?: "left" | "right";
  placement?: "down" | "up";
  compact?: boolean;
  borderless?: boolean;
  hintCheap?: boolean;
  ariaLabel?: string;
}

interface ModelTier {
  id: string;
  label: string;
  rawDisplay: string;
}

interface ModelFamily {
  key: string;
  providerId: string;
  name: string;
  group: string;
  icon: string;
  isOrchestrator: boolean;
  isLowCost: boolean;
  tiers: ModelTier[];
}

function parseFamilyAndTier(m: AgentModelInfoDto): {
  familyName: string;
  tierLabel: string;
  isLowCost: boolean;
} {
  const disp = m.displayName.trim();
  const parenMatch = /^(.*?)\s*\(([^)]+)\)\s*$/.exec(disp);
  const rawFamily = parenMatch ? parenMatch[1].trim() : disp;
  const rawTier = parenMatch ? parenMatch[2].trim() : "";
  const lowerId = m.id.toLowerCase();

  let tierLabel = rawTier;
  if (rawTier.toLowerCase() === "xhigh") tierLabel = "Extra High";
  else if (!tierLabel) {
    if (lowerId.endsWith("-xhigh")) tierLabel = "Extra High";
    else if (lowerId.endsWith("-high")) tierLabel = "High";
    else if (lowerId.endsWith("-medium")) tierLabel = "Medium";
    else if (lowerId.endsWith("-low")) tierLabel = "Low";
    else tierLabel = "Default";
  }

  const lowCostTokenRe = /(?:^|[-_\s])(helium|hydrogen|flash|haiku|mini|nano)(?:$|[-_\s])/i;
  const isLowCost =
    !m.isOrchestrator &&
    (lowCostTokenRe.test(lowerId) || lowCostTokenRe.test(rawFamily));

  return { familyName: rawFamily, tierLabel, isLowCost };
}

function familyIcon(group: string, isOrchestrator: boolean): string {
  if (isOrchestrator) return "account_tree";
  const g = group.toLowerCase();
  if (g.includes("claude")) return "layers";
  if (g.includes("codex") || g.includes("astra") || g.includes("openai")) return "terminal";
  return "hub";
}

function groupModels(models: AgentModelInfoDto[]): ModelFamily[] {
  const map = new Map<string, ModelFamily>();
  for (const m of models) {
    const { familyName, tierLabel, isLowCost } = parseFamilyAndTier(m);
    const key = `${m.providerId}:${familyName.toLowerCase()}`;
    const existing = map.get(key);
    if (existing) {
      if (!existing.tiers.some((t) => t.id === m.id)) {
        existing.tiers.push({ id: m.id, label: tierLabel, rawDisplay: m.displayName });
      }
      if (isLowCost) existing.isLowCost = true;
    } else {
      map.set(key, {
        key,
        providerId: m.providerId,
        name: familyName,
        group: m.group || "Models",
        icon: familyIcon(m.group || "", m.isOrchestrator),
        isOrchestrator: m.isOrchestrator,
        isLowCost,
        tiers: [{ id: m.id, label: tierLabel, rawDisplay: m.displayName }],
      });
    }
  }
  const order: Record<string, number> = {
    "extra high": 0,
    high: 1,
    medium: 2,
    low: 3,
    neon: 0,
    carbon: 1,
    default: 4,
  };
  for (const fam of map.values()) {
    fam.tiers.sort(
      (a, b) => (order[a.label.toLowerCase()] ?? 5) - (order[b.label.toLowerCase()] ?? 5),
    );
  }
  return Array.from(map.values());
}

export function formatSelectedModelLabel(value: string, models: AgentModelInfoDto[], autoLabel: string): string {
  if (!value) return autoLabel;
  const found = models.find((m) => m.id === value);
  if (!found) return value;
  const { familyName, tierLabel } = parseFamilyAndTier(found);
  return tierLabel === "Default" ? familyName : `${familyName} ${tierLabel}`;
}

export function AgentModelPicker({
  label,
  value,
  models,
  onChange,
  onRefresh,
  onViewUsage,
  align = "right",
  placement = "down",
  compact = false,
  borderless = false,
  hintCheap = false,
  ariaLabel,
}: AgentModelPickerProps) {
  const { t } = useI18n();
  const [open, setOpen] = useState(false);
  const [expandedKey, setExpandedKey] = useState<string | null>(null);
  const wrapRef = useRef<HTMLDivElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);

  useLayoutEffect(() => {
    const menu = menuRef.current;
    const trigger = wrapRef.current?.querySelector("button");
    const panel = trigger?.closest(".agent-drawer__config-body");
    if (!open || !menu || !trigger || !panel) return;
    const position = () => {
      const rect = trigger.getBoundingClientRect();
      const below = window.innerHeight - rect.bottom;
      const up = below < Math.min(310, rect.top);
      menu.style.position = "fixed";
      menu.style.right = `${Math.max(8, window.innerWidth - rect.right)}px`;
      menu.style.top = up ? "auto" : `${rect.bottom + 4}px`;
      menu.style.bottom = up ? `${window.innerHeight - rect.top + 4}px` : "auto";
      menu.style.maxHeight = `${Math.min(310, (up ? rect.top : below) - 12)}px`;
    };
    position();
    window.addEventListener("resize", position);
    panel.addEventListener("scroll", position);
    return () => {
      window.removeEventListener("resize", position);
      panel.removeEventListener("scroll", position);
    };
  }, [open]);

  const families = useMemo(() => groupModels(models), [models]);

  const selectedModel = useMemo(
    () => models.find((m) => m.id === value) ?? null,
    [models, value],
  );

  const triggerText = selectedModel
    ? formatSelectedModelLabel(value, models, t("settings.antigravity.modelAuto"))
    : value || t("settings.antigravity.modelAuto");

  const triggerParsed = selectedModel ? parseFamilyAndTier(selectedModel) : null;

  useEffect(() => {
    if (!open) {
      setExpandedKey(null);
      return;
    }
    const onPointer = (e: MouseEvent) => {
      if (wrapRef.current && !wrapRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        setOpen(false);
      }
    };
    document.addEventListener("mousedown", onPointer);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onPointer);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);

  return (
    <div
      ref={wrapRef}
      className={`model-picker${compact ? " is-compact" : ""}${borderless ? " is-borderless" : ""}`}
    >
      {label && <span className="model-picker__label">{label}</span>}
      <button
        type="button"
        className={`model-picker__trigger${open ? " is-open" : ""}`}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-label={ariaLabel || label || t("modelPicker.heading")}
        onClick={() => setOpen((prev) => !prev)}
      >
        <Icon
          name={
            selectedModel
              ? familyIcon(selectedModel.group || "", selectedModel.isOrchestrator)
              : "tune"
          }
          size={15}
        />
        <span className="model-picker__trigger-text">
          <span className="model-picker__trigger-name">
            {triggerParsed ? triggerParsed.familyName : triggerText}
          </span>
          {triggerParsed && triggerParsed.tierLabel !== "Default" && (
            <span className="model-picker__trigger-tier">{triggerParsed.tierLabel}</span>
          )}
        </span>
        <Icon name={open ? "expand_less" : "expand_more"} size={16} />
      </button>

      {open && (
        <div
          className={`model-picker__menu is-align-${align}${placement === "up" ? " is-placement-up" : ""}`}
          ref={menuRef}
          role="menu"
          aria-label={t("modelPicker.heading")}
        >
          <div className="model-picker__menu-head">
            <span>{t("modelPicker.heading")}</span>
            {onRefresh && (
              <button
                type="button"
                className="model-picker__icon-btn"
                aria-label={t("settings.antigravity.refresh")}
                onClick={onRefresh}
              >
                <Icon name="refresh" size={14} />
              </button>
            )}
          </div>

          <button
            type="button"
            role="menuitemradio"
            aria-checked={!value}
            className={`model-picker__row${!value ? " is-selected" : ""}`}
            onClick={() => {
              onChange("");
              setOpen(false);
            }}
          >
            <Icon name="tune" size={15} />
            <span className="model-picker__row-main">
              <span className="model-picker__row-name">{t("settings.antigravity.modelAuto")}</span>
            </span>
            {!value && <Icon name="check" size={14} />}
          </button>

          <div className="model-picker__list">
            {families.map((fam) => {
              const hasActiveTier = fam.tiers.some((tier) => tier.id === value);
              const activeTier =
                fam.tiers.find((tier) => tier.id === value) ??
                fam.tiers.find((tier) => tier.label.toLowerCase() === "medium") ??
                fam.tiers[0];
              const isExpanded = expandedKey === fam.key;
              const multiTier = fam.tiers.length > 1;

              return (
                <div key={fam.key} className="model-picker__family">
                  <button
                    type="button"
                    role={multiTier ? "menuitem" : "menuitemradio"}
                    aria-checked={!multiTier ? hasActiveTier : undefined}
                    aria-expanded={multiTier ? isExpanded : undefined}
                    className={`model-picker__row${hasActiveTier ? " is-selected" : ""}`}
                    onClick={() => {
                      if (multiTier) {
                        setExpandedKey((prev) => (prev === fam.key ? null : fam.key));
                      } else if (activeTier) {
                        onChange(activeTier.id, fam.providerId);
                        setOpen(false);
                      }
                    }}
                  >
                    <Icon name={fam.icon} size={15} />
                    <span className="model-picker__row-main">
                      <span className="model-picker__row-name">{fam.name}</span>
                      {multiTier && activeTier && (
                        <span className="model-picker__row-tier">{activeTier.label}</span>
                      )}
                      {hintCheap && fam.isLowCost && (
                        <span className="model-picker__badge-cheap">{t("modelPicker.lowCost")}</span>
                      )}
                    </span>
                    {multiTier ? (
                      <Icon
                        name={isExpanded ? "expand_more" : "chevron_right"}
                        size={15}
                      />
                    ) : hasActiveTier ? (
                      <Icon name="check" size={14} />
                    ) : null}
                  </button>

                  {multiTier && isExpanded && (
                    <div className="model-picker__sublist" role="group" aria-label={fam.name}>
                      {fam.tiers.map((tier) => {
                        const selected = tier.id === value;
                        return (
                          <button
                            key={tier.id}
                            type="button"
                            role="menuitemradio"
                            aria-checked={selected}
                            className={`model-picker__subrow${selected ? " is-selected" : ""}`}
                            onClick={() => {
                              onChange(tier.id, fam.providerId);
                              setOpen(false);
                            }}
                          >
                            <span>{fam.name}</span>
                            <span className="model-picker__row-tier">{tier.label}</span>
                            {selected && <Icon name="check" size={14} />}
                          </button>
                        );
                      })}
                    </div>
                  )}
                </div>
              );
            })}
          </div>

          {onViewUsage && (
            <>
              <div className="model-picker__divider" />
              <button
                type="button"
                role="menuitem"
                className="model-picker__row model-picker__usage-row"
                onClick={() => {
                  setOpen(false);
                  onViewUsage();
                }}
              >
                <Icon name="data_usage" size={15} />
                <span className="model-picker__row-main">
                  <span className="model-picker__row-name">{t("modelPicker.viewUsage")}</span>
                </span>
                <Icon name="chevron_right" size={15} />
              </button>
            </>
          )}
        </div>
      )}
    </div>
  );
}
