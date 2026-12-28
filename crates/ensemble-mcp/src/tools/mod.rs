mod agentic;
mod chapters;
mod lore;
mod media;
mod project;
mod skills;

use crate::activity::{AgentActivityEvent, AgentActivityType};
use crate::security::{
    ApprovalPromptSpec, ApprovalRiskLevel, APPROVAL_PROGRESS_INTERVAL, APPROVAL_TIMEOUT,
    CLIENT_SAFE_APPROVAL_TIMEOUT,
};
use crate::server::EnsembleMcpService;
use chrono::Utc;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::model::{CallToolResult, ContentBlock, ProgressNotificationParam, Tool};
use rmcp::service::RequestContext;
use rmcp::RoleServer;
use serde_json::Value;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

pub(crate) fn ok_json(value: Value) -> CallToolResult {
    CallToolResult::success(vec![ContentBlock::text(value.to_string())])
}

pub(crate) fn err_text(msg: impl Into<String>) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(msg.into())])
}

pub(crate) fn check_read(service: &EnsembleMcpService, tool: &str) -> Result<(), CallToolResult> {
    let caller = service.caller_session();
    service
        .handler
        .security()
        .check_read_allowed(&caller.name, tool)
        .map_err(err_text)
}

pub(crate) struct WriteAuthSpec {
    pub tool_name: String,
    pub plain_action_summary: String,
    pub target_label: String,
    pub impact_summary: String,
    pub has_unsaved_edits: bool,
    pub risk_level: ApprovalRiskLevel,
    pub diff_preview: String,
    pub raw_params: Value,
}

fn approval_progress_interval() -> Duration {
    if let Ok(raw) = std::env::var("ENSEMBLE_MCP_PROGRESS_INTERVAL_MS") {
        if let Ok(ms) = raw.trim().parse::<u64>() {
            return Duration::from_millis(ms.max(10));
        }
    }
    APPROVAL_PROGRESS_INTERVAL
}

pub(crate) async fn authorize_write(
    service: &EnsembleMcpService,
    spec: WriteAuthSpec,
    context: RequestContext<RoleServer>,
) -> Result<(), CallToolResult> {
    let caller = service.caller_session();
    let progress_token = context.meta.get_progress_token();
    let approval_timeout = if progress_token.is_some() {
        APPROVAL_TIMEOUT
    } else {
        CLIENT_SAFE_APPROVAL_TIMEOUT
    };

    let prompt = ApprovalPromptSpec {
        session_id: service.session_id.clone(),
        agent_name: caller.name,
        agent_model: service.resolve_caller_model(None),
        transport: service.transport_label.clone(),
        tool_name: spec.tool_name,
        plain_action_summary: spec.plain_action_summary,
        target_label: spec.target_label,
        impact_summary: spec.impact_summary,
        has_unsaved_edits: spec.has_unsaved_edits,
        risk_level: spec.risk_level,
        diff_preview: spec.diff_preview,
        raw_params_json: serde_json::to_string_pretty(&spec.raw_params)
            .unwrap_or_else(|_| "{}".to_string()),
    };

    let progress_stop = CancellationToken::new();
    let progress_handle = progress_token.map(|token| {
        let peer = context.peer.clone();
        let stop = progress_stop.clone();
        let cancel = context.ct.clone();
        let interval_dur = approval_progress_interval();
        let total_secs = approval_timeout.as_secs_f64();
        tokio::spawn(async move {
            let start = tokio::time::Instant::now();
            let mut ticker = tokio::time::interval_at(start + interval_dur, interval_dur);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                tokio::select! {
                    _ = stop.cancelled() => break,
                    _ = cancel.cancelled() => break,
                    _ = ticker.tick() => {
                        let elapsed = start.elapsed().as_secs_f64().max(0.01);
                        let param = ProgressNotificationParam::new(token.clone(), elapsed)
                            .with_total(total_secs)
                            .with_message("Waiting for author approval in Ensemble...");
                        if peer.notify_progress(param).await.is_err() {
                            break;
                        }
                    }
                }
            }
        })
    });

    let res = service
        .handler
        .security()
        .authorize_write_with_timeout(prompt, context.ct, approval_timeout)
        .await
        .map_err(err_text);

    progress_stop.cancel();
    if let Some(handle) = progress_handle {
        handle.abort();
    }

    res
}

pub(crate) async fn authorize_chapter_read(
    service: &EnsembleMcpService,
    chapter_index: usize,
    is_active_chapter: bool,
    target_label: String,
    chapter_limit: u32,
    raw_params: Value,
    context: RequestContext<RoleServer>,
) -> Result<(), CallToolResult> {
    let caller = service.caller_session();
    let progress_token = context.meta.get_progress_token();
    let approval_timeout = if progress_token.is_some() {
        APPROVAL_TIMEOUT
    } else {
        CLIENT_SAFE_APPROVAL_TIMEOUT
    };

    let prompt = ApprovalPromptSpec {
        session_id: service.session_id.clone(),
        agent_name: caller.name,
        agent_model: service.resolve_caller_model(None),
        transport: service.transport_label.clone(),
        tool_name: "get_chapter".to_string(),
        plain_action_summary: format!(
            "Read {} beyond the {}-chapter read allowance",
            target_label,
            chapter_limit.max(1)
        ),
        target_label,
        impact_summary:
            "Grants read-only access to additional chapters. Chapter edits still require separate one-chapter-at-a-time approval."
                .to_string(),
        has_unsaved_edits: false,
        risk_level: ApprovalRiskLevel::Normal,
        diff_preview: String::new(),
        raw_params_json: serde_json::to_string_pretty(&raw_params)
            .unwrap_or_else(|_| "{}".to_string()),
    };

    let progress_stop = CancellationToken::new();
    let progress_handle = progress_token.map(|token| {
        let peer = context.peer.clone();
        let stop = progress_stop.clone();
        let cancel = context.ct.clone();
        let interval_dur = approval_progress_interval();
        let total_secs = approval_timeout.as_secs_f64();
        tokio::spawn(async move {
            let start = tokio::time::Instant::now();
            let mut ticker = tokio::time::interval_at(start + interval_dur, interval_dur);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                tokio::select! {
                    _ = stop.cancelled() => break,
                    _ = cancel.cancelled() => break,
                    _ = ticker.tick() => {
                        let elapsed = start.elapsed().as_secs_f64().max(0.01);
                        let param = ProgressNotificationParam::new(token.clone(), elapsed)
                            .with_total(total_secs)
                            .with_message("Waiting for chapter read permission in Ensemble...");
                        if peer.notify_progress(param).await.is_err() {
                            break;
                        }
                    }
                }
            }
        })
    });

    let res = service
        .handler
        .security()
        .authorize_chapter_read_with_timeout(
            chapter_index,
            is_active_chapter,
            prompt,
            context.ct,
            approval_timeout,
        )
        .await
        .map_err(err_text);

    progress_stop.cancel();
    if let Some(handle) = progress_handle {
        handle.abort();
    }

    res
}

pub(crate) fn emit_tool_activity(
    service: &EnsembleMcpService,
    category: &str,
    summary: String,
    details: String,
    chapter_index: i32,
    word_count_delta: i32,
    explicit_model: Option<&str>,
) {
    let caller = service.caller_session();
    let model = service.resolve_caller_model(explicit_model);
    service.handler.emit_activity(AgentActivityEvent {
        id: uuid::Uuid::new_v4().to_string(),
        timestamp: Utc::now(),
        event_type: AgentActivityType::Action,
        agent_name: caller.name,
        agent_role: caller.role,
        agent_model: model,
        category: category.to_string(),
        summary,
        details,
        chapter_index,
        word_count_delta,
        error_message: String::new(),
    });
}

pub fn build_tool_router() -> ToolRouter<EnsembleMcpService> {
    let mut router = ToolRouter::new();
    router.merge(EnsembleMcpService::project_tool_router());
    router.merge(EnsembleMcpService::chapters_tool_router());
    router.merge(EnsembleMcpService::lore_tool_router());
    router.merge(EnsembleMcpService::agentic_tool_router());
    router.merge(EnsembleMcpService::media_tool_router());
    router.merge(EnsembleMcpService::skills_tool_router());
    router
}

pub fn all_tool_definitions() -> Vec<Tool> {
    build_tool_router().list_all()
}

pub fn get_mcp_all_tool_definitions() -> Value {
    serde_json::to_value(all_tool_definitions()).unwrap_or_else(|_| serde_json::json!([]))
}
