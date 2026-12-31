use crate::agent_runtime::{
    ActiveAgentTurnSnapshot, AgentSessionRuntime, AgentTurnFinishedEvent,
};
use crate::commands::theme::{build_current_theme_state, ThemeStateDto};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use chrono::Utc;
use ensemble_core::{
    derive_chat_title, estimate_text_tokens, AgentActivityStepRecord, AgentChatMessageRecord,
    AgentChatStore, AgentConversation, AgentConversationKind, AgentConversationSummary,
    AgentConversationWindow, AgentParticipantConfig, AgentTokenUsage,
};
use ensemble_mcp::{all_tool_definitions, list_available_skills, McpAgentInstaller};
use ensemble_theme::ThemeManager;
use ensemble_third_party_agents_integration::{
    peer_quota_board_from_entries, peer_quota_entry, run_haa2a_discussion,
    run_haa2a_plan_and_execute, run_orchestrated_turn, AgentEffortLevel, AgentExecutionMode,
    AgentModelInfo, AgentProviderStatus, AgentStreamEvent, AgentTurnRequest, AgentTurnResult,
    AgentUsageReport, Haa2aMessageInput, Haa2aPlanExecuteRequest, Haa2aTurnOrder, Haa2aTurnRequest,
    Haa2aTurnResult, IntegrationInstallReport, OrchestratorRequest, PeerQuotaBoard,
    SideQuestionRequest, StreamSink, StudioPromptContext, TokenUsageCounts,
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

fn is_compactable_message(msg: &AgentChatMessageRecord) -> bool {
    msg.role != "system" && msg.turn_kind != "compaction"
}

/// Token footprint of a message as it appears in the model context. Reported
/// provider usage is intentionally excluded: Antigravity reports the sum over
/// every internal tool step in a turn, not the size of the visible message.
fn estimate_message_context_tokens(msg: &AgentChatMessageRecord) -> u64 {
    if !is_compactable_message(msg) {
        return 0;
    }
    let text = estimate_text_tokens(&msg.text);
    if msg.role == "user" {
        text
    } else {
        text.saturating_add(
            msg.thinking_text
                .as_deref()
                .map(estimate_text_tokens)
                .unwrap_or(0),
        )
    }
}

fn active_conversational_message_count(conv: &AgentConversation) -> usize {
    let start = conv.compacted_up_to_count.min(conv.messages.len());
    conv.messages[start..]
        .iter()
        .filter(|m| is_compactable_message(m))
        .count()
}

fn estimated_system_and_extensions_tokens() -> u64 {
    let enabled_skills_count = list_available_skills(&McpAgentInstaller::local_skills_root())
        .into_iter()
        .filter(|sk| sk.enabled && sk.security_passed)
        .count();
    let mcp_tools_count = all_tool_definitions().len();
    750u64
        .saturating_add((mcp_tools_count as u64).saturating_mul(190))
        .saturating_add((enabled_skills_count as u64).saturating_mul(65))
}

/// Picks the message index where compacted history ends and retained raw
/// history begins. Keeps up to four recent conversational messages, then drops
/// older retained messages until the post-compaction estimate fits well under
/// the auto-compact threshold.
fn select_compaction_boundary(
    conv: &AgentConversation,
    context_limit_tokens: u64,
    target_percent: u8,
) -> Option<usize> {
    let total = conv.messages.len();
    let prev_end = conv.compacted_up_to_count.min(total);
    let active_indices: Vec<usize> = (prev_end..total)
        .filter(|&i| is_compactable_message(&conv.messages[i]))
        .collect();
    if active_indices.is_empty() {
        return None;
    }

    let target_tokens = context_limit_tokens
        .saturating_mul(u64::from(target_percent.clamp(1, 95)))
        / 100;
    let summary_reserve = estimate_text_tokens(conv.compacted_summary.as_deref().unwrap_or(""))
        .max(1500);
    let retained_budget = target_tokens.saturating_sub(
        estimated_system_and_extensions_tokens().saturating_add(summary_reserve),
    );

    let max_keep = active_indices.len().saturating_sub(1).min(4);
    let mut keep = max_keep;
    while keep > 0 {
        let start = active_indices.len().saturating_sub(keep);
        let retained_tokens: u64 = active_indices[start..]
            .iter()
            .map(|&i| estimate_message_context_tokens(&conv.messages[i]))
            .sum();
        if retained_tokens <= retained_budget {
            break;
        }
        keep -= 1;
    }

    Some(if keep == 0 {
        total
    } else {
        active_indices[active_indices.len().saturating_sub(keep)]
    })
}

fn build_haa2a_history_inputs(conv: &AgentConversation) -> Vec<Haa2aMessageInput> {
    let start = conv.compacted_up_to_count.min(conv.messages.len());
    conv.messages[start..]
        .iter()
        .filter(|m| is_compactable_message(m))
        .map(|m| Haa2aMessageInput {
            sender_alias: m.sender_alias.clone(),
            role: m.role.clone(),
            turn_kind: m.turn_kind.clone(),
            text: m.text.clone(),
        })
        .collect()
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
        if !is_compactable_message(msg) {
            continue;
        }
        active_messages_count += 1;
        if msg.role == "user" {
            conv_msg_tokens = conv_msg_tokens.saturating_add(estimate_text_tokens(&msg.text));
        } else {
            reply_tokens = reply_tokens.saturating_add(estimate_message_context_tokens(msg));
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

    let estimated_sys_ext = estimated_system_and_extensions_tokens();

    let subtotal = conv_msg_tokens
        .saturating_add(reply_tokens)
        .saturating_add(tool_calls_tokens);
    // Codex reports the actual input size of its last model call, so it can
    // top up the system/tool-schema estimate. Antigravity's input count is the
    // cumulative total across internal tool steps and must not be used here.
    let system_and_extensions_tokens = if pid == "codex" && conv.last_call_input_tokens > subtotal
    {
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

fn build_compacted_context_for_prompt(
    conv: &AgentConversation,
    include_recent: bool,
) -> Option<String> {
    let summary = conv
        .compacted_summary
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    let mut parts = vec![summary.to_string()];
    if include_recent {
        let active_start = conv.compacted_up_to_count.min(conv.messages.len());
        let recent: Vec<String> = conv.messages[active_start..]
            .iter()
            .filter(|m| is_compactable_message(m))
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
        // HAA2A sends its own active transcript, so only the summary belongs
        // in the shared studio header there.
        build_compacted_context_for_prompt(
            conv,
            conv.kind != AgentConversationKind::Haa2a,
        )
    } else {
        None
    };

    StudioPromptContext {
        images: None,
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
    let settings = ThemeManager::instance().settings().clone();
    let (_, _, threshold) = context_preferences(&settings, provider_id);
    let context_limit = if provider_id == "codex" {
        ensemble_third_party_agents_integration::codex::context_limit(
            model.as_deref().unwrap_or(""),
        )
        .unwrap_or(200_000)
    } else {
        model_context_limit_tokens(model.as_deref().unwrap_or(""))
    };
    let target_percent = threshold.saturating_sub(25).clamp(35, 60);
    let Some(effective_end) =
        select_compaction_boundary(conv, context_limit, target_percent)
    else {
        return (
            conv.compacted_summary
                .clone()
                .unwrap_or_else(|| "Conversation compacted with no prior turns.".to_string()),
            0,
            0,
        );
    };
    let total_msgs = conv.messages.len();
    let prev_end = conv.compacted_up_to_count.min(total_msgs);
    let slice = &conv.messages[prev_end..effective_end];
    let messages_compacted = slice
        .iter()
        .filter(|m| is_compactable_message(m))
        .count();
    if messages_compacted == 0 {
        return (
            conv.compacted_summary
                .clone()
                .unwrap_or_else(|| "Conversation compacted with no prior turns.".to_string()),
            0,
            0,
        );
    }

    let mut before_tokens: u64 = conv
        .compacted_summary
        .as_deref()
        .map(estimate_text_tokens)
        .unwrap_or(0);
    for msg in slice {
        before_tokens = before_tokens.saturating_add(estimate_message_context_tokens(msg));
    }

    let fallback_summary =
        AgentChatStore::build_extractive_compaction_summary(conv, effective_end, focus_instructions);

    let mut final_summary = fallback_summary.clone();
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
                if !is_compactable_message(msg) {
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
    force: Option<bool>,
    state: State<'_, AppState>,
) -> AppResult<Vec<AgentProviderStatus>> {
    let chromium_override = {
        let tm = ThemeManager::instance();
        let raw = tm.settings().antigravity_chromium_path.trim().to_string();
        (!raw.is_empty()).then_some(raw)
    };
    let key = provider_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_ascii_lowercase)
        .unwrap_or_else(|| "*".to_string());
    let requested = provider_id.clone();
    state
        .agent_probe_cache
        .statuses(&key, force.unwrap_or(false), || async {
            Ok::<_, AppError>(
                state
                    .agent_registry
                    .filtered(|id| {
                        requested
                            .as_deref()
                            .is_none_or(|wanted| wanted == id)
                    })
                    .detect_all_statuses(chromium_override.as_deref())
                    .await,
            )
        })
        .await
}

#[tauri::command]
pub async fn agents_list_models(
    provider_id: Option<String>,
    force: Option<bool>,
    state: State<'_, AppState>,
) -> AppResult<Vec<AgentModelInfo>> {
    let pid = provider_id.unwrap_or_else(|| "antigravity".to_string());
    let provider = state
        .agent_registry
        .get(&pid)
        .ok_or_else(|| AppError::Validation(format!("Unknown agent provider '{}'.", pid)))?;
    let key = pid.to_ascii_lowercase();
    state
        .agent_probe_cache
        .models(&key, force.unwrap_or(false), move || async move {
            provider
                .list_models()
                .await
                .map_err(|e| AppError::Validation(e.to_string()))
        })
        .await
}

#[tauri::command]
pub async fn agents_get_usage(
    provider_id: Option<String>,
    force: Option<bool>,
    state: State<'_, AppState>,
) -> AppResult<AgentUsageReport> {
    let pid = provider_id.unwrap_or_else(|| "antigravity".to_string());
    let provider = state
        .agent_registry
        .get(&pid)
        .ok_or_else(|| AppError::Validation(format!("Unknown agent provider '{}'.", pid)))?;
    let key = pid.to_ascii_lowercase();
    state
        .agent_probe_cache
        .usage(&key, force.unwrap_or(false), move || async move {
            Ok::<_, AppError>(provider.fetch_usage().await)
        })
        .await
}

#[tauri::command]
pub async fn agents_get_peer_quota_board(
    force: Option<bool>,
    state: State<'_, AppState>,
) -> AppResult<PeerQuotaBoard> {
    let chromium_override = {
        let tm = ThemeManager::instance();
        let raw = tm.settings().antigravity_chromium_path.trim().to_string();
        (!raw.is_empty()).then_some(raw)
    };
    let force_flag = force.unwrap_or(false);
    let cache = &state.agent_probe_cache;
    let providers = enabled_registry(&state).list();
    cache
        .quota_board("*", force_flag, move || async move {
            let mut entries = Vec::new();
            for provider in providers {
                let pid = provider.id().to_string();
                let statuses = cache
                    .statuses(&pid, force_flag, || async {
                        Ok::<_, AppError>(vec![
                            provider
                                .detect_status(chromium_override.as_deref())
                                .await,
                        ])
                    })
                    .await?;
                let Some(status) = statuses.into_iter().next() else {
                    continue;
                };
                let usage = if status.cli_installed && status.signed_in {
                    Some(
                        cache
                            .usage(&pid, force_flag, || async {
                                Ok::<_, AppError>(provider.fetch_usage().await)
                            })
                            .await?,
                    )
                } else {
                    None
                };
                entries.push(peer_quota_entry(
                    provider.id(),
                    provider.display_name(),
                    &status,
                    usage,
                ));
            }
            Ok::<_, AppError>(peer_quota_board_from_entries(entries))
        })
        .await
}

#[tauri::command]
pub async fn agents_install_integration(
    provider_id: Option<String>,
    force: Option<bool>,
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
    let report = if force.unwrap_or(false) {
        provider.reinstall_integration(&exe, &skills_root).await
    } else {
        provider.install_integration(&exe, &skills_root).await
    };
    state.agent_probe_cache.invalidate_all();
    Ok(report)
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
    state.agent_probe_cache.invalidate_all();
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
    state.agent_probe_cache.invalidate_all();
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
pub fn agents_load_project_chat_window(
    project_key: String,
    chat_id: Option<String>,
    before_index: Option<usize>,
    after_index: Option<usize>,
    limit: Option<usize>,
) -> AppResult<AgentConversationWindow> {
    let store = AgentChatStore::from_app_paths();
    store
        .load_conversation_window(
            &project_key,
            chat_id.as_deref(),
            before_index,
            after_index,
            limit.unwrap_or(20),
        )
        .map_err(AppError::Validation)
}

#[tauri::command]
pub fn agents_get_active_turn(
    project_key: String,
    chat_id: Option<String>,
    state: State<'_, AppState>,
) -> AppResult<Option<ActiveAgentTurnSnapshot>> {
    Ok(state
        .agent_runtime
        .get_active_turn(&project_key, chat_id.as_deref()))
}

struct ActiveTurnGuard {
    runtime: Arc<AgentSessionRuntime>,
    app_handle: AppHandle,
    turn_id: String,
    project_key: String,
    chat_id: String,
    finished: bool,
}

impl ActiveTurnGuard {
    fn complete(mut self, status: &str, error: Option<String>, total_messages: usize) {
        self.finished = true;
        self.runtime.finish_turn(&self.turn_id, status, error.clone());
        let _ = self.app_handle.emit(
            "agent-chat-turn-finished",
            &AgentTurnFinishedEvent {
                turn_id: self.turn_id.clone(),
                project_key: self.project_key.clone(),
                chat_id: self.chat_id.clone(),
                status: status.to_string(),
                error,
                total_messages,
            },
        );
    }
}

impl Drop for ActiveTurnGuard {
    fn drop(&mut self) {
        if !self.finished {
            let msg = "Agent turn ended unexpectedly.".to_string();
            self.runtime
                .finish_turn(&self.turn_id, "failed", Some(msg.clone()));
            let _ = self.app_handle.emit(
                "agent-chat-turn-finished",
                &AgentTurnFinishedEvent {
                    turn_id: self.turn_id.clone(),
                    project_key: self.project_key.clone(),
                    chat_id: self.chat_id.clone(),
                    status: "failed".to_string(),
                    error: Some(msg),
                    total_messages: 0,
                },
            );
        }
    }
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
    #[serde(default)]
    pub images: Vec<String>,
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
                activity_steps: Vec::new(),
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

    // Auto-compact before adding the new turn so the summary covers prior history
    // and the current prompt is never folded into the summary.
    let preferences = {
        let tm = ThemeManager::instance();
        let s = tm.settings();
        context_preferences(s, &payload.provider_id)
    };
    let (_, auto_compact_on, auto_compact_pct) = preferences;
    if auto_compact_on && active_conversational_message_count(&conv) > 0 {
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
        }
    }

    let session_key_for_check = if effective_orchestrate {
        format!("{}:orchestrate", payload.provider_id)
    } else {
        format!("{}:default", payload.provider_id)
    };
    let has_live_session = conv.provider_sessions.contains_key(&session_key_for_check);

    let mut studio_context = build_studio_context(
        &state,
        &conv,
        &payload.project_key,
        &mcp_access_mode,
        &payload.referenced_chat_ids,
        !conv.agent_titled && !conv.title_locked_by_user,
        !has_live_session,
    );
    studio_context.images = state.handler.chat_images.prepare(&conv.chat_id, payload.images).await
        .map_err(AppError::Validation)?;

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
        activity_steps: Vec::new(),
        duration_seconds: 0.0,
        usage_tokens: AgentTokenUsage::default(),
        created_at: now,
        orchestrator_trace: None,
        browser_warning: None,
    });
    let _ = store.save_conversation(&conv);

    let turn_kind = if effective_orchestrate {
        "orchestrate"
    } else {
        "chat"
    };
    let initial_phase = if effective_orchestrate {
        "Starting orchestrated run...".to_string()
    } else {
        "Thinking...".to_string()
    };

    let planner_setup = if effective_orchestrate {
        let planner_provider = payload
            .planner_provider
            .clone()
            .unwrap_or_else(|| payload.provider_id.clone());
        let worker_provider = payload
            .worker_provider
            .clone()
            .unwrap_or_else(|| payload.provider_id.clone());
        ensure_ai_enabled(&planner_provider)?;
        ensure_ai_enabled(&worker_provider)?;
        let registry = state
            .agent_registry
            .filtered(|id| id == planner_provider || id == worker_provider);
        Some((planner_provider, worker_provider, registry))
    } else {
        None
    };

    let single_setup = if !effective_orchestrate {
        let provider = state.agent_registry.get(&payload.provider_id).ok_or_else(|| {
            AppError::Validation(format!("Unknown provider '{}'.", payload.provider_id))
        })?;
        let display_name = provider.display_name().to_string();
        Some((provider, display_name))
    } else {
        None
    };

    state
        .agent_runtime
        .begin_turn(
            &payload.project_key,
            &conv.chat_id,
            &payload.turn_id,
            &payload.provider_id,
            turn_kind,
            Some(initial_phase),
        )
        .map_err(AppError::Validation)?;

    let runtime = Arc::clone(&state.agent_runtime);
    let runtime_for_sink = Arc::clone(&state.agent_runtime);
    let app_bg = app_handle.clone();
    let emit_handle = app_handle.clone();
    let turn_id_bg = payload.turn_id.clone();
    let project_key_bg = conv.project_key.clone();
    let chat_id_bg = conv.chat_id.clone();

    let (tx, rx) = tokio::sync::oneshot::channel::<AppResult<SendAgentMessageResponse>>();

    tokio::spawn(async move {
        let guard = ActiveTurnGuard {
            runtime,
            app_handle: app_bg,
            turn_id: turn_id_bg.clone(),
            project_key: project_key_bg,
            chat_id: chat_id_bg,
            finished: false,
        };

        let recorded_tools: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let recorded_steps: Arc<Mutex<Vec<AgentActivityStepRecord>>> =
            Arc::new(Mutex::new(Vec::new()));
        let recorded_tools_sink = Arc::clone(&recorded_tools);
        let recorded_steps_sink = Arc::clone(&recorded_steps);
        let sink_turn_id = turn_id_bg.clone();

        let sink: StreamSink = Arc::new(move |event| {
            runtime_for_sink.apply_stream_event(&sink_turn_id, &event);
            if let AgentStreamEvent::ToolCall {
                ref tool_name,
                ref state,
                ref detail,
                ref sender_alias,
                ..
            } = event
            {
                let norm_state =
                    ensemble_third_party_agents_integration::normalize_activity_state(state);
                if norm_state == "running" {
                    recorded_tools_sink.lock().push(tool_name.clone());
                }
                let mut steps = recorded_steps_sink.lock();
                if norm_state != "running" {
                    if let Some(existing) = steps.iter_mut().rev().find(|s| {
                        s.state == "running"
                            && s.label == *tool_name
                            && s.sender_alias == *sender_alias
                    }) {
                        existing.state = norm_state.to_string();
                        if detail.is_some() {
                            existing.detail = detail.clone();
                        }
                        let _ = emit_handle.emit("agent-chat-stream", &event);
                        return;
                    }
                }
                if steps.len() < 200 {
                    steps.push(AgentActivityStepRecord {
                        kind: "tool".to_string(),
                        label: tool_name.clone(),
                        detail: detail.clone(),
                        state: norm_state.to_string(),
                        sender_alias: sender_alias.clone(),
                        timestamp: Utc::now().to_rfc3339(),
                    });
                }
            }
            let _ = emit_handle.emit("agent-chat-stream", &event);
        });

        let exec_res = if let Some((planner_provider, worker_provider, registry)) = planner_setup {
            let planner_default = (planner_provider == payload.provider_id)
                .then(|| model.clone())
                .flatten();
            let worker_default = (worker_provider == payload.provider_id)
                .then(|| model.clone())
                .flatten();
            run_orchestrated_turn(
                &registry,
                OrchestratorRequest {
                    turn_id: turn_id_bg.clone(),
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
            .map(|res| (res, None))
            .map_err(|e| AppError::Validation(e.to_string()))
        } else if let Some((provider, display_name)) = single_setup {
            let session_key = format!("{}:default", payload.provider_id);
            provider
                .run_turn(
                    AgentTurnRequest {
                        turn_id: turn_id_bg.clone(),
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
                .map(|res| {
                    if !res.conversation_id.is_empty() {
                        conv.provider_sessions
                            .insert(session_key, res.conversation_id.clone());
                    }
                    (res, Some(display_name))
                })
                .map_err(|e| AppError::Validation(e.to_string()))
        } else {
            Err(AppError::Validation("Agent setup failed.".to_string()))
        };

        let mut result = match exec_res {
            Ok((res, _)) => res,
            Err(err) => {
                let msg = err.to_string();
                guard.complete("failed", Some(msg), conv.messages.len());
                let _ = tx.send(Err(err));
                return;
            }
        };

        let single_alias = if result.step_messages.is_empty() {
            Some(result.provider_id.clone())
        } else {
            None
        };
        let fallback_alias = match single_alias.as_deref() {
            Some("antigravity") => "Antigravity",
            Some("codex") => "Codex",
            _ => "Agent",
        };

        for tool_name in recorded_tools.lock().drain(..) {
            AgentChatStore::record_tool_call(&mut conv, &tool_name, 380);
        }
        let fallback_steps: Vec<AgentActivityStepRecord> =
            recorded_steps.lock().drain(..).collect();

        if !result.step_messages.is_empty() {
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
                let step_ts = Utc::now().to_rfc3339();
                let step_activity: Vec<AgentActivityStepRecord> = step
                    .activity_steps
                    .iter()
                    .map(|a| AgentActivityStepRecord {
                        kind: a.kind.clone(),
                        label: a.label.clone(),
                        detail: a.detail.clone(),
                        state: a.state.clone(),
                        sender_alias: a.sender_alias.clone(),
                        timestamp: step_ts.clone(),
                    })
                    .collect();
                conv.messages.push(AgentChatMessageRecord {
                    id: format!("{}-step-{}", turn_id_bg, i),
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
                    activity_steps: step_activity,
                    duration_seconds: step.duration_seconds,
                    usage_tokens: usage_core,
                    created_at: step_ts,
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
            let usage_core = to_core_usage(&result.usage_tokens);
            AgentChatStore::record_agent_turn_stats(
                &mut conv,
                fallback_alias,
                &result.provider_id,
                &result.model,
                "chat",
                result.duration_seconds,
                &usage_core,
                None,
                false,
            );
            let msg_ts = Utc::now().to_rfc3339();
            let msg_activity: Vec<AgentActivityStepRecord> = if !result.activity_steps.is_empty() {
                result
                    .activity_steps
                    .iter()
                    .map(|a| AgentActivityStepRecord {
                        kind: a.kind.clone(),
                        label: a.label.clone(),
                        detail: a.detail.clone(),
                        state: a.state.clone(),
                        sender_alias: a.sender_alias.clone(),
                        timestamp: msg_ts.clone(),
                    })
                    .collect()
            } else {
                fallback_steps
            };
            conv.messages.push(AgentChatMessageRecord {
                id: format!("{}-assistant", turn_id_bg),
                chat_id: conv.chat_id.clone(),
                role: "assistant".to_string(),
                sender_alias: fallback_alias.to_string(),
                provider_id: result.provider_id.clone(),
                model: result.model.clone(),
                turn_kind: "chat".to_string(),
                review_verdict: None,
                text: result.response_text.clone(),
                thinking_text: (!result.thinking_text.is_empty())
                    .then_some(result.thinking_text.clone()),
                activity_steps: msg_activity,
                duration_seconds: result.duration_seconds,
                usage_tokens: usage_core,
                created_at: msg_ts,
                orchestrator_trace: result.orchestrator_trace.clone(),
                browser_warning: result.browser_warning.clone(),
            });
        }

        conv.updated_at = Utc::now().to_rfc3339();
        let save_res = store.save_conversation(&conv).map_err(AppError::Validation);
        match save_res {
            Ok(()) => {
                guard.complete("completed", None, conv.messages.len());
                let _ = tx.send(Ok(SendAgentMessageResponse {
                    conversation: conv,
                    result,
                }));
            }
            Err(err) => {
                let msg = err.to_string();
                guard.complete("failed", Some(msg), conv.messages.len());
                let _ = tx.send(Err(err));
            }
        }
    });

    rx.await
        .map_err(|_| AppError::Validation("Agent background task closed unexpectedly.".to_string()))?
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunHaa2aTurnPayload {
    #[serde(default)]
    pub images: Vec<String>,
    pub max_autonomous_calls: Option<u8>,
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
    let lead = payload.participants.iter().find(|p| p.enabled).cloned()
        .ok_or_else(|| AppError::Validation("Enable a HAA2A participant first.".into()))?;
    let pid = lead.provider_id.clone();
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

    let drafter = if effective_plan_and_execute {
        Some(payload.participants.iter().find(|p| p.enabled && p.alias.trim().eq_ignore_ascii_case("Drafter"))
            .cloned().ok_or_else(|| AppError::Validation("Enable Drafter to run /plan in HAA2A.".into()))?)
    } else {
        None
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

    let preferences = {
        let tm = ThemeManager::instance();
        let s = tm.settings();
        context_preferences(s, &pid)
    };
    let (_, auto_compact_on, auto_compact_pct) = preferences;
    if auto_compact_on && active_conversational_message_count(&conv) > 0 {
        let pre_diag = compute_context_diagnostics(
            &conv,
            lead.model.as_deref(),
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
                lead.model.clone(),
                true,
            )
            .await;
        }
    }

    let history_inputs = build_haa2a_history_inputs(&conv);
    let stats_summary = format_conv_stats_summary(&conv);
    let mut studio_context = build_studio_context(
        &state,
        &conv,
        &payload.project_key,
        &mcp_access_mode,
        &payload.referenced_chat_ids,
        !conv.agent_titled && !conv.title_locked_by_user,
        conv.compacted_summary.is_some(),
    );
    studio_context.images = state.handler.chat_images.prepare(&conv.chat_id, payload.images).await
        .map_err(AppError::Validation)?;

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
        activity_steps: Vec::new(),
        duration_seconds: 0.0,
        usage_tokens: AgentTokenUsage::default(),
        created_at: Utc::now().to_rfc3339(),
        orchestrator_trace: None,
        browser_warning: None,
    });
    conv.updated_at = Utc::now().to_rfc3339();
    let _ = store.save_conversation(&conv);

    let registry_bg = enabled_registry(&state);
    let initial_phase = if effective_plan_and_execute {
        "Planning with Drafter...".to_string()
    } else {
        "Running group chat turn...".to_string()
    };

    state
        .agent_runtime
        .begin_turn(
            &payload.project_key,
            &conv.chat_id,
            &payload.turn_id,
            &pid,
            if effective_plan_and_execute {
                "haa2a-plan"
            } else {
                "haa2a"
            },
            Some(initial_phase),
        )
        .map_err(AppError::Validation)?;

    let runtime = Arc::clone(&state.agent_runtime);
    let runtime_for_sink = Arc::clone(&state.agent_runtime);
    let app_bg = app_handle.clone();
    let emit_handle = app_handle.clone();
    let turn_id_bg = payload.turn_id.clone();
    let project_key_bg = conv.project_key.clone();
    let chat_id_bg = conv.chat_id.clone();

    let (tx, rx) = tokio::sync::oneshot::channel::<AppResult<RunHaa2aTurnResponse>>();

    tokio::spawn(async move {
        let guard = ActiveTurnGuard {
            runtime,
            app_handle: app_bg,
            turn_id: turn_id_bg.clone(),
            project_key: project_key_bg,
            chat_id: chat_id_bg,
            finished: false,
        };

        let recorded_tools: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let recorded_steps: Arc<Mutex<Vec<AgentActivityStepRecord>>> =
            Arc::new(Mutex::new(Vec::new()));
        let recorded_tools_sink = Arc::clone(&recorded_tools);
        let recorded_steps_sink = Arc::clone(&recorded_steps);
        let sink_turn_id = turn_id_bg.clone();

        let sink: StreamSink = Arc::new(move |event| {
            runtime_for_sink.apply_stream_event(&sink_turn_id, &event);
            if let AgentStreamEvent::ToolCall {
                ref tool_name,
                ref state,
                ref detail,
                ref sender_alias,
                ..
            } = event
            {
                let norm_state =
                    ensemble_third_party_agents_integration::normalize_activity_state(state);
                if norm_state == "running" {
                    recorded_tools_sink.lock().push(tool_name.clone());
                }
                let mut steps = recorded_steps_sink.lock();
                if norm_state != "running" {
                    if let Some(existing) = steps.iter_mut().rev().find(|s| {
                        s.state == "running"
                            && s.label == *tool_name
                            && s.sender_alias == *sender_alias
                    }) {
                        existing.state = norm_state.to_string();
                        if detail.is_some() {
                            existing.detail = detail.clone();
                        }
                        let _ = emit_handle.emit("agent-chat-stream", &event);
                        return;
                    }
                }
                if steps.len() < 200 {
                    steps.push(AgentActivityStepRecord {
                        kind: "tool".to_string(),
                        label: tool_name.clone(),
                        detail: detail.clone(),
                        state: norm_state.to_string(),
                        sender_alias: sender_alias.clone(),
                        timestamp: Utc::now().to_rfc3339(),
                    });
                }
            }
            let _ = emit_handle.emit("agent-chat-stream", &event);
        });

        let exec_res = if let Some(drafter) = drafter {
            let room = registry_bg.filtered(|id| id == lead.provider_id || id == drafter.provider_id);
            run_haa2a_plan_and_execute(
                &room,
                Haa2aPlanExecuteRequest {
                    turn_id: turn_id_bg.clone(),
                    prompt: effective_prompt,
                    lead_provider: lead.provider_id,
                    lead_model: lead.model,
                    lead_alias: lead.alias,
                    executor_provider: drafter.provider_id,
                    executor_model: drafter.model,
                    executor_alias: drafter.alias,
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
            .map_err(|e| AppError::Validation(e.to_string()))
        } else {
            let order = payload
                .order
                .as_deref()
                .map(Haa2aTurnOrder::from_setting)
                .unwrap_or(Haa2aTurnOrder::InOrder);
            run_haa2a_discussion(
                &registry_bg,
                Haa2aTurnRequest {
                    max_autonomous_calls: payload.max_autonomous_calls,
                    turn_id: turn_id_bg.clone(),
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
            .map_err(|e| AppError::Validation(e.to_string()))
        };

        let result = match exec_res {
            Ok(res) => res,
            Err(err) => {
                let msg = err.to_string();
                guard.complete("failed", Some(msg), conv.messages.len());
                let _ = tx.send(Err(err));
                return;
            }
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
            let step_ts = Utc::now().to_rfc3339();
            let step_activity: Vec<AgentActivityStepRecord> = step
                .activity_steps
                .iter()
                .map(|a| AgentActivityStepRecord {
                    kind: a.kind.clone(),
                    label: a.label.clone(),
                    detail: a.detail.clone(),
                    state: a.state.clone(),
                    sender_alias: a.sender_alias.clone(),
                    timestamp: step_ts.clone(),
                })
                .collect();
            conv.messages.push(AgentChatMessageRecord {
                id: format!("{}-haa2a-{}", turn_id_bg, i),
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
                activity_steps: step_activity,
                duration_seconds: step.duration_seconds,
                usage_tokens: usage_core,
                created_at: step_ts,
                orchestrator_trace: (i + 1 == result.step_messages.len())
                    .then(|| result.orchestrator_trace.clone()),
                browser_warning: None,
            });
        }
        conv.updated_at = Utc::now().to_rfc3339();
        match store.save_conversation(&conv).map_err(AppError::Validation) {
            Ok(()) => {
                guard.complete("completed", None, conv.messages.len());
                let _ = tx.send(Ok(RunHaa2aTurnResponse {
                    conversation: conv,
                    result,
                }));
            }
            Err(err) => {
                let msg = err.to_string();
                guard.complete("failed", Some(msg), conv.messages.len());
                let _ = tx.send(Err(err));
            }
        }
    });

    rx.await
        .map_err(|_| AppError::Validation("HAA2A background task closed unexpectedly.".to_string()))?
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

    fn test_message(role: &str, kind: &str, text: &str) -> AgentChatMessageRecord {
        AgentChatMessageRecord {
            id: format!("m-{}", text.len()),
            chat_id: "chat-test".to_string(),
            role: role.to_string(),
            sender_alias: if role == "user" { "You" } else { "Drafter" }.to_string(),
            provider_id: "antigravity".to_string(),
            model: "gemini-4-neon-high".to_string(),
            turn_kind: kind.to_string(),
            review_verdict: None,
            text: text.to_string(),
            thinking_text: None,
            activity_steps: Vec::new(),
            duration_seconds: 0.0,
            usage_tokens: AgentTokenUsage::default(),
            created_at: Utc::now().to_rfc3339(),
            orchestrator_trace: None,
            browser_warning: None,
        }
    }

    fn test_conv() -> AgentConversation {
        let tmp = tempfile::tempdir().expect("tempdir");
        let store = AgentChatStore::new(tmp.path());
        store
            .create_conversation("proj", AgentConversationKind::Haa2a, None, None)
            .expect("create conversation")
    }

    #[test]
    fn diagnostics_after_compaction_ignore_aggregate_usage_and_cleared_tools() {
        let mut conv = test_conv();
        for i in 0..3 {
            conv.messages
                .push(test_message("user", "haa2a", &format!("old {}", i)));
        }
        conv.last_call_input_tokens = 269_532;
        conv.last_call_cache_read_tokens = 1_723_233;
        conv.tool_call_counts.insert("read_file".to_string(), 200);
        conv.tool_estimated_tokens.insert("read_file".to_string(), 300_000);

        AgentChatStore::apply_compaction(
            &mut conv,
            "Short continuity summary.".to_string(),
            3,
            0,
            false,
        );
        assert!(conv.tool_call_counts.is_empty());
        assert!(conv.tool_estimated_tokens.is_empty());
        assert_eq!(conv.last_call_input_tokens, 0);

        conv.messages
            .push(test_message("user", "haa2a", "Polish the ending."));
        let mut reply = test_message("assistant", "haa2a", "A short visible reply.");
        reply.usage_tokens = AgentTokenUsage {
            input_tokens: 269_532,
            output_tokens: 74_388,
            thinking_tokens: 16_511,
            cache_read_tokens: 1_723_233,
            total_tokens: 343_920,
        };
        conv.messages.push(reply);
        conv.last_call_input_tokens = 269_532;
        conv.last_call_cache_read_tokens = 1_723_233;

        let diag = compute_context_diagnostics(
            &conv,
            Some("gemini-4-neon-high"),
            ("antigravity", true, 85),
        );
        assert_eq!(diag.tool_calls_tokens, 0);
        assert_eq!(diag.last_call_input_tokens, 269_532);
        assert!(diag.agent_replies_tokens < 100, "reply should use visible text");
        assert!(
            diag.percent_used < 5.0,
            "stale aggregate usage must not inflate context"
        );
    }

    #[test]
    fn compaction_boundary_keeps_recent_messages_within_budget() {
        let mut conv = test_conv();
        for i in 0..8 {
            conv.messages
                .push(test_message("user", "haa2a", &format!("message {} {}", i, "x".repeat(200))));
        }
        let boundary = select_compaction_boundary(&conv, 200_000, 60).expect("boundary");
        assert_eq!(boundary, 4, "should compact the older four and retain four");

        let mut oversized = test_conv();
        for i in 0..6 {
            oversized.messages.push(test_message(
                "assistant",
                "haa2a",
                &format!("reply {} {}", i, "y".repeat(500_000)),
            ));
        }
        let boundary = select_compaction_boundary(&oversized, 200_000, 60).expect("boundary");
        assert_eq!(
            boundary,
            oversized.messages.len(),
            "oversized recent messages must all be compacted to fit the budget"
        );
    }

    #[test]
    fn haa2a_history_skips_compacted_and_system_messages() {
        let mut conv = test_conv();
        conv.messages.push(test_message("user", "haa2a", "old compacted message"));
        conv.messages.push(test_message("assistant", "haa2a", "old reply"));
        conv.messages.push(test_message("system", "compaction", "Compacted context"));
        conv.compacted_up_to_count = 3;
        conv.messages.push(test_message("user", "haa2a", "recent question"));
        conv.messages.push(test_message("system", "compaction", "Compacted context"));
        conv.messages.push(test_message("assistant", "haa2a", "recent answer"));

        let history = build_haa2a_history_inputs(&conv);
        let texts: Vec<&str> = history.iter().map(|m| m.text.as_str()).collect();
        assert_eq!(texts, vec!["recent question", "recent answer"]);
    }
}
