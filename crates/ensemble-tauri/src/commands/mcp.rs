use crate::error::{AppError, AppResult};
use crate::path_guard::validate_skill_file_path;
use crate::state::AppState;
use ensemble_mcp::{
    import_validated_community_skill, inspect_skill_file, ActiveGrantInfo, AgentActivityEvent,
    AgentInstallResult, ApprovalDecision, InstalledSkillInfo, McpAccessMode, McpAgentInstaller,
    McpAgentSession, McpSecurityConfig, McpServer, McpTestResult, PendingApprovalRequest,
    SkillImportResult, SkillSecurityReport,
};
use ensemble_theme::{AppSettings, McpAccessMode as ThemeMcpAccessMode, ThemeManager};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_dialog::{DialogExt, FilePath};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpStatusDto {
    pub running: bool,
    pub allow_mcp_access: bool,
    pub warning_acknowledged: bool,
    pub access_mode: McpAccessMode,
    pub allow_disk_reload: bool,
    pub require_chapter_revision: bool,
    pub http_enabled: bool,
    pub port: u16,
    pub endpoint: String,
    pub ipc_path: String,
    pub connected_clients: usize,
    pub connected_agents: Vec<McpAgentSession>,
    pub active_grants: Vec<ActiveGrantInfo>,
    pub pending_approvals: Vec<PendingApprovalRequest>,
    pub discovery_file_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentActivityDto {
    pub id: String,
    pub agent_name: String,
    pub action: String,
    pub summary: String,
    pub timestamp: String,
}

impl From<AgentActivityEvent> for AgentActivityDto {
    fn from(ev: AgentActivityEvent) -> Self {
        Self::from(&ev)
    }
}

impl From<&AgentActivityEvent> for AgentActivityDto {
    fn from(ev: &AgentActivityEvent) -> Self {
        Self {
            id: ev.id.clone(),
            agent_name: ev.agent_name.clone(),
            action: ev.category.clone(),
            summary: ev.summary.clone(),
            timestamp: ev.timestamp.to_rfc3339(),
        }
    }
}

pub(crate) fn theme_mode_to_mcp(mode: ThemeMcpAccessMode) -> McpAccessMode {
    match mode {
        ThemeMcpAccessMode::AskBeforeWrite => McpAccessMode::AskBeforeWrite,
        ThemeMcpAccessMode::AlwaysAllow => McpAccessMode::AlwaysAllow,
        ThemeMcpAccessMode::ReadOnly => McpAccessMode::ReadOnly,
    }
}

pub(crate) fn mcp_mode_to_theme(mode: McpAccessMode) -> ThemeMcpAccessMode {
    match mode {
        McpAccessMode::AskBeforeWrite => ThemeMcpAccessMode::AskBeforeWrite,
        McpAccessMode::AlwaysAllow => ThemeMcpAccessMode::AlwaysAllow,
        McpAccessMode::ReadOnly => ThemeMcpAccessMode::ReadOnly,
    }
}

pub(crate) fn security_config_from_settings(s: &AppSettings) -> McpSecurityConfig {
    McpSecurityConfig {
        allow_mcp_access: s.allow_mcp_access,
        access_mode: theme_mode_to_mcp(s.mcp_access_mode),
        allow_disk_reload: s.mcp_allow_disk_reload,
        require_chapter_revision: s.mcp_require_chapter_revision,
        http_enabled: s.allow_mcp_access && s.mcp_http_enabled,
        auto_snapshot_on_write: s.flag_auto_snapshot_automation,
    }
}

pub(crate) fn build_mcp_status(state: &AppState) -> McpStatusDto {
    let sec_cfg = state.handler.security().config();
    let http_enabled = state.mcp_server.is_http_enabled();
    let warning_acknowledged = ThemeManager::instance().settings().mcp_warning_acknowledged;
    McpStatusDto {
        running: state.mcp_server.is_running(),
        allow_mcp_access: sec_cfg.allow_mcp_access,
        warning_acknowledged,
        access_mode: sec_cfg.access_mode,
        allow_disk_reload: sec_cfg.allow_disk_reload,
        require_chapter_revision: sec_cfg.require_chapter_revision,
        http_enabled,
        port: state.mcp_server.actual_port(),
        endpoint: if http_enabled {
            state.mcp_server.url()
        } else {
            String::new()
        },
        ipc_path: state.mcp_server.ipc_path(),
        connected_clients: state.handler.connected_client_count(),
        connected_agents: state.handler.connected_agents(),
        active_grants: state.handler.active_grants(),
        pending_approvals: state.handler.pending_approvals(),
        discovery_file_path: McpServer::discovery_file_path(),
    }
}

pub(crate) fn emit_mcp_status_changed(state: &AppState, app_handle: &AppHandle) {
    let _ = app_handle.emit("mcp-status-changed", build_mcp_status(state));
}

pub(crate) fn sync_mcp_runtime_from_settings(
    state: &AppState,
    app_handle: &AppHandle,
    s: &AppSettings,
) {
    let prev_cfg = state.handler.security().config();
    let cfg = security_config_from_settings(s);
    let security_policy_changed = prev_cfg.access_mode != cfg.access_mode
        || prev_cfg.allow_disk_reload != cfg.allow_disk_reload
        || prev_cfg.require_chapter_revision != cfg.require_chapter_revision;

    state.handler.update_security_config(cfg.clone());
    if cfg.allow_mcp_access {
        if !state.mcp_server.is_running() {
            let _ = state
                .mcp_server
                .start_with_options(state.mcp_port, cfg.http_enabled);
        } else {
            let was_http = state.mcp_server.is_http_enabled();
            let _ = state
                .mcp_server
                .set_http_enabled(cfg.http_enabled, state.mcp_port);
            if was_http && cfg.http_enabled && security_policy_changed {
                let _ = state.mcp_server.rotate_http_token(state.mcp_port);
            }
        }
    } else if state.mcp_server.is_running() {
        state.mcp_server.stop();
    }
    emit_mcp_status_changed(state, app_handle);
}

#[tauri::command]
pub fn get_mcp_status(state: State<'_, AppState>) -> AppResult<McpStatusDto> {
    Ok(build_mcp_status(&state))
}

#[tauri::command]
pub fn set_mcp_enabled(
    enabled: bool,
    state: State<'_, AppState>,
    app_handle: AppHandle,
) -> AppResult<McpStatusDto> {
    let updated_settings = {
        let mut tm = ThemeManager::instance();
        tm.update_settings(|s| {
            s.allow_mcp_access = enabled;
            s.mcp_enabled = enabled;
            if !enabled {
                s.mcp_warning_acknowledged = false;
            }
        });
        tm.settings().clone()
    };

    sync_mcp_runtime_from_settings(&state, &app_handle, &updated_settings);
    Ok(build_mcp_status(&state))
}

#[tauri::command]
pub fn acknowledge_mcp_warning(
    enable_mcp: bool,
    state: State<'_, AppState>,
    app_handle: AppHandle,
) -> AppResult<McpStatusDto> {
    let updated_settings = {
        let mut tm = ThemeManager::instance();
        tm.update_settings(|s| {
            s.mcp_warning_acknowledged = enable_mcp;
            s.allow_mcp_access = enable_mcp;
            s.mcp_enabled = enable_mcp;
        });
        tm.settings().clone()
    };

    sync_mcp_runtime_from_settings(&state, &app_handle, &updated_settings);
    Ok(build_mcp_status(&state))
}

#[tauri::command]
pub async fn ask_llama(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    endpoint: String,
    model: String,
    prompt: String,
    include_project: bool,
) -> AppResult<ensemble_mcp::llama::LlamaReply> {
    if window.label() != "main" {
        return Err(AppError::Validation("Use the main Ensemble window.".into()));
    }
    let ipc = if include_project {
        if !state.handler.security().config().allow_mcp_access || !state.mcp_server.is_running() {
            return Err(AppError::Validation("Enable MCP access to include project details.".into()));
        }
        Some(state.mcp_server.ipc_path())
    } else {
        None
    };
    ensemble_mcp::llama::ask(&endpoint, &model, &prompt, ipc.as_deref())
        .await
        .map_err(|e| AppError::Network(e.to_string()))
}

#[tauri::command]
pub fn test_mcp_connection(state: State<'_, AppState>) -> AppResult<McpTestResult> {
    Ok(state.mcp_server.test_connection())
}

#[tauri::command]
pub fn resolve_mcp_approval(
    request_id: String,
    decision: ApprovalDecision,
    state: State<'_, AppState>,
    app_handle: AppHandle,
) -> AppResult<McpStatusDto> {
    state.handler.resolve_approval(&request_id, decision);
    emit_mcp_status_changed(&state, &app_handle);
    Ok(build_mcp_status(&state))
}

#[tauri::command]
pub fn revoke_mcp_grants(
    grant_id: Option<String>,
    state: State<'_, AppState>,
    app_handle: AppHandle,
) -> AppResult<McpStatusDto> {
    if let Some(id) = grant_id.filter(|v| !v.trim().is_empty()) {
        state.handler.revoke_grant(id.trim());
    } else {
        state.handler.revoke_all_grants();
    }
    emit_mcp_status_changed(&state, &app_handle);
    Ok(build_mcp_status(&state))
}

#[tauri::command]
pub fn rotate_mcp_token(
    state: State<'_, AppState>,
    app_handle: AppHandle,
) -> AppResult<McpStatusDto> {
    state.handler.revoke_all_grants();
    if state.mcp_server.is_http_enabled() && !state.mcp_server.rotate_http_token(state.mcp_port) {
        return Err(AppError::Network(
            "Failed to rotate Streamable HTTP Bearer token".to_string(),
        ));
    }
    emit_mcp_status_changed(&state, &app_handle);
    Ok(build_mcp_status(&state))
}

#[tauri::command]
pub fn install_mcp_agent_configs(state: State<'_, AppState>) -> AppResult<AgentInstallResult> {
    let exe = std::env::current_exe()
        .ok()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    let port = state.mcp_server.actual_port();
    Ok(McpAgentInstaller::install_all(&exe, port))
}

#[tauri::command]
pub async fn pick_skill_file(
    app_handle: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<Option<String>> {
    let (tx, rx) = tokio::sync::oneshot::channel::<Option<FilePath>>();
    app_handle
        .dialog()
        .file()
        .add_filter("Agent Skill Markdown (.md)", &["md"])
        .pick_file(move |picked| {
            let _ = tx.send(picked);
        });

    let selected = rx.await.unwrap_or(None);
    let path_buf = match selected {
        Some(FilePath::Path(p)) => p,
        Some(FilePath::Url(u)) => match u.to_file_path() {
            Ok(p) => p,
            Err(_) => return Ok(None),
        },
        None => return Ok(None),
    };
    state.approved_paths.lock().approve_skill_file(&path_buf);
    Ok(Some(path_buf.to_string_lossy().to_string()))
}

#[tauri::command]
pub fn inspect_skill_import(
    path: String,
    state: State<'_, AppState>,
) -> AppResult<SkillSecurityReport> {
    let validated = {
        let approved = state.approved_paths.lock();
        validate_skill_file_path(&path, &approved)?
    };
    inspect_skill_file(&validated).map_err(AppError::Validation)
}

#[tauri::command]
pub fn import_local_skill(
    path: String,
    author: Option<String>,
    slug: Option<String>,
    state: State<'_, AppState>,
) -> AppResult<SkillImportResult> {
    let validated = {
        let approved = state.approved_paths.lock();
        validate_skill_file_path(&path, &approved)?
    };
    import_validated_community_skill(
        &validated,
        &McpAgentInstaller::local_skills_root(),
        author.as_deref(),
        slug.as_deref(),
    )
    .map_err(AppError::Validation)
}

#[tauri::command]
pub fn list_installed_skills() -> AppResult<Vec<InstalledSkillInfo>> {
    let local_dev = ensemble_net::MarketplaceEndpointsConfig::from_env().dev_override_active;
    Ok(ensemble_mcp::list_available_skills_with_revocations(
        &McpAgentInstaller::local_skills_root(),
        local_dev,
    ))
}

#[tauri::command]
pub fn toggle_skill_enabled(
    skill_id: String,
    enabled: bool,
) -> AppResult<Vec<InstalledSkillInfo>> {
    let root = McpAgentInstaller::local_skills_root();
    let local_dev = ensemble_net::MarketplaceEndpointsConfig::from_env().dev_override_active;
    ensemble_mcp::set_skill_enabled_with_revocations(&root, &skill_id, enabled, local_dev)
        .map_err(AppError::Validation)?;
    Ok(ensemble_mcp::list_available_skills_with_revocations(
        &root, local_dev,
    ))
}

#[tauri::command]
pub fn uninstall_local_skill(slug: String) -> AppResult<Vec<InstalledSkillInfo>> {
    let root = McpAgentInstaller::local_skills_root();
    let local_dev = ensemble_net::MarketplaceEndpointsConfig::from_env().dev_override_active;
    ensemble_mcp::uninstall_local_skill(&root, &slug).map_err(AppError::Validation)?;
    Ok(ensemble_mcp::list_available_skills_with_revocations(
        &root, local_dev,
    ))
}

#[tauri::command]
pub fn list_agent_activity(state: State<'_, AppState>) -> AppResult<Vec<AgentActivityDto>> {
    let ws_arc = state.handler.workspace();
    let ws = ws_arc.lock();
    let mut items: Vec<AgentActivityDto> = ws
        .activity_events
        .iter()
        .rev()
        .take(50)
        .map(|ev| AgentActivityDto {
            id: ev.id.clone(),
            agent_name: ev.agent_name.clone(),
            action: ev.category.clone(),
            summary: ev.summary.clone(),
            timestamp: ev.timestamp.to_rfc3339(),
        })
        .collect();
    items.reverse();
    Ok(items)
}
