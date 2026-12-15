use crate::error::{AppError, AppResult};
use crate::state::{Ao3WebviewState, AppState, RecentProjectEntry};
use ensemble_core::{Ao3Project, Chapter};
use ensemble_html::HtmlFormatter;
use ensemble_net::{Ao3Client, Ao3FullWork, Ao3Parser};
use serde::{Deserialize, Serialize};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;
use tauri::webview::{DownloadEvent, PageLoadEvent, WebviewBuilder};
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, State, Webview, WebviewUrl,
    WindowBuilder, WindowEvent,
};
use url::Url;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ao3AuthStatusDto {
    pub authenticated: bool,
    pub username: String,
    pub pseuds: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ao3WorkSummaryDto {
    pub work_id: i32,
    pub title: String,
    pub author: String,
    pub fandoms: Vec<String>,
    pub words: usize,
    pub chapters: String,
    pub is_draft: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ao3WorkSkinDto {
    pub skin_id: i32,
    pub title: String,
    pub css_preview: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterSummaryDto {
    pub id: String,
    pub title: String,
    pub order: i32,
    pub word_count: usize,
    pub unloaded: bool,
    pub dirty: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterDetailDto {
    pub id: String,
    pub index: usize,
    pub title: String,
    pub html: String,
    pub word_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectMetadataDto {
    pub title: String,
    pub author: String,
    pub rating: String,
    pub archive_warnings: Vec<String>,
    pub categories: Vec<String>,
    pub fandoms: Vec<String>,
    pub relationships: Vec<String>,
    pub characters: Vec<String>,
    pub tags: Vec<String>,
    pub created_date: String,
    pub modified_date: String,
    pub last_modified_by: String,
    pub file_path: String,
    pub dirty: bool,
    pub is_legacy_format: bool,
    pub work_skin_css: String,
    pub total_words: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceStateDto {
    pub has_project: bool,
    pub metadata: Option<ProjectMetadataDto>,
    pub chapters: Vec<ChapterSummaryDto>,
    pub active_chapter_index: usize,
    pub active_chapter: Option<ChapterDetailDto>,
    pub recent_projects: Vec<RecentProjectEntry>,
}

fn convert_full_work_to_project(
    work_id: i32,
    full: Ao3FullWork,
    history_note: Option<&str>,
) -> Ao3Project {
    let mut proj = Ao3Project::new();
    proj.title = if full.summary.title.trim().is_empty() {
        if work_id > 0 {
            format!("AO3 Work {}", work_id)
        } else {
            "Imported AO3 Work".to_string()
        }
    } else {
        full.summary.title.trim().to_string()
    };
    proj.author = if full.summary.pseud.trim().is_empty() {
        "Anonymous".to_string()
    } else {
        full.summary.pseud.trim().to_string()
    };
    if !full.summary.rating.trim().is_empty() {
        proj.rating = full.summary.rating.trim().to_string();
    }
    proj.archive_warnings = full.summary.archive_warnings;
    proj.categories = full.summary.categories;
    proj.fandoms = if full.summary.fandoms.is_empty() && !full.summary.fandom.trim().is_empty() {
        vec![full.summary.fandom.trim().to_string()]
    } else {
        full.summary.fandoms
    };
    proj.relationships = full.summary.relationships;
    proj.characters = full.summary.characters;
    proj.tags = full.summary.tags;

    if !full.work_skin_css.trim().is_empty() {
        proj.work_skin_css = full.work_skin_css;
    }

    if !full.chapters.is_empty() {
        proj.chapters = full
            .chapters
            .into_iter()
            .enumerate()
            .map(|(idx, ch)| {
                let title = if ch.title.trim().is_empty() {
                    format!("Chapter {}", idx + 1)
                } else {
                    ch.title.trim().to_string()
                };
                let body = if ch.body_html.trim().is_empty() {
                    "<p></p>".to_string()
                } else {
                    HtmlFormatter::format_html_source(&ch.body_html)
                };
                let mut chapter = Chapter::with_id(Uuid::new_v4(), title, idx as i32, body);
                chapter.dirty_chapter = true;
                chapter
            })
            .collect();
    }

    proj.active_chapter_index = 0;
    proj.mark_dirty_by("ao3-import");
    let commit_author = proj.author.clone();
    let default_note = if work_id > 0 {
        format!("Imported AO3 work #{}", work_id)
    } else {
        "Imported AO3 HTML work".to_string()
    };
    proj.append_history_commit(&commit_author, history_note.unwrap_or(&default_note));
    proj
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ao3HtmlPreviewDto {
    pub title: String,
    pub author: String,
    pub rating: String,
    pub fandoms: Vec<String>,
    pub tags: Vec<String>,
    pub chapter_count: usize,
    pub total_words: usize,
    pub has_work_skin: bool,
    pub work_skin_css: String,
    pub source_kind: String,
    pub warnings: Vec<String>,
    pub suspicious_directive_warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ao3WebviewStatusDto {
    pub is_open: bool,
    pub url: String,
    pub title: String,
    pub page_kind: String,
    pub can_import_work: bool,
    pub can_import_skin: bool,
    pub suggest_entire_work: bool,
    pub has_captured_download: bool,
    pub captured_download_filename: Option<String>,
    pub captured_download_preview: Option<Ao3HtmlPreviewDto>,
}

const AO3_WINDOW_LABEL: &str = "ao3-browser-win";
const AO3_CHROME_LABEL: &str = "ao3-chrome";
const AO3_WEBVIEW_LABEL: &str = "ao3-browser";
const AO3_CHROME_HEIGHT: f64 = 40.0;

pub fn is_ao3_host(url: &Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let lower = host.to_ascii_lowercase();
    lower == "archiveofourown.org" || lower.ends_with(".archiveofourown.org")
}

pub fn is_allowed_ao3_navigation(url: &Url) -> bool {
    if url.as_str() == "about:blank" {
        return true;
    }
    url.scheme() == "https" && is_ao3_host(url)
}

fn validate_ao3_https_url(raw: &str) -> AppResult<Url> {
    let parsed = Url::parse(raw.trim())
        .map_err(|_| AppError::Validation("URL must be a valid https://archiveofourown.org link.".to_string()))?;
    if parsed.scheme() != "https" || !is_ao3_host(&parsed) {
        return Err(AppError::Validation(
            "Only HTTPS links on archiveofourown.org are permitted.".to_string(),
        ));
    }
    Ok(parsed)
}

fn extract_work_id_from_url(raw: &str) -> i32 {
    if let Ok(url) = Url::parse(raw) {
        let segments: Vec<&str> = url.path_segments().map(|s| s.collect()).unwrap_or_default();
        for pair in segments.windows(2) {
            if pair[0] == "works" {
                if let Ok(id) = pair[1].parse::<i32>() {
                    if id > 0 {
                        return id;
                    }
                }
            }
        }
    }
    0
}

fn count_plain_words(html: &str) -> usize {
    let mut words = 0usize;
    let mut in_tag = false;
    let mut in_word = false;

    for ch in html.chars() {
        if ch == '<' {
            in_tag = true;
            in_word = false;
            continue;
        }
        if ch == '>' {
            in_tag = false;
            continue;
        }
        if !in_tag {
            if ch.is_whitespace() {
                in_word = false;
            } else if !in_word {
                in_word = true;
                words += 1;
            }
        }
    }
    words
}

fn resolve_parsed_html_and_css(
    html: &str,
    custom_css: Option<&str>,
) -> (Ao3FullWork, String, Vec<String>) {
    let mut parsed = Ao3Parser::parse_full_work(html.as_bytes());
    let mut warnings = Vec::new();

    if let Some(override_raw) = custom_css {
        let extracted = Ao3Parser::extract_work_skin_css(override_raw);
        if !extracted.is_empty() {
            parsed.work_skin_css = extracted;
        }
    }

    let source_kind = if html.contains("id=\"preface\"") || html.contains("id='preface'") {
        "download-html"
    } else if html.contains("id=\"workskin\"") || html.contains("dl.work") || html.contains("class=\"work meta") {
        "live-page"
    } else {
        "fragment"
    }
    .to_string();

    if html.contains("id=\"work_login\"") || html.contains("/users/login") && parsed.chapters.iter().all(|c| c.body_html.trim().is_empty()) {
        warnings.push("This HTML appears to be an AO3 sign-in page rather than a story.".to_string());
    }
    if parsed.chapters.iter().all(|c| c.body_html.trim().is_empty()) {
        warnings.push("No chapter prose could be extracted from this HTML file.".to_string());
    }

    (parsed, source_kind, warnings)
}

fn build_html_preview(html: &str, custom_css: Option<&str>) -> Ao3HtmlPreviewDto {
    let (parsed, source_kind, warnings) = resolve_parsed_html_and_css(html, custom_css);
    let total_words: usize = parsed
        .chapters
        .iter()
        .map(|c| count_plain_words(&c.body_html))
        .sum();
    let chapter_count = if parsed.chapters.iter().any(|c| !c.body_html.trim().is_empty()) {
        parsed.chapters.len()
    } else {
        0
    };

    let fandoms = if parsed.summary.fandoms.is_empty() && !parsed.summary.fandom.trim().is_empty() {
        vec![parsed.summary.fandom.clone()]
    } else {
        parsed.summary.fandoms.clone()
    };

    let mut suspicious_directive_warnings = Vec::new();
    for ch in &parsed.chapters {
        for w in ensemble_core::prompt_guard::detect_suspicious_directives(&ch.body_html) {
            if !suspicious_directive_warnings.contains(&w) {
                suspicious_directive_warnings.push(w);
            }
        }
    }
    for w in ensemble_core::prompt_guard::detect_suspicious_directives(&parsed.work_skin_css) {
        if !suspicious_directive_warnings.contains(&w) {
            suspicious_directive_warnings.push(w);
        }
    }

    Ao3HtmlPreviewDto {
        title: if parsed.summary.title.trim().is_empty() {
            "Untitled AO3 HTML Import".to_string()
        } else {
            parsed.summary.title.clone()
        },
        author: if parsed.summary.pseud.trim().is_empty() {
            "Anonymous".to_string()
        } else {
            parsed.summary.pseud.clone()
        },
        rating: parsed.summary.rating.clone(),
        fandoms,
        tags: parsed.summary.tags.clone(),
        chapter_count,
        total_words,
        has_work_skin: !parsed.work_skin_css.trim().is_empty(),
        work_skin_css: parsed.work_skin_css.clone(),
        source_kind,
        warnings,
        suspicious_directive_warnings,
    }
}

pub fn import_parsed_html_to_project(
    html: &str,
    custom_css: Option<&str>,
    work_id_hint: i32,
    history_note: &str,
) -> AppResult<Ao3Project> {
    if html.trim().is_empty() {
        return Err(AppError::Validation(
            "Selected HTML content is empty.".to_string(),
        ));
    }

    let (parsed, _, warnings) = resolve_parsed_html_and_css(html, custom_css);
    let has_content = parsed
        .chapters
        .iter()
        .any(|c| !c.body_html.trim().is_empty());
    if !has_content {
        let msg = warnings
            .into_iter()
            .next()
            .unwrap_or_else(|| "No chapter body could be parsed from the provided HTML.".to_string());
        return Err(AppError::Validation(msg));
    }

    Ok(convert_full_work_to_project(
        work_id_hint,
        parsed,
        Some(history_note),
    ))
}

fn classify_ao3_page_kind(url: &str) -> (&'static str, bool, bool, bool) {
    let lower = url.to_ascii_lowercase();
    if lower.contains("/users/login") {
        return ("login", false, false, false);
    }
    if lower.contains("/skins/") {
        return ("skin", false, true, false);
    }
    if lower.contains("/works/") && !lower.ends_with("/works") && !lower.contains("/works/search") {
        let is_multi_single_chapter =
            lower.contains("/chapters/") && !lower.contains("view_full_work=true");
        return ("work", true, true, is_multi_single_chapter);
    }
    if lower.contains("/works") || lower.contains("/drafts") {
        return ("works-list", false, false, false);
    }
    ("other", false, false, false)
}

fn build_webview_status_dto(st: &Ao3WebviewState) -> Ao3WebviewStatusDto {
    let (page_kind, can_import_work, can_import_skin, suggest_entire_work) =
        classify_ao3_page_kind(&st.current_url);
    let captured_preview = st
        .last_downloaded_html
        .as_deref()
        .map(|html| build_html_preview(html, None));

    Ao3WebviewStatusDto {
        is_open: st.is_open,
        url: st.current_url.clone(),
        title: st.page_title.clone(),
        page_kind: page_kind.to_string(),
        can_import_work,
        can_import_skin,
        suggest_entire_work,
        has_captured_download: st.last_downloaded_html.is_some(),
        captured_download_filename: st.last_downloaded_filename.clone(),
        captured_download_preview: captured_preview,
    }
}

fn emit_webview_status(app: &AppHandle, dto: &Ao3WebviewStatusDto) {
    let _ = app.emit_to("main", "ao3-webview-status", dto.clone());
    let _ = app.emit_to(AO3_CHROME_LABEL, "ao3-webview-status", dto.clone());
}

fn decode_eval_json<T: for<'de> Deserialize<'de>>(raw: &str) -> AppResult<T> {
    if let Ok(inner_str) = serde_json::from_str::<String>(raw) {
        if let Ok(parsed) = serde_json::from_str::<T>(&inner_str) {
            return Ok(parsed);
        }
    }
    serde_json::from_str::<T>(raw)
        .map_err(|e| AppError::Network(format!("Could not read captured page data: {}", e)))
}

async fn eval_webview_capture_json<T: for<'de> Deserialize<'de> + Send + 'static>(
    wv: &Webview,
    script: &str,
) -> AppResult<T> {
    let (tx, rx) = tokio::sync::oneshot::channel::<String>();
    let tx_slot = Arc::new(parking_lot::Mutex::new(Some(tx)));

    wv.eval_with_callback(script, move |raw| {
        if let Some(sender) = tx_slot.lock().take() {
            let _ = sender.send(raw);
        }
    })
    .map_err(|e| AppError::Network(format!("Failed to inspect AO3 browser page: {}", e)))?;

    let raw = tokio::time::timeout(Duration::from_secs(15), rx)
        .await
        .map_err(|_| AppError::Network("Timed out reading page from AO3 browser window.".to_string()))?
        .map_err(|_| AppError::Network("AO3 browser capture channel closed unexpectedly.".to_string()))?;

    decode_eval_json(&raw)
}

#[derive(Debug, Deserialize)]
struct CapturedWorkPayload {
    url: String,
    html: String,
    error: String,
}

#[derive(Debug, Deserialize)]
struct CapturedSkinPayload {
    url: String,
    css: String,
    error: String,
}

fn build_workspace_state(state: &AppState) -> WorkspaceStateDto {
    let ws_arc = state.handler.workspace();
    let ws = ws_arc.lock();
    let recent_projects = AppState::load_recent_projects();

    let Some(proj) = ws.project.as_ref() else {
        return WorkspaceStateDto {
            has_project: false,
            metadata: None,
            chapters: Vec::new(),
            active_chapter_index: 0,
            active_chapter: None,
            recent_projects,
        };
    };

    let chapters: Vec<ChapterSummaryDto> = proj
        .chapters
        .iter()
        .map(|ch| ChapterSummaryDto {
            id: ch.id_string(),
            title: ch.title.clone(),
            order: ch.order,
            word_count: ch.word_count(),
            unloaded: ch.unloaded,
            dirty: ch.dirty_chapter,
        })
        .collect();

    let total_words = chapters.iter().map(|c| c.word_count).sum();
    let active_idx = proj
        .active_chapter_index
        .min(proj.chapters.len().saturating_sub(1));

    let active_chapter = proj.chapters.get(active_idx).map(|ch| ChapterDetailDto {
        id: ch.id_string(),
        index: active_idx,
        title: ch.title.clone(),
        html: ch.html_for_save(),
        word_count: ch.word_count(),
    });

    let metadata = ProjectMetadataDto {
        title: proj.title.clone(),
        author: proj.author.clone(),
        rating: proj.rating.clone(),
        archive_warnings: proj.archive_warnings.clone(),
        categories: proj.categories.clone(),
        fandoms: proj.fandoms.clone(),
        relationships: proj.relationships.clone(),
        characters: proj.characters.clone(),
        tags: proj.tags.clone(),
        created_date: proj.created_date.to_rfc3339(),
        modified_date: proj.modified_date.to_rfc3339(),
        last_modified_by: proj.last_modified_by.clone(),
        file_path: proj.file_path.clone(),
        dirty: proj.dirty,
        is_legacy_format: proj.is_legacy_format,
        work_skin_css: proj.work_skin_css.clone(),
        total_words,
    };

    WorkspaceStateDto {
        has_project: true,
        metadata: Some(metadata),
        chapters,
        active_chapter_index: active_idx,
        active_chapter,
        recent_projects,
    }
}

pub fn has_unsaved_project(state: &AppState) -> bool {
    let ws_arc = state.handler.workspace();
    let ws = ws_arc.lock();
    let Some(proj) = ws.project.as_ref() else {
        return false;
    };
    if proj.dirty {
        return true;
    }
    if proj.file_path.trim().is_empty() {
        let total_words: usize = proj.chapters.iter().map(|ch| ch.word_count()).sum();
        let title = proj.title.trim();
        return total_words > 0
            || proj.chapters.len() > 1
            || (!title.is_empty() && title != "Untitled Work");
    }
    false
}

pub fn ensure_no_unsaved_project_before_import(state: &AppState) -> AppResult<()> {
    if has_unsaved_project(state) {
        return Err(AppError::Validation(
            "Current project has unsaved changes. Save or discard your current work in Ensemble before importing another project.".to_string(),
        ));
    }
    Ok(())
}

#[tauri::command]
pub async fn ao3_get_auth_status(state: State<'_, AppState>) -> AppResult<Ao3AuthStatusDto> {
    let session = state.ao3_session.lock().clone();
    let authenticated = session.is_authenticated();
    let username = session.username().to_string();
    let pseuds = if authenticated && !username.is_empty() {
        vec![username.clone()]
    } else {
        Vec::new()
    };

    Ok(Ao3AuthStatusDto {
        authenticated,
        username,
        pseuds,
    })
}

#[tauri::command]
pub async fn ao3_login_with_cookie(
    username: String,
    cookie_header: String,
    state: State<'_, AppState>,
) -> AppResult<Ao3AuthStatusDto> {
    let mut session = state.ao3_session.lock().clone();

    let (updated_session, verified_user, pseuds) =
        tokio::task::spawn_blocking(move || -> AppResult<_> {
            let user = session
                .verify_and_set_cookie(&cookie_header, &username)
                .map_err(AppError::Network)?;

            let pseud_names: Vec<String> = match Ao3Client::fetch_pseuds(&mut session) {
                Ok(list) if !list.is_empty() => list.into_iter().map(|p| p.name).collect(),
                _ => vec![user.clone()],
            };

            Ok((session, user, pseud_names))
        })
        .await
        .map_err(|e| AppError::Network(format!("AO3 login worker failed: {}", e)))??;

    *state.ao3_session.lock() = updated_session;

    Ok(Ao3AuthStatusDto {
        authenticated: true,
        username: verified_user,
        pseuds,
    })
}

#[tauri::command]
pub async fn ao3_logout(state: State<'_, AppState>) -> AppResult<Ao3AuthStatusDto> {
    state.ao3_session.lock().logout();
    Ok(Ao3AuthStatusDto {
        authenticated: false,
        username: String::new(),
        pseuds: Vec::new(),
    })
}

#[tauri::command]
pub async fn ao3_fetch_works(
    pseud: String,
    include_drafts: bool,
    state: State<'_, AppState>,
) -> AppResult<Vec<Ao3WorkSummaryDto>> {
    let mut session = state.ao3_session.lock().clone();
    if !session.is_authenticated() {
        return Err(AppError::Network(
            "Sign in to AO3 with your session cookie first.".to_string(),
        ));
    }

    let expected_user = session.username().to_string();
    let (updated_session, works) = tokio::task::spawn_blocking(move || -> AppResult<_> {
        let items = Ao3Client::fetch_works_list(&mut session, &pseud, include_drafts)
            .map_err(AppError::Network)?;
        Ok((session, items))
    })
    .await
    .map_err(|e| AppError::Network(format!("AO3 works fetch failed: {}", e)))??;

    {
        let mut guard = state.ao3_session.lock();
        if guard.is_authenticated() && guard.username() == expected_user {
            *guard = updated_session;
        }
    }

    let mapped = works
        .into_iter()
        .map(|w| {
            let fandoms = if w.fandoms.is_empty() && !w.fandom.trim().is_empty() {
                vec![w.fandom]
            } else {
                w.fandoms
            };
            let chapters = if w.total_chapters > 0 {
                format!("{}/{}", w.chapter_count, w.total_chapters)
            } else {
                format!("{}/?", w.chapter_count)
            };

            Ao3WorkSummaryDto {
                work_id: w.work_id,
                title: w.title,
                author: w.pseud,
                fandoms,
                words: w.word_count,
                chapters,
                is_draft: w.is_draft,
            }
        })
        .collect();

    Ok(mapped)
}

#[tauri::command]
pub async fn ao3_fetch_work_skins(state: State<'_, AppState>) -> AppResult<Vec<Ao3WorkSkinDto>> {
    let mut session = state.ao3_session.lock().clone();
    if !session.is_authenticated() {
        return Err(AppError::Network(
            "Sign in to AO3 with your session cookie first.".to_string(),
        ));
    }

    let expected_user = session.username().to_string();
    let (updated_session, skins) = tokio::task::spawn_blocking(move || -> AppResult<_> {
        let items = Ao3Client::fetch_work_skins(&mut session).map_err(AppError::Network)?;
        Ok((session, items))
    })
    .await
    .map_err(|e| AppError::Network(format!("AO3 skins fetch failed: {}", e)))??;

    {
        let mut guard = state.ao3_session.lock();
        if guard.is_authenticated() && guard.username() == expected_user {
            *guard = updated_session;
        }
    }

    let mapped = skins
        .into_iter()
        .map(|s| Ao3WorkSkinDto {
            skin_id: s.skin_id,
            title: s.name,
            css_preview: s.css_content,
        })
        .collect();

    Ok(mapped)
}

#[tauri::command]
pub async fn ao3_import_work(
    work_id: i32,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<WorkspaceStateDto> {
    if work_id <= 0 {
        return Err(AppError::Validation(
            "Work ID must be a positive number".to_string(),
        ));
    }
    ensure_no_unsaved_project_before_import(&state)?;

    let mut session = state.ao3_session.lock().clone();
    if !session.is_authenticated() {
        return Err(AppError::Network(
            "Sign in to AO3 with your session cookie first.".to_string(),
        ));
    }

    let expected_user = session.username().to_string();
    let (updated_session, full_work) = tokio::task::spawn_blocking(move || -> AppResult<_> {
        let work = Ao3Client::fetch_full_work(&mut session, work_id).map_err(AppError::Network)?;
        Ok((session, work))
    })
    .await
    .map_err(|e| AppError::Network(format!("AO3 import failed: {}", e)))??;

    {
        let mut guard = state.ao3_session.lock();
        if guard.is_authenticated() && guard.username() == expected_user {
            *guard = updated_session;
        }
    }

    let proj = convert_full_work_to_project(work_id, full_work, None);
    state.handler.set_project(Some(proj));
    let _ = app.emit("workspace-updated", ());
    let _ = app.emit_to("main", "project-imported", ());

    Ok(build_workspace_state(&state))
}

#[tauri::command]
pub async fn ao3_preview_html_import(
    html: String,
    custom_css: Option<String>,
) -> AppResult<Ao3HtmlPreviewDto> {
    if html.trim().is_empty() {
        return Err(AppError::Validation(
            "Provide an AO3 HTML file or page export to preview.".to_string(),
        ));
    }
    Ok(build_html_preview(&html, custom_css.as_deref()))
}

#[tauri::command]
pub async fn ao3_import_from_html(
    html: String,
    custom_css: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<WorkspaceStateDto> {
    ensure_no_unsaved_project_before_import(&state)?;
    let proj = import_parsed_html_to_project(
        &html,
        custom_css.as_deref(),
        0,
        "Imported from AO3 HTML file",
    )?;
    state.handler.set_project(Some(proj));
    let _ = app.emit("workspace-updated", ());
    let _ = app.emit_to("main", "project-imported", ());
    Ok(build_workspace_state(&state))
}

#[tauri::command]
pub async fn ao3_extract_work_skin_css(input: String) -> AppResult<String> {
    let extracted = Ao3Parser::extract_work_skin_css(&input);
    if extracted.is_empty() {
        return Err(AppError::Validation(
            "No Work Skin CSS found in the provided text or HTML.".to_string(),
        ));
    }
    Ok(extracted)
}

#[tauri::command]
pub async fn ao3_open_external_url(url: String) -> AppResult<()> {
    let parsed = validate_ao3_https_url(&url)?;
    let url_str = parsed.to_string();

    #[cfg(target_os = "linux")]
    let spawn_res = Command::new("xdg-open").arg(&url_str).spawn();

    #[cfg(target_os = "macos")]
    let spawn_res = Command::new("open").arg(&url_str).spawn();

    #[cfg(target_os = "windows")]
    let spawn_res = Command::new("cmd").args(["/C", "start", "", &url_str]).spawn();

    spawn_res.map_err(|e| AppError::Network(format!("Could not open external browser: {}", e)))?;
    Ok(())
}

#[tauri::command]
pub async fn ao3_webview_status(state: State<'_, AppState>) -> AppResult<Ao3WebviewStatusDto> {
    let guard = state.ao3_webview.lock();
    Ok(build_webview_status_dto(&guard))
}

#[tauri::command]
pub async fn ao3_webview_open(
    start_url: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<Ao3WebviewStatusDto> {
    let target_raw = start_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("https://archiveofourown.org/users/login");
    let target_url = validate_ao3_https_url(target_raw)?;

    if let Some(existing_win) = app.get_window(AO3_WINDOW_LABEL) {
        let _ = existing_win.unminimize();
        let _ = existing_win.set_focus();
        if start_url.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false) {
            if let Some(wv) = app.get_webview(AO3_WEBVIEW_LABEL) {
                let _ = wv.navigate(target_url.clone());
            }
        }
        let mut guard = state.ao3_webview.lock();
        guard.is_open = true;
        if guard.current_url.is_empty() {
            guard.current_url = target_url.to_string();
        }
        let dto = build_webview_status_dto(&guard);
        emit_webview_status(&app, &dto);
        return Ok(dto);
    }

    {
        let mut guard = state.ao3_webview.lock();
        guard.is_open = true;
        guard.current_url = target_url.to_string();
        guard.page_title = "Archive of Our Own".to_string();
    }

    let app_for_load = app.clone();
    let app_for_title = app.clone();
    let app_for_download = app.clone();
    let app_for_events = app.clone();

    let init_w = 1120.0;
    let init_h = 760.0;

    let parent_win = WindowBuilder::new(&app, AO3_WINDOW_LABEL)
        .title("AO3 Browser Session (Ensemble)")
        .inner_size(init_w, init_h)
        .min_inner_size(800.0, 560.0)
        .decorations(false)
        .resizable(true)
        .build()
        .map_err(|e| AppError::Network(format!("Could not create AO3 browser window: {}", e)))?;

    let chrome_builder = WebviewBuilder::new(
        AO3_CHROME_LABEL,
        WebviewUrl::App("index.html?window=ao3-browser".into()),
    );
    parent_win
        .add_child(
            chrome_builder,
            LogicalPosition::new(0.0, 0.0),
            LogicalSize::new(init_w, AO3_CHROME_HEIGHT),
        )
        .map_err(|e| AppError::Network(format!("Could not attach AO3 browser titlebar: {}", e)))?;

    let content_builder = WebviewBuilder::new(AO3_WEBVIEW_LABEL, WebviewUrl::External(target_url))
        .on_navigation(is_allowed_ao3_navigation)
        .on_page_load(move |_wv, payload| {
            let url_str = payload.url().to_string();
            let st = app_for_load.state::<AppState>();
            let dto = {
                let mut guard = st.ao3_webview.lock();
                guard.is_open = true;
                guard.current_url = url_str;
                build_webview_status_dto(&guard)
            };
            if matches!(payload.event(), PageLoadEvent::Started | PageLoadEvent::Finished) {
                emit_webview_status(&app_for_load, &dto);
            }
        })
        .on_document_title_changed(move |_wv, title| {
            let st = app_for_title.state::<AppState>();
            let dto = {
                let mut guard = st.ao3_webview.lock();
                guard.page_title = title;
                build_webview_status_dto(&guard)
            };
            emit_webview_status(&app_for_title, &dto);
        })
        .on_download(move |_wv, event| {
            let st = app_for_download.state::<AppState>();
            match event {
                DownloadEvent::Requested { url, destination } => {
                    let is_html = destination
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm"))
                        .unwrap_or(false);
                    if !is_ao3_host(&url) && !is_html {
                        return false;
                    }
                    let temp_path = std::env::temp_dir()
                        .join(format!("ensemble_ao3_dl_{}.html", Uuid::new_v4()));
                    *destination = temp_path.clone();
                    st.ao3_webview
                        .lock()
                        .pending_downloads
                        .insert(url.to_string(), temp_path);
                    true
                }
                DownloadEvent::Finished { url, path, success } => {
                    let tracked = st
                        .ao3_webview
                        .lock()
                        .pending_downloads
                        .remove(url.as_str());
                    let resolved = path.or(tracked);
                    if success {
                        if let Some(file_path) = resolved {
                            if let Ok(bytes) = std::fs::read(&file_path) {
                                let html = String::from_utf8_lossy(&bytes).into_owned();
                                let filename = url
                                    .path_segments()
                                    .and_then(|mut s| s.next_back())
                                    .filter(|n| !n.is_empty())
                                    .unwrap_or("ao3-download.html")
                                    .to_string();
                                let dto = {
                                    let mut guard = st.ao3_webview.lock();
                                    guard.last_downloaded_html = Some(html);
                                    guard.last_downloaded_filename = Some(filename);
                                    build_webview_status_dto(&guard)
                                };
                                emit_webview_status(&app_for_download, &dto);
                            }
                            let _ = std::fs::remove_file(&file_path);
                        }
                    } else if let Some(file_path) = resolved {
                        let _ = std::fs::remove_file(&file_path);
                    }
                    true
                }
                _ => true,
            }
        });

    parent_win
        .add_child(
            content_builder,
            LogicalPosition::new(0.0, AO3_CHROME_HEIGHT),
            LogicalSize::new(init_w, init_h - AO3_CHROME_HEIGHT),
        )
        .map_err(|e| AppError::Network(format!("Could not open AO3 browser content view: {}", e)))?;

    let win_for_events = parent_win.clone();
    parent_win.on_window_event(move |event| match event {
        WindowEvent::Resized(size) => {
            let scale = win_for_events.scale_factor().unwrap_or(1.0);
            let logical = size.to_logical::<f64>(scale);
            let w = logical.width.max(300.0);
            let h = logical.height.max(160.0);
            if let Some(chrome_wv) = app_for_events.get_webview(AO3_CHROME_LABEL) {
                let _ = chrome_wv.set_position(LogicalPosition::new(0.0, 0.0));
                let _ = chrome_wv.set_size(LogicalSize::new(w, AO3_CHROME_HEIGHT));
            }
            if let Some(content_wv) = app_for_events.get_webview(AO3_WEBVIEW_LABEL) {
                let _ = content_wv.set_position(LogicalPosition::new(0.0, AO3_CHROME_HEIGHT));
                let _ = content_wv.set_size(LogicalSize::new(w, (h - AO3_CHROME_HEIGHT).max(100.0)));
            }
        }
        WindowEvent::Destroyed => {
            let st = app_for_events.state::<AppState>();
            let dto = {
                let mut guard = st.ao3_webview.lock();
                guard.is_open = false;
                guard.pending_downloads.clear();
                build_webview_status_dto(&guard)
            };
            emit_webview_status(&app_for_events, &dto);
        }
        _ => {}
    });

    let guard = state.ao3_webview.lock();
    let dto = build_webview_status_dto(&guard);
    emit_webview_status(&app, &dto);
    Ok(dto)
}

#[tauri::command]
pub async fn ao3_webview_navigate(url: String, app: AppHandle) -> AppResult<()> {
    let parsed = validate_ao3_https_url(&url)?;
    let Some(wv) = app.get_webview(AO3_WEBVIEW_LABEL) else {
        return Err(AppError::Validation(
            "AO3 browser window is not open yet.".to_string(),
        ));
    };
    wv.navigate(parsed)
        .map_err(|e| AppError::Network(format!("Could not navigate AO3 browser: {}", e)))?;
    if let Some(win) = app.get_window(AO3_WINDOW_LABEL) {
        let _ = win.set_focus();
    }
    Ok(())
}

#[tauri::command]
pub async fn ao3_webview_history_back(app: AppHandle) -> AppResult<()> {
    if let Some(wv) = app.get_webview(AO3_WEBVIEW_LABEL) {
        wv.eval("window.history.back()")
            .map_err(|e| AppError::Network(format!("Could not go back in AO3 browser: {}", e)))?;
    }
    Ok(())
}

#[tauri::command]
pub async fn ao3_webview_history_forward(app: AppHandle) -> AppResult<()> {
    if let Some(wv) = app.get_webview(AO3_WEBVIEW_LABEL) {
        wv.eval("window.history.forward()")
            .map_err(|e| AppError::Network(format!("Could not go forward in AO3 browser: {}", e)))?;
    }
    Ok(())
}

#[tauri::command]
pub async fn ao3_webview_reload(app: AppHandle) -> AppResult<()> {
    if let Some(wv) = app.get_webview(AO3_WEBVIEW_LABEL) {
        wv.eval("window.location.reload()")
            .map_err(|e| AppError::Network(format!("Could not reload AO3 browser: {}", e)))?;
    }
    Ok(())
}

pub(crate) fn close_ao3_webview_if_open(app: &AppHandle) {
    if let Some(win) = app.get_window(AO3_WINDOW_LABEL) {
        let _ = win.close();
    }
}

#[tauri::command]
pub async fn ao3_webview_close(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<Ao3WebviewStatusDto> {
    close_ao3_webview_if_open(&app);
    let dto = {
        let mut guard = state.ao3_webview.lock();
        guard.is_open = false;
        guard.pending_downloads.clear();
        build_webview_status_dto(&guard)
    };
    emit_webview_status(&app, &dto);
    Ok(dto)
}

#[tauri::command]
pub async fn ao3_webview_capture_work(
    custom_css: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<WorkspaceStateDto> {
    ensure_no_unsaved_project_before_import(&state)?;
    let Some(wv) = app.get_webview(AO3_WEBVIEW_LABEL) else {
        return Err(AppError::Validation(
            "Open the AO3 browser window and navigate to a story first.".to_string(),
        ));
    };

    const CAPTURE_WORK_JS: &str = r#"(() => {
      try {
        const clone = document.documentElement.cloneNode(true);
        clone.querySelectorAll('script, noscript, iframe').forEach((n) => n.remove());
        return JSON.stringify({
          url: window.location.href || '',
          html: '<!DOCTYPE html>\n' + clone.outerHTML,
          error: ''
        });
      } catch (e) {
        return JSON.stringify({ url: window.location.href || '', html: '', error: String(e) });
      }
    })()"#;

    let payload: CapturedWorkPayload = eval_webview_capture_json(&wv, CAPTURE_WORK_JS).await?;
    if !payload.error.is_empty() {
        return Err(AppError::Network(format!(
            "Page capture script failed: {}",
            payload.error
        )));
    }
    validate_ao3_https_url(&payload.url)?;

    let work_id = extract_work_id_from_url(&payload.url);
    let proj = import_parsed_html_to_project(
        &payload.html,
        custom_css.as_deref(),
        work_id,
        "Imported from AO3 In-App Browser",
    )?;

    state.handler.set_project(Some(proj));
    let _ = app.emit("workspace-updated", ());
    let _ = app.emit_to("main", "project-imported", ());
    Ok(build_workspace_state(&state))
}

#[tauri::command]
pub async fn ao3_webview_capture_skin(app: AppHandle) -> AppResult<String> {
    let Some(wv) = app.get_webview(AO3_WEBVIEW_LABEL) else {
        return Err(AppError::Validation(
            "Open the AO3 browser window and navigate to a Work Skin page first.".to_string(),
        ));
    };

    const CAPTURE_SKIN_JS: &str = r#"(() => {
      try {
        const ta = document.querySelector('textarea#skin_css');
        const pre = document.querySelector('#main pre, pre');
        const ws = document.querySelector('style#workskin');
        const css = (ta && ta.value) || (pre && pre.textContent) || (ws && ws.textContent) || '';
        return JSON.stringify({
          url: window.location.href || '',
          css: String(css || '').trim(),
          error: ''
        });
      } catch (e) {
        return JSON.stringify({ url: window.location.href || '', css: '', error: String(e) });
      }
    })()"#;

    let payload: CapturedSkinPayload = eval_webview_capture_json(&wv, CAPTURE_SKIN_JS).await?;
    if !payload.error.is_empty() {
        return Err(AppError::Network(format!(
            "Work Skin capture failed: {}",
            payload.error
        )));
    }
    validate_ao3_https_url(&payload.url)?;

    let extracted = Ao3Parser::extract_work_skin_css(&payload.css);
    if extracted.is_empty() {
        return Err(AppError::Validation(
            "No Work Skin CSS found on this page. Open a Work Skin (/skins/<id>) or a story using a Work Skin.".to_string(),
        ));
    }
    Ok(extracted)
}

#[tauri::command]
pub async fn ao3_webview_import_captured_download(
    custom_css: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<WorkspaceStateDto> {
    ensure_no_unsaved_project_before_import(&state)?;
    let html = {
        let guard = state.ao3_webview.lock();
        guard.last_downloaded_html.clone()
    }
    .ok_or_else(|| {
        AppError::Validation("No downloaded AO3 HTML file has been captured yet.".to_string())
    })?;

    let proj = import_parsed_html_to_project(
        &html,
        custom_css.as_deref(),
        0,
        "Imported from AO3 Download HTML",
    )?;

    let dto = {
        let mut guard = state.ao3_webview.lock();
        guard.last_downloaded_html = None;
        guard.last_downloaded_filename = None;
        build_webview_status_dto(&guard)
    };
    emit_webview_status(&app, &dto);

    state.handler.set_project(Some(proj));
    let _ = app.emit("workspace-updated", ());
    let _ = app.emit_to("main", "project-imported", ());
    Ok(build_workspace_state(&state))
}
