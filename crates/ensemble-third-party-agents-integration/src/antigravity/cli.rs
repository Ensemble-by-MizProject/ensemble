use crate::antigravity::installer::{check_plugin_and_mcp_installed, PLUGIN_NAME, SERVER_KEY};
use crate::antigravity::parser::{
    parse_agy_models_output, parse_agy_stream_line, parse_agy_usage_json, ParsedAgyLine,
};
use crate::browser_check::detect_chromium_browser;
use crate::error::AgentIntegrationError;
use crate::traits::StreamSink;
use crate::types::{
    record_activity_step, AgentActivityStep, AgentExecutionMode, AgentModelInfo,
    AgentProviderStatus, AgentStreamEvent, AgentTurnRequest, AgentTurnResult, AgentUsageReport,
    SideQuestionRequest, TokenUsageCounts,
};
use chrono::Utc;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::oneshot;

pub fn resolve_home_dir() -> Option<PathBuf> {
    if let Ok(h) = std::env::var("HOME") {
        if !h.trim().is_empty() {
            return Some(PathBuf::from(h));
        }
    }
    dirs::home_dir()
}

pub fn find_agy_binary() -> Option<PathBuf> {
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join("agy");
            if candidate.is_file() {
                return Some(candidate);
            }
            #[cfg(target_os = "windows")]
            {
                let exe = dir.join("agy.exe");
                if exe.is_file() {
                    return Some(exe);
                }
            }
        }
    }
    if let Some(home) = resolve_home_dir() {
        for rel in [".gemini/antigravity/bin/agy", ".local/bin/agy"] {
            let p = home.join(rel);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        for abs in ["/usr/bin/agy", "/usr/local/bin/agy"] {
            let p = Path::new(abs);
            if p.is_file() {
                return Some(p.to_path_buf());
            }
        }
    }
    None
}

fn has_local_auth_state(home: &Path) -> bool {
    // Only check existence, never read OAuth token contents.
    home.join(".gemini/antigravity-cli/antigravity-oauth-token").is_file()
        || home.join(".gemini/antigravity/antigravity_state.pbtxt").is_file()
}

pub async fn detect_antigravity_status(chromium_override: Option<&str>) -> AgentProviderStatus {
    let home = resolve_home_dir();
    let binary = find_agy_binary();
    let cli_installed = binary.is_some();
    let mut cli_version = None;
    let mut notes = Vec::new();

    if let Some(ref bin) = binary {
        if let Ok(out) = Command::new(bin).arg("--version").output().await {
            if out.status.success() {
                let ver = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !ver.is_empty() {
                    cli_version = Some(ver);
                }
            }
        }
    } else {
        notes.push("Antigravity CLI ('agy') is not installed or not in PATH.".to_string());
    }

    let (plugin_installed, mcp_registered, synced_skill_count) = home
        .as_deref()
        .map(check_plugin_and_mcp_installed)
        .unwrap_or((false, false, 0));

    let signed_in = cli_installed && home.as_deref().is_some_and(has_local_auth_state);
    if cli_installed && !signed_in {
        notes.push("Run 'agy login' in your terminal to sign in to Antigravity.".to_string());
    }

    let chromium_status = detect_chromium_browser(chromium_override, home.as_deref());
    if !chromium_status.configured {
        notes.push("No Chromium browser detected. Full Power mode browser features require configuring Chromium.".to_string());
    }

    AgentProviderStatus {
        provider_id: "antigravity".to_string(),
        display_name: "Antigravity".to_string(),
        cloud_only: true,
        cli_installed,
        cli_path: binary.map(|p| p.to_string_lossy().to_string()),
        cli_version,
        signed_in,
        sign_in_command: "agy login".to_string(),
        integration_installed: plugin_installed && mcp_registered,
        mcp_registered,
        plugin_installed,
        synced_skill_count,
        chromium_status,
        notes,
    }
}

pub async fn fetch_agy_models() -> Result<Vec<AgentModelInfo>, AgentIntegrationError> {
    let bin = find_agy_binary().ok_or(AgentIntegrationError::CliNotInstalled)?;
    let out = Command::new(bin)
        .arg("models")
        .output()
        .await
        .map_err(|e| AgentIntegrationError::SpawnFailed(e.to_string()))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(AgentIntegrationError::ProviderError(if err.is_empty() {
            "Failed listing Antigravity models.".to_string()
        } else {
            err
        }));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    Ok(parse_agy_models_output(&text))
}

pub async fn fetch_agy_usage() -> AgentUsageReport {
    let Some(bin) = find_agy_binary() else {
        return AgentUsageReport {
            provider_id: "antigravity".to_string(),
            display_name: "Antigravity".to_string(),
            available: false,
            fetched_at: Utc::now().to_rfc3339(),
            description: None,
            groups: Vec::new(),
            min_remaining_percent: None,
            raw_summary: String::new(),
            error: Some("Antigravity CLI ('agy') is not installed.".to_string()),
        };
    };

    match Command::new(bin).args(["usage", "--json"]).output().await {
        Ok(out) if out.status.success() => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            parse_agy_usage_json(&stdout).unwrap_or_else(|err| AgentUsageReport {
                provider_id: "antigravity".to_string(),
                display_name: "Antigravity".to_string(),
                available: false,
                fetched_at: Utc::now().to_rfc3339(),
                description: None,
                groups: Vec::new(),
                min_remaining_percent: None,
                raw_summary: String::new(),
                error: Some(err),
            })
        }
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            AgentUsageReport {
                provider_id: "antigravity".to_string(),
                display_name: "Antigravity".to_string(),
                available: false,
                fetched_at: Utc::now().to_rfc3339(),
                description: None,
                groups: Vec::new(),
                min_remaining_percent: None,
                raw_summary: String::new(),
                error: Some(if stderr.is_empty() {
                    "Run 'agy login' in your terminal to inspect quota usage.".to_string()
                } else {
                    stderr
                }),
            }
        }
        Err(e) => AgentUsageReport {
            provider_id: "antigravity".to_string(),
            display_name: "Antigravity".to_string(),
            available: false,
            fetched_at: Utc::now().to_rfc3339(),
            description: None,
            groups: Vec::new(),
            min_remaining_percent: None,
            raw_summary: String::new(),
            error: Some(format!("Failed running 'agy usage': {}", e)),
        },
    }
}

pub use crate::prompt::build_turn_prompt;

fn model_embeds_effort_suffix(model: &str) -> bool {
    let lower = model.trim().to_ascii_lowercase();
    ["-low", "-medium", "-high", "-xhigh"]
        .iter()
        .any(|suffix| lower.ends_with(suffix))
}

const ENSEMBLE_MCP_TOOLS: &[&str] = &[
    "add_chapter",
    "add_history_commit",
    "add_lore_node",
    "append_agent_history",
    "connect_lore_nodes",
    "delete_chapter",
    "fetch_skill",
    "get_agent_history",
    "get_agent_presence",
    "get_agentic_summary",
    "get_chapter",
    "get_lore_data",
    "get_lore_graph",
    "get_preview_screenshot",
    "get_problems",
    "get_project_history",
    "get_project_summary",
    "get_snapshot_diff",
    "get_workskin_css",
    "insert_image_embed",
    "list_agent_chats",
    "list_chapters",
    "list_image_embeds",
    "list_skills",
    "manage_lore_data",
    "move_lore_node",
    "post_agent_thought",
    "read_agent_chat",
    "read_agentic_file",
    "register_agent_presence",
    "reload_project",
    "reorder_chapters",
    "set_agent_chat_title",
    "set_workskin_css",
    "test_firewall_connection",
    "update_chapter_html",
    "update_lore_graph",
    "update_project_metadata",
    "write_agentic_file",
];

/// Builds session-only Antigravity permission settings scoped to Ensemble MCP tools.
/// This avoids print-mode auto-denials while keeping Ensemble's own write approvals active
/// and leaving global Antigravity settings and non-Ensemble tools untouched.
pub fn build_agy_permission_settings() -> String {
    let server_target = format!("{}_{}", PLUGIN_NAME, SERVER_KEY);
    let allow: Vec<String> = ENSEMBLE_MCP_TOOLS
        .iter()
        .map(|tool| format!("mcp({}/{})", server_target, tool))
        .collect();
    serde_json::json!({ "permissions": { "allow": allow } }).to_string()
}

pub fn build_agy_args(
    prompt: &str,
    model: Option<&str>,
    effort: &str,
    execution_mode: AgentExecutionMode,
    conversation_id: Option<&str>,
) -> Vec<String> {
    let mut args = vec!["--output-format=stream-json".to_string()];
    let clean_model = model.map(str::trim).filter(|s| !s.is_empty());
    if let Some(m) = clean_model {
        args.push(format!("--model={}", m));
    }
    let embeds_effort = clean_model.is_some_and(model_embeds_effort_suffix);
    if !embeds_effort && !effort.trim().is_empty() {
        args.push(format!("--effort={}", effort.trim()));
    }
    if execution_mode == AgentExecutionMode::SafeMode {
        args.push("--sandbox".to_string());
    }
    if let Some(cid) = conversation_id.map(str::trim).filter(|s| !s.is_empty()) {
        args.push(format!("--conversation={}", cid));
    }
    args.push(format!("--settings={}", build_agy_permission_settings()));
    // Always attach prompt via `-p=` so agy never consumes an adjacent flag as the prompt.
    args.push(format!("-p={}", prompt));
    args
}

fn empty_response_failure(
    response_text: &str,
    denied_actions: &[String],
    activity_steps: &[AgentActivityStep],
    stderr_text: &str,
) -> Option<String> {
    if !response_text.trim().is_empty() {
        return None;
    }
    let clean_stderr = stderr_text.trim();
    if !denied_actions.is_empty() {
        let mut msg = format!(
            "Antigravity auto-denied tool permission for {} in print mode, so the turn ended with no response.",
            denied_actions.join(", ")
        );
        if clean_stderr.is_empty() {
            msg.push_str(" Check the Antigravity integration permissions and retry.");
        } else {
            msg.push(' ');
            msg.push_str(clean_stderr);
        }
        return Some(msg);
    }

    let failed_tools: Vec<String> = activity_steps
        .iter()
        .filter(|step| step.state == "failed")
        .map(|step| match step.detail.as_deref() {
            Some(detail) if !detail.is_empty() => format!("{} ({})", step.label, detail),
            _ => step.label.clone(),
        })
        .collect();
    if !failed_tools.is_empty() {
        let mut msg = format!(
            "Antigravity ended with no response after tool failure: {}.",
            failed_tools.join(", ")
        );
        if !clean_stderr.is_empty() {
            msg.push(' ');
            msg.push_str(clean_stderr);
        }
        return Some(msg);
    }

    if clean_stderr
        .to_ascii_lowercase()
        .contains("no output produced")
    {
        return Some(clean_stderr.to_string());
    }
    None
}

pub async fn execute_agy_stream_turn(
    active_cancels: Arc<Mutex<HashMap<String, oneshot::Sender<()>>>>,
    req: AgentTurnRequest,
    on_event: StreamSink,
) -> Result<AgentTurnResult, AgentIntegrationError> {
    let bin = find_agy_binary().ok_or(AgentIntegrationError::CliNotInstalled)?;
    let home = resolve_home_dir();

    let mut browser_warning = None;
    if req.execution_mode == AgentExecutionMode::FullPower {
        let chromium = detect_chromium_browser(req.chromium_override.as_deref(), home.as_deref());
        if !chromium.configured {
            browser_warning = Some(chromium.setup_guidance.clone());
            on_event(AgentStreamEvent::BrowserSetupRequired {
                turn_id: req.turn_id.clone(),
                message: chromium.setup_guidance,
            });
        }
    }

    let mut prompt = build_turn_prompt(
        &req.prompt,
        req.chapter_context.as_deref(),
        req.studio_context.as_ref(),
    );
    let ticket = req.studio_context.as_ref().and_then(|ctx| ctx.images.as_ref()).map(|images| images.ticket());
    if let Some(ticket) = &ticket {
        prompt.push_str(&ticket.instruction());
    }
    let args = build_agy_args(
        &prompt,
        req.model.as_deref(),
        req.effort.as_str(),
        req.execution_mode,
        req.conversation_id.as_deref(),
    );

    let mut cmd = Command::new(bin);
    cmd.kill_on_drop(true).args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(ref wd) = req.working_dir {
        let p = Path::new(wd);
        if p.is_dir() {
            cmd.current_dir(p);
        }
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| AgentIntegrationError::SpawnFailed(e.to_string()))?;

    let (cancel_tx, mut cancel_rx) = oneshot::channel();
    active_cancels.lock().insert(req.turn_id.clone(), cancel_tx);

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| AgentIntegrationError::SpawnFailed("Missing stdout pipe".to_string()))?;
    let stderr = child.stderr.take();
    let mut lines = BufReader::new(stdout).lines();

    let mut conversation_id = req.conversation_id.clone().unwrap_or_default();
    let mut model = req.model.clone().unwrap_or_default();
    let mut response_text = String::new();
    let mut thinking_text = String::new();
    let mut denied_actions: Vec<String> = Vec::new();
    let mut activity_steps: Vec<AgentActivityStep> = Vec::new();
    let mut usage = TokenUsageCounts::default();
    let mut duration_seconds = 0.0;
    let mut cancelled = false;

    loop {
        tokio::select! {
            _ = &mut cancel_rx => {
                cancelled = true;
                let _ = child.kill().await;
                break;
            }
            next = lines.next_line() => {
                match next {
                    Ok(Some(line)) => {
                        if let Some(parsed) = parse_agy_stream_line(&line) {
                            match parsed {
                                ParsedAgyLine::Init { conversation_id: cid, model: m } => {
                                    if !cid.is_empty() {
                                        conversation_id = cid.clone();
                                    }
                                    if !m.is_empty() {
                                        model = m.clone();
                                    }
                                    on_event(AgentStreamEvent::Init {
                                        turn_id: req.turn_id.clone(),
                                        provider_id: "antigravity".to_string(),
                                        conversation_id: conversation_id.clone(),
                                        model: model.clone(),
                                    });
                                }
                                ParsedAgyLine::ThinkingDelta { text } => {
                                    thinking_text.push_str(&text);
                                    on_event(AgentStreamEvent::ThinkingDelta {
                                        turn_id: req.turn_id.clone(),
                                        text,
                                        sender_alias: None,
                                    });
                                }
                                ParsedAgyLine::TextDelta { text } => {
                                    response_text.push_str(&text);
                                    on_event(AgentStreamEvent::TextDelta {
                                        turn_id: req.turn_id.clone(),
                                        text,
                                    });
                                }
                                ParsedAgyLine::ToolCall { tool_name, state, detail } => {
                                    record_activity_step(
                                        &mut activity_steps,
                                        "tool",
                                        &tool_name,
                                        detail.clone(),
                                        &state,
                                        None,
                                    );
                                    on_event(AgentStreamEvent::ToolCall {
                                        turn_id: req.turn_id.clone(),
                                        tool_name,
                                        state,
                                        detail,
                                        sender_alias: None,
                                    });
                                }
                                ParsedAgyLine::Usage { counts } => {
                                    usage = counts.clone();
                                    on_event(AgentStreamEvent::Usage {
                                        turn_id: req.turn_id.clone(),
                                        counts,
                                    });
                                }
                                ParsedAgyLine::Result {
                                    conversation_id: cid,
                                    status,
                                    response,
                                    thinking,
                                    error,
                                    denied_actions: denied,
                                    duration_seconds: dur,
                                    usage: u,
                                } => {
                                    if !cid.is_empty() {
                                        conversation_id = cid;
                                    }
                                    if !response.is_empty() && response_text.trim().is_empty() {
                                        response_text = response;
                                    }
                                    if !thinking.is_empty() && thinking_text.trim().is_empty() {
                                        thinking_text = thinking;
                                    }
                                    if !denied.is_empty() {
                                        denied_actions = denied;
                                    }
                                    duration_seconds = dur;
                                    if u.total_tokens > 0 {
                                        usage = u;
                                    }
                                    if !status.is_empty() && !status.eq_ignore_ascii_case("SUCCESS") {
                                        active_cancels.lock().remove(&req.turn_id);
                                        let msg = if !error.trim().is_empty() {
                                            error.trim().to_string()
                                        } else {
                                            format!("Antigravity returned status '{}'.", status)
                                        };
                                        on_event(AgentStreamEvent::Error {
                                            turn_id: req.turn_id.clone(),
                                            message: msg.clone(),
                                        });
                                        return Err(AgentIntegrationError::ProviderError(msg));
                                    }
                                }
                            }
                        }
                    }
                    Ok(None) => break,
                    Err(e) => {
                        active_cancels.lock().remove(&req.turn_id);
                        return Err(AgentIntegrationError::ProviderError(e.to_string()));
                    }
                }
            }
        }
    }

    active_cancels.lock().remove(&req.turn_id);

    if cancelled {
        on_event(AgentStreamEvent::Error {
            turn_id: req.turn_id.clone(),
            message: "Turn cancelled.".to_string(),
        });
        return Err(AgentIntegrationError::Cancelled);
    }

    let mut stderr_text = String::new();
    if let Some(err_pipe) = stderr {
        let mut reader = BufReader::new(err_pipe);
        let _ = reader.read_to_string(&mut stderr_text).await;
    }

    let status = child
        .wait()
        .await
        .map_err(|e| AgentIntegrationError::ProviderError(e.to_string()))?;

    if let Some(msg) = empty_response_failure(
        &response_text,
        &denied_actions,
        &activity_steps,
        &stderr_text,
    ) {
        on_event(AgentStreamEvent::Error {
            turn_id: req.turn_id.clone(),
            message: msg.clone(),
        });
        return Err(AgentIntegrationError::ProviderError(msg));
    }

    if !status.success() && response_text.trim().is_empty() {
        let clean_err = stderr_text.trim();
        let msg = if clean_err.is_empty() {
            "Antigravity exited with an error. Confirm you are signed in with 'agy login'."
                .to_string()
        } else {
            clean_err.to_string()
        };
        on_event(AgentStreamEvent::Error {
            turn_id: req.turn_id.clone(),
            message: msg.clone(),
        });
        return Err(AgentIntegrationError::ProviderError(msg));
    }

    if ticket.is_some_and(|ticket| !ticket.retrieved()) {
        return Err(AgentIntegrationError::ProviderError(
            "Antigravity did not retrieve the attached images. Check the Ensemble MCP connection and retry.".into()
        ));
    }
    let result = AgentTurnResult {
        conversation_id,
        response_text: response_text.trim().to_string(),
        thinking_text: thinking_text.trim().to_string(),
        activity_steps,
        model,
        provider_id: "antigravity".to_string(),
        duration_seconds,
        usage_tokens: usage,
        browser_warning,
        orchestrator_trace: None,
        review_verdict: None,
        step_messages: Vec::new(),
    };
    on_event(AgentStreamEvent::Done {
        turn_id: req.turn_id,
        result: result.clone(),
    });
    Ok(result)
}

pub async fn execute_agy_side_question(
    active_cancels: Arc<Mutex<HashMap<String, oneshot::Sender<()>>>>,
    req: SideQuestionRequest,
    on_event: StreamSink,
) -> Result<AgentTurnResult, AgentIntegrationError> {
    let wrapped_prompt = match req.context_summary.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(ctx) => format!(
            "Quick side question (ephemeral, do not continue or modify any main drafting thread).\nContext:\n{}\n\nQuestion:\n{}",
            ctx,
            req.question.trim()
        ),
        None => format!(
            "Quick side question (ephemeral, answer concisely in a few sentences):\n{}",
            req.question.trim()
        ),
    };
    execute_agy_stream_turn(
        active_cancels,
        AgentTurnRequest {
            turn_id: req.turn_id,
            provider_id: "antigravity".to_string(),
            prompt: wrapped_prompt,
            model: req.model,
            effort: req.effort,
            execution_mode: AgentExecutionMode::SafeMode,
            conversation_id: None, // Never attach to main conversation thread
            chapter_context: None,
            working_dir: None,
            chromium_override: None,
            studio_context: None,
        },
        on_event,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permission_settings_are_scoped_to_ensemble_mcp_tools() {
        let raw = build_agy_permission_settings();
        let parsed: serde_json::Value = serde_json::from_str(&raw).expect("valid settings JSON");
        let allow = parsed
            .pointer("/permissions/allow")
            .and_then(serde_json::Value::as_array)
            .expect("permissions.allow array");
        let entries: Vec<&str> = allow.iter().filter_map(serde_json::Value::as_str).collect();
        assert!(entries.contains(&"mcp(ensemble_ensemble-ao3-typewriter/write_agentic_file)"));
        assert!(entries.contains(&"mcp(ensemble_ensemble-ao3-typewriter/update_chapter_html)"));
        assert!(entries.iter().all(|entry| {
            entry.starts_with("mcp(ensemble_ensemble-ao3-typewriter/") && entry.ends_with(')')
        }));
    }

    #[test]
    fn empty_response_with_denied_actions_becomes_error() {
        let message = empty_response_failure(
            "",
            &["McpTool (mcp)".to_string()],
            &[],
            "jetski: no output produced",
        )
        .expect("denied action must produce an error");
        assert!(message.contains("auto-denied tool permission"));
        assert!(message.contains("McpTool (mcp)"));
    }

    #[test]
    fn empty_response_after_failed_tool_becomes_error() {
        let steps = vec![AgentActivityStep {
            kind: "tool".to_string(),
            label: "call_mcp_tool".to_string(),
            detail: Some("permission check failed".to_string()),
            state: "failed".to_string(),
            sender_alias: None,
        }];
        let message =
            empty_response_failure("", &[], &steps, "").expect("failed tool must produce an error");
        assert!(message.contains("call_mcp_tool"));
        assert!(message.contains("permission check failed"));
    }

    #[test]
    fn non_empty_response_is_never_treated_as_empty_failure() {
        let message = empty_response_failure(
            "Here is the updated chapter.",
            &["McpTool (mcp)".to_string()],
            &[],
            "jetski: no output produced",
        );
        assert!(message.is_none());
    }
}
