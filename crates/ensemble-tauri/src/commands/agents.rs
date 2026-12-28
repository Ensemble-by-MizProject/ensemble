use crate::commands::theme::{build_current_theme_state, ThemeStateDto};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use chrono::Utc;
use ensemble_core::{
    derive_chat_title, estimate_text_tokens, AgentChatMessageRecord, AgentChatStore,
    AgentConversation, AgentConversationKind, AgentConversationSummary, AgentParticipantConfig,
    AgentTokenUsage,
};
use ensemble_mcp::{all_tool_definitions, list_available_skills, McpAgentInstaller};
use ensemble_theme::ThemeManager;
use ensemble_third_party_agents_integration::{
    run_haa2a_discussion, run_haa2a_plan_and_execute, run_orchestrated_turn, AgentEffortLevel,
    AgentExecutionMode, AgentModelInfo, AgentProviderStatus, AgentStreamEvent, AgentTurnRequest,
    AgentTurnResult, AgentUsageReport, Haa2aMessageInput, Haa2aPlanExecuteRequest, Haa2aTurnOrder,
    Haa2aTurnRequest, Haa2aTurnResult, IntegrationInstallReport, OrchestratorRequest,
    PeerQuotaBoard, SideQuestionRequest, StreamSink, StudioPromptContext, TokenUsageCounts,
};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

fn to_core_usage(u: &TokenUsageCounts) -> AgentTokenUsage {
    AgentTokenUsage {
        input_tokens: u.input_tokens,
        output_tokens: u.output_tokens,
        thinking_tokens: u.thinking_tokens,
        cache_read_tokens: u.cache_read_tokens,
        total_tokens: u.total_tokens,
    }
}

fn provider_enabled(s: &ensemble_theme::AppSettings, id: &str) -> bool {
    s.allow_mcp_access && match id {
        "antigravity" => s.antigravity_enabled,
        "codex" => s.codex_enabled,
        _ => false,
    }
}

fn enabled_registry(state: &AppState) -> ensemble_third_party_agents_integration::CloudAgentRegistry {
    let tm = ThemeManager::instance();
    state.agent_registry.filtered(|id| provider_enabled(tm.settings(), id))
}

fn context_preferences(s: &ensemble_theme::AppSettings, id: &str) -> (&'static str, bool, u8) {
    if id == "codex" {
        ("codex", s.codex_auto_compact, s.codex_auto_compact_threshold.clamp(60, 95))
    } else {
        ("antigravity", s.antigravity_auto_compact, s.antigravity_auto_compact_threshold.clamp(60, 95))
    }
}

fn ensure_ai_enabled(
    id: &str,
) -> AppResult<(String, AgentExecutionMode, AgentEffortLevel, String, String)> {
    let tm = ThemeManager::instance();
    let s = tm.settings();
    if !s.allow_mcp_access {
        return Err(AppError::Validation(
            "AI and MCP integration is disabled in Ensemble Settings. Turn it on to use external agents.".to_string(),
        ));
    }
    if !provider_enabled(s, id) {
        return Err(AppError::Validation(
            format!("Enable {id} in Settings > AI & MCP Server before sending a message."),
        ));
    }
    Ok((
        preferred_model(s, id).to_string(),
        if id == "codex" { AgentExecutionMode::SafeMode } else { AgentExecutionMode::from_setting(&s.antigravity_execution_mode) },
        AgentEffortLevel::from_setting(if id == "codex" { &s.codex_default_effort } else { &s.antigravity_default_effort }),
        s.antigravity_chromium_path.clone(),
        match s.mcp_access_mode {
            ensemble_theme::McpAccessMode::AskBeforeWrite => "ask-before-write".to_string(),
            ensemble_theme::McpAccessMode::AlwaysAllow => "always-allow".to_string(),
            ensemble_theme::McpAccessMode::ReadOnly => "read-only".to_string(),
        },
    ))
}

// A missing model inherits the saved preference. An explicit empty selection requests CLI Auto.
fn selected_model(model: Option<String>, default: &str) -> Option<String> {
    model.or_else(|| Some(default.to_string())).filter(|m| !m.trim().is_empty())
}

fn preferred_model<'a>(settings: &'a ensemble_theme::AppSettings, id: &str) -> &'a str {
    if id == "codex" { &settings.codex_default_model } else { &settings.antigravity_default_model }
}

fn model_context_limit_tokens(model_id: &str) -> u64 {
    let lower = model_id.trim().to_ascii_lowercase();
    if lower.is_empty()
        || lower.contains("neon")
        || lower.contains("carbon")
        || lower.contains("helium")
        || lower.contains("hydrogen")
        || lower.contains("gemini")
        || lower.contains("orchestrator")
    {
        512_000
    } else {
        200_000
    }
}

fn friendly_model_name(model_id: &str) -> String {
    let clean = model_id.trim();
    if clean.is_empty() {
        return "Auto (Antigravity)".to_string();
    }
    clean
        .split(['-', '_'])
        .filter(|p| !p.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextToolBreakdownDto {
    pub name: String,
    pub calls: u32,
    pub estimated_tokens: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextDiagnosticsDto {
    pub chat_id: String,
    pub model_id: String,
    pub model_display_name: String,
    pub context_limit_tokens: u64,
    pub used_tokens: u64,
    pub percent_used: f64,
    pub conversation_messages_tokens: u64,
    pub agent_replies_tokens: u64,
    pub tool_calls_tokens: u64,
    pub system_and_extensions_tokens: u64,
    pub last_call_input_tokens: u64,
    pub last_call_cache_read_tokens: u64,
    pub last_call_cache_hit_percent: Option<f64>,
    pub compaction_count: u32,
    pub compacted_tokens_saved: u64,
    pub compacted_messages_count: usize,
    pub active_messages_count: usize,
    pub enabled_skills_count: usize,
    pub mcp_tools_count: usize,
    pub tool_breakdown: Vec<ContextToolBreakdownDto>,
    pub total_input_tokens: u64,
    pub total_uncached_input_tokens: u64,
    pub total_cache_read_tokens: u64,
    pub total_cache_hit_percent: Option<f64>,
    pub total_output_tokens: u64,
    pub total_thinking_tokens: u64,
    pub total_tokens: u64,
    pub turns_completed: u32,
    pub auto_compact_enabled: bool,
    pub auto_compact_threshold_percent: u8,
    pub near_auto_compact: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompactProjectChatPayload {
    pub project_key: String,
    #[serde(default)]
    pub chat_id: Option<String>,
    #[serde(default)]
    pub focus_instructions: Option<String>,
    #[serde(default)]
    pub provider_id: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompactProjectChatResponse {
    pub conversation: AgentConversation,
    pub summary_text: String,
    pub messages_compacted: usize,
    pub tokens_saved: u64,
    pub compaction_count: u32,
    pub diagnostics: ContextDiagnosticsDto,
}

fn compute_context_diagnostics(
    conv: &AgentConversation,
    model_override: Option<&str>,
    preferences: (&str, bool, u8),
) -> ContextDiagnosticsDto {
    let (pid, auto_compact_enabled, auto_compact_threshold) = preferences;
    let resolved_model = model_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            conv.messages
                .iter()
                .rev()
                .find(|m| m.provider_id == pid && !m.model.trim().is_empty())
                .map(|m| m.model.clone())
        })
        .unwrap_or_default();

    let limit = if pid == "codex" {
        ensemble_third_party_agents_integration::codex::context_limit(&resolved_model).unwrap_or(200_000)
    } else {
        model_context_limit_tokens(&resolved_model)
    };
    let active_start = conv.compacted_up_to_count.min(conv.messages.len());
    let active_slice = &conv.messages[active_start..];

    let mut conv_msg_tokens: u64 = conv
        .compacted_summary
        .as_deref()
        .map(estimate_text_tokens)
        .unwrap_or(0);
    let mut reply_tokens: u64 = 0;
    let mut active_messages_count: usize = 0;

    for msg in active_slice {
        if msg.role == "system" || msg.turn_kind == "compaction" {
            continue;
        }
        active_messages_count += 1;
        if msg.role == "user" {
            conv_msg_tokens = conv_msg_tokens.saturating_add(estimate_text_tokens(&msg.text));
        } else {
            let text_est = estimate_text_tokens(&msg.text).saturating_add(
                msg.thinking_text
                    .as_deref()
                    .map(estimate_text_tokens)
                    .unwrap_or(0),
            );
            let reported = msg
                .usage_tokens
                .output_tokens
                .saturating_add(msg.usage_tokens.thinking_tokens);
            reply_tokens = reply_tokens.saturating_add(reported.max(text_est));
        }
    }

    let mut tool_breakdown: Vec<ContextToolBreakdownDto> = conv
        .tool_call_counts
        .iter()
        .map(|(name, &calls)| ContextToolBreakdownDto {
            name: name.clone(),
            calls,
            estimated_tokens: conv.tool_estimated_tokens.get(name).copied().unwrap_or(0),
        })
        .collect();
    tool_breakdown.sort_by(|a, b| {
        b.estimated_tokens
            .cmp(&a.estimated_tokens)
            .then(a.name.cmp(&b.name))
    });
    let tool_calls_tokens: u64 = tool_breakdown.iter().map(|t| t.estimated_tokens).sum();

    let enabled_skills_count = list_available_skills(&McpAgentInstaller::local_skills_root())
        .into_iter()
        .filter(|sk| sk.enabled && sk.security_passed)
        .count();
    let mcp_tools_count = all_tool_definitions().len();

    let estimated_sys_ext: u64 = 750u64
        .saturating_add((mcp_tools_count as u64).saturating_mul(190))
        .saturating_add((enabled_skills_count as u64).saturating_mul(65));

    let subtotal = conv_msg_tokens
        .saturating_add(reply_tokens)
        .saturating_add(tool_calls_tokens);
    let system_and_extensions_tokens = if conv.last_call_input_tokens > subtotal {
        conv.last_call_input_tokens
            .saturating_sub(subtotal)
            .max(estimated_sys_ext)
    } else {
        estimated_sys_ext
    };

    let used_tokens = subtotal.saturating_add(system_and_extensions_tokens);
    let percent_used = if limit > 0 {
        ((used_tokens as f64 / limit as f64) * 100.0).min(100.0)
    } else {
        0.0
    };

    let last_call_cache_hit_percent =
        if conv.last_call_input_tokens > 0 && conv.last_call_cache_read_tokens > 0 {
            Some(
                ((conv.last_call_cache_read_tokens as f64 / conv.last_call_input_tokens as f64)
                    * 100.0)
                    .clamp(0.0, 100.0),
            )
        } else {
            None
        };

    let mut total_input_tokens: u64 = 0;
    let mut total_cache_read_tokens: u64 = 0;
    let mut total_output_tokens: u64 = 0;
    let mut total_thinking_tokens: u64 = 0;
    let mut total_tokens: u64 = 0;
    let mut turns_completed: u32 = 0;
    for st in conv.agent_stats.values() {
        total_input_tokens = total_input_tokens.saturating_add(st.input_tokens);
        total_cache_read_tokens = total_cache_read_tokens.saturating_add(st.cache_read_tokens);
        total_output_tokens = total_output_tokens.saturating_add(st.output_tokens);
        total_thinking_tokens = total_thinking_tokens.saturating_add(st.thinking_tokens);
        total_tokens = total_tokens.saturating_add(st.total_tokens);
        turns_completed = turns_completed.saturating_add(st.turns_completed);
    }
    let total_uncached_input_tokens = total_input_tokens.saturating_sub(total_cache_read_tokens);
    let total_cache_hit_percent = if total_input_tokens > 0 && total_cache_read_tokens > 0 {
        Some(
            ((total_cache_read_tokens as f64 / total_input_tokens as f64) * 100.0)
                .clamp(0.0, 100.0),
        )
    } else {
        None
    };

    let threshold = auto_compact_threshold.clamp(60, 95);
    let near_auto_compact = percent_used >= f64::from(threshold.saturating_sub(10));

    ContextDiagnosticsDto {
        chat_id: conv.chat_id.clone(),
        model_id: resolved_model.clone(),
        model_display_name: if pid == "codex" && resolved_model.is_empty() { "Auto (Codex)".into() } else { friendly_model_name(&resolved_model) },
        context_limit_tokens: limit,
        used_tokens,
        percent_used: (percent_used * 10.0).round() / 10.0,
        conversation_messages_tokens: conv_msg_tokens,
        agent_replies_tokens: reply_tokens,
        tool_calls_tokens,
        system_and_extensions_tokens,
        last_call_input_tokens: conv.last_call_input_tokens,
        last_call_cache_read_tokens: conv.last_call_cache_read_tokens,
        last_call_cache_hit_percent: last_call_cache_hit_percent
            .map(|v| (v * 10.0).round() / 10.0),
        compaction_count: conv.compaction_count,
        compacted_tokens_saved: conv.compacted_tokens_saved,
        compacted_messages_count: active_start,
        active_messages_count,
        enabled_skills_count,
        mcp_tools_count,
        tool_breakdown,
        total_input_tokens,
        total_uncached_input_tokens,
        total_cache_read_tokens,
        total_cache_hit_percent: total_cache_hit_percent.map(|v| (v * 10.0).round() / 10.0),
        total_output_tokens,
        total_thinking_tokens,
        total_tokens,
        turns_completed,
        auto_compact_enabled,
        auto_compact_threshold_percent: threshold,
        near_auto_compact,
    }
}

fn build_compacted_context_for_prompt(conv: &AgentConversation) -> Option<String> {
    let summary = conv
        .compacted_summary
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    let mut parts = vec![summary.to_string()];
    let active_start = conv.compacted_up_to_count.min(conv.messages.len());
    let recent: Vec<String> = conv.messages[active_start..]
        .iter()
        .filter(|m| m.role != "system" && m.turn_kind != "compaction")
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(|m| {
            let who = if m.sender_alias.trim().is_empty() {
                m.role.as_str()
            } else {
                m.sender_alias.as_str()
            };
            let snippet: String = m.text.chars().take(800).collect();
            format!("{}: {}", who, snippet)
        })
        .collect();
    if !recent.is_empty() {
        parts.push(format!("Recent uncompacted turns:\n{}", recent.join("\n")));
    }
    Some(parts.join("\n\n"))
}

fn build_studio_context(
    state: &AppState,
    conv: &AgentConversation,
    project_key: &str,
    mcp_access_mode: &str,
    referenced_chat_ids: &[String],
    allow_auto_title: bool,
    include_compacted_context: bool,
) -> StudioPromptContext {
    let (project_title, active_chapter_title) = {
        let ws = state.handler.workspace();
        let guard = ws.lock();
        if let Some(proj) = guard.project.as_ref() {
            let active_ch = proj
                .chapters
                .get(proj.active_chapter_index)
                .map(|c| c.title.clone());
            (Some(proj.title.clone()), active_ch)
        } else {
            (None, None)
        }
    };

    let store = AgentChatStore::from_app_paths();
    let mut excerpts = Vec::new();
    for ref_id in referenced_chat_ids.iter().take(4) {
        if ref_id.trim().is_empty() || ref_id.trim() == conv.chat_id {
            continue;
        }
        if let Ok(excerpt) = store.format_conversation_excerpt(project_key, ref_id.trim(), 20) {
            excerpts.push(excerpt);
        }
    }
    let referenced_chats_excerpt = (!excerpts.is_empty()).then(|| excerpts.join("\n\n"));
    let settings = ThemeManager::instance().settings().clone();
    let compacted_context = if include_compacted_context {
        build_compacted_context_for_prompt(conv)
    } else {
        None
    };

    StudioPromptContext {
        chat_id: Some(conv.chat_id.clone()),
        project_title,
        active_chapter_title,
        mcp_access_mode: mcp_access_mode.to_string(),
        referenced_chats_excerpt,
        compacted_context,
        allow_auto_title,
        chapter_read_limit: Some(settings.mcp_chapter_read_limit.clamp(1, 50)),
        allow_full_chapter_read: settings.mcp_allow_full_chapter_read,
    }
}

async fn compact_conversation_internal(
    state: &AppState,
    conv: &mut AgentConversation,
    focus_instructions: Option<&str>,
    provider_id: &str,
    model: Option<String>,
    auto_triggered: bool,
) -> (String, usize, u64) {
    let total_msgs = conv.messages.len();
    let keep_recent = if total_msgs > 4 { 4 } else { 0 };
    let compact_end = total_msgs.saturating_sub(keep_recent);
    let prev_end = conv.compacted_up_to_count.min(total_msgs);

    let effective_end = if compact_end > prev_end {
        compact_end
    } else {
        total_msgs
    };
    let slice = &conv.messages[prev_end..effective_end];
    let messages_compacted = slice
        .iter()
        .filter(|m| m.role != "system" && m.turn_kind != "compaction")
        .count();

    let mut before_tokens: u64 = conv
        .compacted_summary
        .as_deref()
        .map(estimate_text_tokens)
        .unwrap_or(0);
    for msg in slice {
        if msg.role == "system" || msg.turn_kind == "compaction" {
            continue;
        }
        before_tokens = before_tokens
            .saturating_add(estimate_text_tokens(&msg.text))
            .saturating_add(
                msg.thinking_text
                    .as_deref()
                    .map(estimate_text_tokens)
                    .unwrap_or(0),
            );
    }
    if conv.last_call_input_tokens > before_tokens && messages_compacted > 0 {
        before_tokens = conv.last_call_input_tokens;
    }

    let fallback_summary =
        AgentChatStore::build_extractive_compaction_summary(conv, effective_end, focus_instructions);

    let mut final_summary = fallback_summary.clone();
    if messages_compacted > 0 {
        let can_call_provider = {
            let tm = ThemeManager::instance();
            let s = tm.settings();
            provider_enabled(s, provider_id)
        };
        if can_call_provider {
            if let Some(provider) = state.agent_registry.get(provider_id) {
                let mut transcript = Vec::new();
                if let Some(prev) = conv
                    .compacted_summary
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    transcript.push(format!("[Previous Summary]\n{}", prev));
                }
                for msg in slice {
                    if msg.role == "system" || msg.turn_kind == "compaction" {
                        continue;
                    }
                    let who = if msg.sender_alias.trim().is_empty() {
                        msg.role.as_str()
                    } else {
                        msg.sender_alias.as_str()
                    };
                    let clip: String = msg.text.chars().take(1500).collect();
                    transcript.push(format!("{}: {}", who, clip));
                }
                let focus_note = focus_instructions
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|f| format!("\nPrioritize preserving details about: {}", f))
                    .unwrap_or_default();
                let compact_prompt = format!(
                    "Compact the following Ensemble writing assistant conversation into a crisp, high-signal continuity summary (max 250 words). Preserve key plot/canon decisions, chapter revisions, open questions, and author preferences. Output ONLY the summary bullets.{}\n\n{}",
                    focus_note,
                    transcript.join("\n\n")
                );
                let silent_sink: StreamSink = Arc::new(|_| {});
                if let Ok(res) = provider
                    .run_turn(
                        AgentTurnRequest {
                            turn_id: format!("compact-{}", Utc::now().timestamp_millis()),
                            provider_id: provider_id.to_string(),
                            prompt: compact_prompt,
                            model: model.or_else(|| (provider_id == "antigravity").then(|| "gemini-helium-low".to_string())),
                            effort: AgentEffortLevel::Low,
                            execution_mode: AgentExecutionMode::SafeMode,
                            conversation_id: None,
                            chapter_context: None,
                            working_dir: None,
                            chromium_override: None,
                            studio_context: None,
                        },
                        silent_sink,
                    )
                    .await
                {
                    let cleaned = res.response_text.trim();
                    if !cleaned.is_empty() {
                        final_summary = cleaned.to_string();
                    }
                }
            }
        }
    }

    let after_tokens = estimate_text_tokens(&final_summary);
    let tokens_saved = before_tokens.saturating_sub(after_tokens);
    AgentChatStore::apply_compaction(
        conv,
        final_summary.clone(),
        effective_end,
        tokens_saved,
        auto_triggered,
    );
    (final_summary, messages_compacted, tokens_saved)
}

fn extract_leading_title(text: &str) -> (Option<String>, String) {
    let mut lines = text.split('\n');
    let Some(first) = lines.next() else {
        return (None, text.to_string());
    };
    let trimmed_first = first.trim();
    if trimmed_first
        .get(..6)
        .is_some_and(|p| p.eq_ignore_ascii_case("title:"))
    {
        let candidate = trimmed_first[6..].trim();
        let cleaned = candidate
            .trim_matches('"')
            .trim_matches('\'')
            .trim_matches('*')
            .trim();
        if let Ok(valid) = AgentChatStore::sanitize_chat_title(cleaned) {
            let char_count = valid.chars().count();
            if (3..=80).contains(&char_count) {
                let rest = lines.collect::<Vec<_>>().join("\n");
                return (Some(valid), rest.trim_start_matches(['\r', '\n']).to_string());
            }
        }
    }
    (None, text.to_string())
}

fn format_conv_stats_summary(conv: &AgentConversation) -> String {
    if conv.agent_stats.is_empty() {
        return String::new();
    }
    conv.agent_stats
        .values()
        .map(|s| {
            format!(
                "- {} ({}, model {}): {} turns, {} tok, avg {:.1}s, approved {}, revisions {}, status {}",
                s.alias,
                s.provider_id,
                if s.model.is_empty() { "auto" } else { &s.model },
                s.turns_completed,
                s.total_tokens,
                s.avg_duration_seconds,
                s.reviews_approved,
                s.revisions_requested,
                s.last_status
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[tauri::command]
pub async fn agents_get_status(
    provider_id: Option<String>,
    state: State<'_, AppState>,
) -> AppResult<Vec<AgentProviderStatus>> {
    let chromium_override = {
        let tm = ThemeManager::instance();
        let raw = tm.settings().antigravity_chromium_path.trim().to_string();
        (!raw.is_empty()).then_some(raw)
    };
    Ok(state
        .agent_registry
        .filtered(|id| provider_id.as_deref().is_none_or(|requested| requested == id))
        .detect_all_statuses(chromium_override.as_deref())
        .await)
}

#[tauri::command]
pub async fn agents_list_models(
    provider_id: Option<String>,
    state: State<'_, AppState>,
) -> AppResult<Vec<AgentModelInfo>> {
    let pid = provider_id.unwrap_or_else(|| "antigravity".to_string());
    let provider = state
        .agent_registry
        .get(&pid)
        .ok_or_else(|| AppError::Validation(format!("Unknown agent provider '{}'.", pid)))?;
    provider
        .list_models()
        .await
        .map_err(|e| AppError::Validation(e.to_string()))
}

#[tauri::command]
pub async fn agents_get_usage(
    provider_id: Option<String>,
    state: State<'_, AppState>,
) -> AppResult<AgentUsageReport> {
    let pid = provider_id.unwrap_or_else(|| "antigravity".to_string());
    let provider = state
        .agent_registry
        .get(&pid)
        .ok_or_else(|| AppError::Validation(format!("Unknown agent provider '{}'.", pid)))?;
    Ok(provider.fetch_usage().await)
}

#[tauri::command]
pub async fn agents_get_peer_quota_board(
    state: State<'_, AppState>,
) -> AppResult<PeerQuotaBoard> {
    let chromium_override = {
        let tm = ThemeManager::instance();
        let raw = tm.settings().antigravity_chromium_path.trim().to_string();
        (!raw.is_empty()).then_some(raw)
    };
    Ok(enabled_registry(&state)
        .build_peer_quota_board(chromium_override.as_deref())
        .await)
}

#[tauri::command]
pub async fn agents_install_integration(
    provider_id: Option<String>,
    state: State<'_, AppState>,
) -> AppResult<IntegrationInstallReport> {
    let tm_ok = ThemeManager::instance().settings().allow_mcp_access;
    if !tm_ok {
        return Err(AppError::Validation(
            "Enable AI & MCP Server in Settings first before connecting external agents.".to_string(),
        ));
    }
    let pid = provider_id.unwrap_or_else(|| "antigravity".to_string());
    let provider = state
        .agent_registry
        .get(&pid)
        .ok_or_else(|| AppError::Validation(format!("Unknown agent provider '{}'.", pid)))?;
    let exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| "ensemble".to_string());
    let skills_root = McpAgentInstaller::local_skills_root();
    Ok(provider.install_integration(&exe, &skills_root).await)
}

#[tauri::command]
pub async fn agents_set_antigravity_enabled(
    enabled: bool,
    state: State<'_, AppState>,
) -> AppResult<ThemeStateDto> {
    if enabled {
        let mcp_on = ThemeManager::instance().settings().allow_mcp_access;
        if !mcp_on {
            return Err(AppError::Validation(
                "Enable AI & MCP Server first before turning on Antigravity.".to_string(),
            ));
        }
        let provider = state
            .agent_registry
            .get("antigravity")
            .ok_or_else(|| AppError::Validation("Antigravity provider unavailable.".to_string()))?;
        let status = provider.detect_status(None).await;
        if !status.cli_installed {
            return Err(AppError::Validation(
                "Antigravity CLI ('agy') was not detected on this system. Install 'agy' first, then try again.".to_string(),
            ));
        }
    }

    let mut tm = ThemeManager::instance();
    tm.update_settings(|s| {
        s.antigravity_enabled = enabled;
        if !enabled && !s.codex_enabled {
            s.editor_agent_panel_open = false;
        }
    });
    Ok(build_current_theme_state(&tm))
}

#[tauri::command]
pub async fn agents_set_codex_enabled(
    enabled: bool,
    state: State<'_, AppState>,
) -> AppResult<ThemeStateDto> {
    if enabled {
        let provider = state.agent_registry.get("codex")
            .ok_or_else(|| AppError::Validation("Codex provider unavailable.".into()))?;
        let status = provider.detect_status(None).await;
        if !status.cli_installed || !status.signed_in {
            return Err(AppError::Validation("Install the Codex CLI and run 'codex login' first.".into()));
        }
    }
    let mut tm = ThemeManager::instance();
    if enabled && !tm.settings().allow_mcp_access {
        return Err(AppError::Validation("Enable AI & MCP Server first.".into()));
    }
    tm.update_settings(|s| {
        s.codex_enabled = enabled;
        if !enabled && !s.antigravity_enabled {
            s.editor_agent_panel_open = false;
        }
    });
    Ok(build_current_theme_state(&tm))
}

#[tauri::command]
pub fn agents_list_project_chats(project_key: String) -> AppResult<Vec<AgentConversationSummary>> {
    let store = AgentChatStore::from_app_paths();
    Ok(store.list_conversations(&project_key))
}

#[tauri::command]
pub fn agents_create_project_chat(
    project_key: String,
    kind: Option<String>,
    title: Option<String>,
    participants: Option<Vec<AgentParticipantConfig>>,
) -> AppResult<AgentConversation> {
    let store = AgentChatStore::from_app_paths();
    let parsed_kind = kind
        .as_deref()
        .map(AgentConversationKind::from_str_lossy)
        .unwrap_or(AgentConversationKind::Direct);
    store
        .create_conversation(&project_key, parsed_kind, title, participants)
        .map_err(AppError::Validation)
}

#[tauri::command]
pub fn agents_load_project_chat(
    project_key: String,
    chat_id: Option<String>,
) -> AppResult<AgentConversation> {
    let store = AgentChatStore::from_app_paths();
    store
        .load_or_create_conversation(&project_key, chat_id.as_deref())
        .map_err(AppError::Validation)
}

#[tauri::command]
pub fn agents_delete_project_chat(
    project_key: String,
    chat_id: String,
) -> AppResult<Vec<AgentConversationSummary>> {
    let store = AgentChatStore::from_app_paths();
    store
        .delete_conversation(&project_key, &chat_id)
        .map_err(AppError::Validation)
}

#[tauri::command]
pub fn agents_rename_project_chat(
    project_key: String,
    chat_id: String,
    title: String,
) -> AppResult<AgentConversation> {
    let store = AgentChatStore::from_app_paths();
    store
        .rename_conversation(&project_key, &chat_id, &title, true)
        .map_err(AppError::Validation)
}

#[tauri::command]
pub fn agents_fork_project_chat(
    project_key: String,
    chat_id: String,
    title: Option<String>,
) -> AppResult<AgentConversation> {
    let store = AgentChatStore::from_app_paths();
    store
        .fork_conversation(&project_key, &chat_id, title)
        .map_err(AppError::Validation)
}

#[tauri::command]
pub fn agents_clear_project_chat(
    project_key: String,
    chat_id: Option<String>,
) -> AppResult<AgentConversation> {
    let store = AgentChatStore::from_app_paths();
    store
        .clear_conversation(&project_key, chat_id.as_deref())
        .map_err(AppError::Validation)
}

#[tauri::command]
pub async fn agents_get_context_diagnostics(
    project_key: String,
    chat_id: Option<String>,
    model: Option<String>,
    provider_id: Option<String>,
) -> AppResult<ContextDiagnosticsDto> {
    let pid = provider_id.as_deref().unwrap_or("antigravity");
    let store = AgentChatStore::from_app_paths();
    let conv = store
        .load_or_create_conversation(&project_key, chat_id.as_deref())
        .map_err(AppError::Validation)?;
    let settings = ThemeManager::instance().settings().clone();
    let effective_model = selected_model(model, preferred_model(&settings, pid));
    Ok(compute_context_diagnostics(
        &conv,
        effective_model.as_deref(),
        context_preferences(&settings, pid),
    ))
}

#[tauri::command]
pub async fn agents_compact_project_chat(
    payload: CompactProjectChatPayload,
    state: State<'_, AppState>,
) -> AppResult<CompactProjectChatResponse> {
    let store = AgentChatStore::from_app_paths();
    let mut conv = store
        .load_or_create_conversation(&payload.project_key, payload.chat_id.as_deref())
        .map_err(AppError::Validation)?;
    let settings = ThemeManager::instance().settings().clone();
    let pid = payload
        .provider_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("antigravity");
    let model = selected_model(payload.model, preferred_model(&settings, pid));

    let (summary_text, messages_compacted, tokens_saved) = compact_conversation_internal(
        &state,
        &mut conv,
        payload.focus_instructions.as_deref(),
        pid,
        model.clone(),
        false,
    )
    .await;
    store.save_conversation(&conv).map_err(AppError::Validation)?;

    let diagnostics = compute_context_diagnostics(
        &conv,
        model.as_deref(),
        context_preferences(&settings, pid),
    );
    Ok(CompactProjectChatResponse {
        compaction_count: conv.compaction_count,
        conversation: conv,
        summary_text,
        messages_compacted,
        tokens_saved,
        diagnostics,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SlashCommand {
    Plan(String),
    FollowUp(String),
    Compact(String),
}

fn parse_slash_command(prompt: &str) -> Option<SlashCommand> {
    let trimmed = prompt.trim();
    if !trimmed.starts_with('/') {
        return None;
    }
    let split_idx = trimmed.find(char::is_whitespace).unwrap_or(trimmed.len());
    let cmd = trimmed[..split_idx].to_ascii_lowercase();
    let rest = trimmed[split_idx..].trim().to_string();
    match cmd.as_str() {
        "/plan" => Some(SlashCommand::Plan(rest)),
        "/follow-up" | "/grill-me" => Some(SlashCommand::FollowUp(rest)),
        "/compact" => Some(SlashCommand::Compact(rest)),
        _ => None,
    }
}

fn wrap_follow_up_prompt(topic: &str) -> String {
    let subject = if topic.trim().is_empty() {
        "Help clarify the author's current scene, plot direction, or decision."
    } else {
        topic.trim()
    };
    format!(
        "[Follow-Up Interview Mode (/follow-up)]\nDo not draft final prose or modify files yet. Act like a sharp story editor and interview the author to resolve ambiguities, stakes, canon constraints, voice, and choices first. Ask 2 to 4 concise, direct, numbered follow-up questions with concrete options or a recommended default for each, then wait for the author's replies.\n\nAuthor prompt: {}",
        subject
    )
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SendAgentMessagePayload {
    pub turn_id: String,
    pub project_key: String,
    #[serde(default)]
    pub chat_id: Option<String>,
    pub provider_id: String,
    pub prompt: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub execution_mode: Option<String>,
    pub chapter_context: Option<String>,
    pub orchestrate: Option<bool>,
    pub planner_provider: Option<String>,
    pub planner_model: Option<String>,
    pub planner_alias: Option<String>,
    pub worker_provider: Option<String>,
    pub worker_model: Option<String>,
    pub worker_alias: Option<String>,
    pub max_review_rounds: Option<u8>,
    pub require_planner_review: Option<bool>,
    #[serde(default)]
    pub referenced_chat_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SendAgentMessageResponse {
    pub conversation: AgentConversation,
    pub result: AgentTurnResult,
}

#[tauri::command]
pub async fn agents_send_message(
    payload: SendAgentMessagePayload,
    app_handle: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<SendAgentMessageResponse> {
    let (default_model, default_mode, default_effort, chromium_path, mcp_access_mode) =
        ensure_ai_enabled(&payload.provider_id)?;
    let trimmed_prompt = payload.prompt.trim().to_string();
    if trimmed_prompt.is_empty() {
        return Err(AppError::Validation("Enter a message before sending.".to_string()));
    }

    let slash = parse_slash_command(&trimmed_prompt);
    if let Some(SlashCommand::Compact(ref focus)) = slash {
        let store = AgentChatStore::from_app_paths();
        let mut conv = store
            .load_or_create_conversation(&payload.project_key, payload.chat_id.as_deref())
            .map_err(AppError::Validation)?;
        let model = selected_model(payload.model, &default_model);
        let (summary_text, messages_compacted, tokens_saved) = compact_conversation_internal(
            &state,
            &mut conv,
            (!focus.is_empty()).then_some(focus.as_str()),
            &payload.provider_id,
            model.clone(),
            false,
        )
        .await;
        store.save_conversation(&conv).map_err(AppError::Validation)?;
        return Ok(SendAgentMessageResponse {
            conversation: conv,
            result: AgentTurnResult {
                conversation_id: String::new(),
                response_text: format!(
                    "Compacted {} message(s), saving ~{} tokens.\n\n{}",
                    messages_compacted, tokens_saved, summary_text
                ),
                thinking_text: String::new(),
                model: model.unwrap_or_default(),
                provider_id: payload.provider_id,
                duration_seconds: 0.0,
                usage_tokens: TokenUsageCounts::default(),
                browser_warning: None,
                orchestrator_trace: None,
                review_verdict: None,
                step_messages: Vec::new(),
            },
        });
    }

    let (effective_prompt, effective_orchestrate, effective_require_review) = match slash {
        Some(SlashCommand::Plan(ref goal)) => {
            let clean = if goal.is_empty() {
                "Create a clear plan and execute the next logical step.".to_string()
            } else {
                goal.clone()
            };
            (clean, true, true)
        }
        Some(SlashCommand::FollowUp(ref topic)) => (wrap_follow_up_prompt(topic), false, false),
        Some(SlashCommand::Compact(_)) | None => (
            trimmed_prompt.clone(),
            payload.orchestrate.unwrap_or(false),
            payload.require_planner_review.unwrap_or(true),
        ),
    };

    let execution_mode = payload
        .execution_mode
        .as_deref()
        .map(AgentExecutionMode::from_setting)
        .unwrap_or(default_mode);
    let effort = payload
        .effort
        .as_deref()
        .map(AgentEffortLevel::from_setting)
        .unwrap_or(default_effort);
    let model = selected_model(payload.model, &default_model);
    let chromium_override = (!chromium_path.trim().is_empty()).then_some(chromium_path);

    let store = AgentChatStore::from_app_paths();
    let mut conv = store
        .load_or_create_conversation(&payload.project_key, payload.chat_id.as_deref())
        .map_err(AppError::Validation)?;
    if effective_orchestrate && conv.kind == AgentConversationKind::Direct {
        conv.kind = AgentConversationKind::Orchestrate;
    }
    if conv.messages.is_empty()
        && matches!(
            conv.title.as_str(),
            "New Agent Chat" | "Orchestrated Run" | "HAA2A Group Room"
        )
    {
        conv.title = derive_chat_title(&trimmed_prompt, &conv.title);
    }

    let now = Utc::now().to_rfc3339();
    conv.updated_at = now.clone();
    conv.messages.push(AgentChatMessageRecord {
        id: format!("{}-user", payload.turn_id),
        chat_id: conv.chat_id.clone(),
        role: "user".to_string(),
        sender_alias: "You".to_string(),
        provider_id: payload.provider_id.clone(),
        model: model.clone().unwrap_or_default(),
        turn_kind: if effective_orchestrate {
            "orchestrate".to_string()
        } else {
            "chat".to_string()
        },
        review_verdict: None,
        text: trimmed_prompt.clone(),
        thinking_text: None,
        duration_seconds: 0.0,
        usage_tokens: AgentTokenUsage::default(),
        created_at: now,
        orchestrator_trace: None,
        browser_warning: None,
    });
    let _ = store.save_conversation(&conv);

    // Auto-compact before dispatching if the conversation is approaching the model context limit.
    let preferences = {
        let tm = ThemeManager::instance();
        let s = tm.settings();
        context_preferences(s, &payload.provider_id)
    };
    let (_, auto_compact_on, auto_compact_pct) = preferences;
    if auto_compact_on {
        let active_msgs = conv.messages.len().saturating_sub(conv.compacted_up_to_count);
        if active_msgs >= 6 {
            let pre_diag = compute_context_diagnostics(
                &conv,
                model.as_deref(),
                preferences,
            );
            if pre_diag.percent_used >= f64::from(auto_compact_pct) {
                let _ = app_handle.emit(
                    "agent-chat-stream",
                    &AgentStreamEvent::Phase {
                        turn_id: payload.turn_id.clone(),
                        phase: "compacting".to_string(),
                        label: format!(
                            "Auto-compacting context ({:.0}% of limit)...",
                            pre_diag.percent_used
                        ),
                    },
                );
                let _ = compact_conversation_internal(
                    &state,
                    &mut conv,
                    None,
                    &payload.provider_id,
                    model.clone(),
                    true,
                )
                .await;
                let _ = store.save_conversation(&conv);
            }
        }
    }

    let session_key_for_check = if effective_orchestrate {
        format!("{}:orchestrate", payload.provider_id)
    } else {
        format!("{}:default", payload.provider_id)
    };
    let has_live_session = conv.provider_sessions.contains_key(&session_key_for_check);

    let studio_context = build_studio_context(
        &state,
        &conv,
        &payload.project_key,
        &mcp_access_mode,
        &payload.referenced_chat_ids,
        !conv.agent_titled && !conv.title_locked_by_user,
        !has_live_session,
    );

    let recorded_tools: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let recorded_tools_sink = Arc::clone(&recorded_tools);
    let emit_handle = app_handle.clone();
    let sink: StreamSink = Arc::new(move |event| {
        if let AgentStreamEvent::ToolCall { ref tool_name, .. } = event {
            recorded_tools_sink.lock().push(tool_name.clone());
        }
        let _ = emit_handle.emit("agent-chat-stream", &event);
    });

    let mut result = if effective_orchestrate {
        let planner_provider = payload
            .planner_provider
            .unwrap_or_else(|| payload.provider_id.clone());
        let worker_provider = payload
            .worker_provider
            .unwrap_or_else(|| payload.provider_id.clone());
        ensure_ai_enabled(&planner_provider)?;
        ensure_ai_enabled(&worker_provider)?;
        let planner_default = (planner_provider == payload.provider_id).then(|| model.clone()).flatten();
        let worker_default = (worker_provider == payload.provider_id).then(|| model.clone()).flatten();
        let registry = state.agent_registry.filtered(|id| id == planner_provider || id == worker_provider);
        run_orchestrated_turn(
            &registry,
            OrchestratorRequest {
                turn_id: payload.turn_id.clone(),
                prompt: effective_prompt,
                planner_provider,
                planner_model: payload
                    .planner_model
                    .filter(|s| !s.trim().is_empty())
                    .or(planner_default),
                planner_alias: payload.planner_alias,
                worker_provider,
                worker_model: payload
                    .worker_model
                    .filter(|s| !s.trim().is_empty())
                    .or(worker_default),
                worker_alias: payload.worker_alias,
                effort,
                execution_mode,
                conversation_id: conv
                    .provider_sessions
                    .get(&format!("{}:orchestrate", payload.provider_id))
                    .cloned(),
                chapter_context: payload.chapter_context,
                working_dir: None,
                chromium_override,
                max_review_rounds: payload.max_review_rounds.unwrap_or(2),
                require_planner_review: effective_require_review,
                studio_context: Some(studio_context),
            },
            sink,
        )
        .await
        .map_err(|e| AppError::Validation(e.to_string()))?
    } else {
        let session_key = format!("{}:default", payload.provider_id);
        let provider = state
            .agent_registry
            .get(&payload.provider_id)
            .ok_or_else(|| AppError::Validation(format!("Unknown provider '{}'.", payload.provider_id)))?;
        let res = provider
            .run_turn(
                AgentTurnRequest {
                    turn_id: payload.turn_id.clone(),
                    provider_id: payload.provider_id.clone(),
                    prompt: effective_prompt,
                    model,
                    effort,
                    execution_mode,
                    conversation_id: conv.provider_sessions.get(&session_key).cloned(),
                    chapter_context: payload.chapter_context,
                    working_dir: None,
                    chromium_override,
                    studio_context: Some(studio_context),
                },
                sink,
            )
            .await
            .map_err(|e| AppError::Validation(e.to_string()))?;
        if !res.conversation_id.is_empty() {
            conv.provider_sessions
                .insert(session_key, res.conversation_id.clone());
        }
        res
    };

    for tool_name in recorded_tools.lock().drain(..) {
        AgentChatStore::record_tool_call(&mut conv, &tool_name, 380);
    }

    if !result.step_messages.is_empty() {
        for tool_name in recorded_tools.lock().drain(..) {
        AgentChatStore::record_tool_call(&mut conv, &tool_name, 380);
    }

    for (i, step) in result.step_messages.iter().enumerate() {
            let verdict_str = step.review_verdict.map(|v| v.as_str().to_string());
            let usage_core = to_core_usage(&step.usage_tokens);
            AgentChatStore::record_agent_turn_stats(
                &mut conv,
                &step.sender_alias,
                &step.provider_id,
                &step.model,
                &step.stage,
                step.duration_seconds,
                &usage_core,
                verdict_str.as_deref(),
                step.is_error,
            );
            conv.messages.push(AgentChatMessageRecord {
                id: format!("{}-step-{}", payload.turn_id, i),
                chat_id: conv.chat_id.clone(),
                role: if step.is_error {
                    "error".to_string()
                } else {
                    "assistant".to_string()
                },
                sender_alias: step.sender_alias.clone(),
                provider_id: step.provider_id.clone(),
                model: step.model.clone(),
                turn_kind: step.stage.clone(),
                review_verdict: verdict_str,
                text: step.text.clone(),
                thinking_text: step.thinking_text.clone(),
                duration_seconds: step.duration_seconds,
                usage_tokens: usage_core,
                created_at: Utc::now().to_rfc3339(),
                orchestrator_trace: (i + 1 == result.step_messages.len())
                    .then(|| result.orchestrator_trace.clone())
                    .flatten(),
                browser_warning: (i + 1 == result.step_messages.len())
                    .then(|| result.browser_warning.clone())
                    .flatten(),
            });
        }
    } else {
        let (extracted_title, cleaned_response) = extract_leading_title(&result.response_text);
        if let Some(new_title) = extracted_title {
            if !conv.agent_titled && !conv.title_locked_by_user {
                conv.title = new_title;
                conv.agent_titled = true;
            }
            result.response_text = cleaned_response;
        }
        let alias = state.agent_registry.get(&result.provider_id)
            .map(|p| p.display_name()).unwrap_or("Agent");
        let usage_core = to_core_usage(&result.usage_tokens);
        AgentChatStore::record_agent_turn_stats(
            &mut conv,
            alias,
            &result.provider_id,
            &result.model,
            "chat",
            result.duration_seconds,
            &usage_core,
            None,
            false,
        );
        conv.messages.push(AgentChatMessageRecord {
            id: format!("{}-assistant", payload.turn_id),
            chat_id: conv.chat_id.clone(),
            role: "assistant".to_string(),
            sender_alias: alias.to_string(),
            provider_id: result.provider_id.clone(),
            model: result.model.clone(),
            turn_kind: "chat".to_string(),
            review_verdict: None,
            text: result.response_text.clone(),
            thinking_text: (!result.thinking_text.is_empty()).then_some(result.thinking_text.clone()),
            duration_seconds: result.duration_seconds,
            usage_tokens: usage_core,
            created_at: Utc::now().to_rfc3339(),
            orchestrator_trace: result.orchestrator_trace.clone(),
            browser_warning: result.browser_warning.clone(),
        });
    }

    conv.updated_at = Utc::now().to_rfc3339();
    store.save_conversation(&conv).map_err(AppError::Validation)?;

    Ok(SendAgentMessageResponse {
        conversation: conv,
        result,
    })
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunHaa2aTurnPayload {
    pub turn_id: String,
    pub project_key: String,
    #[serde(default)]
    pub chat_id: Option<String>,
    pub prompt: String,
    pub order: Option<String>,
    pub execution_mode: Option<String>,
    pub participants: Vec<AgentParticipantConfig>,
    #[serde(default)]
    pub plan_and_execute: bool,
    pub lead_alias: Option<String>,
    pub lead_provider: Option<String>,
    pub lead_model: Option<String>,
    pub executor_alias: Option<String>,
    pub executor_provider: Option<String>,
    pub executor_model: Option<String>,
    pub max_review_rounds: Option<u8>,
    #[serde(default)]
    pub referenced_chat_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunHaa2aTurnResponse {
    pub conversation: AgentConversation,
    pub result: Haa2aTurnResult,
}

#[tauri::command]
pub async fn agents_run_haa2a_turn(
    payload: RunHaa2aTurnPayload,
    app_handle: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<RunHaa2aTurnResponse> {
    let pid = payload.lead_provider.clone()
        .or_else(|| payload.participants.first().map(|p| p.provider_id.clone()))
        .unwrap_or_else(|| "antigravity".into());
    let (_default_model, default_mode, default_effort, chromium_path, mcp_access_mode) =
        ensure_ai_enabled(&pid)?;
    let trimmed_prompt = payload.prompt.trim().to_string();
    if trimmed_prompt.is_empty() {
        return Err(AppError::Validation("Enter a message for the HAA2A room.".to_string()));
    }

    let slash = parse_slash_command(&trimmed_prompt);
    let (effective_prompt, effective_plan_and_execute) = match slash {
        Some(SlashCommand::Plan(ref goal)) => {
            let clean = if goal.is_empty() {
                "Synthesize the room discussion into a plan and execute it.".to_string()
            } else {
                goal.clone()
            };
            (clean, true)
        }
        Some(SlashCommand::FollowUp(ref topic)) => (wrap_follow_up_prompt(topic), false),
        Some(SlashCommand::Compact(_)) | None => (trimmed_prompt.clone(), payload.plan_and_execute),
    };

    let execution_mode = payload
        .execution_mode
        .as_deref()
        .map(AgentExecutionMode::from_setting)
        .unwrap_or(default_mode);
    let chromium_override = (!chromium_path.trim().is_empty()).then_some(chromium_path);

    let store = AgentChatStore::from_app_paths();
    let mut conv = store
        .load_or_create_conversation(&payload.project_key, payload.chat_id.as_deref())
        .map_err(AppError::Validation)?;
    conv.kind = AgentConversationKind::Haa2a;
    if !payload.participants.is_empty() {
        conv.participants = payload.participants.clone();
    }
    if conv.messages.is_empty() && matches!(conv.title.as_str(), "New Agent Chat" | "HAA2A Group Room") {
        conv.title = derive_chat_title(&trimmed_prompt, "HAA2A Group Room");
    }

    let history_inputs: Vec<Haa2aMessageInput> = conv
        .messages
        .iter()
        .map(|m| Haa2aMessageInput {
            sender_alias: m.sender_alias.clone(),
            role: m.role.clone(),
            turn_kind: m.turn_kind.clone(),
            text: m.text.clone(),
        })
        .collect();
    let stats_summary = format_conv_stats_summary(&conv);

    conv.messages.push(AgentChatMessageRecord {
        id: format!("{}-user", payload.turn_id),
        chat_id: conv.chat_id.clone(),
        role: "user".to_string(),
        sender_alias: "You".to_string(),
        provider_id: "human".to_string(),
        model: String::new(),
        turn_kind: if effective_plan_and_execute {
            "haa2a-plan-request".to_string()
        } else {
            "haa2a".to_string()
        },
        review_verdict: None,
        text: trimmed_prompt.clone(),
        thinking_text: None,
        duration_seconds: 0.0,
        usage_tokens: AgentTokenUsage::default(),
        created_at: Utc::now().to_rfc3339(),
        orchestrator_trace: None,
        browser_warning: None,
    });
    conv.updated_at = Utc::now().to_rfc3339();
    let _ = store.save_conversation(&conv);

    let preferences = {
        let tm = ThemeManager::instance();
        let s = tm.settings();
        context_preferences(s, &pid)
    };
    let (_, auto_compact_on, auto_compact_pct) = preferences;
    if auto_compact_on {
        let active_msgs = conv.messages.len().saturating_sub(conv.compacted_up_to_count);
        if active_msgs >= 6 {
            let pre_diag = compute_context_diagnostics(
                &conv,
                payload.lead_model.as_deref(),
                preferences,
            );
            if pre_diag.percent_used >= f64::from(auto_compact_pct) {
                let _ = app_handle.emit(
                    "agent-chat-stream",
                    &AgentStreamEvent::Phase {
                        turn_id: payload.turn_id.clone(),
                        phase: "compacting".to_string(),
                        label: format!(
                            "Auto-compacting context ({:.0}% of limit)...",
                            pre_diag.percent_used
                        ),
                    },
                );
                let _ = compact_conversation_internal(
                    &state,
                    &mut conv,
                    None,
                    &pid,
                    payload.lead_model.clone(),
                    true,
                )
                .await;
                let _ = store.save_conversation(&conv);
            }
        }
    }

    let studio_context = build_studio_context(
        &state,
        &conv,
        &payload.project_key,
        &mcp_access_mode,
        &payload.referenced_chat_ids,
        !conv.agent_titled && !conv.title_locked_by_user,
        conv.compacted_summary.is_some(),
    );

    let recorded_tools: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let recorded_tools_sink = Arc::clone(&recorded_tools);
    let emit_handle = app_handle.clone();
    let sink: StreamSink = Arc::new(move |event| {
        if let AgentStreamEvent::ToolCall { ref tool_name, .. } = event {
            recorded_tools_sink.lock().push(tool_name.clone());
        }
        let _ = emit_handle.emit("agent-chat-stream", &event);
    });

    let result = if effective_plan_and_execute {
        let lead_provider = payload
            .lead_provider
            .unwrap_or_else(|| pid.clone());
        let executor_provider = payload
            .executor_provider
            .unwrap_or_else(|| pid.clone());
        run_haa2a_plan_and_execute(
            &enabled_registry(&state),
            Haa2aPlanExecuteRequest {
                turn_id: payload.turn_id.clone(),
                prompt: effective_prompt,
                lead_provider,
                lead_model: payload.lead_model.filter(|s| !s.trim().is_empty()),
                lead_alias: payload
                    .lead_alias
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "Lead".to_string()),
                executor_provider,
                executor_model: payload.executor_model.filter(|s| !s.trim().is_empty()),
                executor_alias: payload
                    .executor_alias
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "Executor".to_string()),
                history: history_inputs,
                effort: default_effort,
                execution_mode,
                max_review_rounds: payload.max_review_rounds.unwrap_or(2),
                working_dir: None,
                chromium_override,
                studio_context: Some(studio_context),
            },
            sink,
        )
        .await
        .map_err(|e| AppError::Validation(e.to_string()))?
    } else {
        let order = payload
            .order
            .as_deref()
            .map(Haa2aTurnOrder::from_setting)
            .unwrap_or(Haa2aTurnOrder::InOrder);
        run_haa2a_discussion(
            &enabled_registry(&state),
            Haa2aTurnRequest {
                turn_id: payload.turn_id.clone(),
                prompt: effective_prompt,
                order,
                participants: conv.participants.clone(),
                history: history_inputs,
                stats_summary,
                effort: default_effort,
                execution_mode,
                working_dir: None,
                chromium_override,
                studio_context: Some(studio_context),
            },
            sink,
        )
        .await
        .map_err(|e| AppError::Validation(e.to_string()))?
    };

    for tool_name in recorded_tools.lock().drain(..) {
        AgentChatStore::record_tool_call(&mut conv, &tool_name, 380);
    }

    for (i, step) in result.step_messages.iter().enumerate() {
        let verdict_str = step.review_verdict.map(|v| v.as_str().to_string());
        let usage_core = to_core_usage(&step.usage_tokens);
        AgentChatStore::record_agent_turn_stats(
            &mut conv,
            &step.sender_alias,
            &step.provider_id,
            &step.model,
            &step.stage,
            step.duration_seconds,
            &usage_core,
            verdict_str.as_deref(),
            step.is_error,
        );
        conv.messages.push(AgentChatMessageRecord {
            id: format!("{}-haa2a-{}", payload.turn_id, i),
            chat_id: conv.chat_id.clone(),
            role: if step.is_error {
                "error".to_string()
            } else {
                "assistant".to_string()
            },
            sender_alias: step.sender_alias.clone(),
            provider_id: step.provider_id.clone(),
            model: step.model.clone(),
            turn_kind: step.stage.clone(),
            review_verdict: verdict_str,
            text: step.text.clone(),
            thinking_text: step.thinking_text.clone(),
            duration_seconds: step.duration_seconds,
            usage_tokens: usage_core,
            created_at: Utc::now().to_rfc3339(),
            orchestrator_trace: (i + 1 == result.step_messages.len())
                .then(|| result.orchestrator_trace.clone()),
            browser_warning: None,
        });
    }
    conv.updated_at = Utc::now().to_rfc3339();
    store.save_conversation(&conv).map_err(AppError::Validation)?;

    Ok(RunHaa2aTurnResponse {
        conversation: conv,
        result,
    })
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SideQuestionPayload {
    pub turn_id: String,
    pub provider_id: String,
    pub question: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub context_summary: Option<String>,
}

#[tauri::command]
pub async fn agents_ask_side_question(
    payload: SideQuestionPayload,
    app_handle: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<AgentTurnResult> {
    let (default_model, _mode, default_effort, _chromium, _mcp_mode) = ensure_ai_enabled(&payload.provider_id)?;
    let question = payload.question.trim().to_string();
    if question.is_empty() {
        return Err(AppError::Validation("Enter a side question first.".to_string()));
    }
    let provider = state
        .agent_registry
        .get(&payload.provider_id)
        .ok_or_else(|| AppError::Validation(format!("Unknown provider '{}'.", payload.provider_id)))?;
    let model = selected_model(payload.model, &default_model);
    let effort = payload
        .effort
        .as_deref()
        .map(AgentEffortLevel::from_setting)
        .unwrap_or(default_effort);

    let emit_handle = app_handle.clone();
    let sink: StreamSink = Arc::new(move |event| {
        let _ = emit_handle.emit("agent-side-question-stream", &event);
    });

    provider
        .ask_side_question(
            SideQuestionRequest {
                turn_id: payload.turn_id,
                provider_id: payload.provider_id,
                question,
                model,
                effort,
                context_summary: payload.context_summary,
            },
            sink,
        )
        .await
        .map_err(|e| AppError::Validation(e.to_string()))
}

#[tauri::command]
pub fn agents_cancel_turn(
    provider_id: String,
    turn_id: String,
    state: State<'_, AppState>,
) -> AppResult<bool> {
    let Some(provider) = state.agent_registry.get(&provider_id) else {
        return Ok(false);
    };
    let mut cancelled = provider.cancel_turn(&turn_id);
    for peer in state.agent_registry.list() {
        if peer.id() != provider.id() {
            cancelled |= peer.cancel_turn(&turn_id);
        }
    }
    Ok(cancelled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_auto_overrides_a_saved_model() {
        assert_eq!(selected_model(None, "writer").as_deref(), Some("writer"));
        assert_eq!(selected_model(Some(String::new()), "writer"), None);
    }

    #[test]
    fn codex_is_opt_in_and_respects_master_switch() {
        let mut s = ensemble_theme::AppSettings { allow_mcp_access: true, ..Default::default() };
        assert!(!provider_enabled(&s, "codex"));
        s.codex_enabled = true;
        assert!(provider_enabled(&s, "codex"));
        assert!(!provider_enabled(&s, "antigravity"));
        assert!(!provider_enabled(&s, "unknown"));
        s.codex_auto_compact_threshold = 99;
        assert_eq!(context_preferences(&s, "codex"), ("codex", true, 95));
        s.allow_mcp_access = false;
        assert!(!provider_enabled(&s, "codex"));
    }

    #[test]
    fn slash_command_parser_handles_plan_follow_up_and_grill_me() {
        assert_eq!(
            parse_slash_command("/plan tighten chapter 2 pacing"),
            Some(SlashCommand::Plan("tighten chapter 2 pacing".to_string()))
        );
        assert_eq!(
            parse_slash_command("/PLAN"),
            Some(SlashCommand::Plan(String::new()))
        );
        assert_eq!(
            parse_slash_command("/follow-up should Maren betray her sister?"),
            Some(SlashCommand::FollowUp(
                "should Maren betray her sister?".to_string()
            ))
        );
        assert_eq!(
            parse_slash_command("/grill-me chapter 3 ending"),
            Some(SlashCommand::FollowUp("chapter 3 ending".to_string()))
        );
        assert_eq!(
            parse_slash_command("/compact keep character arcs"),
            Some(SlashCommand::Compact("keep character arcs".to_string()))
        );
        assert_eq!(
            parse_slash_command("/compact"),
            Some(SlashCommand::Compact(String::new()))
        );
        assert_eq!(parse_slash_command("/planned-scene"), None);
        assert_eq!(parse_slash_command("normal message"), None);
        let wrapped = wrap_follow_up_prompt("ending stakes");
        assert!(wrapped.contains("Follow-Up Interview Mode"));
        assert!(wrapped.contains("ending stakes"));
        assert!(!wrapped.contains('\u{2014}'));
    }

    #[test]
    fn extract_leading_title_parses_and_strips_first_line() {
        let (title, body) = extract_leading_title("TITLE: **Prologue Continuity Audit**\n\nRead Chapter 1 cleanly.");
        assert_eq!(title.as_deref(), Some("Prologue Continuity Audit"));
        assert_eq!(body, "Read Chapter 1 cleanly.");

        let (none_title, untouched) = extract_leading_title("No title line here.\nTITLE: ignored");
        assert!(none_title.is_none());
        assert_eq!(untouched, "No title line here.\nTITLE: ignored");
    }
}
