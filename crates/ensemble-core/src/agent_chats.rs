use crate::fs_secure::{ensure_private_dir, write_private_file};
use crate::paths::AppPaths;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum AgentConversationKind {
    #[default]
    Direct,
    Orchestrate,
    Haa2a,
}

impl AgentConversationKind {
    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "orchestrate" | "orchestrator" => Self::Orchestrate,
            "haa2a" | "group" => Self::Haa2a,
            _ => Self::Direct,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Direct => "direct",
            Self::Orchestrate => "orchestrate",
            Self::Haa2a => "haa2a",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentParticipantConfig {
    pub alias: String,
    pub provider_id: String,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub role: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentTokenUsage {
    #[serde(default)]
    pub input_tokens: u64,
    #[serde(default)]
    pub output_tokens: u64,
    #[serde(default)]
    pub thinking_tokens: u64,
    #[serde(default)]
    pub cache_read_tokens: u64,
    #[serde(default)]
    pub total_tokens: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentParticipantStats {
    pub agent_key: String,
    pub alias: String,
    pub provider_id: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub turns_completed: u32,
    #[serde(default)]
    pub input_tokens: u64,
    #[serde(default)]
    pub output_tokens: u64,
    #[serde(default)]
    pub thinking_tokens: u64,
    #[serde(default)]
    pub cache_read_tokens: u64,
    #[serde(default)]
    pub total_tokens: u64,
    #[serde(default)]
    pub total_duration_seconds: f64,
    #[serde(default)]
    pub avg_duration_seconds: f64,
    #[serde(default)]
    pub reviews_approved: u32,
    #[serde(default)]
    pub revisions_requested: u32,
    #[serde(default)]
    pub errors_count: u32,
    #[serde(default)]
    pub last_status: String,
    #[serde(default)]
    pub last_active_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentActivityStepRecord {
    pub kind: String,
    pub label: String,
    #[serde(default)]
    pub detail: Option<String>,
    pub state: String,
    #[serde(default)]
    pub sender_alias: Option<String>,
    #[serde(default)]
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentChatMessageRecord {
    pub id: String,
    pub chat_id: String,
    pub role: String,
    #[serde(default)]
    pub sender_alias: String,
    #[serde(default)]
    pub provider_id: String,
    #[serde(default)]
    pub model: String,
    #[serde(default = "default_turn_kind")]
    pub turn_kind: String,
    #[serde(default)]
    pub review_verdict: Option<String>,
    pub text: String,
    #[serde(default)]
    pub thinking_text: Option<String>,
    #[serde(default)]
    pub activity_steps: Vec<AgentActivityStepRecord>,
    #[serde(default)]
    pub duration_seconds: f64,
    #[serde(default)]
    pub usage_tokens: AgentTokenUsage,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub orchestrator_trace: Option<Vec<String>>,
    #[serde(default)]
    pub browser_warning: Option<String>,
}

fn default_turn_kind() -> String {
    "chat".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentConversationSummary {
    pub chat_id: String,
    pub project_key: String,
    pub title: String,
    #[serde(default)]
    pub title_locked_by_user: bool,
    #[serde(default)]
    pub agent_titled: bool,
    #[serde(default)]
    pub forked_from: Option<String>,
    pub kind: AgentConversationKind,
    pub created_at: String,
    pub updated_at: String,
    pub message_count: usize,
    #[serde(default)]
    pub participants: Vec<AgentParticipantConfig>,
    #[serde(default)]
    pub agent_stats: Vec<AgentParticipantStats>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentConversation {
    pub chat_id: String,
    pub project_key: String,
    pub title: String,
    #[serde(default)]
    pub title_locked_by_user: bool,
    #[serde(default)]
    pub agent_titled: bool,
    #[serde(default)]
    pub forked_from: Option<String>,
    #[serde(default)]
    pub kind: AgentConversationKind,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub participants: Vec<AgentParticipantConfig>,
    #[serde(default)]
    pub provider_sessions: BTreeMap<String, String>,
    #[serde(default)]
    pub messages: Vec<AgentChatMessageRecord>,
    #[serde(default)]
    pub agent_stats: BTreeMap<String, AgentParticipantStats>,
    #[serde(default)]
    pub compacted_summary: Option<String>,
    #[serde(default)]
    pub compacted_up_to_count: usize,
    #[serde(default)]
    pub compaction_count: u32,
    #[serde(default)]
    pub compacted_tokens_saved: u64,
    #[serde(default)]
    pub last_call_input_tokens: u64,
    #[serde(default)]
    pub last_call_cache_read_tokens: u64,
    #[serde(default)]
    pub tool_call_counts: BTreeMap<String, u32>,
    #[serde(default)]
    pub tool_estimated_tokens: BTreeMap<String, u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentConversationWindow {
    pub chat_id: String,
    pub project_key: String,
    pub title: String,
    #[serde(default)]
    pub title_locked_by_user: bool,
    #[serde(default)]
    pub agent_titled: bool,
    #[serde(default)]
    pub forked_from: Option<String>,
    #[serde(default)]
    pub kind: AgentConversationKind,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub participants: Vec<AgentParticipantConfig>,
    #[serde(default)]
    pub provider_sessions: BTreeMap<String, String>,
    #[serde(default)]
    pub messages: Vec<AgentChatMessageRecord>,
    #[serde(default)]
    pub agent_stats: BTreeMap<String, AgentParticipantStats>,
    #[serde(default)]
    pub compacted_summary: Option<String>,
    #[serde(default)]
    pub compacted_up_to_count: usize,
    #[serde(default)]
    pub compaction_count: u32,
    #[serde(default)]
    pub compacted_tokens_saved: u64,
    #[serde(default)]
    pub last_call_input_tokens: u64,
    #[serde(default)]
    pub last_call_cache_read_tokens: u64,
    #[serde(default)]
    pub tool_call_counts: BTreeMap<String, u32>,
    #[serde(default)]
    pub tool_estimated_tokens: BTreeMap<String, u64>,
    pub total_messages: usize,
    pub window_start: usize,
    pub window_end: usize,
    pub has_older: bool,
    pub has_newer: bool,
}

impl AgentConversation {
    pub fn slice_window(
        &self,
        before_index: Option<usize>,
        after_index: Option<usize>,
        limit: usize,
    ) -> AgentConversationWindow {
        let clamped_limit = if limit == 0 { 20 } else { limit.clamp(1, 100) };
        let total = self.messages.len();
        let (start, end) = if let Some(before) = before_index {
            let e = before.min(total);
            (e.saturating_sub(clamped_limit), e)
        } else if let Some(after) = after_index {
            let s = after.min(total);
            (s, s.saturating_add(clamped_limit).min(total))
        } else {
            (total.saturating_sub(clamped_limit), total)
        };
        AgentConversationWindow {
            chat_id: self.chat_id.clone(),
            project_key: self.project_key.clone(),
            title: self.title.clone(),
            title_locked_by_user: self.title_locked_by_user,
            agent_titled: self.agent_titled,
            forked_from: self.forked_from.clone(),
            kind: self.kind,
            created_at: self.created_at.clone(),
            updated_at: self.updated_at.clone(),
            participants: self.participants.clone(),
            provider_sessions: self.provider_sessions.clone(),
            messages: self.messages[start..end].to_vec(),
            agent_stats: self.agent_stats.clone(),
            compacted_summary: self.compacted_summary.clone(),
            compacted_up_to_count: self.compacted_up_to_count,
            compaction_count: self.compaction_count,
            compacted_tokens_saved: self.compacted_tokens_saved,
            last_call_input_tokens: self.last_call_input_tokens,
            last_call_cache_read_tokens: self.last_call_cache_read_tokens,
            tool_call_counts: self.tool_call_counts.clone(),
            tool_estimated_tokens: self.tool_estimated_tokens.clone(),
            total_messages: total,
            window_start: start,
            window_end: end,
            has_older: start > 0,
            has_newer: end < total,
        }
    }
}

pub fn estimate_text_tokens(text: &str) -> u64 {
    let chars = text.chars().count() as u64;
    if chars == 0 {
        0
    } else {
        chars.div_ceil(4)
    }
}

impl AgentConversation {
    pub fn to_summary(&self) -> AgentConversationSummary {
        AgentConversationSummary {
            chat_id: self.chat_id.clone(),
            project_key: self.project_key.clone(),
            title: self.title.clone(),
            title_locked_by_user: self.title_locked_by_user,
            agent_titled: self.agent_titled,
            forked_from: self.forked_from.clone(),
            kind: self.kind,
            created_at: self.created_at.clone(),
            updated_at: self.updated_at.clone(),
            message_count: self.messages.len(),
            participants: self.participants.clone(),
            agent_stats: self.agent_stats.values().cloned().collect(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConversationIndexFile {
    pub schema_version: u32,
    pub project_key: String,
    pub chats: Vec<AgentConversationSummary>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyThreadFile {
    #[serde(default)]
    project_key: String,
    #[serde(default)]
    provider_id: String,
    #[serde(default)]
    conversation_id: Option<String>,
    #[serde(default)]
    updated_at: String,
    #[serde(default)]
    messages: Vec<LegacyMessage>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyMessage {
    id: String,
    role: String,
    text: String,
    #[serde(default)]
    thinking_text: Option<String>,
    #[serde(default)]
    provider_id: String,
    #[serde(default)]
    model: String,
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    orchestrator_trace: Option<Vec<String>>,
    #[serde(default)]
    browser_warning: Option<String>,
}

pub fn default_haa2a_participants() -> Vec<AgentParticipantConfig> {
    vec![
        AgentParticipantConfig {
            alias: "Lead".to_string(),
            provider_id: "antigravity".to_string(),
            model: Some("gemini-4-neon-high".to_string()),
            role: "Lead planner and reviewer".to_string(),
            enabled: true,
        },
        AgentParticipantConfig {
            alias: "Critic".to_string(),
            provider_id: "antigravity".to_string(),
            model: Some("claude-sonnet-5-5-medium".to_string()),
            role: "Continuity and voice critic".to_string(),
            enabled: true,
        },
        AgentParticipantConfig {
            alias: "Drafter".to_string(),
            provider_id: "antigravity".to_string(),
            model: Some("gemini-helium-low".to_string()),
            role: "Fast low-cost executor".to_string(),
            enabled: true,
        },
    ]
}

pub fn default_participants_for_kind(kind: AgentConversationKind) -> Vec<AgentParticipantConfig> {
    match kind {
        AgentConversationKind::Direct => vec![AgentParticipantConfig {
            alias: "Antigravity".to_string(),
            provider_id: "antigravity".to_string(),
            model: None,
            role: "Writing assistant".to_string(),
            enabled: true,
        }],
        AgentConversationKind::Orchestrate => vec![
            AgentParticipantConfig {
                alias: "Agent A".to_string(),
                provider_id: "antigravity".to_string(),
                model: Some("gemini-4-neon-high".to_string()),
                role: "Planner and verifier".to_string(),
                enabled: true,
            },
            AgentParticipantConfig {
                alias: "Agent B".to_string(),
                provider_id: "antigravity".to_string(),
                model: Some("gemini-helium-low".to_string()),
                role: "Executor".to_string(),
                enabled: true,
            },
        ],
        AgentConversationKind::Haa2a => default_haa2a_participants(),
    }
}

pub fn validate_chat_id(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.len() < 3 || trimmed.len() > 48 {
        return Err("Invalid chat ID length (expected 3 to 48 characters).".to_string());
    }
    if trimmed.contains("..")
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains('\0')
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
    {
        return Err(
            "Invalid chat ID format. Use lowercase letters, digits, hyphens, or underscores."
                .to_string(),
        );
    }
    Ok(trimmed.to_string())
}

pub fn generate_chat_id() -> String {
    let raw = Uuid::new_v4().simple().to_string();
    format!("chat-{}", &raw[..8])
}

pub fn normalize_project_key(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        "default".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn project_key_hash(project_key: &str) -> String {
    let clean = normalize_project_key(project_key);
    let mut hasher = Sha256::new();
    hasher.update(clean.as_bytes());
    let digest = hasher.finalize();
    let hex: String = digest.iter().map(|b| format!("{:02x}", b)).collect();
    hex.chars().take(24).collect()
}

pub fn derive_chat_title(prompt: &str, fallback: &str) -> String {
    let single_line: String = prompt.split_whitespace().collect::<Vec<_>>().join(" ");
    if single_line.is_empty() {
        return fallback.to_string();
    }
    let mut out: String = single_line.chars().take(48).collect();
    if single_line.chars().count() > 48 {
        out.push_str("...");
    }
    out
}

pub fn make_agent_stats_key(alias: &str, provider_id: &str) -> String {
    let clean_alias: String = alias
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let clean_provider = provider_id.trim().to_ascii_lowercase();
    format!("{}:{}", clean_provider, clean_alias.trim_matches('-'))
}

#[derive(Debug, Clone)]
pub struct AgentChatStore {
    root_dir: PathBuf,
}

impl Default for AgentChatStore {
    fn default() -> Self {
        Self::from_app_paths()
    }
}

impl AgentChatStore {
    pub fn from_app_paths() -> Self {
        Self {
            root_dir: AppPaths::app_config_dir().join("agent_chats"),
        }
    }

    pub fn new(root_dir: impl Into<PathBuf>) -> Self {
        Self {
            root_dir: root_dir.into(),
        }
    }

    fn project_dir(&self, project_key: &str) -> PathBuf {
        self.root_dir.join(project_key_hash(project_key))
    }

    fn legacy_file_path(&self, project_key: &str) -> PathBuf {
        self.root_dir
            .join(format!("{}.json", project_key_hash(project_key)))
    }

    fn index_path(&self, project_key: &str) -> PathBuf {
        self.project_dir(project_key).join("index.json")
    }

    fn chat_file_path(&self, project_key: &str, chat_id: &str) -> Result<PathBuf, String> {
        let valid_id = validate_chat_id(chat_id)?;
        Ok(self.project_dir(project_key).join(format!("{}.json", valid_id)))
    }

    fn maybe_migrate_legacy(&self, project_key: &str) {
        let legacy_path = self.legacy_file_path(project_key);
        let dir = self.project_dir(project_key);
        if !legacy_path.is_file() || dir.join("index.json").is_file() {
            return;
        }
        let Ok(bytes) = fs::read(&legacy_path) else {
            return;
        };
        let Ok(legacy) = serde_json::from_slice::<LegacyThreadFile>(&bytes) else {
            return;
        };
        let chat_id = "chat-legacy01".to_string();
        let now = if legacy.updated_at.trim().is_empty() {
            Utc::now().to_rfc3339()
        } else {
            legacy.updated_at.clone()
        };
        let first_user = legacy
            .messages
            .iter()
            .find(|m| m.role == "user")
            .map(|m| m.text.as_str())
            .unwrap_or("");
        let title = derive_chat_title(first_user, "Imported Chat");
        let mut provider_sessions = BTreeMap::new();
        if let Some(cid) = legacy.conversation_id.filter(|s| !s.trim().is_empty()) {
            let pid = if legacy.provider_id.trim().is_empty() {
                "antigravity".to_string()
            } else {
                legacy.provider_id.clone()
            };
            provider_sessions.insert(format!("{}:default", pid), cid);
        }
        let messages = legacy
            .messages
            .into_iter()
            .map(|m| AgentChatMessageRecord {
                id: m.id,
                chat_id: chat_id.clone(),
                sender_alias: if m.role == "user" {
                    "You".to_string()
                } else if m.provider_id.is_empty() {
                    "Antigravity".to_string()
                } else {
                    m.provider_id.clone()
                },
                role: m.role,
                provider_id: m.provider_id,
                model: m.model,
                turn_kind: "chat".to_string(),
                review_verdict: None,
                text: m.text,
                thinking_text: m.thinking_text,
                activity_steps: Vec::new(),
                duration_seconds: 0.0,
                usage_tokens: AgentTokenUsage::default(),
                created_at: m.created_at,
                orchestrator_trace: m.orchestrator_trace,
                browser_warning: m.browser_warning,
            })
            .collect();

        let conv = AgentConversation {
            chat_id,
            project_key: if legacy.project_key.trim().is_empty() {
                normalize_project_key(project_key)
            } else {
                legacy.project_key
            },
            title,
            title_locked_by_user: false,
            agent_titled: false,
            forked_from: None,
            kind: AgentConversationKind::Direct,
            created_at: now.clone(),
            updated_at: now,
            participants: default_participants_for_kind(AgentConversationKind::Direct),
            provider_sessions,
            messages,
            agent_stats: BTreeMap::new(),
            compacted_summary: None,
            compacted_up_to_count: 0,
            compaction_count: 0,
            compacted_tokens_saved: 0,
            last_call_input_tokens: 0,
            last_call_cache_read_tokens: 0,
            tool_call_counts: BTreeMap::new(),
            tool_estimated_tokens: BTreeMap::new(),
        };
        let _ = self.save_conversation(&conv);
    }

    fn rebuild_index(&self, project_key: &str) -> Vec<AgentConversationSummary> {
        let dir = self.project_dir(project_key);
        let mut summaries = Vec::new();
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("json") {
                    continue;
                }
                if path.file_name().and_then(|n| n.to_str()) == Some("index.json") {
                    continue;
                }
                if let Ok(bytes) = fs::read(&path) {
                    if let Ok(conv) = serde_json::from_slice::<AgentConversation>(&bytes) {
                        summaries.push(conv.to_summary());
                    }
                }
            }
        }
        summaries.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        summaries
    }

    fn write_index(
        &self,
        project_key: &str,
        summaries: &[AgentConversationSummary],
    ) -> Result<(), String> {
        let idx = ConversationIndexFile {
            schema_version: 1,
            project_key: normalize_project_key(project_key),
            chats: summaries.to_vec(),
        };
        let bytes = serde_json::to_vec_pretty(&idx)
            .map_err(|e| format!("Failed serializing agent chat index: {}", e))?;
        write_private_file(&self.index_path(project_key), &bytes)
            .map_err(|e| format!("Failed writing agent chat index: {}", e))
    }

    pub fn list_conversations(&self, project_key: &str) -> Vec<AgentConversationSummary> {
        let key = normalize_project_key(project_key);
        self.maybe_migrate_legacy(&key);
        let idx_path = self.index_path(&key);
        if let Ok(bytes) = fs::read(&idx_path) {
            if let Ok(mut parsed) = serde_json::from_slice::<ConversationIndexFile>(&bytes) {
                parsed.chats.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
                return parsed.chats;
            }
        }
        self.rebuild_index(&key)
    }

    pub fn read_conversation(
        &self,
        project_key: &str,
        chat_id: &str,
    ) -> Result<AgentConversation, String> {
        let key = normalize_project_key(project_key);
        self.maybe_migrate_legacy(&key);
        let path = self.chat_file_path(&key, chat_id)?;
        let bytes = fs::read(&path)
            .map_err(|_| format!("Agent conversation '{}' was not found.", chat_id.trim()))?;
        serde_json::from_slice::<AgentConversation>(&bytes)
            .map_err(|e| format!("Corrupted conversation '{}': {}", chat_id.trim(), e))
    }

    pub fn load_or_create_conversation(
        &self,
        project_key: &str,
        chat_id: Option<&str>,
    ) -> Result<AgentConversation, String> {
        let key = normalize_project_key(project_key);
        self.maybe_migrate_legacy(&key);
        if let Some(cid) = chat_id.map(str::trim).filter(|s| !s.is_empty()) {
            return self.read_conversation(&key, cid);
        }
        let existing = self.list_conversations(&key);
        if let Some(first) = existing.first() {
            if let Ok(conv) = self.read_conversation(&key, &first.chat_id) {
                return Ok(conv);
            }
        }
        self.create_conversation(&key, AgentConversationKind::Direct, None, None)
    }

    pub fn load_conversation_window(
        &self,
        project_key: &str,
        chat_id: Option<&str>,
        before_index: Option<usize>,
        after_index: Option<usize>,
        limit: usize,
    ) -> Result<AgentConversationWindow, String> {
        let conv = self.load_or_create_conversation(project_key, chat_id)?;
        Ok(conv.slice_window(before_index, after_index, limit))
    }

    pub fn create_conversation(
        &self,
        project_key: &str,
        kind: AgentConversationKind,
        title: Option<String>,
        participants: Option<Vec<AgentParticipantConfig>>,
    ) -> Result<AgentConversation, String> {
        let key = normalize_project_key(project_key);
        let dir = self.project_dir(&key);
        ensure_private_dir(&dir)
            .map_err(|e| format!("Failed creating agent chat directory: {}", e))?;

        let now = Utc::now().to_rfc3339();
        let default_title = match kind {
            AgentConversationKind::Direct => "New Agent Chat",
            AgentConversationKind::Orchestrate => "Orchestrated Run",
            AgentConversationKind::Haa2a => "HAA2A Group Room",
        };
        let resolved_title = title
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| default_title.to_string());
        let resolved_participants = participants
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| default_participants_for_kind(kind));

        let conv = AgentConversation {
            chat_id: generate_chat_id(),
            project_key: key,
            title: resolved_title,
            title_locked_by_user: false,
            agent_titled: false,
            forked_from: None,
            kind,
            created_at: now.clone(),
            updated_at: now,
            participants: resolved_participants,
            provider_sessions: BTreeMap::new(),
            messages: Vec::new(),
            agent_stats: BTreeMap::new(),
            compacted_summary: None,
            compacted_up_to_count: 0,
            compaction_count: 0,
            compacted_tokens_saved: 0,
            last_call_input_tokens: 0,
            last_call_cache_read_tokens: 0,
            tool_call_counts: BTreeMap::new(),
            tool_estimated_tokens: BTreeMap::new(),
        };
        self.save_conversation(&conv)?;
        Ok(conv)
    }

    pub fn sanitize_chat_title(raw: &str) -> Result<String, String> {
        let cleaned: String = raw
            .chars()
            .filter(|c| !c.is_control())
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if cleaned.is_empty() {
            return Err("Chat title cannot be empty.".to_string());
        }
        Ok(cleaned.chars().take(80).collect())
    }

    pub fn rename_conversation(
        &self,
        project_key: &str,
        chat_id: &str,
        new_title: &str,
        by_user: bool,
    ) -> Result<AgentConversation, String> {
        let cleaned = Self::sanitize_chat_title(new_title)?;
        let mut conv = self.read_conversation(project_key, chat_id)?;
        if !by_user {
            if conv.title_locked_by_user {
                return Err("This chat title was set by the author and cannot be changed by agents.".to_string());
            }
            if conv.agent_titled {
                return Err("This chat title was already set once by an agent.".to_string());
            }
            conv.agent_titled = true;
        } else {
            conv.title_locked_by_user = true;
        }
        conv.title = cleaned;
        conv.updated_at = Utc::now().to_rfc3339();
        self.save_conversation(&conv)?;
        Ok(conv)
    }

    pub fn fork_conversation(
        &self,
        project_key: &str,
        source_chat_id: &str,
        custom_title: Option<String>,
    ) -> Result<AgentConversation, String> {
        let key = normalize_project_key(project_key);
        let source = self.read_conversation(&key, source_chat_id)?;
        let new_id = generate_chat_id();
        let now = Utc::now().to_rfc3339();

        let (resolved_title, locked_by_user) = match custom_title
            .as_deref()
            .map(Self::sanitize_chat_title)
            .transpose()?
        {
            Some(t) => (t, true),
            None => {
                let suffix = " (Fork)";
                let max_base = 80usize.saturating_sub(suffix.chars().count());
                let base: String = source.title.chars().take(max_base).collect();
                (format!("{}{}", base.trim_end(), suffix), false)
            }
        };

        let messages = source
            .messages
            .into_iter()
            .map(|mut m| {
                m.chat_id = new_id.clone();
                m
            })
            .collect();

        let forked = AgentConversation {
            chat_id: new_id,
            project_key: key,
            title: resolved_title,
            title_locked_by_user: locked_by_user,
            agent_titled: false,
            forked_from: Some(source.chat_id),
            kind: source.kind,
            created_at: now.clone(),
            updated_at: now,
            participants: source.participants,
            provider_sessions: BTreeMap::new(),
            messages,
            agent_stats: BTreeMap::new(),
            compacted_summary: source.compacted_summary,
            compacted_up_to_count: source.compacted_up_to_count,
            compaction_count: source.compaction_count,
            compacted_tokens_saved: source.compacted_tokens_saved,
            last_call_input_tokens: 0,
            last_call_cache_read_tokens: 0,
            tool_call_counts: BTreeMap::new(),
            tool_estimated_tokens: BTreeMap::new(),
        };
        self.save_conversation(&forked)?;
        Ok(forked)
    }

    pub fn save_conversation(&self, conv: &AgentConversation) -> Result<(), String> {
        let key = normalize_project_key(&conv.project_key);
        let dir = self.project_dir(&key);
        ensure_private_dir(&dir)
            .map_err(|e| format!("Failed creating agent chat directory: {}", e))?;
        let path = self.chat_file_path(&key, &conv.chat_id)?;
        let bytes = serde_json::to_vec_pretty(conv)
            .map_err(|e| format!("Failed serializing agent conversation: {}", e))?;
        write_private_file(&path, &bytes)
            .map_err(|e| format!("Failed writing agent conversation: {}", e))?;

        let mut summaries = self.list_conversations(&key);
        let summary = conv.to_summary();
        if let Some(slot) = summaries.iter_mut().find(|s| s.chat_id == conv.chat_id) {
            *slot = summary;
        } else {
            summaries.push(summary);
        }
        summaries.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        self.write_index(&key, &summaries)
    }

    pub fn delete_conversation(
        &self,
        project_key: &str,
        chat_id: &str,
    ) -> Result<Vec<AgentConversationSummary>, String> {
        let key = normalize_project_key(project_key);
        let path = self.chat_file_path(&key, chat_id)?;
        if path.is_file() {
            fs::remove_file(&path)
                .map_err(|e| format!("Failed removing conversation '{}': {}", chat_id, e))?;
        }
        let summaries: Vec<AgentConversationSummary> = self
            .list_conversations(&key)
            .into_iter()
            .filter(|s| s.chat_id != chat_id.trim())
            .collect();
        self.write_index(&key, &summaries)?;
        Ok(summaries)
    }

    pub fn clear_conversation(
        &self,
        project_key: &str,
        chat_id: Option<&str>,
    ) -> Result<AgentConversation, String> {
        let mut conv = self.load_or_create_conversation(project_key, chat_id)?;
        conv.messages.clear();
        conv.provider_sessions.clear();
        conv.agent_stats.clear();
        conv.compacted_summary = None;
        conv.compacted_up_to_count = 0;
        conv.compaction_count = 0;
        conv.compacted_tokens_saved = 0;
        conv.last_call_input_tokens = 0;
        conv.last_call_cache_read_tokens = 0;
        conv.tool_call_counts.clear();
        conv.tool_estimated_tokens.clear();
        conv.updated_at = Utc::now().to_rfc3339();
        self.save_conversation(&conv)?;
        Ok(conv)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_agent_turn_stats(
        conv: &mut AgentConversation,
        alias: &str,
        provider_id: &str,
        model: &str,
        role: &str,
        duration_seconds: f64,
        usage: &AgentTokenUsage,
        review_verdict: Option<&str>,
        is_error: bool,
    ) {
        let key = make_agent_stats_key(alias, provider_id);
        let entry = conv
            .agent_stats
            .entry(key.clone())
            .or_insert_with(|| AgentParticipantStats {
                agent_key: key,
                alias: alias.to_string(),
                provider_id: provider_id.to_string(),
                model: model.to_string(),
                role: role.to_string(),
                last_status: "idle".to_string(),
                ..Default::default()
            });

        if !model.trim().is_empty() {
            entry.model = model.to_string();
        }
        if !role.trim().is_empty() {
            entry.role = role.to_string();
        }
        entry.last_active_at = Utc::now().to_rfc3339();
        if is_error {
            entry.errors_count = entry.errors_count.saturating_add(1);
            entry.last_status = "error".to_string();
            return;
        }
        entry.turns_completed = entry.turns_completed.saturating_add(1);
        entry.input_tokens = entry.input_tokens.saturating_add(usage.input_tokens);
        entry.output_tokens = entry.output_tokens.saturating_add(usage.output_tokens);
        entry.thinking_tokens = entry.thinking_tokens.saturating_add(usage.thinking_tokens);
        entry.cache_read_tokens = entry.cache_read_tokens.saturating_add(usage.cache_read_tokens);
        if usage.input_tokens > 0 {
            conv.last_call_input_tokens = usage.input_tokens;
            conv.last_call_cache_read_tokens = usage.cache_read_tokens;
        }
        let computed_total = if usage.total_tokens > 0 {
            usage.total_tokens
        } else {
            usage.input_tokens.saturating_add(usage.output_tokens)
        };
        entry.total_tokens = entry.total_tokens.saturating_add(computed_total);
        entry.total_duration_seconds += duration_seconds.max(0.0);
        if entry.turns_completed > 0 {
            entry.avg_duration_seconds =
                entry.total_duration_seconds / f64::from(entry.turns_completed);
        }
        match review_verdict {
            Some("approved") => {
                entry.reviews_approved = entry.reviews_approved.saturating_add(1);
                entry.last_status = "approved".to_string();
            }
            Some("revise") | Some("needs-human-review") => {
                entry.revisions_requested = entry.revisions_requested.saturating_add(1);
                entry.last_status = "requested-revision".to_string();
            }
            _ => {
                entry.last_status = "ready".to_string();
            }
        }
    }

    pub fn format_conversation_excerpt(
        &self,
        project_key: &str,
        chat_id: &str,
        max_messages: usize,
    ) -> Result<String, String> {
        let conv = self.read_conversation(project_key, chat_id)?;
        let cap = max_messages.clamp(1, 50);
        let start = conv.messages.len().saturating_sub(cap);
        let mut lines = vec![format!(
            "[Referenced Conversation {} | title: '{}' | mode: {}]",
            conv.chat_id,
            conv.title,
            conv.kind.as_str()
        )];
        if !conv.agent_stats.is_empty() {
            lines.push("Agent Stats:".to_string());
            for stat in conv.agent_stats.values() {
                lines.push(format!(
                    "- {} ({}, model: {}): {} turns, {} tokens, avg {:.1}s, approved {}, revisions {}, status {}",
                    stat.alias,
                    stat.provider_id,
                    if stat.model.is_empty() {
                        "auto"
                    } else {
                        &stat.model
                    },
                    stat.turns_completed,
                    stat.total_tokens,
                    stat.avg_duration_seconds,
                    stat.reviews_approved,
                    stat.revisions_requested,
                    stat.last_status
                ));
            }
        }
        lines.push("Messages:".to_string());
        for msg in &conv.messages[start..] {
            let speaker = if msg.sender_alias.trim().is_empty() {
                msg.role.as_str()
            } else {
                msg.sender_alias.as_str()
            };
            let snippet: String = msg.text.chars().take(600).collect();
            let verdict_tag = msg
                .review_verdict
                .as_deref()
                .map(|v| format!(" [{}]", v))
                .unwrap_or_default();
            lines.push(format!(
                "- {} ({}{}): {}",
                speaker, msg.turn_kind, verdict_tag, snippet
            ));
        }
        lines.push(format!("[End Referenced Conversation {}]", conv.chat_id));
        Ok(lines.join("\n"))
    }

    pub fn record_tool_call(conv: &mut AgentConversation, tool_name: &str, estimated_tokens: u64) {
        let clean = tool_name.trim();
        if clean.is_empty() {
            return;
        }
        *conv.tool_call_counts.entry(clean.to_string()).or_insert(0) += 1;
        *conv
            .tool_estimated_tokens
            .entry(clean.to_string())
            .or_insert(0) += estimated_tokens.max(120);
    }

    pub fn build_extractive_compaction_summary(
        conv: &AgentConversation,
        compact_end: usize,
        focus: Option<&str>,
    ) -> String {
        let end = compact_end.min(conv.messages.len());
        let mut lines = Vec::new();
        if let Some(prev) = conv
            .compacted_summary
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let clipped: String = prev.chars().take(4000).collect();
            lines.push(format!("Prior summary:\n{}", clipped));
        }
        if let Some(f) = focus.map(str::trim).filter(|s| !s.is_empty()) {
            lines.push(format!("Focus instructions: {}", f));
        }
        let start = conv.compacted_up_to_count.min(end);
        let mut items = Vec::new();
        for msg in &conv.messages[start..end] {
            if msg.role == "system" || msg.turn_kind == "compaction" {
                continue;
            }
            let speaker = if msg.sender_alias.trim().is_empty() {
                msg.role.as_str()
            } else {
                msg.sender_alias.as_str()
            };
            let single: String = msg
                .text
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(220)
                .collect();
            if !single.is_empty() {
                items.push(format!("- {}: {}", speaker, single));
            }
        }
        if !items.is_empty() {
            let cap = 24usize;
            let keep_from = items.len().saturating_sub(cap);
            lines.push(format!(
                "Key earlier points ({} turns condensed):\n{}",
                items.len(),
                items[keep_from..].join("\n")
            ));
        }
        if lines.is_empty() {
            "Conversation compacted with no prior turns.".to_string()
        } else {
            lines.join("\n\n")
        }
    }

    pub fn apply_compaction(
        conv: &mut AgentConversation,
        summary: String,
        compact_end: usize,
        tokens_saved: u64,
        auto_triggered: bool,
    ) {
        let now = Utc::now().to_rfc3339();
        let prev_end = conv.compacted_up_to_count.min(conv.messages.len());
        let new_end = compact_end.min(conv.messages.len());
        let compacted_count = new_end.saturating_sub(prev_end);
        conv.compacted_summary = Some(summary.clone());
        conv.compacted_up_to_count = new_end;
        conv.compaction_count = conv.compaction_count.saturating_add(1);
        conv.compacted_tokens_saved = conv.compacted_tokens_saved.saturating_add(tokens_saved);
        conv.provider_sessions.clear();
        conv.last_call_input_tokens = 0;
        conv.last_call_cache_read_tokens = 0;
        // Tool telemetry describes the active provider session; compaction
        // clears that session, so only post-compaction tool calls belong here.
        conv.tool_call_counts.clear();
        conv.tool_estimated_tokens.clear();

        let prefix = if auto_triggered {
            "Auto-compacted context"
        } else {
            "Compacted context"
        };
        let label = format!(
            "{}: condensed {} message(s), saved ~{} tokens.",
            prefix, compacted_count, tokens_saved
        );
        conv.messages.push(AgentChatMessageRecord {
            id: format!("compact-{}", Uuid::new_v4().simple()),
            chat_id: conv.chat_id.clone(),
            role: "system".to_string(),
            sender_alias: "Context".to_string(),
            provider_id: "ensemble".to_string(),
            model: String::new(),
            turn_kind: "compaction".to_string(),
            review_verdict: None,
            text: label,
            thinking_text: None,
            activity_steps: Vec::new(),
            duration_seconds: 0.0,
            usage_tokens: AgentTokenUsage::default(),
            created_at: now.clone(),
            orchestrator_trace: None,
            browser_warning: None,
        });
        conv.updated_at = now;
    }

    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_list_load_delete_and_stats_roundtrip() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let store = AgentChatStore::new(tmp.path());

        let mut conv = store
            .create_conversation(
                "harbor-rain",
                AgentConversationKind::Haa2a,
                Some("Plot Room".into()),
                None,
            )
            .expect("create");
        assert!(conv.chat_id.starts_with("chat-"));
        assert_eq!(conv.participants.len(), 3);

        AgentChatStore::record_agent_turn_stats(
            &mut conv,
            "Lead",
            "antigravity",
            "gemini-4-neon-high",
            "Planner",
            2.4,
            &AgentTokenUsage {
                input_tokens: 400,
                output_tokens: 150,
                thinking_tokens: 50,
                cache_read_tokens: 0,
                total_tokens: 550,
            },
            Some("approved"),
            false,
        );
        conv.messages.push(AgentChatMessageRecord {
            id: "m1".into(),
            chat_id: conv.chat_id.clone(),
            role: "assistant".into(),
            sender_alias: "Lead".into(),
            provider_id: "antigravity".into(),
            model: "gemini-4-neon-high".into(),
            turn_kind: "review".into(),
            review_verdict: Some("approved".into()),
            text: "VERDICT: APPROVED. Strong pacing.".into(),
            thinking_text: None,
            activity_steps: Vec::new(),
            duration_seconds: 2.4,
            usage_tokens: AgentTokenUsage {
                input_tokens: 400,
                output_tokens: 150,
                thinking_tokens: 50,
                cache_read_tokens: 0,
                total_tokens: 550,
            },
            created_at: Utc::now().to_rfc3339(),
            orchestrator_trace: None,
            browser_warning: None,
        });
        store.save_conversation(&conv).expect("save");

        let list = store.list_conversations("harbor-rain");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].chat_id, conv.chat_id);
        assert_eq!(list[0].agent_stats.len(), 1);
        assert_eq!(list[0].agent_stats[0].reviews_approved, 1);
        assert_eq!(list[0].agent_stats[0].total_tokens, 550);

        let excerpt = store
            .format_conversation_excerpt("harbor-rain", &conv.chat_id, 10)
            .expect("excerpt");
        assert!(excerpt.contains(&conv.chat_id));
        assert!(excerpt.contains("Lead"));
        assert!(excerpt.contains("550 tokens"));
        assert!(excerpt.contains("VERDICT: APPROVED"));

        let remaining = store
            .delete_conversation("harbor-rain", &conv.chat_id)
            .expect("delete");
        assert!(remaining.is_empty());
    }

    #[test]
    fn rejects_path_traversal_chat_ids() {
        assert!(validate_chat_id("../secrets").is_err());
        assert!(validate_chat_id("chat/escape").is_err());
        assert!(validate_chat_id("CHAT-UPPER").is_err());
        assert!(validate_chat_id("chat-1234abcd").is_ok());
    }

    #[test]
    fn windowed_conversation_paginates_backscroll_and_forward_cleanly() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let store = AgentChatStore::new(tmp.path());
        let mut conv = store
            .create_conversation("harbor-rain", AgentConversationKind::Haa2a, None, None)
            .expect("create");

        let empty_win = conv.slice_window(None, None, 20);
        assert_eq!(empty_win.total_messages, 0);
        assert_eq!(empty_win.window_start, 0);
        assert_eq!(empty_win.window_end, 0);
        assert!(!empty_win.has_older);
        assert!(!empty_win.has_newer);
        assert!(empty_win.messages.is_empty());

        for i in 0..85usize {
            conv.messages.push(AgentChatMessageRecord {
                id: format!("msg-{i}"),
                chat_id: conv.chat_id.clone(),
                role: if i % 2 == 0 { "user" } else { "assistant" }.into(),
                sender_alias: if i % 2 == 0 { "You" } else { "Lead" }.into(),
                provider_id: "antigravity".into(),
                model: "gemini-4-neon-high".into(),
                turn_kind: "haa2a".into(),
                review_verdict: None,
                text: format!("Message #{i}"),
                thinking_text: None,
                activity_steps: Vec::new(),
                duration_seconds: 0.0,
                usage_tokens: AgentTokenUsage::default(),
                created_at: Utc::now().to_rfc3339(),
                orchestrator_trace: None,
                browser_warning: None,
            });
        }
        store.save_conversation(&conv).expect("save");

        let tail = store
            .load_conversation_window("harbor-rain", Some(&conv.chat_id), None, None, 20)
            .expect("tail");
        assert_eq!(tail.total_messages, 85);
        assert_eq!((tail.window_start, tail.window_end), (65, 85));
        assert!(tail.has_older);
        assert!(!tail.has_newer);
        assert_eq!(tail.messages.first().map(|m| m.id.as_str()), Some("msg-65"));
        assert_eq!(tail.messages.last().map(|m| m.id.as_str()), Some("msg-84"));

        let older = store
            .load_conversation_window("harbor-rain", Some(&conv.chat_id), Some(65), None, 20)
            .expect("older");
        assert_eq!((older.window_start, older.window_end), (45, 65));
        assert!(older.has_older);
        assert!(older.has_newer);
        assert_eq!(older.messages.first().map(|m| m.id.as_str()), Some("msg-45"));

        let top = store
            .load_conversation_window("harbor-rain", Some(&conv.chat_id), Some(5), None, 20)
            .expect("top");
        assert_eq!((top.window_start, top.window_end), (0, 5));
        assert!(!top.has_older);
        assert!(top.has_newer);
        assert_eq!(top.messages.len(), 5);

        let forward = store
            .load_conversation_window("harbor-rain", Some(&conv.chat_id), None, Some(25), 20)
            .expect("forward");
        assert_eq!((forward.window_start, forward.window_end), (25, 45));
        assert!(forward.has_older);
        assert!(forward.has_newer);

        let clamped_zero = conv.slice_window(None, None, 0);
        assert_eq!(clamped_zero.messages.len(), 20);
        let clamped_hi = conv.slice_window(None, None, 999);
        assert_eq!(clamped_hi.messages.len(), 85);
        let oob_after = conv.slice_window(None, Some(500), 20);
        assert_eq!((oob_after.window_start, oob_after.window_end), (85, 85));
        assert!(!oob_after.has_newer);
        assert!(oob_after.has_older);
    }

    #[test]
    fn rename_once_by_agent_user_lock_and_fork_preserve_history() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let store = AgentChatStore::new(tmp.path());

        let mut conv = store
            .create_conversation("harbor-rain", AgentConversationKind::Direct, None, None)
            .expect("create");
        conv.messages.push(AgentChatMessageRecord {
            id: "m1".into(),
            chat_id: conv.chat_id.clone(),
            role: "user".into(),
            sender_alias: "You".into(),
            provider_id: "human".into(),
            model: String::new(),
            turn_kind: "chat".into(),
            review_verdict: None,
            text: "Check pacing".into(),
            thinking_text: None,
            activity_steps: Vec::new(),
            duration_seconds: 0.0,
            usage_tokens: AgentTokenUsage::default(),
            created_at: Utc::now().to_rfc3339(),
            orchestrator_trace: None,
            browser_warning: None,
        });
        store.save_conversation(&conv).expect("save");

        let titled = store
            .rename_conversation("harbor-rain", &conv.chat_id, "Harbor Pacing Audit", false)
            .expect("agent first title");
        assert_eq!(titled.title, "Harbor Pacing Audit");
        assert!(titled.agent_titled);
        assert!(!titled.title_locked_by_user);

        assert!(
            store
                .rename_conversation("harbor-rain", &conv.chat_id, "Second Agent Title", false)
                .is_err(),
            "agent must not rename a second time"
        );

        let user_renamed = store
            .rename_conversation("harbor-rain", &conv.chat_id, "Final Author Title", true)
            .expect("user rename");
        assert_eq!(user_renamed.title, "Final Author Title");
        assert!(user_renamed.title_locked_by_user);

        let forked = store
            .fork_conversation("harbor-rain", &conv.chat_id, None)
            .expect("fork");
        assert_ne!(forked.chat_id, conv.chat_id);
        assert_eq!(forked.forked_from.as_deref(), Some(conv.chat_id.as_str()));
        assert_eq!(forked.title, "Final Author Title (Fork)");
        assert_eq!(forked.messages.len(), 1);
        assert_eq!(forked.messages[0].chat_id, forked.chat_id);
        assert!(forked.provider_sessions.is_empty());
        assert!(forked.agent_stats.is_empty());
        assert!(!forked.agent_titled);
    }
}
