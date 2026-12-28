import type { ThemePreference, ThemeStateDto, UiSurfaceTint } from "../types/ipc";

const TOKEN_CSS_VAR_KEYS: [keyof ThemeStateDto["tokens"], string][] = [
  ["surfaceBase", "--color-surface-base"],
  ["surfaceContainer", "--color-surface-container"],
  ["surfaceContainerHigh", "--color-surface-container-high"],
  ["surfaceElevated", "--color-surface-elevated"],
  ["textPrimary", "--color-text-primary"],
  ["textSecondary", "--color-text-secondary"],
  ["accentPrimary", "--color-accent-primary"],
  ["accentPrimaryHover", "--color-accent-primary-hover"],
  ["accentOnPrimary", "--color-accent-on-primary"],
  ["accentText", "--color-accent-text"],
  ["accentTonalBg", "--color-accent-tonal-bg"],
  ["accentOnTonal", "--color-accent-on-tonal"],
  ["borderSubtle", "--color-border-subtle"],
  ["borderOutline", "--color-border-outline"],
  ["focusRing", "--color-focus-ring"],
  ["statusSuccess", "--color-status-success"],
  ["statusWarning", "--color-status-warning"],
  ["statusDanger", "--color-status-danger"],
  ["elevationOverlay", "--elevation-overlay"],
];

interface Rgb {
  r: number;
  g: number;
  b: number;
}

function parseHex(hex: string): Rgb | null {
  const clean = hex.trim().replace(/^#/, "");
  if (!/^[0-9a-fA-F]{6}$/.test(clean)) return null;
  return {
    r: Number.parseInt(clean.slice(0, 2), 16),
    g: Number.parseInt(clean.slice(2, 4), 16),
    b: Number.parseInt(clean.slice(4, 6), 16),
  };
}

function toHex(c: Rgb): string {
  const p = (n: number) => Math.max(0, Math.min(255, Math.round(n))).toString(16).padStart(2, "0");
  return `#${p(c.r)}${p(c.g)}${p(c.b)}`;
}

function mixRgb(a: Rgb, b: Rgb, t: number): Rgb {
  const w = Math.max(0, Math.min(1, t));
  return {
    r: Math.round(a.r * (1 - w) + b.r * w),
    g: Math.round(a.g * (1 - w) + b.g * w),
    b: Math.round(a.b * (1 - w) + b.b * w),
  };
}

function srgbLinear(v: number): number {
  const s = v / 255;
  return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
}

function relativeLuminance(c: Rgb): number {
  return 0.2126 * srgbLinear(c.r) + 0.7152 * srgbLinear(c.g) + 0.0722 * srgbLinear(c.b);
}

export function contrastRatioHex(fgHex: string, bgHex: string): number {
  const fg = parseHex(fgHex);
  const bg = parseHex(bgHex);
  if (!fg || !bg) return 0;
  const lf = relativeLuminance(fg);
  const lb = relativeLuminance(bg);
  return (Math.max(lf, lb) + 0.05) / (Math.min(lf, lb) + 0.05);
}

function ensureContrast(fg: Rgb, bg: Rgb, target: number, lighten: boolean): Rgb {
  const ratio = (a: Rgb, b: Rgb) => {
    const la = relativeLuminance(a);
    const lb = relativeLuminance(b);
    return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
  };
  if (ratio(fg, bg) >= target) return fg;
  const anchor: Rgb = lighten ? { r: 255, g: 255, b: 255 } : { r: 15, g: 13, b: 14 };
  let lo = 0;
  let hi = 1;
  let best = anchor;
  for (let i = 0; i < 16; i += 1) {
    const mid = (lo + hi) * 0.5;
    const candidate = mixRgb(fg, anchor, mid);
    if (ratio(candidate, bg) >= target) {
      best = candidate;
      hi = mid;
    } else {
      lo = mid;
    }
  }
  return best;
}

function pickOnColor(bg: Rgb): Rgb {
  const white: Rgb = { r: 255, g: 255, b: 255 };
  const dark: Rgb = { r: 0x16, g: 0x13, b: 0x14 };
  const lw = relativeLuminance(white);
  const ld = relativeLuminance(dark);
  const lb = relativeLuminance(bg);
  const rw = (Math.max(lw, lb) + 0.05) / (Math.min(lw, lb) + 0.05);
  const rd = (Math.max(ld, lb) + 0.05) / (Math.min(ld, lb) + 0.05);
  return rw >= rd ? white : dark;
}

export function normalizeHexInput(raw: string | null | undefined): string | null {
  if (!raw) return null;
  const cleaned = raw.trim().replace(/^#/, "");
  if (!/^[0-9a-fA-F]{6}$/.test(cleaned)) return null;
  return `#${cleaned.toLowerCase()}`;
}

export function computePreviewTokens(
  themeAttr: "reversi" | "paper-light" | "darker",
  customAccentHex: string | null | undefined,
  surfaceTint: UiSurfaceTint,
): ThemeStateDto["tokens"] {
  const isDark = themeAttr !== "paper-light";
  const isOled = themeAttr === "darker";

  const base: ThemeStateDto["tokens"] =
    themeAttr === "paper-light"
      ? {
          themeAttribute: "paper-light",
          surfaceBase: "#faf7f4",
          surfaceContainer: "#f1ebe5",
          surfaceContainerHigh: "#e8dfd7",
          surfaceElevated: "#ffffff",
          textPrimary: "#1d191a",
          textSecondary: "#5c5255",
          accentPrimary: "#990000",
          accentPrimaryHover: "#7a0000",
          accentOnPrimary: "#ffffff",
          accentText: "#990000",
          accentTonalBg: "#f8e0df",
          accentOnTonal: "#6e0b0b",
          borderSubtle: "#ddd3cb",
          borderOutline: "#7a6f72",
          focusRing: "#990000",
          statusSuccess: "#157347",
          statusWarning: "#925400",
          statusDanger: "#b91c1c",
          elevationOverlay: "0 8px 24px rgba(0, 0, 0, 0.14)",
        }
      : themeAttr === "darker"
        ? {
            themeAttribute: "darker",
            surfaceBase: "#000000",
            surfaceContainer: "#0a0a0c",
            surfaceContainerHigh: "#141418",
            surfaceElevated: "#1c1c22",
            textPrimary: "#f4f1ee",
            textSecondary: "#b0a8a4",
            accentPrimary: "#990000",
            accentPrimaryHover: "#b31b1b",
            accentOnPrimary: "#fff8f7",
            accentText: "#f07a7a",
            accentTonalBg: "#3b1518",
            accentOnTonal: "#ffdad8",
            borderSubtle: "#24242b",
            borderOutline: "#726c70",
            focusRing: "#f07a7a",
            statusSuccess: "#6ee7a0",
            statusWarning: "#fbbf4d",
            statusDanger: "#f87171",
            elevationOverlay: "0 8px 24px rgba(0, 0, 0, 0.65)",
          }
        : {
            themeAttribute: "reversi",
            surfaceBase: "#141213",
            surfaceContainer: "#1e1b1c",
            surfaceContainerHigh: "#272325",
            surfaceElevated: "#2f2a2c",
            textPrimary: "#efeae6",
            textSecondary: "#b5aca7",
            accentPrimary: "#990000",
            accentPrimaryHover: "#b31b1b",
            accentOnPrimary: "#fff8f7",
            accentText: "#f07a7a",
            accentTonalBg: "#421c1e",
            accentOnTonal: "#ffdad8",
            borderSubtle: "#363032",
            borderOutline: "#786e71",
            focusRing: "#f07a7a",
            statusSuccess: "#6ee7a0",
            statusWarning: "#fbbf4d",
            statusDanger: "#f87171",
            elevationOverlay: "0 8px 24px rgba(0, 0, 0, 0.45)",
          };

  const tintSpec: Record<string, [string, number]> = {
    "warm-paper": isDark
      ? isOled
        ? ["#16110e", 0.34]
        : ["#31251e", 0.24]
      : ["#ede0cc", 0.32],
    "slate-ink": isDark
      ? isOled
        ? ["#0d141d", 0.36]
        : ["#1e2938", 0.26]
      : ["#dce5f0", 0.30],
    "sage-mist": isDark
      ? isOled
        ? ["#0d1612", 0.36]
        : ["#1c2e26", 0.26]
      : ["#d9e8de", 0.30],
    "midnight-plum": isDark
      ? isOled
        ? ["#150e19", 0.36]
        : ["#2d1f35", 0.26]
      : ["#e7dcf0", 0.28],
  };

  if (surfaceTint !== "neutral" && tintSpec[surfaceTint]) {
    const [targetHex, weight] = tintSpec[surfaceTint];
    const tintRgb = parseHex(targetHex);
    if (tintRgb) {
      const tintField = (cur: string, w: number) => {
        const rgb = parseHex(cur);
        return rgb ? toHex(mixRgb(rgb, tintRgb, w)) : cur;
      };
      base.surfaceBase = tintField(base.surfaceBase, isOled ? weight * 0.45 : weight);
      base.surfaceContainer = tintField(base.surfaceContainer, weight);
      base.surfaceContainerHigh = tintField(base.surfaceContainerHigh, weight * 0.95);
      if (isDark) base.surfaceElevated = tintField(base.surfaceElevated, weight * 0.9);
      base.borderSubtle = tintField(base.borderSubtle, weight * 1.15);

      const sBase = parseHex(base.surfaceBase);
      const sContainer = parseHex(base.surfaceContainer);
      const fg = parseHex(base.textPrimary);
      const sec = parseHex(base.textSecondary);
      const outline = parseHex(base.borderOutline);
      if (sBase && sContainer && fg && sec && outline) {
        base.textPrimary = toHex(ensureContrast(fg, sBase, 10.0, isDark));
        base.textSecondary = toHex(ensureContrast(sec, sContainer, 4.8, isDark));
        base.borderOutline = toHex(ensureContrast(outline, sContainer, 3.1, isDark));
      }
    }
  }

  const normalizedAccent = normalizeHexInput(customAccentHex);
  if (normalizedAccent) {
    const seed = parseHex(normalizedAccent);
    const sBase = parseHex(base.surfaceBase);
    const sContainer = parseHex(base.surfaceContainer);
    if (seed && sBase && sContainer) {
      let accentPrimary = isDark
        ? ensureContrast(seed, sBase, 3.2, true)
        : ensureContrast(seed, sBase, 4.5, false);
      const accentOnPrimary = pickOnColor(accentPrimary);
      const lightenBtn = relativeLuminance(accentOnPrimary) < 0.5;
      accentPrimary = ensureContrast(accentPrimary, accentOnPrimary, 4.6, lightenBtn);
      const hoverCandidate = isDark
        ? mixRgb(accentPrimary, { r: 255, g: 255, b: 255 }, 0.12)
        : mixRgb(accentPrimary, { r: 0, g: 0, b: 0 }, 0.14);
      const accentPrimaryHover = ensureContrast(hoverCandidate, accentOnPrimary, 4.5, lightenBtn);
      const accentText = ensureContrast(seed, sContainer, 5.2, isDark);
      const tonalBg = isDark
        ? mixRgb(sContainer, seed, 0.24)
        : mixRgb({ r: 255, g: 255, b: 255 }, seed, 0.18);
      const onTonal = ensureContrast(seed, tonalBg, 6.5, isDark);

      base.accentPrimary = toHex(accentPrimary);
      base.accentPrimaryHover = toHex(accentPrimaryHover);
      base.accentOnPrimary = toHex(accentOnPrimary);
      base.accentText = toHex(accentText);
      base.accentTonalBg = toHex(tonalBg);
      base.accentOnTonal = toHex(onTonal);
      base.focusRing = toHex(accentText);
    }
  }

  return base;
}

export function previewTokensToStyle(tokens: ThemeStateDto["tokens"]): Record<string, string> {
  const style: Record<string, string> = {};
  for (const [key, cssVar] of TOKEN_CSS_VAR_KEYS) {
    style[cssVar] = tokens[key];
  }
  return style;
}

export function applyDocumentTheme(
  themeState: ThemeStateDto,
  pref: ThemePreference,
): void {
  const root = document.documentElement;
  let attr = (themeState.tokens.themeAttribute || "reversi") as "reversi" | "paper-light" | "darker";

  if (
    pref === "system" &&
    typeof window !== "undefined" &&
    window.matchMedia
  ) {
    const prefersDark = window.matchMedia("(prefers-color-scheme: dark)").matches;
    attr = prefersDark ? "reversi" : "paper-light";
  }

  root.setAttribute("data-theme", attr);
  root.setAttribute(
    "data-menu-style",
    themeState.settings.contextMenuStyle || "material-expressive",
  );
  root.setAttribute("data-ui-texture", themeState.settings.uiTexture || "none");
  root.setAttribute("data-ui-corners", themeState.settings.uiCornerStyle || "editorial");
  root.setAttribute("data-ui-density", themeState.settings.uiDensity || "comfortable");
  root.setAttribute("data-ui-btn-feel", themeState.settings.uiButtonFeel || "standard");

  const hasCustomColors =
    themeState.isMaterialYou ||
    Boolean(themeState.settings.customAccentHex) ||
    (Boolean(themeState.settings.customSurfaceTint) &&
      themeState.settings.customSurfaceTint !== "neutral");

  if (hasCustomColors) {
    const resolvedTokens =
      pref === "system" && !themeState.isMaterialYou
        ? computePreviewTokens(
            attr,
            themeState.settings.customAccentHex,
            themeState.settings.customSurfaceTint || "neutral",
          )
        : themeState.tokens;
    for (const [key, cssVar] of TOKEN_CSS_VAR_KEYS) {
      root.style.setProperty(cssVar, resolvedTokens[key]);
    }
  } else {
    for (const [, cssVar] of TOKEN_CSS_VAR_KEYS) {
      root.style.removeProperty(cssVar);
    }
  }

  const sizePx = Math.min(24, Math.max(12, themeState.settings.proseFontSize || 16));
  root.style.setProperty("--prose-font-size", `${sizePx}px`);
  root.style.setProperty("--prose-line-height", `${Math.round(sizePx * 1.625)}px`);
}

export function derivePreferenceFromTheme(
  themeState: ThemeStateDto,
): ThemePreference {
  if (themeState.isMaterialYou) return "material-you";
  if (themeState.isOledMode) return "darker";
  if (!themeState.isDarkMode) return "paper-light";
  return "reversi";
}
