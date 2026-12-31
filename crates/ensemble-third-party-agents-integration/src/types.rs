use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum AgentExecutionMode {
    #[default]
    #[serde(rename = "safe-mode", alias = "safe-studio")]
    SafeMode,
    FullPower,
}

impl AgentExecutionMode {
    pub fn from_setting(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "full-power" | "full" => Self::FullPower,
            _ => Self::SafeMode,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::SafeMode => "safe-mode",
            Self::FullPower => "full-power",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReviewVerdict {
    Approved,
    Revise,
    NeedsHumanReview,
}

impl ReviewVerdict {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Approved => "approved",
            Self::Revise => "revise",
            Self::NeedsHumanReview => "needs-human-review",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Haa2aTurnOrder {
    #[default]
    InOrder,
    AllAtOnce,
}

impl Haa2aTurnOrder {
    pub fn from_setting(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "all-at-once" | "parallel" | "all" => Self::AllAtOnce,
            _ => Self::InOrder,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::InOrder => "in-order",
            Self::AllAtOnce => "all-at-once",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioPromptContext {
    #[serde(skip)]
    pub images: Option<std::sync::Arc<ensemble_mcp::chat_images::ChatImages>>,
    #[serde(default)]
    pub chat_id: Option<String>,
    #[serde(default)]
    pub project_title: Option<String>,
    #[serde(default)]
    pub active_chapter_title: Option<String>,
    #[serde(default)]
    pub mcp_access_mode: String,
    #[serde(default)]
    pub referenced_chats_excerpt: Option<String>,
    #[serde(default)]
    pub compacted_context: Option<String>,
    #[serde(default)]
    pub allow_auto_title: bool,
    #[serde(default)]
    pub chapter_read_limit: Option<u32>,
    #[serde(default)]
    pub allow_full_chapter_read: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentActivityStep {
    pub kind: String,
    pub label: String,
    #[serde(default)]
    pub detail: Option<String>,
    pub state: String,
    #[serde(default)]
    pub sender_alias: Option<String>,
}

/// Normalizes a tool/phase lifecycle state into `"running"`, `"completed"`, or `"failed"`.
pub fn normalize_activity_state(raw: &str) -> &'static str {
    let lower = raw.trim().to_ascii_lowercase();
    if lower.contains("fail") || lower.contains("err") || lower.contains("cancel") {
        "failed"
    } else if lower.contains("complet")
        || lower.contains("done")
        || lower.contains("finish")
        || lower.contains("success")
    {
        "completed"
    } else {
        "running"
    }
}

/// Updates an existing running step matching `(kind, label, sender_alias)` or appends a new entry.
pub fn record_activity_step(
    steps: &mut Vec<AgentActivityStep>,
    kind: &str,
    label: &str,
    detail: Option<String>,
    raw_state: &str,
    sender_alias: Option<&str>,
) {
    let state = normalize_activity_state(raw_state);
    let clean_detail = detail
        .map(|d| clean_activity_detail(&d))
        .filter(|d| !d.is_empty());

    if state != "running" {
        if let Some(existing) = steps.iter_mut().rev().find(|s| {
            s.state == "running"
                && s.kind == kind
                && s.label == label
                && s.sender_alias.as_deref() == sender_alias
        }) {
            existing.state = state.to_string();
            if clean_detail.is_some() {
                existing.detail = clean_detail;
            }
            return;
        }
    }

    if steps.len() >= 200 {
        return;
    }

    steps.push(AgentActivityStep {
        kind: kind.to_string(),
        label: label.to_string(),
        detail: clean_detail,
        state: state.to_string(),
        sender_alias: sender_alias.map(str::to_string),
    });
}

/// Produces a single-line, control-character-free preview capped at 120 characters.
pub fn clean_activity_detail(raw: &str) -> String {
    let compact: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let trimmed = compact.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = trimmed.chars();
    let taken: String = chars.by_ref().take(120).collect();
    if chars.next().is_some() {
        format!("{}...", taken.trim_end())
    } else {
        taken
    }
}

/// Extracts a compact human-readable detail string from a JSON tool payload or arguments object.
pub fn summarize_tool_detail(val: &serde_json::Value) -> Option<String> {
    match val {
        serde_json::Value::String(s) => {
            let clean = clean_activity_detail(s);
            (!clean.is_empty()).then_some(clean)
        }
        serde_json::Value::Array(arr) => arr.iter().find_map(summarize_tool_detail),
        serde_json::Value::Object(map) => {
            for key in [
                "summary",
                "path",
                "filePath",
                "file_path",
                "chapterIndex",
                "chapter_index",
                "name",
                "graphName",
                "action",
                "query",
                "command",
                "title",
                "url",
            ] {
                if let Some(v) = map.get(key) {
                    let text = match v {
                        serde_json::Value::String(s) => s.clone(),
                        serde_json::Value::Number(n) => n.to_string(),
                        serde_json::Value::Bool(b) => b.to_string(),
                        _ => continue,
                    };
                    let clean = clean_activity_detail(&text);
                    if !clean.is_empty() {
                        return Some(if matches!(key, "chapterIndex" | "chapter_index" | "action") {
                            format!("{key}: {clean}")
                        } else {
                            clean
                        });
                    }
                }
            }
            let mut parts = Vec::new();
            for (k, v) in map.iter().take(3) {
                let preview = match v {
                    serde_json::Value::String(s) => s.clone(),
                    serde_json::Value::Number(n) => n.to_string(),
                    serde_json::Value::Bool(b) => b.to_string(),
                    _ => continue,
                };
                if !preview.trim().is_empty() {
                    parts.push(format!("{k}={}", clean_activity_detail(&preview)));
                }
            }
            (!parts.is_empty()).then(|| clean_activity_detail(&parts.join(", ")))
        }
        _ => None,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrchestratorStepOutput {
    pub stage: String,
    pub sender_alias: String,
    pub provider_id: String,
    pub model: String,
    pub text: String,
    #[serde(default)]
    pub thinking_text: Option<String>,
    #[serde(default)]
    pub activity_steps: Vec<AgentActivityStep>,
    pub duration_seconds: f64,
    pub usage_tokens: TokenUsageCounts,
    #[serde(default)]
    pub review_verdict: Option<ReviewVerdict>,
    #[serde(default)]
    pub is_error: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum AgentEffortLevel {
    Low,
    #[default]
    Medium,
    High,
    XHigh,
}

impl AgentEffortLevel {
    pub fn from_setting(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "low" => Self::Low,
            "high" => Self::High,
            "xhigh" | "extra" => Self::XHigh,
            _ => Self::Medium,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::XHigh => "xhigh",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChromiumBrowserStatus {
    pub configured: bool,
    pub detected_binary: Option<String>,
    pub configured_source: Option<String>,
    pub setup_guidance: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentProviderStatus {
    pub provider_id: String,
    pub display_name: String,
    pub cloud_only: bool,
    pub cli_installed: bool,
    pub cli_path: Option<String>,
    pub cli_version: Option<String>,
    pub signed_in: bool,
    pub sign_in_command: String,
    pub integration_installed: bool,
    pub mcp_registered: bool,
    pub plugin_installed: bool,
    pub synced_skill_count: usize,
    pub chromium_status: ChromiumBrowserStatus,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentModelInfo {
    pub id: String,
    pub display_name: String,
    pub provider_id: String,
    pub group: Option<String>,
    pub is_orchestrator: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct QuotaBucket {
    pub id: String,
    pub name: String,
    pub window: String,
    pub remaining_fraction: f64,
    pub remaining_percent: u8,
    pub reset_time: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct QuotaGroup {
    pub name: String,
    pub description: Option<String>,
    pub buckets: Vec<QuotaBucket>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentUsageReport {
    pub provider_id: String,
    pub display_name: String,
    pub available: bool,
    pub fetched_at: String,
    pub description: Option<String>,
    pub groups: Vec<QuotaGroup>,
    pub min_remaining_percent: Option<u8>,
    pub raw_summary: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PeerQuotaEntry {
    pub provider_id: String,
    pub display_name: String,
    pub cli_installed: bool,
    pub signed_in: bool,
    pub min_remaining_percent: Option<u8>,
    pub groups: Vec<QuotaGroup>,
    pub status_summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PeerQuotaBoard {
    pub generated_at: String,
    pub cloud_only_notice: String,
    pub entries: Vec<PeerQuotaEntry>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TokenUsageCounts {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub thinking_tokens: u64,
    pub cache_read_tokens: u64,
    pub total_tokens: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentTurnRequest {
    pub turn_id: String,
    pub provider_id: String,
    pub prompt: String,
    pub model: Option<String>,
    pub effort: AgentEffortLevel,
    pub execution_mode: AgentExecutionMode,
    pub conversation_id: Option<String>,
    pub chapter_context: Option<String>,
    pub working_dir: Option<String>,
    pub chromium_override: Option<String>,
    #[serde(default)]
    pub studio_context: Option<StudioPromptContext>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SideQuestionRequest {
    pub turn_id: String,
    pub provider_id: String,
    pub question: String,
    pub model: Option<String>,
    pub effort: AgentEffortLevel,
    pub context_summary: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrchestratorRequest {
    pub turn_id: String,
    pub prompt: String,
    pub planner_provider: String,
    pub planner_model: Option<String>,
    #[serde(default)]
    pub planner_alias: Option<String>,
    pub worker_provider: String,
    pub worker_model: Option<String>,
    #[serde(default)]
    pub worker_alias: Option<String>,
    pub effort: AgentEffortLevel,
    pub execution_mode: AgentExecutionMode,
    pub conversation_id: Option<String>,
    pub chapter_context: Option<String>,
    pub working_dir: Option<String>,
    pub chromium_override: Option<String>,
    #[serde(default = "default_max_review_rounds")]
    pub max_review_rounds: u8,
    #[serde(default = "default_true_flag")]
    pub require_planner_review: bool,
    #[serde(default)]
    pub studio_context: Option<StudioPromptContext>,
}

fn default_max_review_rounds() -> u8 {
    2
}

fn default_true_flag() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Haa2aMessageInput {
    pub sender_alias: String,
    pub role: String,
    pub turn_kind: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Haa2aTurnRequest {
    #[serde(default)]
    pub max_autonomous_calls: Option<u8>,
    pub turn_id: String,
    pub prompt: String,
    pub order: Haa2aTurnOrder,
    pub participants: Vec<ensemble_core::AgentParticipantConfig>,
    pub history: Vec<Haa2aMessageInput>,
    pub stats_summary: String,
    pub effort: AgentEffortLevel,
    pub execution_mode: AgentExecutionMode,
    pub working_dir: Option<String>,
    pub chromium_override: Option<String>,
    #[serde(default)]
    pub studio_context: Option<StudioPromptContext>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Haa2aPlanExecuteRequest {
    pub turn_id: String,
    pub prompt: String,
    pub lead_provider: String,
    pub lead_model: Option<String>,
    pub lead_alias: String,
    pub executor_provider: String,
    pub executor_model: Option<String>,
    pub executor_alias: String,
    pub history: Vec<Haa2aMessageInput>,
    pub effort: AgentEffortLevel,
    pub execution_mode: AgentExecutionMode,
    pub max_review_rounds: u8,
    pub working_dir: Option<String>,
    pub chromium_override: Option<String>,
    #[serde(default)]
    pub studio_context: Option<StudioPromptContext>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Haa2aTurnResult {
    pub step_messages: Vec<OrchestratorStepOutput>,
    pub total_usage: TokenUsageCounts,
    pub total_duration_seconds: f64,
    pub review_verdict: Option<ReviewVerdict>,
    pub orchestrator_trace: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum AgentStreamEvent {
    Init {
        turn_id: String,
        provider_id: String,
        conversation_id: String,
        model: String,
    },
    Phase {
        turn_id: String,
        phase: String,
        label: String,
    },
    ThinkingDelta {
        turn_id: String,
        text: String,
        #[serde(default)]
        sender_alias: Option<String>,
    },
    TextDelta {
        turn_id: String,
        text: String,
    },
    ToolCall {
        turn_id: String,
        tool_name: String,
        state: String,
        #[serde(default)]
        detail: Option<String>,
        #[serde(default)]
        sender_alias: Option<String>,
    },
    Usage {
        turn_id: String,
        counts: TokenUsageCounts,
    },
    StepMessage {
        turn_id: String,
        sender_alias: String,
        provider_id: String,
        model: String,
        turn_kind: String,
        text: String,
        #[serde(default)]
        thinking_text: Option<String>,
        #[serde(default)]
        activity_steps: Vec<AgentActivityStep>,
        review_verdict: Option<ReviewVerdict>,
        duration_seconds: f64,
        usage_tokens: TokenUsageCounts,
    },
    BrowserSetupRequired {
        turn_id: String,
        message: String,
    },
    Done {
        turn_id: String,
        result: AgentTurnResult,
    },
    Error {
        turn_id: String,
        message: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentTurnResult {
    pub conversation_id: String,
    pub response_text: String,
    pub thinking_text: String,
    #[serde(default)]
    pub activity_steps: Vec<AgentActivityStep>,
    pub model: String,
    pub provider_id: String,
    pub duration_seconds: f64,
    pub usage_tokens: TokenUsageCounts,
    pub browser_warning: Option<String>,
    pub orchestrator_trace: Option<Vec<String>>,
    #[serde(default)]
    pub review_verdict: Option<ReviewVerdict>,
    #[serde(default)]
    pub step_messages: Vec<OrchestratorStepOutput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IntegrationInstallReport {
    pub provider_id: String,
    pub success: bool,
    pub plugin_dir: Option<String>,
    pub mcp_config_updated: bool,
    pub agy_mcp_registered: bool,
    pub bundled_skills_synced: usize,
    pub community_skills_synced: usize,
    pub validation_output: String,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
}
