use crate::commands::mcp::{
    mcp_mode_to_theme, sync_mcp_runtime_from_settings, theme_mode_to_mcp,
};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use ensemble_core::{AppPaths, RgbColor};
use ensemble_mcp::McpAccessMode;
use ensemble_theme::{AppSettings, AppTheme, SkinFlavor, ThemeManager};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use tauri::{AppHandle, State};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeTokensDto {
    pub theme_attribute: String,
    pub surface_base: String,
    pub surface_container: String,
    pub surface_container_high: String,
    pub surface_elevated: String,
    pub text_primary: String,
    pub text_secondary: String,
    pub accent_primary: String,
    pub accent_primary_hover: String,
    pub accent_on_primary: String,
    pub accent_text: String,
    pub accent_tonal_bg: String,
    pub accent_on_tonal: String,
    pub border_subtle: String,
    pub border_outline: String,
    pub focus_ring: String,
    pub status_success: String,
    pub status_warning: String,
    pub status_danger: String,
    pub elevation_overlay: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettingsDto {
    pub theme: String,
    pub skin_flavor: String,
    pub gpu_acceleration: bool,
    pub auto_format_html: bool,
    pub hover_element_info: bool,
    pub highlight_errors: bool,
    pub hover_error_details: bool,
    pub mimic_ao3_body: bool,
    pub allow_mcp_access: bool,
    pub allow_api_access: bool,
    pub local_llms_mcp_enabled: bool,
    #[serde(default)]
    pub mcp_enabled: bool,
    #[serde(default)]
    pub mcp_warning_acknowledged: bool,
    #[serde(default)]
    pub mcp_access_mode: McpAccessMode,
    #[serde(default)]
    pub mcp_allow_disk_reload: bool,
    #[serde(default)]
    pub mcp_require_chapter_revision: bool,
    #[serde(default)]
    pub mcp_http_enabled: bool,
    #[serde(default = "default_mcp_chapter_read_limit")]
    pub mcp_chapter_read_limit: u32,
    #[serde(default)]
    pub mcp_allow_full_chapter_read: bool,
    #[serde(default)]
    pub experimental_flags_acknowledged: bool,
    #[serde(default)]
    pub flag_skills_marketplace_live: bool,
    #[serde(default)]
    pub flag_community_github_skills: bool,
    #[serde(default)]
    pub flag_marketplace_portal_handshake: bool,
    #[serde(default)]
    pub flag_deep_link_skill_install: bool,
    #[serde(default)]
    pub flag_allow_http_builtin_browser: bool,
    #[serde(default)]
    pub flag_allow_http_plugin_browser: bool,
    #[serde(default)]
    pub flag_allow_http_plugins: bool,
    #[serde(default = "default_true")]
    pub flag_auto_snapshot_automation: bool,
    #[serde(default)]
    pub flag_cli_plugin_installer: bool,
    #[serde(default = "default_true")]
    pub wrangling_autocomplete_enabled: bool,
    #[serde(default)]
    pub flag_guided_new_project_wizard: bool,
    #[serde(default)]
    pub flag_zstd_project_compression: bool,
    #[serde(default)]
    pub flag_legacy_json_ao3proj: bool,
    #[serde(default)]
    pub flag_eff_format_preview: bool,
    #[serde(default)]
    pub flag_ao3_direct_upload: bool,
    #[serde(default)]
    pub custom_accent_hex: Option<String>,
    #[serde(default = "default_surface_tint")]
    pub custom_surface_tint: String,
    #[serde(default = "default_ui_texture")]
    pub ui_texture: String,
    #[serde(default = "default_ui_corner_style")]
    pub ui_corner_style: String,
    #[serde(default = "default_ui_density")]
    pub ui_density: String,
    #[serde(default = "default_ui_button_feel")]
    pub ui_button_feel: String,
    #[serde(default)]
    pub codex_enabled: bool,
    #[serde(default)]
    pub antigravity_enabled: bool,
    #[serde(default = "default_antigravity_execution_mode")]
    pub antigravity_execution_mode: String,
    #[serde(default)]
    pub codex_default_model: String,
    #[serde(default)]
    pub antigravity_default_model: String,
    #[serde(default = "default_antigravity_effort")]
    pub codex_default_effort: String,
    #[serde(default = "default_antigravity_effort")]
    pub antigravity_default_effort: String,
    #[serde(default)]
    pub antigravity_chromium_path: String,
    #[serde(default)]
    pub antigravity_show_thoughts: bool,
    #[serde(default = "default_true")]
    pub codex_auto_compact: bool,
    #[serde(default = "default_true")]
    pub antigravity_auto_compact: bool,
    #[serde(default = "default_auto_compact_threshold")]
    pub codex_auto_compact_threshold: u8,
    #[serde(default = "default_auto_compact_threshold")]
    pub antigravity_auto_compact_threshold: u8,
    #[serde(default)]
    pub editor_agent_panel_open: bool,
    #[serde(default = "default_ui_language")]
    pub ui_language: String,
    pub prose_font: String,
    pub code_font: String,
    pub prose_font_size: u32,
    pub preserve_tab_state: bool,
    #[serde(default = "default_context_menu_style")]
    pub context_menu_style: String,
    #[serde(default)]
    pub pinned_plugin_ids: Vec<String>,
    #[serde(default)]
    pub browser_disable_gif_render: bool,
    #[serde(default = "default_true")]
    pub browser_reject_oversized_images: bool,
    #[serde(default = "default_browser_max_image_download_mb")]
    pub browser_max_image_download_mb: u32,
    #[serde(default = "default_true")]
    pub browser_send_do_not_track: bool,
    #[serde(default)]
    pub browser_disable_javascript: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BrowserPreferences {
    pub disable_gif_render: bool,
    pub reject_oversized_images: bool,
    pub max_image_download_mb: u32,
    pub send_do_not_track: bool,
    pub disable_javascript: bool,
}

pub fn load_browser_preferences() -> BrowserPreferences {
    let prefs = UiPreferences::load();
    BrowserPreferences {
        disable_gif_render: prefs.browser_disable_gif_render,
        reject_oversized_images: prefs.browser_reject_oversized_images,
        max_image_download_mb: normalize_browser_max_image_mb(prefs.browser_max_image_download_mb),
        send_do_not_track: prefs.browser_send_do_not_track,
        disable_javascript: prefs.browser_disable_javascript,
    }
}

fn default_browser_max_image_download_mb() -> u32 {
    5
}

pub fn normalize_browser_max_image_mb(raw: u32) -> u32 {
    if raw == 0 {
        default_browser_max_image_download_mb()
    } else {
        raw.clamp(1, 100)
    }
}

fn default_ui_language() -> String {
    "en".to_string()
}

fn default_surface_tint() -> String {
    "neutral".to_string()
}

fn default_ui_texture() -> String {
    "none".to_string()
}

fn default_ui_corner_style() -> String {
    "editorial".to_string()
}

fn default_ui_density() -> String {
    "comfortable".to_string()
}

fn default_ui_button_feel() -> String {
    "standard".to_string()
}

fn default_antigravity_execution_mode() -> String {
    "safe-mode".to_string()
}

fn default_antigravity_effort() -> String {
    "medium".to_string()
}

fn default_mcp_chapter_read_limit() -> u32 {
    3
}

fn default_auto_compact_threshold() -> u8 {
    85
}

pub fn normalize_custom_accent_hex(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        return None;
    }
    let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(format!("#{}", hex.to_ascii_lowercase()))
    } else {
        None
    }
}

pub fn normalize_surface_tint(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "warm-paper" | "warm" => "warm-paper".to_string(),
        "slate-ink" | "slate" => "slate-ink".to_string(),
        "sage-mist" | "sage" => "sage-mist".to_string(),
        "midnight-plum" | "plum" => "midnight-plum".to_string(),
        _ => "neutral".to_string(),
    }
}

pub fn normalize_ui_texture(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "paper-grain" | "grain" => "paper-grain".to_string(),
        "linen-weave" | "linen" => "linen-weave".to_string(),
        "soft-matte" | "matte" => "soft-matte".to_string(),
        _ => "none".to_string(),
    }
}

pub fn normalize_ui_corner_style(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "sharp" => "sharp".to_string(),
        "rounded" => "rounded".to_string(),
        _ => "editorial".to_string(),
    }
}

pub fn normalize_ui_density(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "compact" => "compact".to_string(),
        "spacious" => "spacious".to_string(),
        _ => "comfortable".to_string(),
    }
}

pub fn normalize_ui_button_feel(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "flat" => "flat".to_string(),
        "tactile" => "tactile".to_string(),
        _ => "standard".to_string(),
    }
}

pub fn normalize_antigravity_execution_mode(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "full-power" | "full" => "full-power".to_string(),
        _ => "safe-mode".to_string(),
    }
}

pub fn normalize_antigravity_effort(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "low" => "low".to_string(),
        "high" => "high".to_string(),
        "xhigh" | "extra" => "xhigh".to_string(),
        _ => "medium".to_string(),
    }
}

fn normalize_ui_language(raw: &str) -> String {
    let trimmed = raw.trim();
    match trimmed.to_ascii_lowercase().as_str() {
        "fil-ph" | "fil" | "tl" | "taglish" => "fil-PH".to_string(),
        "en" | "en-us" | "en-gb" => "en".to_string(),
        _ if (2..=16).contains(&trimmed.len())
            && trimmed
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && !trimmed.starts_with('-')
            && !trimmed.ends_with('-') =>
        {
            trimmed.to_string()
        }
        _ => "en".to_string(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeStateDto {
    pub current_theme: String,
    pub skin_flavor: String,
    pub is_dark_mode: bool,
    pub is_oled_mode: bool,
    pub is_ao3_reversi: bool,
    pub is_material_you: bool,
    pub wallpaper_name: String,
    pub wallpaper_status: String,
    pub material_you_accent_hex: String,
    pub tokens: ThemeTokensDto,
    pub settings: AppSettingsDto,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UiPreferences {
    #[serde(default = "default_prose_font")]
    prose_font: String,
    #[serde(default = "default_code_font")]
    code_font: String,
    #[serde(default = "default_prose_font_size")]
    prose_font_size: u32,
    #[serde(default = "default_preserve_tab_state")]
    preserve_tab_state: bool,
    #[serde(default = "default_context_menu_style")]
    context_menu_style: String,
    #[serde(default)]
    pinned_plugin_ids: Vec<String>,
    #[serde(default = "default_ui_language")]
    ui_language: String,
    #[serde(default)]
    browser_disable_gif_render: bool,
    #[serde(default = "default_true")]
    browser_reject_oversized_images: bool,
    #[serde(default = "default_browser_max_image_download_mb")]
    browser_max_image_download_mb: u32,
    #[serde(default = "default_true")]
    browser_send_do_not_track: bool,
    #[serde(default)]
    browser_disable_javascript: bool,
}

fn default_prose_font() -> String {
    "Literata".to_string()
}

fn default_code_font() -> String {
    "IBM Plex Mono".to_string()
}

fn default_prose_font_size() -> u32 {
    16
}

fn default_preserve_tab_state() -> bool {
    true
}

fn default_true() -> bool {
    true
}

fn default_context_menu_style() -> String {
    "material-expressive".to_string()
}

fn normalize_context_menu_style(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "material-compact" | "compact" => "material-compact".to_string(),
        "material-tonal" | "tonal" => "material-tonal".to_string(),
        _ => "material-expressive".to_string(),
    }
}

fn normalize_pinned_plugin_ids(ids: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for raw in ids {
        let trimmed = raw.trim();
        if !trimmed.is_empty() && !out.iter().any(|existing: &String| existing == trimmed) {
            out.push(trimmed.to_string());
        }
    }
    out
}

impl Default for UiPreferences {
    fn default() -> Self {
        Self {
            prose_font: default_prose_font(),
            code_font: default_code_font(),
            prose_font_size: default_prose_font_size(),
            preserve_tab_state: default_preserve_tab_state(),
            context_menu_style: default_context_menu_style(),
            pinned_plugin_ids: Vec::new(),
            ui_language: default_ui_language(),
            browser_disable_gif_render: false,
            browser_reject_oversized_images: true,
            browser_max_image_download_mb: default_browser_max_image_download_mb(),
            browser_send_do_not_track: true,
            browser_disable_javascript: false,
        }
    }
}

impl UiPreferences {
    fn path() -> PathBuf {
        AppPaths::app_config_dir().join("ui_preferences.json")
    }

    fn load() -> Self {
        let path = Self::path();
        if let Ok(bytes) = fs::read(path) {
            if let Ok(prefs) = serde_json::from_slice::<Self>(&bytes) {
                return prefs;
            }
        }
        Self::default()
    }

    fn save(&self) -> AppResult<()> {
        let path = Self::path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_vec_pretty(self)?;
        fs::write(path, json)?;
        Ok(())
    }
}

fn parse_app_theme(raw: &str) -> AppResult<AppTheme> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "reversi" | "ao3reversi" | "ao3-reversi" | "system" => Ok(AppTheme::Ao3Reversi),
        "paper-light" | "light" => Ok(AppTheme::Light),
        "darker" | "oled" => Ok(AppTheme::Darker),
        "dark" => Ok(AppTheme::Dark),
        other => Err(AppError::Validation(format!(
            "Unsupported theme '{}'. Expected 'reversi', 'paper-light', 'darker', or 'dark'.",
            other
        ))),
    }
}

fn parse_skin_flavor(raw: &str) -> AppResult<SkinFlavor> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "ensemble" | "standardensemble" => Ok(SkinFlavor::StandardEnsemble),
        "materialyou" | "material-you" | "material_you" => Ok(SkinFlavor::MaterialYou),
        "kde" | "kdeui" => Ok(SkinFlavor::KdeUi),
        "qt" | "standardqt" => Ok(SkinFlavor::StandardQt),
        "custom" => Ok(SkinFlavor::Custom),
        other => Err(AppError::Validation(format!(
            "Unsupported skin flavor '{}'. Expected 'ensemble', 'materialyou', 'kde', or 'custom'.",
            other
        ))),
    }
}

fn theme_slug(tm: &ThemeManager) -> &'static str {
    match tm.current_theme() {
        AppTheme::Light => "paper-light",
        AppTheme::Darker => "darker",
        AppTheme::Ao3Reversi => "reversi",
        AppTheme::Dark => {
            if tm.is_material_you() {
                "dark"
            } else {
                "reversi"
            }
        }
    }
}

fn flavor_slug(flavor: SkinFlavor) -> &'static str {
    match flavor {
        SkinFlavor::MaterialYou => "materialyou",
        SkinFlavor::KdeUi => "kde",
        SkinFlavor::StandardQt => "qt",
        SkinFlavor::Custom => "custom",
        SkinFlavor::StandardEnsemble => "ensemble",
    }
}

fn srgb_channel_linear(c: u8) -> f64 {
    let s = (c as f64) / 255.0;
    if s <= 0.03928 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

fn relative_luminance(c: RgbColor) -> f64 {
    0.2126 * srgb_channel_linear(c.r)
        + 0.7152 * srgb_channel_linear(c.g)
        + 0.0722 * srgb_channel_linear(c.b)
}

fn contrast_ratio(a: RgbColor, b: RgbColor) -> f64 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

fn mix_rgb(a: RgbColor, b: RgbColor, t: f64) -> RgbColor {
    let clamped = t.clamp(0.0, 1.0);
    let r = ((a.r as f64) * (1.0 - clamped) + (b.r as f64) * clamped).round() as u8;
    let g = ((a.g as f64) * (1.0 - clamped) + (b.g as f64) * clamped).round() as u8;
    let bl = ((a.b as f64) * (1.0 - clamped) + (b.b as f64) * clamped).round() as u8;
    RgbColor::new(r, g, bl)
}

fn ensure_contrast_against(fg: RgbColor, bg: RgbColor, target_ratio: f64, lighten: bool) -> RgbColor {
    if contrast_ratio(fg, bg) >= target_ratio {
        return fg;
    }
    let anchor = if lighten {
        RgbColor::new(255, 255, 255)
    } else {
        RgbColor::new(15, 13, 14)
    };
    let mut lo = 0.0_f64;
    let mut hi = 1.0_f64;
    let mut best = anchor;
    for _ in 0..16 {
        let mid = (lo + hi) * 0.5;
        let candidate = mix_rgb(fg, anchor, mid);
        if contrast_ratio(candidate, bg) >= target_ratio {
            best = candidate;
            hi = mid;
        } else {
            lo = mid;
        }
    }
    best
}

fn pick_on_color(bg: RgbColor) -> RgbColor {
    let white = RgbColor::new(255, 255, 255);
    let dark = RgbColor::new(0x16, 0x13, 0x14);
    if contrast_ratio(white, bg) >= contrast_ratio(dark, bg) {
        white
    } else {
        dark
    }
}

fn reversi_tokens() -> ThemeTokensDto {
    ThemeTokensDto {
        theme_attribute: "reversi".to_string(),
        surface_base: "#141213".to_string(),
        surface_container: "#1e1b1c".to_string(),
        surface_container_high: "#272325".to_string(),
        surface_elevated: "#2f2a2c".to_string(),
        text_primary: "#efeae6".to_string(),
        text_secondary: "#b5aca7".to_string(),
        accent_primary: "#990000".to_string(),
        accent_primary_hover: "#b31b1b".to_string(),
        accent_on_primary: "#fff8f7".to_string(),
        accent_text: "#f07a7a".to_string(),
        accent_tonal_bg: "#421c1e".to_string(),
        accent_on_tonal: "#ffdad8".to_string(),
        border_subtle: "#363032".to_string(),
        border_outline: "#786e71".to_string(),
        focus_ring: "#f07a7a".to_string(),
        status_success: "#6ee7a0".to_string(),
        status_warning: "#fbbf4d".to_string(),
        status_danger: "#f87171".to_string(),
        elevation_overlay: "0 8px 24px rgba(0, 0, 0, 0.45)".to_string(),
    }
}

fn paper_light_tokens() -> ThemeTokensDto {
    ThemeTokensDto {
        theme_attribute: "paper-light".to_string(),
        surface_base: "#faf7f4".to_string(),
        surface_container: "#f1ebe5".to_string(),
        surface_container_high: "#e8dfd7".to_string(),
        surface_elevated: "#ffffff".to_string(),
        text_primary: "#1d191a".to_string(),
        text_secondary: "#5c5255".to_string(),
        accent_primary: "#990000".to_string(),
        accent_primary_hover: "#7a0000".to_string(),
        accent_on_primary: "#ffffff".to_string(),
        accent_text: "#990000".to_string(),
        accent_tonal_bg: "#f8e0df".to_string(),
        accent_on_tonal: "#6e0b0b".to_string(),
        border_subtle: "#ddd3cb".to_string(),
        border_outline: "#7a6f72".to_string(),
        focus_ring: "#990000".to_string(),
        status_success: "#157347".to_string(),
        status_warning: "#925400".to_string(),
        status_danger: "#b91c1c".to_string(),
        elevation_overlay: "0 8px 24px rgba(0, 0, 0, 0.14)".to_string(),
    }
}

fn darker_tokens() -> ThemeTokensDto {
    ThemeTokensDto {
        theme_attribute: "darker".to_string(),
        surface_base: "#000000".to_string(),
        surface_container: "#0a0a0c".to_string(),
        surface_container_high: "#141418".to_string(),
        surface_elevated: "#1c1c22".to_string(),
        text_primary: "#f4f1ee".to_string(),
        text_secondary: "#b0a8a4".to_string(),
        accent_primary: "#990000".to_string(),
        accent_primary_hover: "#b31b1b".to_string(),
        accent_on_primary: "#fff8f7".to_string(),
        accent_text: "#f07a7a".to_string(),
        accent_tonal_bg: "#3b1518".to_string(),
        accent_on_tonal: "#ffdad8".to_string(),
        border_subtle: "#24242b".to_string(),
        border_outline: "#726c70".to_string(),
        focus_ring: "#f07a7a".to_string(),
        status_success: "#6ee7a0".to_string(),
        status_warning: "#fbbf4d".to_string(),
        status_danger: "#f87171".to_string(),
        elevation_overlay: "0 8px 24px rgba(0, 0, 0, 0.65)".to_string(),
    }
}

fn apply_material_you_overrides(tokens: &mut ThemeTokensDto, seed: RgbColor, is_dark: bool) {
    let surface_container = RgbColor::from_css_str(&tokens.surface_container)
        .unwrap_or_else(|| if is_dark { RgbColor::new(0x1e, 0x1b, 0x1c) } else { RgbColor::new(0xf1, 0xeb, 0xe5) });
    let surface_base = RgbColor::from_css_str(&tokens.surface_base)
        .unwrap_or_else(|| if is_dark { RgbColor::new(0x14, 0x12, 0x13) } else { RgbColor::new(0xfa, 0xf7, 0xf4) });

    let mut accent_primary = if is_dark {
        ensure_contrast_against(seed, surface_base, 3.2, true)
    } else {
        ensure_contrast_against(seed, surface_base, 4.5, false)
    };
    let accent_on_primary = pick_on_color(accent_primary);
    let lighten_btn = relative_luminance(accent_on_primary) < 0.5;
    accent_primary = ensure_contrast_against(accent_primary, accent_on_primary, 4.6, lighten_btn);
    let hover_candidate = if is_dark {
        mix_rgb(accent_primary, RgbColor::new(255, 255, 255), 0.12)
    } else {
        mix_rgb(accent_primary, RgbColor::new(0, 0, 0), 0.14)
    };
    let accent_primary_hover =
        ensure_contrast_against(hover_candidate, accent_on_primary, 4.5, lighten_btn);

    let accent_text = ensure_contrast_against(seed, surface_container, 5.2, is_dark);

    let tonal_bg = if is_dark {
        mix_rgb(surface_container, seed, 0.24)
    } else {
        mix_rgb(RgbColor::new(255, 255, 255), seed, 0.18)
    };
    let on_tonal = ensure_contrast_against(seed, tonal_bg, 6.5, is_dark);

    tokens.accent_primary = accent_primary.to_hex();
    tokens.accent_primary_hover = accent_primary_hover.to_hex();
    tokens.accent_on_primary = accent_on_primary.to_hex();
    tokens.accent_text = accent_text.to_hex();
    tokens.accent_tonal_bg = tonal_bg.to_hex();
    tokens.accent_on_tonal = on_tonal.to_hex();
    tokens.focus_ring = accent_text.to_hex();
}

fn apply_surface_tint(tokens: &mut ThemeTokensDto, tint: &str, is_dark: bool, is_oled: bool) {
    let normalized = normalize_surface_tint(tint);
    if normalized == "neutral" {
        return;
    }
    let (target_hex, mix_amount) = match (normalized.as_str(), is_dark, is_oled) {
        ("warm-paper", true, true) => ("#16110e", 0.34),
        ("warm-paper", true, false) => ("#31251e", 0.24),
        ("warm-paper", false, _) => ("#ede0cc", 0.32),
        ("slate-ink", true, true) => ("#0d141d", 0.36),
        ("slate-ink", true, false) => ("#1e2938", 0.26),
        ("slate-ink", false, _) => ("#dce5f0", 0.30),
        ("sage-mist", true, true) => ("#0d1612", 0.36),
        ("sage-mist", true, false) => ("#1c2e26", 0.26),
        ("sage-mist", false, _) => ("#d9e8de", 0.30),
        ("midnight-plum", true, true) => ("#150e19", 0.36),
        ("midnight-plum", true, false) => ("#2d1f35", 0.26),
        ("midnight-plum", false, _) => ("#e7dcf0", 0.28),
        _ => return,
    };
    let Some(tint_rgb) = RgbColor::from_css_str(target_hex) else {
        return;
    };

    let tint_field = |current: &mut String, weight: f64| {
        if let Some(rgb) = RgbColor::from_css_str(current) {
            *current = mix_rgb(rgb, tint_rgb, weight).to_hex();
        }
    };
    tint_field(&mut tokens.surface_base, if is_oled { mix_amount * 0.45 } else { mix_amount });
    tint_field(&mut tokens.surface_container, mix_amount);
    tint_field(&mut tokens.surface_container_high, mix_amount * 0.95);
    if is_dark {
        tint_field(&mut tokens.surface_elevated, mix_amount * 0.9);
    }
    tint_field(&mut tokens.border_subtle, mix_amount * 1.15);

    if let (Some(base), Some(container), Some(fg), Some(sec), Some(outline)) = (
        RgbColor::from_css_str(&tokens.surface_base),
        RgbColor::from_css_str(&tokens.surface_container),
        RgbColor::from_css_str(&tokens.text_primary),
        RgbColor::from_css_str(&tokens.text_secondary),
        RgbColor::from_css_str(&tokens.border_outline),
    ) {
        let primary_safe = ensure_contrast_against(fg, base, 10.0, is_dark);
        let secondary_safe = ensure_contrast_against(sec, container, 4.8, is_dark);
        let outline_safe = ensure_contrast_against(outline, container, 3.1, is_dark);
        tokens.text_primary = primary_safe.to_hex();
        tokens.text_secondary = secondary_safe.to_hex();
        tokens.border_outline = outline_safe.to_hex();
    }
}

pub fn compute_tokens_for_options(
    theme_attr: &str,
    custom_accent_hex: Option<&str>,
    surface_tint: &str,
    material_you_seed: Option<RgbColor>,
) -> ThemeTokensDto {
    let (mut tokens, is_dark, is_oled) = match theme_attr {
        "paper-light" => (paper_light_tokens(), false, false),
        "darker" => (darker_tokens(), true, true),
        _ => (reversi_tokens(), true, false),
    };

    apply_surface_tint(&mut tokens, surface_tint, is_dark, is_oled);

    let accent_seed = normalize_custom_accent_hex(custom_accent_hex)
        .and_then(|hex| RgbColor::from_css_str(&hex))
        .or(material_you_seed);

    if let Some(seed) = accent_seed {
        apply_material_you_overrides(&mut tokens, seed, is_dark);
    }

    tokens
}

fn build_tokens(tm: &ThemeManager) -> ThemeTokensDto {
    let attr = match tm.current_theme() {
        AppTheme::Light => "paper-light",
        AppTheme::Darker => "darker",
        AppTheme::Ao3Reversi | AppTheme::Dark => "reversi",
    };
    let s = tm.settings();
    let mu_seed = if tm.is_material_you() {
        Some(tm.material_you_accent_color())
    } else {
        None
    };
    compute_tokens_for_options(
        attr,
        s.custom_accent_hex.as_deref(),
        &s.custom_surface_tint,
        mu_seed,
    )
}

fn build_theme_state(tm: &ThemeManager) -> ThemeStateDto {
    let prefs = UiPreferences::load();
    let s = tm.settings();
    let current_theme = theme_slug(tm).to_string();
    let skin_flavor = flavor_slug(tm.current_skin_flavor()).to_string();
    let tokens = build_tokens(tm);

    let material_you_accent_hex = if tm.is_material_you() {
        tm.material_you_accent_color().to_hex()
    } else {
        "#990000".to_string()
    };

    let wallpaper_status = if tm.is_material_you() {
        tm.wallpaper_status().to_string()
    } else if tm.is_ao3_reversi() {
        "AO3 Reversi editorial defaults".to_string()
    } else if tm.is_oled_mode() {
        "OLED Darker editorial defaults".to_string()
    } else if !tm.is_dark_mode() {
        "Paper Light editorial defaults".to_string()
    } else {
        tm.wallpaper_status().to_string()
    };

    ThemeStateDto {
        current_theme: current_theme.clone(),
        skin_flavor: skin_flavor.clone(),
        is_dark_mode: tm.is_dark_mode(),
        is_oled_mode: tm.is_oled_mode(),
        is_ao3_reversi: current_theme == "reversi",
        is_material_you: tm.is_material_you(),
        wallpaper_name: tm.wallpaper_name().to_string(),
        wallpaper_status,
        material_you_accent_hex,
        tokens,
        settings: AppSettingsDto {
            theme: current_theme,
            skin_flavor,
            gpu_acceleration: s.gpu_acceleration,
            auto_format_html: s.auto_format_html,
            hover_element_info: s.hover_element_info,
            highlight_errors: s.highlight_errors,
            hover_error_details: s.hover_error_details,
            mimic_ao3_body: s.mimic_ao3_body,
            allow_mcp_access: s.allow_mcp_access,
            allow_api_access: s.allow_api_access,
            local_llms_mcp_enabled: s.local_llms_mcp_enabled,
            mcp_enabled: s.mcp_enabled,
            mcp_warning_acknowledged: s.mcp_warning_acknowledged,
            mcp_access_mode: theme_mode_to_mcp(s.mcp_access_mode),
            mcp_allow_disk_reload: s.mcp_allow_disk_reload,
            mcp_require_chapter_revision: s.mcp_require_chapter_revision,
            mcp_http_enabled: s.mcp_http_enabled,
            mcp_chapter_read_limit: s.mcp_chapter_read_limit.clamp(1, 50),
            mcp_allow_full_chapter_read: s.mcp_allow_full_chapter_read,
            experimental_flags_acknowledged: s.experimental_flags_acknowledged,
            flag_skills_marketplace_live: s.flag_skills_marketplace_live,
            flag_community_github_skills: s.flag_community_github_skills,
            flag_marketplace_portal_handshake: s.flag_marketplace_portal_handshake,
            flag_deep_link_skill_install: s.flag_deep_link_skill_install,
            flag_allow_http_builtin_browser: s.flag_allow_http_builtin_browser,
            flag_allow_http_plugin_browser: s.flag_allow_http_plugin_browser,
            flag_allow_http_plugins: s.flag_allow_http_plugins,
            flag_auto_snapshot_automation: s.flag_auto_snapshot_automation,
            flag_cli_plugin_installer: s.flag_cli_plugin_installer,
            wrangling_autocomplete_enabled: s.wrangling_autocomplete_enabled,
            flag_guided_new_project_wizard: s.flag_guided_new_project_wizard,
            flag_zstd_project_compression: s.flag_zstd_project_compression,
            flag_legacy_json_ao3proj: s.flag_legacy_json_ao3proj,
            flag_eff_format_preview: s.flag_eff_format_preview,
            flag_ao3_direct_upload: s.flag_ao3_direct_upload,
            custom_accent_hex: normalize_custom_accent_hex(s.custom_accent_hex.as_deref()),
            custom_surface_tint: normalize_surface_tint(&s.custom_surface_tint),
            ui_texture: normalize_ui_texture(&s.ui_texture),
            ui_corner_style: normalize_ui_corner_style(&s.ui_corner_style),
            ui_density: normalize_ui_density(&s.ui_density),
            ui_button_feel: normalize_ui_button_feel(&s.ui_button_feel),
            codex_enabled: s.codex_enabled && s.allow_mcp_access,
            antigravity_enabled: s.antigravity_enabled && s.allow_mcp_access,
            antigravity_execution_mode: normalize_antigravity_execution_mode(
                &s.antigravity_execution_mode,
            ),
            codex_default_model: s.codex_default_model.trim().to_string(),
            antigravity_default_model: s.antigravity_default_model.trim().to_string(),
            codex_default_effort: normalize_antigravity_effort(&s.codex_default_effort),
            antigravity_default_effort: normalize_antigravity_effort(&s.antigravity_default_effort),
            antigravity_chromium_path: s.antigravity_chromium_path.trim().to_string(),
            antigravity_show_thoughts: s.antigravity_show_thoughts,
            codex_auto_compact: s.codex_auto_compact,
            antigravity_auto_compact: s.antigravity_auto_compact,
            codex_auto_compact_threshold: s.codex_auto_compact_threshold.clamp(60, 95),
            antigravity_auto_compact_threshold: s.antigravity_auto_compact_threshold.clamp(60, 95),
            editor_agent_panel_open: s.editor_agent_panel_open && s.allow_mcp_access && (s.antigravity_enabled || s.codex_enabled),
            ui_language: normalize_ui_language(&prefs.ui_language),
            prose_font: prefs.prose_font,
            code_font: prefs.code_font,
            prose_font_size: prefs.prose_font_size,
            preserve_tab_state: prefs.preserve_tab_state,
            context_menu_style: normalize_context_menu_style(&prefs.context_menu_style),
            pinned_plugin_ids: normalize_pinned_plugin_ids(&prefs.pinned_plugin_ids),
            browser_disable_gif_render: prefs.browser_disable_gif_render,
            browser_reject_oversized_images: prefs.browser_reject_oversized_images,
            browser_max_image_download_mb: normalize_browser_max_image_mb(
                prefs.browser_max_image_download_mb,
            ),
            browser_send_do_not_track: prefs.browser_send_do_not_track,
            browser_disable_javascript: prefs.browser_disable_javascript,
        },
    }
}

#[tauri::command]
pub fn get_theme_state() -> AppResult<ThemeStateDto> {
    let tm = ThemeManager::instance();
    Ok(build_theme_state(&tm))
}

#[tauri::command]
pub fn set_theme(theme: String) -> AppResult<ThemeStateDto> {
    let parsed = parse_app_theme(&theme)?;
    let mut tm = ThemeManager::instance();
    tm.set_theme(parsed);
    Ok(build_theme_state(&tm))
}

#[tauri::command]
pub fn set_skin_flavor(flavor: String) -> AppResult<ThemeStateDto> {
    let parsed = parse_skin_flavor(&flavor)?;
    let mut tm = ThemeManager::instance();
    tm.set_skin_flavor(parsed);
    Ok(build_theme_state(&tm))
}

#[tauri::command]
pub fn update_app_settings(
    settings: AppSettingsDto,
    state: State<'_, AppState>,
    app_handle: AppHandle,
) -> AppResult<ThemeStateDto> {
    let parsed_theme = parse_app_theme(&settings.theme)?;
    let parsed_flavor = parse_skin_flavor(&settings.skin_flavor)?;

    let clamped_font_size = settings.prose_font_size.clamp(12, 28);
    let prose_font = if settings.prose_font.trim().is_empty() {
        default_prose_font()
    } else {
        settings.prose_font.trim().to_string()
    };
    let code_font = if settings.code_font.trim().is_empty() {
        default_code_font()
    } else {
        settings.code_font.trim().to_string()
    };

    let prefs = UiPreferences {
        prose_font,
        code_font,
        prose_font_size: clamped_font_size,
        preserve_tab_state: settings.preserve_tab_state,
        context_menu_style: normalize_context_menu_style(&settings.context_menu_style),
        pinned_plugin_ids: normalize_pinned_plugin_ids(&settings.pinned_plugin_ids),
        ui_language: normalize_ui_language(&settings.ui_language),
        browser_disable_gif_render: settings.browser_disable_gif_render,
        browser_reject_oversized_images: settings.browser_reject_oversized_images,
        browser_max_image_download_mb: normalize_browser_max_image_mb(
            settings.browser_max_image_download_mb,
        ),
        browser_send_do_not_track: settings.browser_send_do_not_track,
        browser_disable_javascript: settings.browser_disable_javascript,
    };
    prefs.save()?;

    let (theme_state, updated_settings) = {
        let mut tm = ThemeManager::instance();
        tm.set_theme(parsed_theme);
        tm.set_skin_flavor(parsed_flavor);
        tm.update_settings(|s| {
            s.gpu_acceleration = settings.gpu_acceleration;
            s.auto_format_html = settings.auto_format_html;
            s.hover_element_info = settings.hover_element_info;
            s.highlight_errors = settings.highlight_errors;
            s.hover_error_details = settings.hover_error_details;
            s.mimic_ao3_body = settings.mimic_ao3_body;
            s.allow_mcp_access = settings.allow_mcp_access;
            s.allow_api_access = settings.allow_api_access;
            s.local_llms_mcp_enabled = settings.local_llms_mcp_enabled;
            s.mcp_enabled = settings.allow_mcp_access;
            s.mcp_warning_acknowledged = if settings.allow_mcp_access {
                settings.mcp_warning_acknowledged
            } else {
                false
            };
            s.mcp_access_mode = mcp_mode_to_theme(settings.mcp_access_mode);
            s.mcp_allow_disk_reload = settings.mcp_allow_disk_reload;
            s.mcp_require_chapter_revision = settings.mcp_require_chapter_revision;
            s.mcp_http_enabled = settings.mcp_http_enabled;
            s.mcp_chapter_read_limit = settings.mcp_chapter_read_limit.clamp(1, 50);
            s.mcp_allow_full_chapter_read = settings.mcp_allow_full_chapter_read;
            s.experimental_flags_acknowledged = settings.experimental_flags_acknowledged;
            s.flag_skills_marketplace_live = settings.flag_skills_marketplace_live;
            s.flag_community_github_skills = settings.flag_community_github_skills;
            s.flag_marketplace_portal_handshake = settings.flag_marketplace_portal_handshake;
            s.flag_deep_link_skill_install = settings.flag_deep_link_skill_install;
            s.flag_allow_http_builtin_browser = settings.flag_allow_http_builtin_browser;
            s.flag_allow_http_plugin_browser = settings.flag_allow_http_plugin_browser;
            s.flag_allow_http_plugins = settings.flag_allow_http_plugins;
            s.flag_auto_snapshot_automation = settings.flag_auto_snapshot_automation;
            s.flag_cli_plugin_installer = settings.flag_cli_plugin_installer;
            s.wrangling_autocomplete_enabled = settings.wrangling_autocomplete_enabled;
            s.flag_guided_new_project_wizard = settings.flag_guided_new_project_wizard;
            s.flag_zstd_project_compression = settings.flag_zstd_project_compression;
            s.flag_legacy_json_ao3proj = settings.flag_legacy_json_ao3proj;
            s.flag_eff_format_preview = settings.flag_eff_format_preview;
            s.flag_ao3_direct_upload = settings.flag_ao3_direct_upload;
            s.custom_accent_hex = normalize_custom_accent_hex(settings.custom_accent_hex.as_deref());
            s.custom_surface_tint = normalize_surface_tint(&settings.custom_surface_tint);
            s.ui_texture = normalize_ui_texture(&settings.ui_texture);
            s.ui_corner_style = normalize_ui_corner_style(&settings.ui_corner_style);
            s.ui_density = normalize_ui_density(&settings.ui_density);
            s.ui_button_feel = normalize_ui_button_feel(&settings.ui_button_feel);
            s.antigravity_execution_mode =
                normalize_antigravity_execution_mode(&settings.antigravity_execution_mode);
            s.codex_default_model = settings.codex_default_model.trim().to_string();
            s.antigravity_default_model = settings.antigravity_default_model.trim().to_string();
            s.codex_default_effort =
                normalize_antigravity_effort(&settings.codex_default_effort);
            s.antigravity_default_effort =
                normalize_antigravity_effort(&settings.antigravity_default_effort);
            s.antigravity_chromium_path = settings.antigravity_chromium_path.trim().to_string();
            s.antigravity_show_thoughts = settings.antigravity_show_thoughts;
            s.codex_auto_compact = settings.codex_auto_compact;
            s.antigravity_auto_compact = settings.antigravity_auto_compact;
            s.codex_auto_compact_threshold = settings.codex_auto_compact_threshold.clamp(60, 95);
            s.antigravity_auto_compact_threshold = settings.antigravity_auto_compact_threshold.clamp(60, 95);
            if !settings.allow_mcp_access {
                s.codex_enabled = false;
                s.antigravity_enabled = false;
                s.editor_agent_panel_open = false;
            } else {
                s.codex_enabled = settings.codex_enabled && s.codex_enabled;
                s.antigravity_enabled = settings.antigravity_enabled && s.antigravity_enabled;
                s.editor_agent_panel_open = settings.editor_agent_panel_open && (s.antigravity_enabled || s.codex_enabled);
            }
        });

        (build_theme_state(&tm), tm.settings().clone())
    };

    sync_mcp_runtime_from_settings(&state, &app_handle, &updated_settings);
    state.agent_probe_cache.invalidate_all();
    crate::commands::browser::emit_theme_to_browser_chromes(&app_handle, &state, &theme_state);
    Ok(theme_state)
}

#[tauri::command]
pub fn reset_app_settings(
    state: State<'_, AppState>,
    app_handle: AppHandle,
) -> AppResult<ThemeStateDto> {
    UiPreferences::default().save()?;

    let defaults = AppSettings::default();
    let (theme_state, updated_settings) = {
        let mut tm = ThemeManager::instance();
        tm.set_theme(AppTheme::Ao3Reversi);
        tm.set_skin_flavor(SkinFlavor::StandardEnsemble);
        tm.update_settings(|s| {
            s.gpu_acceleration = defaults.gpu_acceleration;
            s.auto_format_html = defaults.auto_format_html;
            s.hover_element_info = defaults.hover_element_info;
            s.highlight_errors = defaults.highlight_errors;
            s.hover_error_details = defaults.hover_error_details;
            s.mimic_ao3_body = defaults.mimic_ao3_body;
            s.allow_mcp_access = defaults.allow_mcp_access;
            s.allow_api_access = defaults.allow_api_access;
            s.local_llms_mcp_enabled = defaults.local_llms_mcp_enabled;
            s.mcp_enabled = defaults.mcp_enabled;
            s.mcp_warning_acknowledged = defaults.mcp_warning_acknowledged;
            s.mcp_access_mode = defaults.mcp_access_mode;
            s.mcp_allow_disk_reload = defaults.mcp_allow_disk_reload;
            s.mcp_require_chapter_revision = defaults.mcp_require_chapter_revision;
            s.mcp_http_enabled = defaults.mcp_http_enabled;
            s.mcp_chapter_read_limit = defaults.mcp_chapter_read_limit;
            s.mcp_allow_full_chapter_read = defaults.mcp_allow_full_chapter_read;
            s.experimental_flags_acknowledged = defaults.experimental_flags_acknowledged;
            s.flag_skills_marketplace_live = defaults.flag_skills_marketplace_live;
            s.flag_community_github_skills = defaults.flag_community_github_skills;
            s.flag_marketplace_portal_handshake = defaults.flag_marketplace_portal_handshake;
            s.flag_deep_link_skill_install = defaults.flag_deep_link_skill_install;
            s.flag_allow_http_builtin_browser = defaults.flag_allow_http_builtin_browser;
            s.flag_allow_http_plugin_browser = defaults.flag_allow_http_plugin_browser;
            s.flag_allow_http_plugins = defaults.flag_allow_http_plugins;
            s.flag_auto_snapshot_automation = defaults.flag_auto_snapshot_automation;
            s.flag_cli_plugin_installer = defaults.flag_cli_plugin_installer;
            s.wrangling_autocomplete_enabled = defaults.wrangling_autocomplete_enabled;
            s.flag_guided_new_project_wizard = defaults.flag_guided_new_project_wizard;
            s.flag_zstd_project_compression = defaults.flag_zstd_project_compression;
            s.flag_legacy_json_ao3proj = defaults.flag_legacy_json_ao3proj;
            s.flag_eff_format_preview = defaults.flag_eff_format_preview;
            s.flag_ao3_direct_upload = defaults.flag_ao3_direct_upload;
            s.custom_accent_hex = defaults.custom_accent_hex.clone();
            s.custom_surface_tint = defaults.custom_surface_tint.clone();
            s.ui_texture = defaults.ui_texture.clone();
            s.ui_corner_style = defaults.ui_corner_style.clone();
            s.ui_density = defaults.ui_density.clone();
            s.ui_button_feel = defaults.ui_button_feel.clone();
            s.codex_enabled = false;
            s.antigravity_enabled = false;
            s.antigravity_execution_mode = defaults.antigravity_execution_mode.clone();
            s.codex_default_model = String::new();
            s.antigravity_default_model = String::new();
            s.codex_default_effort = defaults.codex_default_effort.clone();
            s.antigravity_default_effort = defaults.antigravity_default_effort.clone();
            s.antigravity_chromium_path = String::new();
            s.antigravity_show_thoughts = defaults.antigravity_show_thoughts;
            s.codex_auto_compact = defaults.codex_auto_compact;
            s.antigravity_auto_compact = defaults.antigravity_auto_compact;
            s.codex_auto_compact_threshold = defaults.codex_auto_compact_threshold;
            s.antigravity_auto_compact_threshold = defaults.antigravity_auto_compact_threshold;
            s.editor_agent_panel_open = false;
        });

        (build_theme_state(&tm), tm.settings().clone())
    };

    sync_mcp_runtime_from_settings(&state, &app_handle, &updated_settings);
    state.agent_probe_cache.invalidate_all();
    crate::commands::browser::emit_theme_to_browser_chromes(&app_handle, &state, &theme_state);
    Ok(theme_state)
}

#[tauri::command]
pub async fn rescan_wallpaper_color() -> AppResult<ThemeStateDto> {
    tokio::task::spawn_blocking(|| {
        let mut tm = ThemeManager::instance();
        tm.rescan_wallpaper_color();
        build_theme_state(&tm)
    })
    .await
    .map_err(|e| AppError::Project(format!("Wallpaper scan task failed: {}", e)))
}

pub(crate) fn build_current_theme_state(tm: &ThemeManager) -> ThemeStateDto {
    build_theme_state(tm)
}
