import { useLayoutEffect, useRef, useState, type RefObject } from "react";
import { useI18n } from "../../i18n";

const widthKey = "ensemble.workspacePaneWidth";
const minimum = 192;

export function PaneDivider({ panel }: { panel: RefObject<HTMLDivElement | null> }) {
  const { t } = useI18n();
  const [bounds, setBounds] = useState({ value: minimum, max: minimum });
  const dragOffset = useRef<number | null>(null);
  const desired = useRef<number | null>(null);

  function resize(width: number | null) {
    const el = panel.current;
    if (!el) return;
    const max = Math.max(minimum, Math.floor((el.closest(".workspace-layout")?.getBoundingClientRect().right ?? window.innerWidth) - el.getBoundingClientRect().left - 480));
    desired.current = width;
    el.style.width = width === null ? "" : Math.max(minimum, Math.min(max, Math.round(width))) + "px";
    const value = el.offsetWidth;
    setBounds(old => old.value === value && old.max === max ? old : { value, max });
  }

  function save() {
    if (desired.current === null) localStorage.removeItem(widthKey);
    else localStorage.setItem(widthKey, String(panel.current?.offsetWidth));
  }

  useLayoutEffect(() => {
    const width = Number(localStorage.getItem(widthKey));
    resize(Number.isFinite(width) && width > 0 ? width : null);
    const update = () => resize(desired.current);
    window.addEventListener("resize", update);
    const el = panel.current;
    return () => {
      window.removeEventListener("resize", update);
      if (el) el.style.width = "";
    };
  }, [panel]);

  return (
    <div className="pane-divider" role="separator" tabIndex={0}
      aria-label={t("pane.resize")} title={t("pane.resizeHint")} aria-orientation="vertical"
      aria-controls="workspace-pane" aria-valuemin={minimum} aria-valuemax={bounds.max} aria-valuenow={bounds.value}
      onPointerDown={event => {
        if (event.button !== 0 || !panel.current) return;
        event.currentTarget.setPointerCapture(event.pointerId);
        dragOffset.current = event.clientX - panel.current.offsetWidth;
      }}
      onPointerMove={event => {
        if (dragOffset.current !== null && event.currentTarget.hasPointerCapture(event.pointerId)) {
          resize(event.clientX - dragOffset.current);
        }
      }}
      onLostPointerCapture={() => { dragOffset.current = null; save(); }}
      onDoubleClick={() => { resize(null); save(); }}
      onKeyDown={event => {
        const step = event.shiftKey ? 40 : 8;
        switch (event.key) {
          case "ArrowLeft": resize(bounds.value - step); break;
          case "ArrowRight": resize(bounds.value + step); break;
          case "Home": resize(minimum); break;
          case "End": resize(bounds.max); break;
          case "Enter": resize(null); break;
          default: return;
        }
        event.preventDefault();
        save();
      }} />
  );
}
