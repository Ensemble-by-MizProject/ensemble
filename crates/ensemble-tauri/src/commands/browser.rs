use crate::commands::net::{
    build_webview_status_dto, classify_ao3_page_kind, emit_webview_status,
    is_allowed_ao3_navigation_with_http, is_ao3_host, validate_ao3_url_with_http,
    Ao3HtmlPreviewDto,
};
use crate::commands::theme::ThemeStateDto;
use crate::error::{AppError, AppResult};
use crate::state::{AppState, BrowserSessionState};
use crate::tls_inspect::{inspect_https_certificate, SslCertificateInfoDto};
use ensemble_plugin_engine::analyze_url_security;
use reqwest::header::{LOCATION, REFRESH};
use reqwest::redirect::Policy;
use reqwest::StatusCode;
use serde::Serialize;
use std::time::Duration;
use tauri::webview::{DownloadEvent, PageLoadEvent, WebviewBuilder};
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, State, WebviewUrl, Window,
    WindowBuilder, WindowEvent,
};
use url::Url;
use uuid::Uuid;

pub const BUILTIN_AO3_SESSION_ID: &str = "builtin-ao3";
pub const AO3_WINDOW_LABEL: &str = "ao3-browser-win";
pub const AO3_CHROME_LABEL: &str = "ao3-chrome";
pub const AO3_WEBVIEW_LABEL: &str = "ao3-browser";
pub const DEFAULT_CHROME_HEIGHT: f64 = 46.0;
const MIN_CHROME_HEIGHT: f64 = 46.0;
const MAX_CHROME_HEIGHT: f64 = 520.0;

const DNT_INIT_SCRIPT: &str = r#"(() => {
  try {
    Object.defineProperty(navigator, 'doNotTrack', {
      get: function() { return '1'; },
      configurable: true
    });
  } catch (_) {}
  try {
    Object.defineProperty(window, 'doNotTrack', {
      get: function() { return '1'; },
      configurable: true
    });
  } catch (_) {}
})();"#;

const IMAGE_EXTENSIONS: &[&str] = &[
    "gif", "png", "jpg", "jpeg", "webp", "avif", "bmp", "ico", "svg", "tif", "tiff", "jfif",
];

fn path_or_url_has_ext(url: &Url, destination: &std::path::Path, allowed: &[&str]) -> bool {
    if let Some(ext) = destination.extension().and_then(|e| e.to_str()) {
        if allowed.iter().any(|a| ext.eq_ignore_ascii_case(a)) {
            return true;
        }
    }
    if let Some(last) = url.path_segments().and_then(|mut s| s.next_back()) {
        if let Some((_, ext)) = last.rsplit_once('.') {
            if allowed.iter().any(|a| ext.eq_ignore_ascii_case(a)) {
                return true;
            }
        }
    }
    false
}

pub fn is_gif_download_target(url: &Url, destination: &std::path::Path) -> bool {
    if url.scheme() == "data" {
        let lower = url.as_str().to_ascii_lowercase();
        if lower.starts_with("data:image/gif") {
            return true;
        }
    }
    path_or_url_has_ext(url, destination, &["gif"])
}

pub fn is_image_download_target(url: &Url, destination: &std::path::Path) -> bool {
    if url.scheme() == "data" {
        let lower = url.as_str().to_ascii_lowercase();
        if lower.starts_with("data:image/") {
            return true;
        }
    }
    path_or_url_has_ext(url, destination, IMAGE_EXTENSIONS)
}

pub fn build_browser_media_guard_script(
    disable_gif: bool,
    reject_oversized: bool,
    max_image_mb: u32,
) -> Option<String> {
    if !disable_gif && !reject_oversized {
        return None;
    }
    let clamped_mb = crate::commands::theme::normalize_browser_max_image_mb(max_image_mb);
    let max_bytes: u64 = (clamped_mb as u64) * 1024 * 1024;
    Some(format!(
        r#"(() => {{
  const DISABLE_GIF = {disable_gif};
  const REJECT_OVERSIZED = {reject_oversized};
  const MAX_BYTES = {max_bytes};
  const MAX_MB = {clamped_mb};

  function isGifRef(raw) {{
    if (!raw || typeof raw !== 'string') return false;
    const trimmed = raw.trim().toLowerCase();
    if (trimmed.startsWith('data:image/gif')) return true;
    const clean = trimmed.split('#')[0].split('?')[0];
    return clean.endsWith('.gif');
  }}

  function blockGifEl(el) {{
    if (!el || el.nodeType !== 1) return;
    if (el.tagName === 'IMG') {{
      const src = el.getAttribute('src') || '';
      const srcset = el.getAttribute('srcset') || '';
      if (isGifRef(src) || isGifRef(srcset)) {{
        el.removeAttribute('src');
        el.removeAttribute('srcset');
        el.setAttribute('data-ensemble-gif-blocked', 'true');
        if (!el.getAttribute('alt')) el.setAttribute('alt', '[GIF blocked]');
      }}
    }} else if (el.tagName === 'SOURCE') {{
      const type = (el.getAttribute('type') || '').toLowerCase();
      const srcset = el.getAttribute('srcset') || '';
      if (type.includes('image/gif') || isGifRef(srcset)) {{
        el.removeAttribute('srcset');
        el.setAttribute('data-ensemble-gif-blocked', 'true');
      }}
    }}
    const bg = el.style && el.style.backgroundImage ? el.style.backgroundImage : '';
    if (bg && bg.toLowerCase().includes('.gif')) {{
      el.style.backgroundImage = 'none';
      el.setAttribute('data-ensemble-gif-blocked', 'true');
    }}
  }}

  function blockOversizedUrl(targetUrl) {{
    if (!targetUrl) return;
    document.querySelectorAll('img').forEach((img) => {{
      const current = img.currentSrc || img.getAttribute('src') || '';
      if (current === targetUrl) {{
        img.removeAttribute('src');
        img.removeAttribute('srcset');
        img.setAttribute('data-ensemble-image-blocked', 'true');
        img.setAttribute('alt', '[Image blocked: exceeds ' + MAX_MB + ' MB limit]');
      }}
    }});
  }}

  function installGuards() {{
    if (DISABLE_GIF) {{
      try {{
        const style = document.createElement('style');
        style.setAttribute('data-ensemble-media-guard', 'gif');
        style.textContent = 'img[src*=".gif" i], img[srcset*=".gif" i], img[src^="data:image/gif" i], picture source[type="image/gif" i] {{ display: none !important; visibility: hidden !important; }}';
        (document.head || document.documentElement).appendChild(style);
      }} catch (_) {{}}
      try {{
        document.querySelectorAll('img, source, [style*=".gif" i]').forEach(blockGifEl);
        const obs = new MutationObserver((mutations) => {{
          for (const m of mutations) {{
            if (m.type === 'attributes') blockGifEl(m.target);
            for (const n of m.addedNodes) {{
              if (n.nodeType === 1) {{
                blockGifEl(n);
                if (n.querySelectorAll) {{
                  n.querySelectorAll('img, source, [style*=".gif" i]').forEach(blockGifEl);
                }}
              }}
            }}
          }}
        }});
        obs.observe(document.documentElement, {{ childList: true, subtree: true, attributes: true, attributeFilter: ['src', 'srcset', 'style'] }});
      }} catch (_) {{}}
    }}

    if (REJECT_OVERSIZED && typeof PerformanceObserver !== 'undefined') {{
      try {{
        const checkEntry = (entry) => {{
          if (!entry || entry.initiatorType !== 'img') return;
          const size = Math.max(entry.encodedBodySize || 0, entry.decodedBodySize || 0, entry.transferSize || 0);
          if (size > MAX_BYTES) blockOversizedUrl(entry.name);
        }};
        const po = new PerformanceObserver((list) => {{
          for (const entry of list.getEntries()) checkEntry(entry);
        }});
        po.observe({{ type: 'resource', buffered: true }});
      }} catch (_) {{}}
    }}
  }}

  if (REJECT_OVERSIZED && typeof window.fetch === 'function') {{
    try {{
      const origFetch = window.fetch.bind(window);
      window.fetch = async (...args) => {{
        const res = await origFetch(...args);
        try {{
          const ct = (res.headers.get('content-type') || '').toLowerCase();
          const cl = Number(res.headers.get('content-length') || '0');
          if (ct.startsWith('image/') && cl > MAX_BYTES) {{
            throw new Error('Blocked image response exceeding ' + MAX_MB + ' MB limit');
          }}
        }} catch (e) {{
          if (e && String(e.message || '').includes('Blocked image response')) throw e;
        }}
        return res;
      }};
    }} catch (_) {{}}
  }}

  if (document.readyState === 'loading') {{
    document.addEventListener('DOMContentLoaded', installGuards, {{ once: true }});
  }} else {{
    installGuards();
  }}
}})();"#,
        disable_gif = if disable_gif { "true" } else { "false" },
        reject_oversized = if reject_oversized { "true" } else { "false" },
        max_bytes = max_bytes,
        clamped_mb = clamped_mb,
    ))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserSessionStatusDto {
    pub session_id: String,
    pub is_open: bool,
    pub source_kind: String,
    pub source_plugin_id: Option<String>,
    pub source_plugin_name: Option<String>,
    pub url: String,
    pub title: String,
    pub allowed_host: Option<String>,
    pub no_redirect: bool,
    pub javascript_enabled: bool,
    pub send_do_not_track: bool,
    pub last_blocked_navigation: Option<String>,
    pub ssl_info: Option<SslCertificateInfoDto>,
    pub page_kind: String,
    pub can_import_work: bool,
    pub can_import_skin: bool,
    pub suggest_entire_work: bool,
    pub has_captured_download: bool,
    pub captured_download_filename: Option<String>,
    pub captured_download_preview: Option<Ao3HtmlPreviewDto>,
}

pub fn sanitize_plugin_session_slug(plugin_id: &str) -> String {
    let slug: String = plugin_id
        .trim()
        .chars()
        .map(|c| {
            let lower = c.to_ascii_lowercase();
            if lower.is_ascii_alphanumeric() || lower == '_' || lower == '-' {
                lower
            } else {
                '_'
            }
        })
        .take(48)
        .collect();
    let trimmed = slug.trim_matches(|c| c == '_' || c == '-');
    if trimmed.is_empty() {
        "plugin".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn plugin_session_id(plugin_id: &str) -> String {
    format!("plugin:{}", sanitize_plugin_session_slug(plugin_id))
}

fn validate_plugin_url(
    url: &Url,
    allowed_host: Option<&str>,
    allow_http: bool,
) -> Result<(), String> {
    let scheme = url.scheme();
    let scheme_allowed = scheme == "https" || (allow_http && scheme == "http");
    if !scheme_allowed {
        return Err(format!(
            "Blocked non-HTTPS navigation to scheme '{}'.",
            scheme
        ));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("Blocked URL containing embedded user credentials.".to_string());
    }
    let Some(host) = url.host_str() else {
        return Err("Blocked URL without a valid host.".to_string());
    };
    let analysis = analyze_url_security(url.as_str());
    if analysis.has_homograph_or_non_ascii {
        return Err(format!(
            "Blocked deceptive Unicode/homograph host: {}",
            analysis.character_id_representation
        ));
    }
    if analysis.is_punycode_idn {
        return Err(format!(
            "Blocked Punycode/IDN host in plugin browser: {}",
            host
        ));
    }
    if let Some(summary) = analysis.violation_summary {
        return Err(format!("Blocked URL by security check: {}", summary));
    }
    if let Some(expected) = allowed_host {
        if !host.eq_ignore_ascii_case(expected) {
            return Err(format!(
                "Blocked cross-origin navigation to '{}' (session locked to '{}').",
                host, expected
            ));
        }
    }
    Ok(())
}

pub async fn preflight_plugin_no_redirect(
    url: &Url,
    send_dnt: bool,
    allow_http: bool,
) -> AppResult<()> {
    let client = reqwest::Client::builder()
        .redirect(Policy::none())
        .https_only(!allow_http)
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| AppError::Network(format!("Failed to initialize preflight client: {}", e)))?;

    let mut req = client.get(url.clone());
    if send_dnt {
        req = req.header("DNT", "1");
    }

    let resp = req
        .send()
        .await
        .map_err(|e| AppError::Network(format!("Preflight request failed: {}", e)))?;

    let status = resp.status();
    if status.is_redirection() && status != StatusCode::NOT_MODIFIED {
        let loc = resp
            .headers()
            .get(LOCATION)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("(unspecified)");
        return Err(AppError::Validation(format!(
            "Blocked HTTP {} redirect to '{}' (zero-redirect policy enforced).",
            status.as_u16(),
            loc
        )));
    }
    if resp.headers().contains_key(LOCATION) {
        let loc = resp
            .headers()
            .get(LOCATION)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("(unspecified)");
        return Err(AppError::Validation(format!(
            "Blocked response containing Location header pointing to '{}'.",
            loc
        )));
    }
    if resp.headers().contains_key(REFRESH) {
        return Err(AppError::Validation(
            "Blocked response containing Refresh redirect header.".to_string(),
        ));
    }

    Ok(())
}

pub async fn preflight_plugin_https_no_redirect(url: &Url, send_dnt: bool) -> AppResult<()> {
    preflight_plugin_no_redirect(url, send_dnt, false).await
}

fn default_session_dto(session_id: &str) -> BrowserSessionStatusDto {
    let is_builtin = session_id == BUILTIN_AO3_SESSION_ID;
    let prefs = crate::commands::theme::load_browser_preferences();
    BrowserSessionStatusDto {
        session_id: session_id.to_string(),
        is_open: false,
        source_kind: if is_builtin { "builtin" } else { "plugin" }.to_string(),
        source_plugin_id: None,
        source_plugin_name: None,
        url: String::new(),
        title: if is_builtin {
            "Archive of Our Own".to_string()
        } else {
            "Plugin Browser Session".to_string()
        },
        allowed_host: None,
        no_redirect: !is_builtin,
        javascript_enabled: is_builtin && !prefs.disable_javascript,
        send_do_not_track: prefs.send_do_not_track,
        last_blocked_navigation: None,
        ssl_info: None,
        page_kind: "other".to_string(),
        can_import_work: false,
        can_import_skin: false,
        suggest_entire_work: false,
        has_captured_download: false,
        captured_download_filename: None,
        captured_download_preview: None,
    }
}

pub fn build_session_status_dto(state: &AppState, session_id: &str) -> BrowserSessionStatusDto {
    let session_opt = state.browser_sessions.lock().get(session_id).cloned();
    if session_id == BUILTIN_AO3_SESSION_ID {
        let ao3_dto = {
            let guard = state.ao3_webview.lock();
            build_webview_status_dto(&guard)
        };
        let (is_open, url, title, js_on, dnt_on, last_blocked, ssl_info) = match session_opt {
            Some(s) => (
                s.is_open || ao3_dto.is_open,
                if !s.url.is_empty() { s.url } else { ao3_dto.url },
                if !s.title.is_empty() { s.title } else { ao3_dto.title },
                s.javascript_enabled,
                s.send_do_not_track,
                s.last_blocked_navigation,
                s.ssl_info,
            ),
            None => (
                ao3_dto.is_open,
                ao3_dto.url,
                ao3_dto.title,
                true,
                true,
                None,
                None,
            ),
        };
        let (page_kind, can_import_work, can_import_skin, suggest_entire_work) =
            classify_ao3_page_kind(&url);
        return BrowserSessionStatusDto {
            session_id: BUILTIN_AO3_SESSION_ID.to_string(),
            is_open,
            source_kind: "builtin".to_string(),
            source_plugin_id: None,
            source_plugin_name: None,
            url,
            title,
            allowed_host: None,
            no_redirect: false,
            javascript_enabled: js_on,
            send_do_not_track: dnt_on,
            last_blocked_navigation: last_blocked,
            ssl_info,
            page_kind: page_kind.to_string(),
            can_import_work,
            can_import_skin,
            suggest_entire_work,
            has_captured_download: ao3_dto.has_captured_download,
            captured_download_filename: ao3_dto.captured_download_filename,
            captured_download_preview: ao3_dto.captured_download_preview,
        };
    }

    let Some(s) = session_opt else {
        return default_session_dto(session_id);
    };

    BrowserSessionStatusDto {
        session_id: s.session_id,
        is_open: s.is_open,
        source_kind: s.source_kind,
        source_plugin_id: s.source_plugin_id,
        source_plugin_name: s.source_plugin_name,
        url: s.url,
        title: s.title,
        allowed_host: s.allowed_host,
        no_redirect: s.no_redirect,
        javascript_enabled: s.javascript_enabled,
        send_do_not_track: s.send_do_not_track,
        last_blocked_navigation: s.last_blocked_navigation,
        ssl_info: s.ssl_info,
        page_kind: "other".to_string(),
        can_import_work: false,
        can_import_skin: false,
        suggest_entire_work: false,
        has_captured_download: false,
        captured_download_filename: None,
        captured_download_preview: None,
    }
}

pub fn emit_session_updated(app: &AppHandle, state: &AppState, session_id: &str) {
    let dto = build_session_status_dto(state, session_id);
    let _ = app.emit_to("main", "browser-session-updated", dto.clone());

    let chrome_label = state
        .browser_sessions
        .lock()
        .get(session_id)
        .map(|s| s.chrome_label.clone())
        .or_else(|| {
            if session_id == BUILTIN_AO3_SESSION_ID {
                Some(AO3_CHROME_LABEL.to_string())
            } else {
                None
            }
        });
    if let Some(label) = chrome_label {
        let _ = app.emit_to(&label, "browser-session-updated", dto);
    }

    if session_id == BUILTIN_AO3_SESSION_ID {
        let legacy = {
            let guard = state.ao3_webview.lock();
            build_webview_status_dto(&guard)
        };
        emit_webview_status(app, &legacy);
    }
}

pub(crate) fn record_blocked_navigation(app: &AppHandle, state: &AppState, session_id: &str, message: &str) {
    if let Some(session) = state.browser_sessions.lock().get_mut(session_id) {
        session.last_blocked_navigation = Some(message.to_string());
    }
    emit_session_updated(app, state, session_id);
}

pub(crate) fn emit_theme_to_browser_chromes(
    app: &AppHandle,
    state: &AppState,
    theme: &ThemeStateDto,
) {
    let _ = app.emit_to(AO3_CHROME_LABEL, "theme-updated", theme.clone());
    let labels: Vec<String> = state
        .browser_sessions
        .lock()
        .values()
        .map(|s| s.chrome_label.clone())
        .filter(|l| l != AO3_CHROME_LABEL)
        .collect();
    for label in labels {
        let _ = app.emit_to(&label, "theme-updated", theme.clone());
    }
}

fn attach_resize_handler(parent_win: &Window, app: AppHandle, session_id: String) {
    let win_for_events = parent_win.clone();
    parent_win.on_window_event(move |event| match event {
        WindowEvent::Resized(size) => {
            let scale = win_for_events.scale_factor().unwrap_or(1.0);
            let logical = size.to_logical::<f64>(scale);
            let w = logical.width.max(300.0);
            let h = logical.height.max(160.0);
            let st = app.state::<AppState>();
            let (chrome_label, content_label, chrome_h) = {
                let sessions = st.browser_sessions.lock();
                match sessions.get(&session_id) {
                    Some(s) => (
                        s.chrome_label.clone(),
                        s.content_label.clone(),
                        s.chrome_height.clamp(MIN_CHROME_HEIGHT, MAX_CHROME_HEIGHT),
                    ),
                    None => return,
                }
            };
            if let Some(chrome_wv) = app.get_webview(&chrome_label) {
                let _ = chrome_wv.set_position(LogicalPosition::new(0.0, 0.0));
                let _ = chrome_wv.set_size(LogicalSize::new(w, chrome_h));
            }
            if let Some(content_wv) = app.get_webview(&content_label) {
                let _ = content_wv.set_position(LogicalPosition::new(0.0, chrome_h));
                let _ = content_wv.set_size(LogicalSize::new(w, (h - chrome_h).max(60.0)));
            }
        }
        WindowEvent::Destroyed => {
            let st = app.state::<AppState>();
            if let Some(s) = st.browser_sessions.lock().get_mut(&session_id) {
                s.is_open = false;
            }
            if session_id == BUILTIN_AO3_SESSION_ID {
                let mut guard = st.ao3_webview.lock();
                guard.is_open = false;
                guard.pending_downloads.clear();
            }
            emit_session_updated(&app, &st, &session_id);
        }
        _ => {}
    });
}

fn attach_content_webview(
    parent_win: &Window,
    session: &BrowserSessionState,
    target_url: Url,
    app: &AppHandle,
    width: f64,
    height: f64,
) -> AppResult<()> {
    let is_builtin = session.source_kind == "builtin";
    let sid_for_nav = session.session_id.clone();
    let sid_for_load = session.session_id.clone();
    let sid_for_title = session.session_id.clone();
    let allowed_host = session.allowed_host.clone();
    let app_for_nav = app.clone();
    let app_for_load = app.clone();
    let app_for_title = app.clone();

    let mut content_builder =
        WebviewBuilder::new(session.content_label.clone(), WebviewUrl::External(target_url));

    if !session.javascript_enabled {
        content_builder = content_builder.disable_javascript();
    }
    if session.send_do_not_track {
        content_builder = content_builder.initialization_script_for_all_frames(DNT_INIT_SCRIPT);
    }
    let browser_prefs = crate::commands::theme::load_browser_preferences();
    if session.javascript_enabled {
        if let Some(media_guard_script) = build_browser_media_guard_script(
            browser_prefs.disable_gif_render,
            browser_prefs.reject_oversized_images,
            browser_prefs.max_image_download_mb,
        ) {
            content_builder =
                content_builder.initialization_script_for_all_frames(&media_guard_script);
        }
    }

    content_builder = content_builder
        .on_navigation(move |url| {
            let settings = ensemble_theme::AppSettings::load();
            if is_builtin {
                let allowed = is_allowed_ao3_navigation_with_http(
                    url,
                    settings.flag_allow_http_builtin_browser,
                );
                if !allowed {
                    let st = app_for_nav.state::<AppState>();
                    record_blocked_navigation(
                        &app_for_nav,
                        &st,
                        &sid_for_nav,
                        &format!("Blocked non-AO3 navigation to {}", url),
                    );
                }
                return allowed;
            }
            if url.as_str() == "about:blank" {
                return true;
            }
            match validate_plugin_url(
                url,
                allowed_host.as_deref(),
                settings.flag_allow_http_plugin_browser,
            ) {
                Ok(()) => true,
                Err(reason) => {
                    let st = app_for_nav.state::<AppState>();
                    record_blocked_navigation(&app_for_nav, &st, &sid_for_nav, &reason);
                    false
                }
            }
        })
        .on_page_load(move |_wv, payload| {
            let url_str = payload.url().to_string();
            let st = app_for_load.state::<AppState>();
            {
                let mut sessions = st.browser_sessions.lock();
                if let Some(s) = sessions.get_mut(&sid_for_load) {
                    s.is_open = true;
                    s.url = url_str.clone();
                }
            }
            if is_builtin {
                let mut guard = st.ao3_webview.lock();
                guard.is_open = true;
                guard.current_url = url_str;
            }
            if matches!(
                payload.event(),
                PageLoadEvent::Started | PageLoadEvent::Finished
            ) {
                emit_session_updated(&app_for_load, &st, &sid_for_load);
            }
        })
        .on_document_title_changed(move |_wv, title| {
            let st = app_for_title.state::<AppState>();
            {
                let mut sessions = st.browser_sessions.lock();
                if let Some(s) = sessions.get_mut(&sid_for_title) {
                    s.title = title.clone();
                }
            }
            if is_builtin {
                let mut guard = st.ao3_webview.lock();
                guard.page_title = title;
            }
            emit_session_updated(&app_for_title, &st, &sid_for_title);
        });

    let app_for_download = app.clone();
    let sid_for_download = session.session_id.clone();
    let tracked_plugin_dls =
        std::sync::Arc::new(parking_lot::Mutex::new(std::collections::BTreeMap::<
            String,
            std::path::PathBuf,
        >::new()));
    content_builder = content_builder.on_download(move |_wv, event| {
        let st = app_for_download.state::<AppState>();
        let prefs = crate::commands::theme::load_browser_preferences();
        match event {
            DownloadEvent::Requested { url, destination } => {
                if prefs.disable_gif_render && is_gif_download_target(&url, destination) {
                    record_blocked_navigation(
                        &app_for_download,
                        &st,
                        &sid_for_download,
                        "Blocked GIF download (Disable GIF Rendering is active in Settings > Browser).",
                    );
                    return false;
                }
                if is_builtin {
                    let is_html = destination
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm"))
                        .unwrap_or(false);
                    if !is_ao3_host(&url) && !is_html {
                        return false;
                    }
                    let ext = if is_html { "html" } else { "bin" };
                    let temp_path = std::env::temp_dir()
                        .join(format!("ensemble_ao3_dl_{}.{}", Uuid::new_v4(), ext));
                    *destination = temp_path.clone();
                    st.ao3_webview
                        .lock()
                        .pending_downloads
                        .insert(url.to_string(), temp_path);
                    true
                } else {
                    if prefs.reject_oversized_images && is_image_download_target(&url, destination)
                    {
                        tracked_plugin_dls
                            .lock()
                            .insert(url.to_string(), destination.clone());
                    }
                    true
                }
            }
            DownloadEvent::Finished { url, path, success } => {
                let max_bytes = (prefs.max_image_download_mb as u64) * 1024 * 1024;
                if is_builtin {
                    let tracked = st
                        .ao3_webview
                        .lock()
                        .pending_downloads
                        .remove(url.as_str());
                    let resolved = path.or(tracked);
                    if success {
                        if let Some(file_path) = resolved {
                            let is_image = is_image_download_target(&url, &file_path);
                            let file_len = std::fs::metadata(&file_path)
                                .map(|m| m.len())
                                .unwrap_or(0);
                            if prefs.reject_oversized_images && is_image && file_len > max_bytes {
                                let _ = std::fs::remove_file(&file_path);
                                record_blocked_navigation(
                                    &app_for_download,
                                    &st,
                                    &sid_for_download,
                                    &format!(
                                        "Blocked oversized image download ({:.1} MB > {} MB limit).",
                                        file_len as f64 / (1024.0 * 1024.0),
                                        prefs.max_image_download_mb
                                    ),
                                );
                                return true;
                            }
                            if !is_image {
                                if let Ok(bytes) = std::fs::read(&file_path) {
                                    let html = String::from_utf8_lossy(&bytes).into_owned();
                                    let filename = url
                                        .path_segments()
                                        .and_then(|mut s| s.next_back())
                                        .filter(|n| !n.is_empty())
                                        .unwrap_or("ao3-download.html")
                                        .to_string();
                                    {
                                        let mut guard = st.ao3_webview.lock();
                                        guard.last_downloaded_html = Some(html);
                                        guard.last_downloaded_filename = Some(filename);
                                    }
                                    emit_session_updated(
                                        &app_for_download,
                                        &st,
                                        BUILTIN_AO3_SESSION_ID,
                                    );
                                }
                            }
                            let _ = std::fs::remove_file(&file_path);
                        }
                    } else if let Some(file_path) = resolved {
                        let _ = std::fs::remove_file(&file_path);
                    }
                    true
                } else {
                    let tracked = tracked_plugin_dls.lock().remove(url.as_str());
                    if success {
                        if let Some(file_path) = path.or(tracked) {
                            let is_image = is_image_download_target(&url, &file_path);
                            let file_len = std::fs::metadata(&file_path)
                                .map(|m| m.len())
                                .unwrap_or(0);
                            if prefs.reject_oversized_images && is_image && file_len > max_bytes {
                                let _ = std::fs::remove_file(&file_path);
                                record_blocked_navigation(
                                    &app_for_download,
                                    &st,
                                    &sid_for_download,
                                    &format!(
                                        "Blocked oversized image download ({:.1} MB > {} MB limit).",
                                        file_len as f64 / (1024.0 * 1024.0),
                                        prefs.max_image_download_mb
                                    ),
                                );
                            }
                        }
                    }
                    true
                }
            }
            _ => true,
        }
    });

    let chrome_h = session.chrome_height.clamp(MIN_CHROME_HEIGHT, MAX_CHROME_HEIGHT);
    parent_win
        .add_child(
            content_builder,
            LogicalPosition::new(0.0, chrome_h),
            LogicalSize::new(width.max(300.0), (height - chrome_h).max(60.0)),
        )
        .map_err(|e| AppError::Network(format!("Could not open browser content view: {}", e)))?;

    Ok(())
}

fn current_window_logical_size(win: &Window) -> (f64, f64) {
    let scale = win.scale_factor().unwrap_or(1.0);
    match win.inner_size() {
        Ok(size) => {
            let logical = size.to_logical::<f64>(scale);
            (logical.width.max(300.0), logical.height.max(160.0))
        }
        Err(_) => (1120.0, 760.0),
    }
}

pub async fn open_or_focus_builtin_ao3(
    start_url: Option<String>,
    app: &AppHandle,
    state: &AppState,
) -> AppResult<BrowserSessionStatusDto> {
    let target_raw = start_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("https://archiveofourown.org/users/login");
    let allow_http = ensemble_theme::AppSettings::load().flag_allow_http_builtin_browser;
    let browser_prefs = crate::commands::theme::load_browser_preferences();
    let target_url = validate_ao3_url_with_http(target_raw, allow_http)?;

    if let Some(existing_win) = app.get_window(AO3_WINDOW_LABEL) {
        let _ = existing_win.unminimize();
        let _ = existing_win.set_focus();
        if start_url.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false) {
            if let Some(wv) = app.get_webview(AO3_WEBVIEW_LABEL) {
                let _ = wv.navigate(target_url.clone());
            }
        }
        {
            let mut sessions = state.browser_sessions.lock();
            let entry = sessions
                .entry(BUILTIN_AO3_SESSION_ID.to_string())
                .or_insert_with(|| BrowserSessionState {
                    session_id: BUILTIN_AO3_SESSION_ID.to_string(),
                    window_label: AO3_WINDOW_LABEL.to_string(),
                    chrome_label: AO3_CHROME_LABEL.to_string(),
                    content_label: AO3_WEBVIEW_LABEL.to_string(),
                    source_kind: "builtin".to_string(),
                    source_plugin_id: None,
                    source_plugin_name: None,
                    is_open: true,
                    url: target_url.to_string(),
                    title: "Archive of Our Own".to_string(),
                    allowed_host: None,
                    no_redirect: false,
                    javascript_enabled: !browser_prefs.disable_javascript,
                    send_do_not_track: browser_prefs.send_do_not_track,
                    last_blocked_navigation: None,
                    ssl_info: None,
                    chrome_height: DEFAULT_CHROME_HEIGHT,
                });
            entry.is_open = true;
            if entry.url.is_empty() || start_url.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false) {
                entry.url = target_url.to_string();
            }
        }
        {
            let mut guard = state.ao3_webview.lock();
            guard.is_open = true;
            if guard.current_url.is_empty() {
                guard.current_url = target_url.to_string();
            }
        }
        emit_session_updated(app, state, BUILTIN_AO3_SESSION_ID);
        return Ok(build_session_status_dto(state, BUILTIN_AO3_SESSION_ID));
    }

    let session = BrowserSessionState {
        session_id: BUILTIN_AO3_SESSION_ID.to_string(),
        window_label: AO3_WINDOW_LABEL.to_string(),
        chrome_label: AO3_CHROME_LABEL.to_string(),
        content_label: AO3_WEBVIEW_LABEL.to_string(),
        source_kind: "builtin".to_string(),
        source_plugin_id: None,
        source_plugin_name: None,
        is_open: true,
        url: target_url.to_string(),
        title: "Archive of Our Own".to_string(),
        allowed_host: None,
        no_redirect: false,
        javascript_enabled: !browser_prefs.disable_javascript,
        send_do_not_track: browser_prefs.send_do_not_track,
        last_blocked_navigation: None,
        ssl_info: None,
        chrome_height: DEFAULT_CHROME_HEIGHT,
    };

    state
        .browser_sessions
        .lock()
        .insert(BUILTIN_AO3_SESSION_ID.to_string(), session.clone());
    {
        let mut guard = state.ao3_webview.lock();
        guard.is_open = true;
        guard.current_url = target_url.to_string();
        guard.page_title = "Archive of Our Own".to_string();
    }

    let init_w = 1120.0;
    let init_h = 760.0;
    let parent_win = WindowBuilder::new(app, AO3_WINDOW_LABEL)
        .title("AO3 Browser Session (Ensemble)")
        .inner_size(init_w, init_h)
        .min_inner_size(800.0, 560.0)
        .decorations(false)
        .resizable(true)
        .build()
        .map_err(|e| AppError::Network(format!("Could not create AO3 browser window: {}", e)))?;

    let chrome_builder = WebviewBuilder::new(
        AO3_CHROME_LABEL,
        WebviewUrl::App("index.html?window=browser&session=builtin-ao3".into()),
    );
    parent_win
        .add_child(
            chrome_builder,
            LogicalPosition::new(0.0, 0.0),
            LogicalSize::new(init_w, DEFAULT_CHROME_HEIGHT),
        )
        .map_err(|e| AppError::Network(format!("Could not attach AO3 browser titlebar: {}", e)))?;

    attach_content_webview(&parent_win, &session, target_url, app, init_w, init_h)?;
    attach_resize_handler(&parent_win, app.clone(), BUILTIN_AO3_SESSION_ID.to_string());

    emit_session_updated(app, state, BUILTIN_AO3_SESSION_ID);
    Ok(build_session_status_dto(state, BUILTIN_AO3_SESSION_ID))
}

#[allow(clippy::too_many_arguments)]
pub async fn open_or_focus_plugin_browser(
    plugin_id: &str,
    plugin_name: &str,
    url_raw: &str,
    title: Option<String>,
    js_opt: Option<bool>,
    dnt_opt: Option<bool>,
    app: &AppHandle,
    state: &AppState,
) -> AppResult<BrowserSessionStatusDto> {
    let allow_http = ensemble_theme::AppSettings::load().flag_allow_http_plugin_browser;
    let parsed_url = Url::parse(url_raw.trim())
        .map_err(|_| AppError::Validation("Plugin browser URL is invalid.".to_string()))?;
    validate_plugin_url(&parsed_url, None, allow_http).map_err(AppError::Validation)?;
    let parsed_host = parsed_url
        .host_str()
        .map(|h| h.to_ascii_lowercase())
        .ok_or_else(|| AppError::Validation("Plugin browser URL has no host.".to_string()))?;

    let sanitized_id = sanitize_plugin_session_slug(plugin_id);
    let session_id = format!("plugin:{}", sanitized_id);
    let window_label = format!("plugin-browser-win-{}", sanitized_id);
    let chrome_label = format!("plugin-browser-chrome-{}", sanitized_id);
    let content_label = format!("plugin-browser-content-{}", sanitized_id);

    let browser_prefs = crate::commands::theme::load_browser_preferences();
    let js_enabled = if browser_prefs.disable_javascript {
        false
    } else {
        js_opt.unwrap_or(false)
    };
    let send_dnt = dnt_opt.unwrap_or(browser_prefs.send_do_not_track);
    let display_title = title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(plugin_name)
        .to_string();

    if let Err(err) = preflight_plugin_no_redirect(&parsed_url, send_dnt, allow_http).await {
        let msg = err.to_string();
        record_blocked_navigation(app, state, &session_id, &msg);
        return Err(err);
    }

    if let Some(existing_win) = app.get_window(&window_label) {
        let _ = existing_win.unminimize();
        let _ = existing_win.set_focus();
        let (w, h) = current_window_logical_size(&existing_win);

        let updated_session = {
            let mut sessions = state.browser_sessions.lock();
            let entry = sessions
                .entry(session_id.clone())
                .or_insert_with(|| BrowserSessionState {
                    session_id: session_id.clone(),
                    window_label: window_label.clone(),
                    chrome_label: chrome_label.clone(),
                    content_label: content_label.clone(),
                    source_kind: "plugin".to_string(),
                    source_plugin_id: Some(plugin_id.to_string()),
                    source_plugin_name: Some(plugin_name.to_string()),
                    is_open: true,
                    url: parsed_url.to_string(),
                    title: display_title.clone(),
                    allowed_host: Some(parsed_host.clone()),
                    no_redirect: true,
                    javascript_enabled: js_enabled,
                    send_do_not_track: send_dnt,
                    last_blocked_navigation: None,
                    ssl_info: None,
                    chrome_height: DEFAULT_CHROME_HEIGHT,
                });
            let flags_changed = entry.javascript_enabled != js_enabled
                || entry.send_do_not_track != send_dnt
                || entry.allowed_host.as_deref() != Some(parsed_host.as_str());
            entry.is_open = true;
            entry.url = parsed_url.to_string();
            entry.title = display_title.clone();
            entry.allowed_host = Some(parsed_host.clone());
            entry.javascript_enabled = js_enabled;
            entry.send_do_not_track = send_dnt;
            entry.last_blocked_navigation = None;
            entry.ssl_info = None;
            (entry.clone(), flags_changed)
        };

        if updated_session.1 {
            if let Some(old_wv) = app.get_webview(&content_label) {
                let _ = old_wv.close();
            }
            attach_content_webview(&existing_win, &updated_session.0, parsed_url, app, w, h)?;
        } else if let Some(wv) = app.get_webview(&content_label) {
            let _ = wv.navigate(parsed_url);
        } else {
            attach_content_webview(&existing_win, &updated_session.0, parsed_url, app, w, h)?;
        }

        emit_session_updated(app, state, &session_id);
        return Ok(build_session_status_dto(state, &session_id));
    }

    let session = BrowserSessionState {
        session_id: session_id.clone(),
        window_label: window_label.clone(),
        chrome_label: chrome_label.clone(),
        content_label: content_label.clone(),
        source_kind: "plugin".to_string(),
        source_plugin_id: Some(plugin_id.to_string()),
        source_plugin_name: Some(plugin_name.to_string()),
        is_open: true,
        url: parsed_url.to_string(),
        title: display_title.clone(),
        allowed_host: Some(parsed_host),
        no_redirect: true,
        javascript_enabled: js_enabled,
        send_do_not_track: send_dnt,
        last_blocked_navigation: None,
        ssl_info: None,
        chrome_height: DEFAULT_CHROME_HEIGHT,
    };

    state
        .browser_sessions
        .lock()
        .insert(session_id.clone(), session.clone());

    let init_w = 1040.0;
    let init_h = 720.0;
    let parent_win = WindowBuilder::new(app, &window_label)
        .title(format!("{} (Plugin Browser)", display_title))
        .inner_size(init_w, init_h)
        .min_inner_size(760.0, 500.0)
        .decorations(false)
        .resizable(true)
        .build()
        .map_err(|e| AppError::Network(format!("Could not create plugin browser window: {}", e)))?;

    let chrome_url = format!("index.html?window=browser&session=plugin%3A{}", sanitized_id);
    let chrome_builder = WebviewBuilder::new(&chrome_label, WebviewUrl::App(chrome_url.into()));
    parent_win
        .add_child(
            chrome_builder,
            LogicalPosition::new(0.0, 0.0),
            LogicalSize::new(init_w, DEFAULT_CHROME_HEIGHT),
        )
        .map_err(|e| AppError::Network(format!("Could not attach plugin browser chrome: {}", e)))?;

    attach_content_webview(&parent_win, &session, parsed_url, app, init_w, init_h)?;
    attach_resize_handler(&parent_win, app.clone(), session_id.clone());

    emit_session_updated(app, state, &session_id);
    Ok(build_session_status_dto(state, &session_id))
}

pub(crate) fn close_plugin_browser_if_open(app: &AppHandle, plugin_id: &str) {
    let win_label = format!("plugin-browser-win-{}", sanitize_plugin_session_slug(plugin_id));
    if let Some(win) = app.get_window(&win_label) {
        let _ = win.close();
    }
}

pub(crate) fn close_all_browser_windows(app: &AppHandle) {
    for (label, win) in app.windows() {
        if label == AO3_WINDOW_LABEL || label.starts_with("plugin-browser-win-") {
            let _ = win.close();
        }
    }
}

fn require_session(state: &AppState, session_id: &str) -> AppResult<BrowserSessionState> {
    state
        .browser_sessions
        .lock()
        .get(session_id)
        .cloned()
        .ok_or_else(|| AppError::Validation(format!("Browser session '{}' is not open.", session_id)))
}

#[tauri::command]
pub async fn browser_session_status(
    session_id: String,
    state: State<'_, AppState>,
) -> AppResult<BrowserSessionStatusDto> {
    Ok(build_session_status_dto(&state, &session_id))
}

#[tauri::command]
pub async fn browser_open_plugin_url(
    plugin_id: String,
    url: String,
    title: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<BrowserSessionStatusDto> {
    let allow_http = ensemble_theme::AppSettings::load().flag_allow_http_plugin_browser;
    let parsed_url = Url::parse(url.trim())
        .map_err(|_| AppError::Validation("URL must be a valid link.".to_string()))?;
    validate_plugin_url(&parsed_url, None, allow_http).map_err(AppError::Validation)?;
    let host = parsed_url
        .host_str()
        .map(|h| h.to_ascii_lowercase())
        .ok_or_else(|| AppError::Validation("URL does not contain a host.".to_string()))?;

    let plugin_name = {
        let pm = state.plugin_manager.lock();
        let meta = pm
            .plugins()
            .into_iter()
            .find(|p| p.id == plugin_id)
            .ok_or_else(|| AppError::Plugin(format!("Plugin '{}' is not installed.", plugin_id)))?;
        if meta.quarantined {
            return Err(AppError::Plugin(format!(
                "Plugin '{}' is quarantined: {}",
                meta.name, meta.quarantine_reason
            )));
        }
        if !meta.enabled {
            return Err(AppError::Plugin(format!(
                "Plugin '{}' is disabled.",
                meta.name
            )));
        }
        if !meta.permissions.allow_browser {
            return Err(AppError::Plugin(format!(
                "In-App Browser permission is disabled for '{}'.",
                meta.name
            )));
        }
        if !meta.permissions.allow_network {
            return Err(AppError::Plugin(format!(
                "HTTPS Network permission is disabled for '{}'.",
                meta.name
            )));
        }
        if !meta.permissions.is_domain_allowed(&host) {
            return Err(AppError::Plugin(format!(
                "Domain '{}' is not approved for '{}'.",
                host, meta.name
            )));
        }
        meta.name
    };

    open_or_focus_plugin_browser(&plugin_id, &plugin_name, &url, title, None, None, &app, &state)
        .await
}

#[tauri::command]
pub async fn browser_navigate(
    session_id: String,
    url: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<()> {
    let session = require_session(&state, &session_id)?;
    let settings = ensemble_theme::AppSettings::load();
    let parsed = if session.source_kind == "builtin" {
        validate_ao3_url_with_http(&url, settings.flag_allow_http_builtin_browser)?
    } else {
        let allow_http = settings.flag_allow_http_plugin_browser;
        let p = Url::parse(url.trim())
            .map_err(|_| AppError::Validation("Enter a valid URL.".to_string()))?;
        if let Err(reason) = validate_plugin_url(&p, session.allowed_host.as_deref(), allow_http) {
            record_blocked_navigation(&app, &state, &session_id, &reason);
            return Err(AppError::Validation(reason));
        }
        if let Err(err) =
            preflight_plugin_no_redirect(&p, session.send_do_not_track, allow_http).await
        {
            let msg = err.to_string();
            record_blocked_navigation(&app, &state, &session_id, &msg);
            return Err(err);
        }
        p
    };

    let Some(wv) = app.get_webview(&session.content_label) else {
        return Err(AppError::Validation(
            "Browser window is not open yet.".to_string(),
        ));
    };
    if let Some(s) = state.browser_sessions.lock().get_mut(&session_id) {
        s.last_blocked_navigation = None;
        s.ssl_info = None;
    }
    wv.navigate(parsed)
        .map_err(|e| AppError::Network(format!("Could not navigate browser: {}", e)))?;
    if let Some(win) = app.get_window(&session.window_label) {
        let _ = win.set_focus();
    }
    Ok(())
}

#[tauri::command]
pub async fn browser_history_back(
    session_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<()> {
    let session = require_session(&state, &session_id)?;
    if let Some(wv) = app.get_webview(&session.content_label) {
        wv.eval("window.history.back()")
            .map_err(|e| AppError::Network(format!("Could not go back in browser: {}", e)))?;
    }
    Ok(())
}

#[tauri::command]
pub async fn browser_history_forward(
    session_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<()> {
    let session = require_session(&state, &session_id)?;
    if let Some(wv) = app.get_webview(&session.content_label) {
        wv.eval("window.history.forward()")
            .map_err(|e| AppError::Network(format!("Could not go forward in browser: {}", e)))?;
    }
    Ok(())
}

#[tauri::command]
pub async fn browser_reload(
    session_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<()> {
    let session = require_session(&state, &session_id)?;
    if let Some(wv) = app.get_webview(&session.content_label) {
        wv.eval("window.location.reload()")
            .map_err(|e| AppError::Network(format!("Could not reload browser: {}", e)))?;
    }
    Ok(())
}

#[tauri::command]
pub async fn browser_close(
    session_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<BrowserSessionStatusDto> {
    let window_label = state
        .browser_sessions
        .lock()
        .get(&session_id)
        .map(|s| s.window_label.clone())
        .or_else(|| {
            if session_id == BUILTIN_AO3_SESSION_ID {
                Some(AO3_WINDOW_LABEL.to_string())
            } else {
                None
            }
        });
    if let Some(label) = window_label {
        if let Some(win) = app.get_window(&label) {
            let _ = win.close();
        }
    }
    if let Some(s) = state.browser_sessions.lock().get_mut(&session_id) {
        s.is_open = false;
    }
    if session_id == BUILTIN_AO3_SESSION_ID {
        let mut guard = state.ao3_webview.lock();
        guard.is_open = false;
        guard.pending_downloads.clear();
    }
    emit_session_updated(&app, &state, &session_id);
    Ok(build_session_status_dto(&state, &session_id))
}

#[tauri::command]
pub async fn browser_update_session_settings(
    session_id: String,
    javascript_enabled: bool,
    send_do_not_track: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<BrowserSessionStatusDto> {
    let updated = {
        let mut sessions = state.browser_sessions.lock();
        let session = sessions.get_mut(&session_id).ok_or_else(|| {
            AppError::Validation(format!("Browser session '{}' is not open.", session_id))
        })?;
        session.javascript_enabled = javascript_enabled;
        session.send_do_not_track = send_do_not_track;
        session.clone()
    };

    if let Some(parent_win) = app.get_window(&updated.window_label) {
        let (w, h) = current_window_logical_size(&parent_win);
        let parsed = Url::parse(updated.url.trim())
            .map_err(|_| AppError::Validation("Current browser URL is invalid.".to_string()))?;

        let settings = ensemble_theme::AppSettings::load();
        if updated.source_kind == "builtin" {
            validate_ao3_url_with_http(parsed.as_str(), settings.flag_allow_http_builtin_browser)?;
        } else {
            validate_plugin_url(
                &parsed,
                updated.allowed_host.as_deref(),
                settings.flag_allow_http_plugin_browser,
            )
            .map_err(AppError::Validation)?;
        }

        if let Some(old_wv) = app.get_webview(&updated.content_label) {
            let _ = old_wv.close();
        }
        attach_content_webview(&parent_win, &updated, parsed, &app, w, h)?;
    }

    emit_session_updated(&app, &state, &session_id);
    Ok(build_session_status_dto(&state, &session_id))
}

#[tauri::command]
pub async fn browser_inspect_ssl(
    session_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<SslCertificateInfoDto> {
    let url = require_session(&state, &session_id)?.url;
    let info = inspect_https_certificate(&url).await;
    if let Some(session) = state.browser_sessions.lock().get_mut(&session_id) {
        session.ssl_info = Some(info.clone());
    }
    emit_session_updated(&app, &state, &session_id);
    Ok(info)
}

#[tauri::command]
pub async fn browser_set_chrome_panel_height(
    session_id: String,
    height: f64,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<()> {
    let clamped = if height.is_finite() {
        height.clamp(MIN_CHROME_HEIGHT, MAX_CHROME_HEIGHT)
    } else {
        DEFAULT_CHROME_HEIGHT
    };

    let (window_label, chrome_label, content_label) = {
        let mut sessions = state.browser_sessions.lock();
        let session = sessions.get_mut(&session_id).ok_or_else(|| {
            AppError::Validation(format!("Browser session '{}' is not open.", session_id))
        })?;
        session.chrome_height = clamped;
        (
            session.window_label.clone(),
            session.chrome_label.clone(),
            session.content_label.clone(),
        )
    };

    if let Some(parent_win) = app.get_window(&window_label) {
        let (w, h) = current_window_logical_size(&parent_win);
        if let Some(chrome_wv) = app.get_webview(&chrome_label) {
            let _ = chrome_wv.set_position(LogicalPosition::new(0.0, 0.0));
            let _ = chrome_wv.set_size(LogicalSize::new(w, clamped));
        }
        if let Some(content_wv) = app.get_webview(&content_label) {
            let _ = content_wv.set_position(LogicalPosition::new(0.0, clamped));
            let _ = content_wv.set_size(LogicalSize::new(w, (h - clamped).max(60.0)));
        }
    }

    Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserClearDataResultDto {
    pub cleared_cache: bool,
    pub cleared_cookies: bool,
    pub cleared_webviews: usize,
    pub cleared_cookies_count: usize,
    pub cleared_temp_files: usize,
    pub message: String,
}

#[tauri::command]
pub async fn browser_clear_browsing_data(
    clear_cache: bool,
    clear_cookies: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<BrowserClearDataResultDto> {
    if !clear_cache && !clear_cookies {
        return Err(AppError::Validation(
            "Select cache, cookies, or both before clearing browsing data.".to_string(),
        ));
    }

    let mut content_labels: Vec<String> = {
        let sessions = state.browser_sessions.lock();
        sessions
            .values()
            .filter(|s| s.is_open && s.content_label != "main")
            .map(|s| s.content_label.clone())
            .collect()
    };
    if state.ao3_webview.lock().is_open
        && !content_labels.iter().any(|lbl| lbl == AO3_WEBVIEW_LABEL)
    {
        content_labels.push(AO3_WEBVIEW_LABEL.to_string());
    }

    let mut cleared_webviews = 0usize;
    let mut cleared_cookies_count = 0usize;
    for label in &content_labels {
        if label == "main" {
            continue;
        }
        let Some(wv) = app.get_webview(label) else {
            continue;
        };
        if clear_cache && clear_cookies {
            let _ = wv.clear_all_browsing_data();
        } else if clear_cookies {
            match wv.cookies() {
                Ok(cookies) => {
                    for cookie in cookies {
                        if wv.delete_cookie(cookie).is_ok() {
                            cleared_cookies_count += 1;
                        }
                    }
                }
                Err(_) => {
                    let _ = wv.clear_all_browsing_data();
                }
            }
        } else if clear_cache {
            let _ = wv.eval(
                "(() => { try { if (window.caches && caches.keys) { caches.keys().then(ks => ks.forEach(k => caches.delete(k))); } } catch(_) {} try { sessionStorage.clear(); } catch(_) {} try { localStorage.clear(); } catch(_) {} })();",
            );
        }
        cleared_webviews += 1;
    }

    let mut cleared_temp_files = 0usize;
    if clear_cache {
        {
            let mut guard = state.ao3_webview.lock();
            for (_url, path) in guard.pending_downloads.drain() {
                if std::fs::remove_file(&path).is_ok() {
                    cleared_temp_files += 1;
                }
            }
            guard.last_downloaded_html = None;
            guard.last_downloaded_filename = None;
        }
        if let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                if let Some(name_str) = name.to_str() {
                    if name_str.starts_with("ensemble_ao3_dl_")
                        && std::fs::remove_file(entry.path()).is_ok()
                    {
                        cleared_temp_files += 1;
                    }
                }
            }
        }
    }

    if clear_cookies {
        state.ao3_session.lock().logout();
    }

    let message = match (clear_cache, clear_cookies) {
        (true, true) => format!(
            "Cleared cache and cookies across {} open browser view(s) ({} temp file(s) removed).",
            cleared_webviews, cleared_temp_files
        ),
        (true, false) => format!(
            "Cleared cached files across {} open browser view(s) ({} temp file(s) removed).",
            cleared_webviews, cleared_temp_files
        ),
        (false, true) => format!(
            "Cleared cookies and AO3 session across {} open browser view(s) ({} cookie(s) deleted).",
            cleared_webviews, cleared_cookies_count
        ),
        (false, false) => unreachable!(),
    };

    Ok(BrowserClearDataResultDto {
        cleared_cache: clear_cache,
        cleared_cookies: clear_cookies,
        cleared_webviews,
        cleared_cookies_count,
        cleared_temp_files,
        message,
    })
}
