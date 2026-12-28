use crate::commands::browser::AO3_WEBVIEW_LABEL;
use crate::error::{AppError, AppResult};
use crate::state::{AppState, StagedAo3UploadInspection};
use ensemble_theme::ThemeManager;
use ensemble_to_ao3::{
    is_allowed_ao3_cookie_domain, parse_ao3_work_url, verify_upload_safety, Ao3CookieStore,
    Ao3DirectClient, Ao3ErrorKind, Ao3StoredCookie, Ao3UploadError, Ao3UploadMode, Ao3VaultStatus,
    Ao3VerificationReport, LocalChapterSnapshot, LocalProjectSnapshot, PlannedUploadAction,
};
use serde::{Deserialize, Serialize};
use std::time::Instant;
use tauri::{AppHandle, Emitter, Manager, State};

const AO3_WRITE_COOLDOWN_SECS: u64 = 30;
const AO3_STAGE_EVENT: &str = "ao3-upload-stage";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Ao3StagePayload<'a> {
    stage: &'a str,
}

fn emit_stage(app: &AppHandle, stage: &str) {
    let _ = app.emit(AO3_STAGE_EVENT, Ao3StagePayload { stage });
}

fn require_direct_upload_flag() -> AppResult<()> {
    let enabled = ThemeManager::instance().settings().flag_ao3_direct_upload;
    if !enabled {
        return Err(AppError::Validation(
            "Enable 'Allow Upload of Fanworks to Archive of Our Own Directly (Beta)' in Settings > Flags first.".to_string(),
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ao3UploadStatusDto {
    pub flag_enabled: bool,
    pub vault: Ao3VaultStatus,
    pub browser_open: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ao3SessionCheckDto {
    pub ok: bool,
    pub username: String,
    pub error_kind: Option<Ao3ErrorKind>,
    pub cf_ray: Option<String>,
    pub retry_after_secs: Option<u64>,
    pub message: String,
    pub vault: Ao3VaultStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ao3InspectResultDto {
    pub ok: bool,
    pub error_kind: Option<Ao3ErrorKind>,
    pub cf_ray: Option<String>,
    pub retry_after_secs: Option<u64>,
    pub message: String,
    pub report: Option<Ao3VerificationReport>,
    pub upload_mode: Ao3UploadMode,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ao3UploadExecuteResultDto {
    pub ok: bool,
    pub error_kind: Option<Ao3ErrorKind>,
    pub cf_ray: Option<String>,
    pub retry_after_secs: Option<u64>,
    pub chapter_id: Option<u64>,
    pub result_url: String,
    pub is_draft: bool,
    pub action_kind: String,
    pub message: String,
}

fn inspect_error_dto(err: Ao3UploadError, upload_mode: Ao3UploadMode) -> Ao3InspectResultDto {
    Ao3InspectResultDto {
        ok: false,
        error_kind: Some(err.kind()),
        cf_ray: err.cf_ray().map(ToOwned::to_owned),
        retry_after_secs: err.retry_after_secs(),
        message: err.to_string(),
        report: None,
        upload_mode,
    }
}

fn execute_error_dto(err: Ao3UploadError) -> Ao3UploadExecuteResultDto {
    Ao3UploadExecuteResultDto {
        ok: false,
        error_kind: Some(err.kind()),
        cf_ray: err.cf_ray().map(ToOwned::to_owned),
        retry_after_secs: err.retry_after_secs(),
        chapter_id: None,
        result_url: String::new(),
        is_draft: false,
        action_kind: String::new(),
        message: err.to_string(),
    }
}

fn parse_mode(raw: &str) -> AppResult<Ao3UploadMode> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "draft" => Ok(Ao3UploadMode::Draft),
        "ask" => Ok(Ao3UploadMode::Ask),
        "publish" => Ok(Ao3UploadMode::Publish),
        other => Err(AppError::Validation(format!(
            "Invalid AO3 upload mode '{}'. Expected draft, ask, or publish.",
            other
        ))),
    }
}

fn build_local_snapshot(
    state: &AppState,
    target_chapter_index: Option<usize>,
) -> AppResult<LocalProjectSnapshot> {
    let ws_arc = state.handler.workspace();
    let mut ws = ws_arc.lock();
    let proj = ws.project.as_mut().ok_or(AppError::NoActiveProject)?;
    let target_idx = target_chapter_index
        .unwrap_or(proj.active_chapter_index)
        .min(proj.chapters.len().saturating_sub(1));

    let mut chapters = Vec::with_capacity(proj.chapters.len());
    for (idx, ch) in proj.chapters.iter_mut().enumerate() {
        ch.ensure_loaded();
        chapters.push(LocalChapterSnapshot {
            index: idx,
            title: ch.title.clone(),
            html: ch.html.clone(),
        });
    }

    Ok(LocalProjectSnapshot {
        ao3_work_url: proj.ao3_work_url.clone(),
        title: proj.title.clone(),
        author: proj.author.clone(),
        fandoms: proj.fandoms.clone(),
        chapters,
        target_chapter_index: target_idx,
    })
}

async fn unlock_cookie_header_nonblocking(
    app: &AppHandle,
    store: Ao3CookieStore,
) -> Result<String, Ao3UploadError> {
    emit_stage(app, "decrypting");
    tokio::task::spawn_blocking(move || store.cookie_header_for_ao3())
        .await
        .map_err(|e| Ao3UploadError::Storage(format!("Vault unlock worker failed: {}", e)))?
}

/// Fast async status query backed by non-secret `auth_meta.json` and in-memory status cache.
/// Never caches cookie values. Only invokes a background `spawn_blocking` decrypt if a legacy
/// `cookies.vault` exists on disk without an accompanying `auth_meta.json`.
#[tauri::command]
pub async fn ao3_upload_get_status(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<Ao3UploadStatusDto> {
    let flag_enabled = ThemeManager::instance().settings().flag_ao3_direct_upload;
    let browser_open = state.ao3_webview.lock().is_open;

    if let Some(cached) = state.ao3_vault_status_cache.lock().clone() {
        return Ok(Ao3UploadStatusDto {
            flag_enabled,
            vault: cached,
            browser_open,
        });
    }

    let store = Ao3CookieStore::open_default();
    let (cached, needs_decrypt) = store.cached_status();
    let vault = if needs_decrypt {
        emit_stage(&app, "decrypting");
        let unlocked = tokio::task::spawn_blocking(move || store.unlock_and_sync_status())
            .await
            .map_err(|e| AppError::Auth(format!("Vault unlock worker failed: {}", e)))?;
        emit_stage(&app, "idle");
        unlocked
    } else {
        cached
    };

    *state.ao3_vault_status_cache.lock() = Some(vault.clone());
    Ok(Ao3UploadStatusDto {
        flag_enabled,
        vault,
        browser_open,
    })
}

#[tauri::command]
pub async fn ao3_upload_set_mode(
    mode: String,
    state: State<'_, AppState>,
) -> AppResult<Ao3VaultStatus> {
    let parsed = parse_mode(&mode)?;
    let vault = tokio::task::spawn_blocking(move || {
        Ao3CookieStore::open_default().set_upload_mode(parsed)
    })
    .await
    .map_err(|e| AppError::Validation(format!("Mode update worker failed: {}", e)))?
    .map_err(|e| AppError::Validation(e.to_string()))?;
    *state.ao3_vault_status_cache.lock() = Some(vault.clone());
    Ok(vault)
}

#[tauri::command]
pub async fn ao3_upload_open_auth_browser(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<Ao3UploadStatusDto> {
    require_direct_upload_flag()?;
    let login_url = "https://archiveofourown.org/users/login".to_string();
    crate::commands::net::ao3_webview_open(Some(login_url), app.clone(), state.clone()).await?;
    ao3_upload_get_status(app, state).await
}

#[tauri::command]
pub async fn ao3_upload_capture_browser_auth(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<Ao3SessionCheckDto> {
    require_direct_upload_flag()?;
    let Some(wv) = app.get_webview(AO3_WEBVIEW_LABEL) else {
        return Err(AppError::Validation(
            "Open the AO3 Sign-In Browser first and finish logging into archiveofourown.org."
                .to_string(),
        ));
    };

    let raw_cookies = wv.cookies().map_err(|e| {
        AppError::Auth(format!(
            "Could not read cookies from the AO3 Sign-In Browser: {}",
            e
        ))
    })?;

    let stored: Vec<Ao3StoredCookie> = raw_cookies
        .into_iter()
        .filter(|c| {
            c.domain()
                .map(is_allowed_ao3_cookie_domain)
                .unwrap_or(false)
        })
        .map(|c| Ao3StoredCookie {
            name: c.name().to_string(),
            value: c.value().to_string(),
            domain: c
                .domain()
                .unwrap_or("archiveofourown.org")
                .to_string(),
            path: c.path().unwrap_or("/").to_string(),
            secure: c.secure().unwrap_or(true),
            http_only: c.http_only().unwrap_or(false),
            expires_at: c.expires_datetime().map(|dt| dt.unix_timestamp()),
        })
        .collect();

    // Build transient Cookie header directly from the just-captured cookies for verification
    // so we do not decrypt the vault immediately after encrypting it.
    let cookie_header: String = stored
        .iter()
        .filter(|c| !c.name.trim().is_empty() && !c.value.trim().is_empty())
        .map(|c| format!("{}={}", c.name, c.value))
        .collect::<Vec<_>>()
        .join("; ");

    emit_stage(&app, "encrypting");
    let store_for_save = Ao3CookieStore::open_default();
    let save_res = tokio::task::spawn_blocking(move || {
        store_for_save.save_cookies(stored, String::new(), Vec::new())
    })
    .await
    .map_err(|e| AppError::Auth(format!("Vault encryption worker failed: {}", e)))?;

    let saved_vault = match save_res {
        Ok(v) => v,
        Err(err) => {
            emit_stage(&app, "idle");
            let fallback = Ao3CookieStore::open_default().cached_status().0;
            *state.ao3_vault_status_cache.lock() = Some(fallback.clone());
            return Ok(Ao3SessionCheckDto {
                ok: false,
                username: String::new(),
                error_kind: Some(err.kind()),
                cf_ray: err.cf_ray().map(ToOwned::to_owned),
                retry_after_secs: err.retry_after_secs(),
                message: err.to_string(),
                vault: fallback,
            });
        }
    };
    *state.ao3_vault_status_cache.lock() = Some(saved_vault.clone());

    let client = match Ao3DirectClient::new() {
        Ok(c) => c,
        Err(err) => {
            emit_stage(&app, "idle");
            return Ok(Ao3SessionCheckDto {
                ok: false,
                username: String::new(),
                error_kind: Some(err.kind()),
                cf_ray: err.cf_ray().map(ToOwned::to_owned),
                retry_after_secs: err.retry_after_secs(),
                message: err.to_string(),
                vault: saved_vault,
            });
        }
    };

    emit_stage(&app, "verifying");
    let verify_res = client.verify_session_with_cookie_header(&cookie_header).await;
    emit_stage(&app, "idle");

    match verify_res {
        Ok(username) => {
            let u_clone = username.clone();
            let updated_vault = tokio::task::spawn_blocking(move || {
                Ao3CookieStore::open_default().update_verified_identity(u_clone, Vec::new())
            })
            .await
            .ok()
            .and_then(Result::ok)
            .unwrap_or(saved_vault);
            *state.ao3_vault_status_cache.lock() = Some(updated_vault.clone());
            Ok(Ao3SessionCheckDto {
                ok: true,
                username: username.clone(),
                error_kind: None,
                cf_ray: None,
                retry_after_secs: None,
                message: format!(
                    "Captured and encrypted AO3 session for '{}' inside the isolated upload vault.",
                    username
                ),
                vault: updated_vault,
            })
        }
        Err(err) => Ok(Ao3SessionCheckDto {
            ok: false,
            username: String::new(),
            error_kind: Some(err.kind()),
            cf_ray: err.cf_ray().map(ToOwned::to_owned),
            retry_after_secs: err.retry_after_secs(),
            message: err.to_string(),
            vault: saved_vault,
        }),
    }
}

#[tauri::command]
pub async fn ao3_upload_verify_session(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<Ao3SessionCheckDto> {
    require_direct_upload_flag()?;
    let store = Ao3CookieStore::open_default();

    let cookie_header = match unlock_cookie_header_nonblocking(&app, store.clone()).await {
        Ok(hdr) => hdr,
        Err(err) => {
            emit_stage(&app, "idle");
            let vault = store.cached_status().0;
            *state.ao3_vault_status_cache.lock() = Some(vault.clone());
            return Ok(Ao3SessionCheckDto {
                ok: false,
                username: String::new(),
                error_kind: Some(err.kind()),
                cf_ray: err.cf_ray().map(ToOwned::to_owned),
                retry_after_secs: err.retry_after_secs(),
                message: err.to_string(),
                vault,
            });
        }
    };

    let client = match Ao3DirectClient::new() {
        Ok(c) => c,
        Err(err) => {
            emit_stage(&app, "idle");
            let vault = store.cached_status().0;
            return Ok(Ao3SessionCheckDto {
                ok: false,
                username: String::new(),
                error_kind: Some(err.kind()),
                cf_ray: err.cf_ray().map(ToOwned::to_owned),
                retry_after_secs: err.retry_after_secs(),
                message: err.to_string(),
                vault,
            });
        }
    };

    emit_stage(&app, "verifying");
    let verify_res = client.verify_session_with_cookie_header(&cookie_header).await;
    emit_stage(&app, "idle");

    match verify_res {
        Ok(username) => {
            let u_clone = username.clone();
            let updated_vault = tokio::task::spawn_blocking(move || {
                Ao3CookieStore::open_default().update_verified_identity(u_clone, Vec::new())
            })
            .await
            .ok()
            .and_then(Result::ok)
            .unwrap_or_else(|| store.cached_status().0);
            *state.ao3_vault_status_cache.lock() = Some(updated_vault.clone());
            Ok(Ao3SessionCheckDto {
                ok: true,
                username: username.clone(),
                error_kind: None,
                cf_ray: None,
                retry_after_secs: None,
                message: format!("Session verified as '{}'.", username),
                vault: updated_vault,
            })
        }
        Err(err) => {
            let vault = store.cached_status().0;
            *state.ao3_vault_status_cache.lock() = Some(vault.clone());
            Ok(Ao3SessionCheckDto {
                ok: false,
                username: String::new(),
                error_kind: Some(err.kind()),
                cf_ray: err.cf_ray().map(ToOwned::to_owned),
                retry_after_secs: err.retry_after_secs(),
                message: err.to_string(),
                vault,
            })
        }
    }
}

#[tauri::command]
pub async fn ao3_upload_clear_auth(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<Ao3UploadStatusDto> {
    let vault = tokio::task::spawn_blocking(|| Ao3CookieStore::open_default().clear_auth())
        .await
        .map_err(|e| AppError::Auth(format!("Vault clear worker failed: {}", e)))?
        .map_err(|e| AppError::Auth(e.to_string()))?;

    state.staged_ao3_upload.lock().take();
    *state.ao3_vault_status_cache.lock() = Some(vault.clone());

    if let Some(wv) = app.get_webview(AO3_WEBVIEW_LABEL) {
        if let Ok(cookies) = wv.cookies() {
            for cookie in cookies {
                if cookie
                    .domain()
                    .map(is_allowed_ao3_cookie_domain)
                    .unwrap_or(false)
                {
                    let _ = wv.delete_cookie(cookie);
                }
            }
        }
    }

    Ok(Ao3UploadStatusDto {
        flag_enabled: ThemeManager::instance().settings().flag_ao3_direct_upload,
        vault,
        browser_open: state.ao3_webview.lock().is_open,
    })
}

#[tauri::command]
pub async fn ao3_upload_inspect_project(
    target_chapter_index: Option<usize>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<Ao3InspectResultDto> {
    require_direct_upload_flag()?;
    let store = Ao3CookieStore::open_default();
    let upload_mode = store.upload_mode();
    let local = build_local_snapshot(&state, target_chapter_index)?;

    let parsed = match parse_ao3_work_url(&local.ao3_work_url) {
        Ok(p) => p,
        Err(err) => return Ok(inspect_error_dto(err, upload_mode)),
    };

    let cookie_header = match unlock_cookie_header_nonblocking(&app, store.clone()).await {
        Ok(hdr) => hdr,
        Err(err) => {
            emit_stage(&app, "idle");
            return Ok(inspect_error_dto(err, upload_mode));
        }
    };

    let client = match Ao3DirectClient::new() {
        Ok(c) => c,
        Err(err) => {
            emit_stage(&app, "idle");
            return Ok(inspect_error_dto(err, upload_mode));
        }
    };

    emit_stage(&app, "inspecting");
    let inspect_res = client
        .inspect_work_with_cookie_header(&cookie_header, parsed.work_id)
        .await;
    emit_stage(&app, "idle");

    let (signed_in_user, remote) = match inspect_res {
        Ok(v) => v,
        Err(err) => return Ok(inspect_error_dto(err, upload_mode)),
    };

    let u_clone = signed_in_user.clone();
    let pseuds: Vec<String> = remote
        .authors
        .iter()
        .filter(|a| a.username.eq_ignore_ascii_case(&signed_in_user))
        .map(|a| a.pseud.clone())
        .collect();
    if let Ok(Ok(updated)) = tokio::task::spawn_blocking(move || {
        Ao3CookieStore::open_default().update_verified_identity(u_clone, pseuds)
    })
    .await
    {
        *state.ao3_vault_status_cache.lock() = Some(updated);
    }

    let report = match verify_upload_safety(&local, &signed_in_user, &remote) {
        Ok(r) => r,
        Err(err) => return Ok(inspect_error_dto(err, upload_mode)),
    };

    if report.ok {
        if let Some(ref action) = report.planned_action {
            let idx = match action {
                PlannedUploadAction::AppendNewChapter { chapter_index, .. }
                | PlannedUploadAction::UpdateExistingChapter { chapter_index, .. } => *chapter_index,
            };
            if let Some(ch) = local.chapters.get(idx) {
                *state.staged_ao3_upload.lock() = Some(StagedAo3UploadInspection {
                    verification_token: report.verification_token.clone(),
                    report: report.clone(),
                    chapter_html: ch.html.clone(),
                    chapter_title: ch.title.clone(),
                });
            }
        }
    } else {
        state.staged_ao3_upload.lock().take();
    }

    let message = report
        .blocking_error
        .clone()
        .unwrap_or_else(|| "All safety checks passed. Ready to upload.".to_string());

    Ok(Ao3InspectResultDto {
        ok: report.ok,
        error_kind: if report.ok {
            None
        } else if !report.conflicts.is_empty() {
            Some(Ao3ErrorKind::StructureConflict)
        } else if report
            .checks
            .iter()
            .any(|c| c.id == "author_owner" && c.status == "fail")
        {
            Some(Ao3ErrorKind::AuthorMismatch)
        } else {
            Some(Ao3ErrorKind::WorkMismatch)
        },
        cf_ray: None,
        retry_after_secs: None,
        message,
        report: Some(report),
        upload_mode,
    })
}

#[tauri::command]
pub async fn ao3_upload_execute(
    verification_token: String,
    publish_override: Option<bool>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<Ao3UploadExecuteResultDto> {
    require_direct_upload_flag()?;

    {
        let last = state.last_ao3_write_at.lock();
        if let Some(ts) = *last {
            let elapsed = ts.elapsed().as_secs();
            if elapsed < AO3_WRITE_COOLDOWN_SECS {
                let wait = AO3_WRITE_COOLDOWN_SECS - elapsed;
                return Ok(execute_error_dto(Ao3UploadError::RateLimited {
                    retry_after_secs: Some(wait),
                    message: format!(
                        "Cooling down between AO3 write requests to avoid triggering rate limits. Wait {} second(s).",
                        wait
                    ),
                }));
            }
        }
    }

    let staged = state
        .staged_ao3_upload
        .lock()
        .clone()
        .ok_or_else(|| {
            AppError::Validation(
                "No verified upload inspection is staged. Run the safety check first.".to_string(),
            )
        })?;

    if !staged.report.ok || staged.verification_token != verification_token.trim() {
        return Err(AppError::Validation(
            "Verification token mismatch or safety checks failed. Re-run the safety check before uploading.".to_string(),
        ));
    }

    let Some(action) = staged.report.planned_action.clone() else {
        return Err(AppError::Validation(
            "No upload action is planned.".to_string(),
        ));
    };

    let store = Ao3CookieStore::open_default();
    let mode = store.upload_mode();
    let as_draft = match mode {
        Ao3UploadMode::Draft => true,
        Ao3UploadMode::Publish => false,
        Ao3UploadMode::Ask => !publish_override.unwrap_or(false),
    };

    let cookie_header = match unlock_cookie_header_nonblocking(&app, store).await {
        Ok(hdr) => hdr,
        Err(err) => {
            emit_stage(&app, "idle");
            return Ok(execute_error_dto(err));
        }
    };

    let client = match Ao3DirectClient::new() {
        Ok(c) => c,
        Err(err) => {
            emit_stage(&app, "idle");
            return Ok(execute_error_dto(err));
        }
    };

    *state.last_ao3_write_at.lock() = Some(Instant::now());
    emit_stage(&app, "uploading");

    let (action_kind, outcome_res) = match action {
        PlannedUploadAction::AppendNewChapter { position, .. } => (
            "append_new_chapter".to_string(),
            client
                .upload_new_chapter_with_cookie_header(
                    &cookie_header,
                    staged.report.work_id,
                    &staged.chapter_title,
                    &staged.chapter_html,
                    position,
                    as_draft,
                )
                .await,
        ),
        PlannedUploadAction::UpdateExistingChapter { chapter_id, .. } => (
            "update_existing_chapter".to_string(),
            client
                .update_existing_chapter_with_cookie_header(
                    &cookie_header,
                    staged.report.work_id,
                    chapter_id,
                    &staged.chapter_title,
                    &staged.chapter_html,
                )
                .await,
        ),
    };

    emit_stage(&app, "idle");

    match outcome_res {
        Ok(outcome) => {
            state.staged_ao3_upload.lock().take();
            let message = if action_kind == "update_existing_chapter" {
                format!("Updated '{}' on AO3.", staged.chapter_title)
            } else if outcome.is_draft {
                format!("Saved '{}' as a draft on AO3.", staged.chapter_title)
            } else {
                format!("Published '{}' to AO3.", staged.chapter_title)
            };
            Ok(Ao3UploadExecuteResultDto {
                ok: true,
                error_kind: None,
                cf_ray: None,
                retry_after_secs: None,
                chapter_id: outcome.chapter_id,
                result_url: outcome.result_url,
                is_draft: outcome.is_draft,
                action_kind,
                message,
            })
        }
        Err(err) => Ok(execute_error_dto(err)),
    }
}
