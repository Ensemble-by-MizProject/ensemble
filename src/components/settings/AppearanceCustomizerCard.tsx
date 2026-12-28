import { useEffect, useId, useMemo, useState } from "react";
import { useI18n, type TranslationKey } from "../../i18n";
import {
  computePreviewTokens,
  contrastRatioHex,
  normalizeHexInput,
  previewTokensToStyle,
} from "../../lib/themeDom";
import type {
  AppSettingsDto,
  ThemeStateDto,
  UiButtonFeel,
  UiCornerStyle,
  UiDensityStyle,
  UiSurfaceTint,
  UiTextureStyle,
} from "../../types/ipc";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { SwitchControl } from "../ui/SwitchControl";

export interface AppearanceCustomizerCardProps {
  themeState: ThemeStateDto;
  onApply: (patch: Partial<AppSettingsDto>) => void;
}

const ACCENT_SWATCHES: { hex: string | null; labelKey: TranslationKey }[] = [
  { hex: null, labelKey: "settings.customizer.accentDefault" },
  { hex: "#990000", labelKey: "settings.customizer.accentCrimson" },
  { hex: "#b84a27", labelKey: "settings.customizer.accentTerracotta" },
  { hex: "#1e6b52", labelKey: "settings.customizer.accentForest" },
  { hex: "#2556a6", labelKey: "settings.customizer.accentCobalt" },
  { hex: "#7a346b", labelKey: "settings.customizer.accentPlum" },
  { hex: "#9c6214", labelKey: "settings.customizer.accentAmber" },
];

const SURFACE_TINTS: { id: UiSurfaceTint; labelKey: TranslationKey; swatchDark: string; swatchLight: string }[] = [
  { id: "neutral", labelKey: "settings.customizer.tintNeutral", swatchDark: "#1e1b1c", swatchLight: "#f1ebe5" },
  { id: "warm-paper", labelKey: "settings.customizer.tintWarm", swatchDark: "#2a211d", swatchLight: "#ece0cf" },
  { id: "slate-ink", labelKey: "settings.customizer.tintSlate", swatchDark: "#1c2530", swatchLight: "#dde6ef" },
  { id: "sage-mist", labelKey: "settings.customizer.tintSage", swatchDark: "#1b2822", swatchLight: "#dde9e1" },
  { id: "midnight-plum", labelKey: "settings.customizer.tintPlum", swatchDark: "#261c2d", swatchLight: "#e7dcee" },
];

const TEXTURE_OPTIONS: { id: UiTextureStyle; labelKey: TranslationKey }[] = [
  { id: "none", labelKey: "settings.customizer.textureNone" },
  { id: "paper-grain", labelKey: "settings.customizer.texturePaper" },
  { id: "linen-weave", labelKey: "settings.customizer.textureLinen" },
  { id: "soft-matte", labelKey: "settings.customizer.textureMatte" },
];

const CORNER_OPTIONS: { id: UiCornerStyle; labelKey: TranslationKey }[] = [
  { id: "sharp", labelKey: "settings.customizer.cornerSharp" },
  { id: "editorial", labelKey: "settings.customizer.cornerEditorial" },
  { id: "rounded", labelKey: "settings.customizer.cornerRounded" },
];

const DENSITY_OPTIONS: { id: UiDensityStyle; labelKey: TranslationKey }[] = [
  { id: "compact", labelKey: "settings.customizer.densityCompact" },
  { id: "comfortable", labelKey: "settings.customizer.densityComfortable" },
  { id: "spacious", labelKey: "settings.customizer.densitySpacious" },
];

const BUTTON_FEEL_OPTIONS: { id: UiButtonFeel; labelKey: TranslationKey }[] = [
  { id: "flat", labelKey: "settings.customizer.feelFlat" },
  { id: "standard", labelKey: "settings.customizer.feelStandard" },
  { id: "tactile", labelKey: "settings.customizer.feelTactile" },
];

export function AppearanceCustomizerCard({
  themeState,
  onApply,
}: AppearanceCustomizerCardProps) {
  const { t } = useI18n();
  const hexInputId = useId();
  const previewInputId = useId();
  const s = themeState.settings;

  const [draftAccent, setDraftAccent] = useState<string>(s.customAccentHex ?? "");
  const [draftTint, setDraftTint] = useState<UiSurfaceTint>(s.customSurfaceTint ?? "neutral");
  const [draftTexture, setDraftTexture] = useState<UiTextureStyle>(s.uiTexture ?? "none");
  const [draftCorners, setDraftCorners] = useState<UiCornerStyle>(s.uiCornerStyle ?? "editorial");
  const [draftDensity, setDraftDensity] = useState<UiDensityStyle>(s.uiDensity ?? "comfortable");
  const [draftButtonFeel, setDraftButtonFeel] = useState<UiButtonFeel>(s.uiButtonFeel ?? "standard");
  const [previewMode, setPreviewMode] = useState<"reversi" | "paper-light">(
    themeState.isDarkMode ? "reversi" : "paper-light",
  );
  const [previewSwitchOn, setPreviewSwitchOn] = useState(true);
  const [previewInputText, setPreviewInputText] = useState("Harbor Rain");

  useEffect(() => {
    setDraftAccent(s.customAccentHex ?? "");
    setDraftTint(s.customSurfaceTint ?? "neutral");
    setDraftTexture(s.uiTexture ?? "none");
    setDraftCorners(s.uiCornerStyle ?? "editorial");
    setDraftDensity(s.uiDensity ?? "comfortable");
    setDraftButtonFeel(s.uiButtonFeel ?? "standard");
  }, [
    s.customAccentHex,
    s.customSurfaceTint,
    s.uiTexture,
    s.uiCornerStyle,
    s.uiDensity,
    s.uiButtonFeel,
  ]);

  useEffect(() => {
    setPreviewMode(themeState.isDarkMode ? "reversi" : "paper-light");
  }, [themeState.isDarkMode]);

  const normalizedDraftAccent = normalizeHexInput(draftAccent);
  const hexInvalid = draftAccent.trim().length > 0 && normalizedDraftAccent === null;

  const previewTokens = useMemo(
    () => computePreviewTokens(previewMode, normalizedDraftAccent, draftTint),
    [previewMode, normalizedDraftAccent, draftTint],
  );

  const previewStyle = useMemo(
    () => previewTokensToStyle(previewTokens),
    [previewTokens],
  );

  const buttonRatio = useMemo(
    () => contrastRatioHex(previewTokens.accentOnPrimary, previewTokens.accentPrimary),
    [previewTokens],
  );
  const accentTextRatio = useMemo(
    () => contrastRatioHex(previewTokens.accentText, previewTokens.surfaceContainer),
    [previewTokens],
  );

  const isDirty =
    (normalizedDraftAccent ?? null) !== (s.customAccentHex ?? null) ||
    draftTint !== (s.customSurfaceTint ?? "neutral") ||
    draftTexture !== (s.uiTexture ?? "none") ||
    draftCorners !== (s.uiCornerStyle ?? "editorial") ||
    draftDensity !== (s.uiDensity ?? "comfortable") ||
    draftButtonFeel !== (s.uiButtonFeel ?? "standard");

  const hasAnyCustom =
    Boolean(s.customAccentHex) ||
    (s.customSurfaceTint ?? "neutral") !== "neutral" ||
    (s.uiTexture ?? "none") !== "none" ||
    (s.uiCornerStyle ?? "editorial") !== "editorial" ||
    (s.uiDensity ?? "comfortable") !== "comfortable" ||
    (s.uiButtonFeel ?? "standard") !== "standard";

  const handleApply = () => {
    if (hexInvalid) return;
    onApply({
      customAccentHex: normalizedDraftAccent,
      customSurfaceTint: draftTint,
      uiTexture: draftTexture,
      uiCornerStyle: draftCorners,
      uiDensity: draftDensity,
      uiButtonFeel: draftButtonFeel,
    });
  };

  const handleDiscard = () => {
    setDraftAccent(s.customAccentHex ?? "");
    setDraftTint(s.customSurfaceTint ?? "neutral");
    setDraftTexture(s.uiTexture ?? "none");
    setDraftCorners(s.uiCornerStyle ?? "editorial");
    setDraftDensity(s.uiDensity ?? "comfortable");
    setDraftButtonFeel(s.uiButtonFeel ?? "standard");
  };

  const handleReset = () => {
    setDraftAccent("");
    setDraftTint("neutral");
    setDraftTexture("none");
    setDraftCorners("editorial");
    setDraftDensity("comfortable");
    setDraftButtonFeel("standard");
    onApply({
      customAccentHex: null,
      customSurfaceTint: "neutral",
      uiTexture: "none",
      uiCornerStyle: "editorial",
      uiDensity: "comfortable",
      uiButtonFeel: "standard",
    });
  };

  return (
    <section className="settings-card" aria-labelledby="settings-heading-customizer">
      <div className="settings-card__header">
        <div>
          <h2 id="settings-heading-customizer" className="settings-card__title">
            {t("settings.customizer.heading")}
          </h2>
          <p className="settings-card__subtitle">
            {t("settings.customizer.subtitle")}
          </p>
        </div>
        {(hasAnyCustom || isDirty) && (
          <Button variant="outlined" size="sm" icon="restart_alt" onClick={handleReset}>
            {t("settings.customizer.reset")}
          </Button>
        )}
      </div>

      <div className="appearance-customizer">
        <div className="appearance-customizer__controls">
          <div className="appearance-field-group">
            <span className="appearance-field-group__label">
              {t("settings.customizer.accentLabel")}
            </span>
            <div className="appearance-swatch-row" role="radiogroup" aria-label={t("settings.customizer.accentLabel")}>
              {ACCENT_SWATCHES.map((swatch) => {
                const isSelected =
                  swatch.hex === null
                    ? normalizedDraftAccent === null && draftAccent.trim() === ""
                    : normalizedDraftAccent === swatch.hex;
                return (
                  <button
                    key={swatch.hex ?? "default"}
                    type="button"
                    role="radio"
                    aria-checked={isSelected}
                    aria-label={t(swatch.labelKey)}
                    title={t(swatch.labelKey)}
                    className={`appearance-swatch-btn${isSelected ? " is-active" : ""}`}
                    style={{
                      background: swatch.hex ?? "linear-gradient(135deg, #990000 50%, #f07a7a 50%)",
                    }}
                    onClick={() => setDraftAccent(swatch.hex ?? "")}
                  >
                    {isSelected && <Icon name="check" size={14} />}
                  </button>
                );
              })}
            </div>
            <div className="appearance-hex-row">
              <input
                type="color"
                className="appearance-color-native"
                aria-label={t("settings.customizer.colorPickerAria")}
                value={normalizedDraftAccent ?? "#990000"}
                onChange={(e) => setDraftAccent(e.target.value)}
              />
              <label htmlFor={hexInputId} className="sr-only">
                {t("settings.customizer.hexInputLabel")}
              </label>
              <input
                id={hexInputId}
                type="text"
                className="appearance-hex-input"
                placeholder="#990000"
                spellCheck={false}
                maxLength={7}
                value={draftAccent}
                onChange={(e) => setDraftAccent(e.target.value)}
                aria-invalid={hexInvalid}
              />
              <span className={`appearance-contrast-chip${buttonRatio >= 4.5 ? " is-pass" : ""}`}>
                {t("settings.customizer.contrastBtn", { ratio: buttonRatio.toFixed(2) })}
              </span>
              <span className={`appearance-contrast-chip${accentTextRatio >= 4.5 ? " is-pass" : ""}`}>
                {t("settings.customizer.contrastText", { ratio: accentTextRatio.toFixed(2) })}
              </span>
            </div>
            {hexInvalid && (
              <p className="form-field__helper" role="alert" style={{ color: "var(--color-status-danger)" }}>
                {t("settings.customizer.hexError")}
              </p>
            )}
          </div>

          <div className="appearance-field-group">
            <span className="appearance-field-group__label">
              {t("settings.customizer.tintLabel")}
            </span>
            <div className="appearance-pill-group" role="radiogroup" aria-label={t("settings.customizer.tintLabel")}>
              {SURFACE_TINTS.map((opt) => {
                const active = draftTint === opt.id;
                return (
                  <button
                    key={opt.id}
                    type="button"
                    role="radio"
                    aria-checked={active}
                    className={`appearance-pill-btn${active ? " is-active" : ""}`}
                    onClick={() => setDraftTint(opt.id)}
                  >
                    <span
                      className="appearance-tint-dot"
                      aria-hidden="true"
                      style={{
                        backgroundColor: previewMode === "paper-light" ? opt.swatchLight : opt.swatchDark,
                      }}
                    />
                    <span>{t(opt.labelKey)}</span>
                  </button>
                );
              })}
            </div>
          </div>

          <div className="appearance-field-group">
            <span className="appearance-field-group__label">
              {t("settings.customizer.textureLabel")}
            </span>
            <div className="appearance-pill-group" role="radiogroup" aria-label={t("settings.customizer.textureLabel")}>
              {TEXTURE_OPTIONS.map((opt) => {
                const active = draftTexture === opt.id;
                return (
                  <button
                    key={opt.id}
                    type="button"
                    role="radio"
                    aria-checked={active}
                    className={`appearance-pill-btn${active ? " is-active" : ""}`}
                    onClick={() => setDraftTexture(opt.id)}
                  >
                    {t(opt.labelKey)}
                  </button>
                );
              })}
            </div>
          </div>

          <div className="appearance-field-group">
            <span className="appearance-field-group__label">
              {t("settings.customizer.cornersLabel")}
            </span>
            <div className="appearance-pill-group" role="radiogroup" aria-label={t("settings.customizer.cornersLabel")}>
              {CORNER_OPTIONS.map((opt) => {
                const active = draftCorners === opt.id;
                return (
                  <button
                    key={opt.id}
                    type="button"
                    role="radio"
                    aria-checked={active}
                    className={`appearance-pill-btn${active ? " is-active" : ""}`}
                    onClick={() => setDraftCorners(opt.id)}
                  >
                    {t(opt.labelKey)}
                  </button>
                );
              })}
            </div>
          </div>

          <div className="appearance-field-group">
            <span className="appearance-field-group__label">
              {t("settings.customizer.densityLabel")}
            </span>
            <div className="appearance-pill-group" role="radiogroup" aria-label={t("settings.customizer.densityLabel")}>
              {DENSITY_OPTIONS.map((opt) => {
                const active = draftDensity === opt.id;
                return (
                  <button
                    key={opt.id}
                    type="button"
                    role="radio"
                    aria-checked={active}
                    className={`appearance-pill-btn${active ? " is-active" : ""}`}
                    onClick={() => setDraftDensity(opt.id)}
                  >
                    {t(opt.labelKey)}
                  </button>
                );
              })}
            </div>
          </div>

          <div className="appearance-field-group">
            <span className="appearance-field-group__label">
              {t("settings.customizer.feelLabel")}
            </span>
            <div className="appearance-pill-group" role="radiogroup" aria-label={t("settings.customizer.feelLabel")}>
              {BUTTON_FEEL_OPTIONS.map((opt) => {
                const active = draftButtonFeel === opt.id;
                return (
                  <button
                    key={opt.id}
                    type="button"
                    role="radio"
                    aria-checked={active}
                    className={`appearance-pill-btn${active ? " is-active" : ""}`}
                    onClick={() => setDraftButtonFeel(opt.id)}
                  >
                    {t(opt.labelKey)}
                  </button>
                );
              })}
            </div>
          </div>

          <div className="settings-actions-row">
            <Button
              variant="primary"
              size="sm"
              icon="check"
              disabled={!isDirty || hexInvalid}
              onClick={handleApply}
            >
              {t("settings.customizer.apply")}
            </Button>
            <Button
              variant="text"
              size="sm"
              disabled={!isDirty}
              onClick={handleDiscard}
            >
              {t("settings.customizer.discard")}
            </Button>
          </div>
        </div>

        <div className="appearance-preview-wrap">
          <div className="appearance-preview-header">
            <span className="appearance-field-group__label">
              {t("settings.customizer.previewTitle")}
            </span>
            <div className="appearance-pill-group" role="radiogroup" aria-label={t("settings.customizer.previewModeAria")}>
              <button
                type="button"
                role="radio"
                aria-checked={previewMode === "reversi"}
                className={`appearance-pill-btn${previewMode === "reversi" ? " is-active" : ""}`}
                onClick={() => setPreviewMode("reversi")}
              >
                {t("settings.customizer.previewDark")}
              </button>
              <button
                type="button"
                role="radio"
                aria-checked={previewMode === "paper-light"}
                className={`appearance-pill-btn${previewMode === "paper-light" ? " is-active" : ""}`}
                onClick={() => setPreviewMode("paper-light")}
              >
                {t("settings.customizer.previewLight")}
              </button>
            </div>
          </div>

          <div
            className="appearance-preview-stage"
            data-theme={previewMode}
            data-ui-texture={draftTexture}
            data-ui-corners={draftCorners}
            data-ui-density={draftDensity}
            data-ui-btn-feel={draftButtonFeel}
            style={previewStyle}
            aria-label={t("settings.customizer.previewAria")}
          >
            <div className="appearance-preview-bar">
              <span className="appearance-preview-bar__pill">
                <Icon name="description" size={13} />
                <span>{previewInputText || t("settings.customizer.previewProject")}</span>
              </span>
              <span className="appearance-preview-bar__status">
                <Icon name="check_circle" size={13} />
                <span>{t("settings.customizer.previewClean")}</span>
              </span>
            </div>

            <div className="appearance-preview-body">
              <div className="appearance-preview-sidebar">
                <div className="appearance-preview-chap is-active">
                  <span>{t("settings.customizer.previewChapter1")}</span>
                </div>
                <div className="appearance-preview-chap">
                  <span>{t("settings.customizer.previewChapter2")}</span>
                </div>
                <div className="appearance-preview-chap">
                  <span>{t("settings.customizer.previewChapter3")}</span>
                </div>
              </div>

              <div className="appearance-preview-editor">
                <p className="appearance-preview-prose">
                  {t("settings.customizer.previewProse")}{" "}
                  <span className="appearance-preview-code">.letter-block</span>
                </p>

                <div className="appearance-preview-controls">
                  <Button variant="primary" size="sm" icon="save" onClick={() => {}}>
                    {t("settings.customizer.previewPrimaryBtn")}
                  </Button>
                  <Button variant="tonal" size="sm" onClick={() => {}}>
                    {t("settings.customizer.previewTonalBtn")}
                  </Button>
                  <Button variant="outlined" size="sm" onClick={() => {}}>
                    {t("settings.customizer.previewOutlinedBtn")}
                  </Button>
                </div>

                <div className="appearance-preview-controls">
                  <label htmlFor={previewInputId} className="sr-only">
                    {t("settings.customizer.previewInputLabel")}
                  </label>
                  <input
                    id={previewInputId}
                    type="text"
                    className="appearance-preview-input"
                    value={previewInputText}
                    onChange={(e) => setPreviewInputText(e.target.value)}
                  />
                  <div className="appearance-preview-menu" aria-hidden="true">
                    <Icon name="content_copy" size={13} />
                    <span>{t("settings.customizer.previewMenuSample")}</span>
                  </div>
                </div>

                <SwitchControl
                  label={t("settings.customizer.previewSwitchLabel")}
                  checked={previewSwitchOn}
                  onChange={setPreviewSwitchOn}
                />

                <div className="appearance-preview-badges">
                  <span className="appearance-badge is-ok">
                    <Icon name="check_circle" size={12} />
                    {t("settings.customizer.previewSaved")}
                  </span>
                  <span className="appearance-badge is-warn">
                    <Icon name="warning" size={12} />
                    {t("settings.customizer.previewWarn")}
                  </span>
                  <span className="appearance-badge is-err">
                    <Icon name="error" size={12} />
                    {t("settings.customizer.previewErr")}
                  </span>
                </div>
              </div>
            </div>
          </div>

          <p className="form-field__helper">
            {t("settings.customizer.previewHint")}
          </p>
        </div>
      </div>
    </section>
  );
}
