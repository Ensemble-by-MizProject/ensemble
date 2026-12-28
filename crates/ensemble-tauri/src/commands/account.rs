use crate::commands::marketplace::{
    evaluate_skill_candidate, sync_revocations_internal, RemoteSkillInspectionDto,
};
use crate::error::{AppError, AppResult};
use crate::state::{AppState, StagedRemoteSkillInspection};
use ensemble_account::{
    clear_account_session, count_missing_synced_skills, generate_pkce_bundle,
    load_account_session, save_account_session, unconfirmed_revocation, AccountError,
    ConnectedDeviceSessionDto, DeviceLoginCheckResult, LoopbackOAuthListener,
    MizProjectAccountClient, MizProjectUserDto, SkillSyncMode, StoredAccountSession,
    SyncedSkillRecordDto,
};
use ensemble_mcp::{
    install_remote_skill_bytes, load_community_sources, McpAgentInstaller,
};
use ensemble_net::{
    fetch_sealed_bundle_manifest, fetch_single_skill_markdown, parse_sealed_release_tag,
    probe_github_sealed_release, probe_github_specific_sealed_tag,
    verify_single_skill_against_sealed_manifest, MarketplaceEndpointsConfig,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MizProjectAccountStatusDto {
    pub signed_in: bool,
    pub user: Option<MizProjectUserDto>,
    pub portal_url: String,
    pub dev_override_active: bool,
    pub skip_remote_scouring: bool,
    pub skill_sync_mode: SkillSyncMode,
    pub synced_skills: Vec<SyncedSkillRecordDto>,
    pub missing_skills_count: usize,
    pub offline_warning: Option<String>,
    #[serde(default)]
    pub revocation_confirmed: Option<bool>,
    #[serde(default)]
    pub revocation_warning: Option<String>,
    #[serde(default)]
    pub remote_sign_out_notice: Option<String>,
    #[serde(default)]
    pub current_family_id: Option<String>,
    #[serde(default)]
    pub last_device_check_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountSkillSyncResultDto {
    pub mode: SkillSyncMode,
    pub auto_installed_slugs: Vec<String>,
    pub skipped_messages: Vec<String>,
    pub staged_inspection: Option<RemoteSkillInspectionDto>,
    pub status: MizProjectAccountStatusDto,
}

fn device_label() -> String {
    format!("Ensemble Desktop 1.3.0 ({})", std::env::consts::OS)
}

fn local_installed_skill_keys() -> BTreeSet<String> {
    let skills_root = McpAgentInstaller::local_skills_root();
    let manifest = load_community_sources(&skills_root);
    manifest
        .skills
        .keys()
        .map(|k| k.trim().to_ascii_lowercase())
        .collect()
}

fn signed_out_status(cfg: &MarketplaceEndpointsConfig) -> MizProjectAccountStatusDto {
    MizProjectAccountStatusDto {
        signed_in: false,
        user: None,
        portal_url: cfg.web_portal_url.clone(),
        dev_override_active: cfg.dev_override_active,
        skip_remote_scouring: cfg.skip_remote_scouring,
        skill_sync_mode: SkillSyncMode::Manual,
        synced_skills: Vec::new(),
        missing_skills_count: 0,
        offline_warning: None,
        revocation_confirmed: None,
        revocation_warning: None,
        remote_sign_out_notice: None,
        current_family_id: None,
        last_device_check_at: None,
    }
}

fn status_from_session(
    cfg: &MarketplaceEndpointsConfig,
    session: &StoredAccountSession,
    offline_warning: Option<String>,
) -> MizProjectAccountStatusDto {
    let local_keys = local_installed_skill_keys();
    let missing_skills_count = count_missing_synced_skills(&session.cached_skills, &local_keys);
    MizProjectAccountStatusDto {
        signed_in: true,
        user: Some(session.user.clone()),
        portal_url: cfg.web_portal_url.clone(),
        dev_override_active: cfg.dev_override_active,
        skip_remote_scouring: cfg.skip_remote_scouring,
        skill_sync_mode: session.skill_sync_mode,
        synced_skills: session.cached_skills.clone(),
        missing_skills_count,
        offline_warning,
        revocation_confirmed: None,
        revocation_warning: None,
        remote_sign_out_notice: None,
        current_family_id: session.family_id.clone(),
        last_device_check_at: None,
    }
}

fn map_account_error(err: AccountError) -> AppError {
    match err {
        AccountError::Validation(m) => AppError::Validation(m),
        AccountError::OAuth(m) | AccountError::Unauthorized(m) => AppError::Auth(m),
        AccountError::Network(m) => AppError::Network(m),
        AccountError::Storage(m) => AppError::Io(std::io::Error::other(m)),
    }
}

fn open_system_browser(url_str: &str) -> AppResult<()> {
    #[cfg(target_os = "linux")]
    let spawn_res = Command::new("xdg-open").arg(url_str).spawn();

    #[cfg(target_os = "macos")]
    let spawn_res = Command::new("open").arg(url_str).spawn();

    #[cfg(target_os = "windows")]
    let spawn_res = Command::new("cmd").args(["/C", "start", "", url_str]).spawn();

    spawn_res.map_err(|e| AppError::Network(format!("Could not open browser for OAuth: {}", e)))?;
    Ok(())
}

fn session_override_flag(cfg: &MarketplaceEndpointsConfig) -> bool {
    cfg.dev_override_active || cfg.web_overridden
}

fn emit_status_changed(app: &AppHandle, status: &MizProjectAccountStatusDto) {
    let _ = app.emit("account-status-changed", status.clone());
}

async fn refresh_session_and_skills(
    cfg: &MarketplaceEndpointsConfig,
    existing: &StoredAccountSession,
) -> Result<StoredAccountSession, AccountError> {
    let dev_flag = session_override_flag(cfg);
    let client = MizProjectAccountClient::new(&cfg.web_portal_url, dev_flag)?;
    let mut active = client.ensure_valid_session(existing, dev_flag).await?;
    let sync = client.fetch_synced_skills(&active.access_token).await?;
    active.skill_sync_mode = sync.sync_mode;
    active.cached_skills = sync.skills;
    save_account_session(dev_flag, &active)?;
    Ok(active)
}

#[tauri::command]
pub async fn account_get_status() -> AppResult<MizProjectAccountStatusDto> {
    let cfg = MarketplaceEndpointsConfig::from_env();
    let dev_flag = session_override_flag(&cfg);
    let Some(stored) = load_account_session(dev_flag) else {
        return Ok(signed_out_status(&cfg));
    };

    match refresh_session_and_skills(&cfg, &stored).await {
        Ok(fresh) => {
            let mut status = status_from_session(&cfg, &fresh, None);
            status.last_device_check_at = Some(chrono::Utc::now().to_rfc3339());
            Ok(status)
        }
        Err(AccountError::Unauthorized(_)) => {
            let _ = clear_account_session(dev_flag);
            let mut status = signed_out_status(&cfg);
            status.remote_sign_out_notice = Some(
                "This device was signed out remotely. Sign in again to reconnect.".to_string(),
            );
            Ok(status)
        }
        Err(err) => Ok(status_from_session(&cfg, &stored, Some(err.to_string()))),
    }
}

#[tauri::command]
pub async fn account_begin_oauth_sign_in(
    app: AppHandle,
) -> AppResult<MizProjectAccountStatusDto> {
    let cfg = MarketplaceEndpointsConfig::from_env();
    let dev_flag = session_override_flag(&cfg);
    let client = MizProjectAccountClient::new(&cfg.web_portal_url, dev_flag)
        .map_err(map_account_error)?;

    let pkce = generate_pkce_bundle();
    let listener = LoopbackOAuthListener::bind()
        .await
        .map_err(map_account_error)?;
    let redirect_uri = listener.redirect_uri().to_string();
    let authorize_url = client
        .build_authorize_url(&redirect_uri, &pkce.code_challenge, &pkce.state)
        .map_err(map_account_error)?;

    open_system_browser(&authorize_url)?;

    let callback = listener
        .wait_for_callback(&pkce.state, Duration::from_secs(180))
        .await
        .map_err(map_account_error)?;

    let mut session = client
        .exchange_code(
            &callback.code,
            &redirect_uri,
            &pkce.code_verifier,
            &device_label(),
        )
        .await
        .map_err(map_account_error)?;

    if let Ok(sync) = client.fetch_synced_skills(&session.access_token).await {
        session.skill_sync_mode = sync.sync_mode;
        session.cached_skills = sync.skills;
    }

    save_account_session(dev_flag, &session).map_err(map_account_error)?;
    let status = status_from_session(&cfg, &session, None);
    emit_status_changed(&app, &status);
    Ok(status)
}

#[tauri::command]
pub async fn account_sign_out(app: AppHandle) -> AppResult<MizProjectAccountStatusDto> {
    let cfg = MarketplaceEndpointsConfig::from_env();
    let dev_flag = session_override_flag(&cfg);

    let outcome = if let Some(stored) = load_account_session(dev_flag) {
        if let Ok(client) = MizProjectAccountClient::new(&cfg.web_portal_url, dev_flag) {
            client.revoke_session(&stored).await
        } else {
            unconfirmed_revocation(None)
        }
    } else {
        ensemble_account::RevocationOutcome {
            confirmed: true,
            status_code: Some(200),
            warning: None,
        }
    };

    // Always clear local credentials even if server revocation could not be confirmed.
    clear_account_session(dev_flag).map_err(map_account_error)?;

    let mut status = signed_out_status(&cfg);
    status.revocation_confirmed = Some(outcome.confirmed);
    status.revocation_warning = outcome.warning;
    emit_status_changed(&app, &status);
    Ok(status)
}

#[tauri::command]
pub async fn account_sign_out_all_devices(
    app: AppHandle,
) -> AppResult<MizProjectAccountStatusDto> {
    let cfg = MarketplaceEndpointsConfig::from_env();
    let dev_flag = session_override_flag(&cfg);

    let outcome = if let Some(stored) = load_account_session(dev_flag) {
        if let Ok(client) = MizProjectAccountClient::new(&cfg.web_portal_url, dev_flag) {
            let access_token = match client.ensure_valid_session(&stored, dev_flag).await {
                Ok(valid) => valid.access_token,
                Err(_) => stored.access_token.clone(),
            };
            client.revoke_all_devices(&access_token).await
        } else {
            unconfirmed_revocation(None)
        }
    } else {
        ensemble_account::RevocationOutcome {
            confirmed: true,
            status_code: Some(200),
            warning: None,
        }
    };

    // Always clear local credentials even if server revocation could not be confirmed.
    clear_account_session(dev_flag).map_err(map_account_error)?;

    let mut status = signed_out_status(&cfg);
    status.revocation_confirmed = Some(outcome.confirmed);
    status.revocation_warning = outcome.warning;
    emit_status_changed(&app, &status);
    Ok(status)
}

#[tauri::command]
pub async fn account_list_device_sessions() -> AppResult<Vec<ConnectedDeviceSessionDto>> {
    let cfg = MarketplaceEndpointsConfig::from_env();
    let dev_flag = session_override_flag(&cfg);
    let stored = load_account_session(dev_flag)
        .ok_or_else(|| AppError::Auth("Sign in to your MizProject Account first.".to_string()))?;

    let client = MizProjectAccountClient::new(&cfg.web_portal_url, dev_flag)
        .map_err(map_account_error)?;
    let active = client
        .ensure_valid_session(&stored, dev_flag)
        .await
        .map_err(map_account_error)?;

    match client.list_device_sessions(&active.access_token).await {
        Ok(list) => Ok(list),
        Err(AccountError::Unauthorized(_)) => {
            let refreshed = client
                .refresh_session(&active)
                .await
                .map_err(map_account_error)?;
            save_account_session(dev_flag, &refreshed).map_err(map_account_error)?;
            client
                .list_device_sessions(&refreshed.access_token)
                .await
                .map_err(map_account_error)
        }
        Err(err) => Err(map_account_error(err)),
    }
}

#[tauri::command]
pub async fn account_revoke_device_session(
    family_id: String,
    app: AppHandle,
) -> AppResult<Vec<ConnectedDeviceSessionDto>> {
    let cfg = MarketplaceEndpointsConfig::from_env();
    let dev_flag = session_override_flag(&cfg);
    let stored = load_account_session(dev_flag)
        .ok_or_else(|| AppError::Auth("Sign in to your MizProject Account first.".to_string()))?;

    let client = MizProjectAccountClient::new(&cfg.web_portal_url, dev_flag)
        .map_err(map_account_error)?;
    let active = client
        .ensure_valid_session(&stored, dev_flag)
        .await
        .map_err(map_account_error)?;

    let clean_family = family_id.trim().to_string();
    let sessions = client
        .revoke_device_session(&active.access_token, &clean_family)
        .await
        .map_err(map_account_error)?;

    if active.family_id.as_deref() == Some(clean_family.as_str()) {
        let _ = clear_account_session(dev_flag);
        let mut status = signed_out_status(&cfg);
        status.revocation_confirmed = Some(true);
        emit_status_changed(&app, &status);
    }

    Ok(sessions)
}

#[tauri::command]
pub async fn account_check_device_session(
    app: AppHandle,
) -> AppResult<MizProjectAccountStatusDto> {
    let cfg = MarketplaceEndpointsConfig::from_env();
    let dev_flag = session_override_flag(&cfg);
    let Some(stored) = load_account_session(dev_flag) else {
        return Ok(signed_out_status(&cfg));
    };

    let client = MizProjectAccountClient::new(&cfg.web_portal_url, dev_flag)
        .map_err(map_account_error)?;
    let checked_at = chrono::Utc::now().to_rfc3339();

    match client.check_device_session(&stored, dev_flag).await {
        DeviceLoginCheckResult::Active { session, .. } => {
            let mut status = status_from_session(&cfg, &session, None);
            status.last_device_check_at = Some(checked_at);
            emit_status_changed(&app, &status);
            Ok(status)
        }
        DeviceLoginCheckResult::RevokedRemotely(_) => {
            let _ = clear_account_session(dev_flag);
            let mut status = signed_out_status(&cfg);
            status.remote_sign_out_notice = Some(
                "This device was signed out remotely. Sign in again to reconnect.".to_string(),
            );
            status.last_device_check_at = Some(checked_at);
            emit_status_changed(&app, &status);
            Ok(status)
        }
        DeviceLoginCheckResult::Unreachable(msg) => {
            let mut status = status_from_session(&cfg, &stored, Some(msg));
            status.last_device_check_at = Some(checked_at);
            Ok(status)
        }
    }
}

#[tauri::command]
pub async fn account_refresh_sync(app: AppHandle) -> AppResult<MizProjectAccountStatusDto> {
    let cfg = MarketplaceEndpointsConfig::from_env();
    let dev_flag = session_override_flag(&cfg);
    let stored = load_account_session(dev_flag)
        .ok_or_else(|| AppError::Auth("Sign in to your MizProject Account first.".to_string()))?;

    let fresh = refresh_session_and_skills(&cfg, &stored)
        .await
        .map_err(map_account_error)?;
    let status = status_from_session(&cfg, &fresh, None);
    emit_status_changed(&app, &status);
    Ok(status)
}

#[tauri::command]
pub async fn account_update_skill_sync_mode(
    mode: String,
    app: AppHandle,
) -> AppResult<MizProjectAccountStatusDto> {
    let target_mode = match mode.trim().to_ascii_lowercase().as_str() {
        "auto" => SkillSyncMode::Auto,
        "manual" => SkillSyncMode::Manual,
        _ => {
            return Err(AppError::Validation(
                "Sync mode must be 'manual' or 'auto'.".to_string(),
            ));
        }
    };

    let cfg = MarketplaceEndpointsConfig::from_env();
    let dev_flag = session_override_flag(&cfg);
    let stored = load_account_session(dev_flag)
        .ok_or_else(|| AppError::Auth("Sign in to your MizProject Account first.".to_string()))?;

    let client = MizProjectAccountClient::new(&cfg.web_portal_url, dev_flag)
        .map_err(map_account_error)?;
    let mut active = client
        .ensure_valid_session(&stored, dev_flag)
        .await
        .map_err(map_account_error)?;
    let sync = client
        .update_skill_sync_mode(&active.access_token, target_mode)
        .await
        .map_err(map_account_error)?;
    active.skill_sync_mode = sync.sync_mode;
    active.cached_skills = sync.skills;
    save_account_session(dev_flag, &active).map_err(map_account_error)?;

    let status = status_from_session(&cfg, &active, None);
    emit_status_changed(&app, &status);
    Ok(status)
}

#[tauri::command]
pub async fn account_remove_synced_skill(
    skill_key: String,
    app: AppHandle,
) -> AppResult<MizProjectAccountStatusDto> {
    let cfg = MarketplaceEndpointsConfig::from_env();
    let dev_flag = session_override_flag(&cfg);
    let stored = load_account_session(dev_flag)
        .ok_or_else(|| AppError::Auth("Sign in to your MizProject Account first.".to_string()))?;

    let client = MizProjectAccountClient::new(&cfg.web_portal_url, dev_flag)
        .map_err(map_account_error)?;
    let mut active = client
        .ensure_valid_session(&stored, dev_flag)
        .await
        .map_err(map_account_error)?;
    let sync = client
        .remove_synced_skill(&active.access_token, Some(skill_key.trim()), false)
        .await
        .map_err(map_account_error)?;
    active.skill_sync_mode = sync.sync_mode;
    active.cached_skills = sync.skills;
    save_account_session(dev_flag, &active).map_err(map_account_error)?;

    let status = status_from_session(&cfg, &active, None);
    emit_status_changed(&app, &status);
    Ok(status)
}

#[tauri::command]
pub async fn account_sync_missing_skills(
    auto_install: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<AccountSkillSyncResultDto> {
    let cfg = MarketplaceEndpointsConfig::from_env();
    let dev_flag = session_override_flag(&cfg);
    let stored = load_account_session(dev_flag)
        .ok_or_else(|| AppError::Auth("Sign in to your MizProject Account first.".to_string()))?;

    let fresh = refresh_session_and_skills(&cfg, &stored)
        .await
        .map_err(map_account_error)?;
    let status_before = status_from_session(&cfg, &fresh, None);

    if cfg.skip_remote_scouring {
        return Ok(AccountSkillSyncResultDto {
            mode: fresh.skill_sync_mode,
            auto_installed_slugs: Vec::new(),
            skipped_messages: vec![
                "Remote GitHub re-downloads are paused while local fixture overrides (ENSEMBLE_MARKETPLACE_*_URL) are active."
                    .to_string(),
            ],
            staged_inspection: None,
            status: status_before,
        });
    }

    let skills_root = McpAgentInstaller::local_skills_root();
    let local_keys = local_installed_skill_keys();
    let missing: Vec<SyncedSkillRecordDto> = fresh
        .cached_skills
        .iter()
        .filter(|s| {
            let key = format!(
                "{}/{}",
                s.author.trim().to_ascii_lowercase(),
                s.slug.trim().to_ascii_lowercase()
            );
            !local_keys.contains(&key)
        })
        .cloned()
        .collect();

    if missing.is_empty() {
        return Ok(AccountSkillSyncResultDto {
            mode: fresh.skill_sync_mode,
            auto_installed_slugs: Vec::new(),
            skipped_messages: Vec::new(),
            staged_inspection: None,
            status: status_before,
        });
    }

    let (revocations, _, _) = sync_revocations_internal(&skills_root, &cfg).await;
    let advisories = revocations.advisories;

    let mut auto_installed_slugs = Vec::new();
    let mut skipped_messages = Vec::new();
    let mut staged_candidates = BTreeMap::new();
    let mut staged_dtos = Vec::new();
    let mut header_repo = String::new();
    let mut header_owner = String::new();
    let mut header_tag = String::new();
    let mut header_verdict: Option<String> = None;
    let mut header_sha = String::new();

    let should_auto_install = auto_install && fresh.skill_sync_mode == SkillSyncMode::Auto;

    for rec in missing {
        let Some((owner, repo_name)) = rec.repo.split_once('/') else {
            skipped_messages.push(format!("Skipped '{}': invalid repository coordinate.", rec.slug));
            continue;
        };

        let resolved = if parse_sealed_release_tag(&rec.branch).is_some() {
            match probe_github_specific_sealed_tag(owner, repo_name, &rec.branch).await {
                Ok(r) => r,
                Err(err) => {
                    skipped_messages.push(format!("Skipped '{}': {}", rec.slug, err));
                    continue;
                }
            }
        } else {
            match probe_github_sealed_release(owner, repo_name).await {
                Ok(r) => r,
                Err(err) => {
                    skipped_messages.push(format!("Skipped '{}': {}", rec.slug, err));
                    continue;
                }
            }
        };
        let commit_sha = resolved.commit_sha;

        let manifest = match fetch_sealed_bundle_manifest(
            owner,
            repo_name,
            &resolved.tag,
            Some(&commit_sha),
        )
        .await
        {
            Ok(m) => m,
            Err(err) => {
                skipped_messages.push(format!("Skipped '{}': {}", rec.slug, err));
                continue;
            }
        };

        let fetched =
            match fetch_single_skill_markdown(owner, repo_name, &commit_sha, &rec.slug).await {
                Ok(f) => f,
                Err(err) => {
                    skipped_messages.push(format!("Skipped '{}': {}", rec.slug, err));
                    continue;
                }
            };
        if let Err(err) = verify_single_skill_against_sealed_manifest(&manifest, &fetched) {
            skipped_messages.push(format!("Blocked '{}': {}", rec.slug, err));
            continue;
        }

        let expected_sha = if rec.sha256.len() == 64 {
            Some(rec.sha256.as_str())
        } else {
            None
        };

        let (dto, staged) = evaluate_skill_candidate(
            &skills_root,
            &advisories,
            owner,
            rec.owner_id,
            &rec.repo,
            &resolved.tag,
            Some(&resolved.tag),
            &commit_sha,
            "single",
            &fetched.slug,
            &fetched.markdown,
            fetched.byte_size,
            &fetched.sha256,
            fetched.extra_non_md_files,
            expected_sha,
            Some(&rec.version),
            None,
            None,
        );

        if should_auto_install {
            if let Some(candidate) = staged {
                match install_remote_skill_bytes(
                    &skills_root,
                    cfg.dev_override_active,
                    &candidate,
                    false,
                ) {
                    Ok(out) if out.installed => {
                        auto_installed_slugs.push(out.slug);
                    }
                    Ok(out) => {
                        skipped_messages.push(format!(
                            "Blocked '{}': {}",
                            out.slug,
                            out.collision_message
                                .or(out.revoked_advisory_id)
                                .unwrap_or(out.report.summary)
                        ));
                    }
                    Err(err) => {
                        skipped_messages.push(format!("Failed '{}': {}", rec.slug, err));
                    }
                }
            } else {
                skipped_messages.push(format!(
                    "Blocked '{}': failed security, SHA-256, or revocation checks.",
                    rec.slug
                ));
            }
        } else {
            if header_repo.is_empty() {
                header_repo = rec.repo.clone();
                header_owner = owner.to_string();
                header_tag = resolved.tag.clone();
                header_verdict = Some(manifest.verdict.clone());
                header_sha = commit_sha;
            }
            if let Some(candidate) = staged {
                staged_candidates.insert(fetched.slug.clone(), candidate);
            }
            staged_dtos.push(dto);
        }
    }

    let staged_inspection = if !should_auto_install && !staged_dtos.is_empty() {
        let inspection_id = Uuid::new_v4().to_string();
        *state.staged_remote_skills.lock() = Some(StagedRemoteSkillInspection {
            inspection_id: inspection_id.clone(),
            local_dev: cfg.dev_override_active,
            candidates: staged_candidates,
        });
        Some(RemoteSkillInspectionDto {
            inspection_id,
            repo: header_repo,
            owner: header_owner,
            branch: header_tag.clone(),
            release_tag: Some(header_tag),
            ci_verdict: header_verdict,
            commit_sha: header_sha,
            install_mode: "single".to_string(),
            skills: staged_dtos,
        })
    } else {
        None
    };

    let status = status_from_session(&cfg, &fresh, None);
    emit_status_changed(&app, &status);

    Ok(AccountSkillSyncResultDto {
        mode: fresh.skill_sync_mode,
        auto_installed_slugs,
        skipped_messages,
        staged_inspection,
        status,
    })
}
