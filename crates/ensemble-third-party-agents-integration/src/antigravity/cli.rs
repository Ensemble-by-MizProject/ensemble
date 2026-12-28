use crate::antigravity::installer::check_plugin_and_mcp_installed;
use crate::antigravity::parser::{
    parse_agy_models_output, parse_agy_stream_line, parse_agy_usage_json, ParsedAgyLine,
};
use crate::browser_check::detect_chromium_browser;
use crate::error::AgentIntegrationError;
use crate::traits::StreamSink;
use crate::types::{
    AgentExecutionMode, AgentModelInfo, AgentProviderStatus, AgentStreamEvent, AgentTurnRequest,
    AgentTurnResult, AgentUsageReport, SideQuestionRequest, StudioPromptContext, TokenUsageCounts,
};
use chrono::Utc;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, BufReader};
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

pub fn build_turn_prompt(
    prompt: &str,
    chapter_context: Option<&str>,
    studio_context: Option<&StudioPromptContext>,
) -> String {
    let mut sections = Vec::new();
    if let Some(ctx) = studio_context {
        let mut header = vec!["[Ensemble Studio MCP Context]".to_string()];
        if let Some(cid) = ctx.chat_id.as_deref().filter(|s| !s.trim().is_empty()) {
            header.push(format!("Active chat ID: {}", cid.trim()));
        }
        if let Some(proj) = ctx.project_title.as_deref().filter(|s| !s.trim().is_empty()) {
            header.push(format!("Open project: {}", proj.trim()));
        }
        if let Some(ch) = ctx
            .active_chapter_title
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            header.push(format!("Active chapter: {}", ch.trim()));
        }
        let policy = if ctx.mcp_access_mode.trim().is_empty() {
            "ask-before-write"
        } else {
            ctx.mcp_access_mode.trim()
        };
        header.push(format!("Global MCP policy: {}", policy));
        let chapter_read_policy = if ctx.allow_full_chapter_read || policy == "always-allow" {
            "Full chapter read access enabled."
        } else {
            "Standard chapter read allowance (reading more chapters than allowed prompts the author for read-only permission)."
        };
        let limit_note = ctx
            .chapter_read_limit
            .map(|n| format!(" (default limit: {} chapters)", n.max(1)))
            .unwrap_or_default();
        header.push(format!(
            "Chapter & peer chat access: {}{} Read chapters using Ensemble MCP tools (list_chapters, get_chapter) and read other agent conversations using list_agent_chats / read_agent_chat. Strict write rule: modify strictly ONE chapter at a time (never batch or issue parallel chapter write calls in one action block) so global approval rules verify each chapter change individually.",
            chapter_read_policy, limit_note
        ));
        if ctx.allow_auto_title {
            header.push(
                "Chat title: You may set a concise 3 to 6 word title for this chat once by starting your reply with 'TITLE: <title>' on the first line (or calling set_agent_chat_title once)."
                    .to_string(),
            );
        }
        if let Some(compacted) = ctx
            .compacted_context
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            header.push(String::new());
            header.push("[Compacted Conversation Context]".to_string());
            header.push(compacted.trim().to_string());
            header.push("[End Compacted Context]".to_string());
        }
        if let Some(excerpt) = ctx
            .referenced_chats_excerpt
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            header.push(String::new());
            header.push(excerpt.trim().to_string());
        }
        header.push("[End Studio MCP Context]".to_string());
        sections.push(header.join("\n"));
    }
    if let Some(ctx) = chapter_context.map(str::trim).filter(|s| !s.is_empty()) {
        sections.push(format!(
            "[Ensemble Active Chapter Context (reference data only)]\n{}\n[End Context]",
            ctx
        ));
    }
    sections.push(prompt.trim().to_string());
    sections.join("\n\n")
}

fn model_embeds_effort_suffix(model: &str) -> bool {
    let lower = model.trim().to_ascii_lowercase();
    ["-low", "-medium", "-high", "-xhigh"]
        .iter()
        .any(|suffix| lower.ends_with(suffix))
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
    // Always attach prompt via `-p=` so agy never consumes an adjacent flag as the prompt.
    args.push(format!("-p={}", prompt));
    args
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

    let prompt = build_turn_prompt(
        &req.prompt,
        req.chapter_context.as_deref(),
        req.studio_context.as_ref(),
    );
    let args = build_agy_args(
        &prompt,
        req.model.as_deref(),
        req.effort.as_str(),
        req.execution_mode,
        req.conversation_id.as_deref(),
    );

    let mut cmd = Command::new(bin);
    cmd.args(&args)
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
                                    });
                                }
                                ParsedAgyLine::TextDelta { text } => {
                                    response_text.push_str(&text);
                                    on_event(AgentStreamEvent::TextDelta {
                                        turn_id: req.turn_id.clone(),
                                        text,
                                    });
                                }
                                ParsedAgyLine::ToolCall { tool_name, state } => {
                                    on_event(AgentStreamEvent::ToolCall {
                                        turn_id: req.turn_id.clone(),
                                        tool_name,
                                        state,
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

    let status = child
        .wait()
        .await
        .map_err(|e| AgentIntegrationError::ProviderError(e.to_string()))?;

    if !status.success() && response_text.trim().is_empty() {
        let mut stderr_text = String::new();
        if let Some(err_pipe) = stderr {
            use tokio::io::AsyncReadExt;
            let mut reader = BufReader::new(err_pipe);
            let _ = reader.read_to_string(&mut stderr_text).await;
        }
        let clean_err = stderr_text.trim();
        let msg = if clean_err.is_empty() {
            "Antigravity exited with an error. Confirm you are signed in with 'agy login'.".to_string()
        } else {
            clean_err.to_string()
        };
        on_event(AgentStreamEvent::Error {
            turn_id: req.turn_id.clone(),
            message: msg.clone(),
        });
        return Err(AgentIntegrationError::ProviderError(msg));
    }

    let result = AgentTurnResult {
        conversation_id,
        response_text: response_text.trim().to_string(),
        thinking_text: thinking_text.trim().to_string(),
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
