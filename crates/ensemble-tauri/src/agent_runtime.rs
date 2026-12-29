use chrono::Utc;
use ensemble_core::{
    normalize_project_key, AgentActivityStepRecord, AgentChatMessageRecord, AgentTokenUsage,
};
use ensemble_third_party_agents_integration::{normalize_activity_state, AgentStreamEvent};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const MAX_STREAMING_TEXT_BYTES: usize = 512 * 1024;
const MAX_STREAMING_THINKING_BYTES: usize = 256 * 1024;
const MAX_LIVE_ACTIVITY_STEPS: usize = 200;
const MAX_LIVE_STEP_MESSAGES: usize = 64;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ActiveAgentTurnSnapshot {
    pub turn_id: String,
    pub project_key: String,
    pub chat_id: String,
    pub provider_id: String,
    pub turn_kind: String,
    pub status: String,
    pub active_phase: Option<String>,
    pub streaming_text: String,
    pub streaming_thinking: String,
    pub live_activity_steps: Vec<AgentActivityStepRecord>,
    pub live_steps: Vec<AgentChatMessageRecord>,
    pub browser_warning: Option<String>,
    pub error: Option<String>,
    pub started_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentTurnFinishedEvent {
    pub turn_id: String,
    pub project_key: String,
    pub chat_id: String,
    pub status: String,
    pub error: Option<String>,
    pub total_messages: usize,
}

#[derive(Default)]
struct RuntimeMaps {
    by_turn: HashMap<String, ActiveAgentTurnSnapshot>,
    by_chat: HashMap<(String, String), String>,
}

/// Tracks active agent turns independently of WebView mounts so navigating
/// away from the Editor never drops streaming output, tool calls, or HAA2A replies.
#[derive(Default)]
pub struct AgentSessionRuntime {
    inner: Mutex<RuntimeMaps>,
}

fn append_capped(buf: &mut String, delta: &str, max_bytes: usize) {
    if delta.is_empty() || buf.len() >= max_bytes {
        return;
    }
    let remaining = max_bytes.saturating_sub(buf.len());
    if delta.len() <= remaining {
        buf.push_str(delta);
        return;
    }
    let mut end = remaining;
    while end > 0 && !delta.is_char_boundary(end) {
        end -= 1;
    }
    if end > 0 {
        buf.push_str(&delta[..end]);
    }
}

impl AgentSessionRuntime {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn begin_turn(
        &self,
        project_key: &str,
        chat_id: &str,
        turn_id: &str,
        provider_id: &str,
        turn_kind: &str,
        initial_phase: Option<String>,
    ) -> Result<ActiveAgentTurnSnapshot, String> {
        let norm_proj = normalize_project_key(project_key);
        let chat_key = (norm_proj.clone(), chat_id.to_string());
        let mut guard = self.inner.lock();
        if guard.by_chat.contains_key(&chat_key) {
            return Err("An agent turn is already running in this chat.".to_string());
        }
        if guard.by_turn.contains_key(turn_id) {
            return Err(format!("Turn ID '{turn_id}' is already active."));
        }
        let now = Utc::now().to_rfc3339();
        let snap = ActiveAgentTurnSnapshot {
            turn_id: turn_id.to_string(),
            project_key: norm_proj,
            chat_id: chat_id.to_string(),
            provider_id: provider_id.to_string(),
            turn_kind: turn_kind.to_string(),
            status: "running".to_string(),
            active_phase: initial_phase,
            streaming_text: String::new(),
            streaming_thinking: String::new(),
            live_activity_steps: Vec::new(),
            live_steps: Vec::new(),
            browser_warning: None,
            error: None,
            started_at: now.clone(),
            updated_at: now,
        };
        guard.by_chat.insert(chat_key, turn_id.to_string());
        guard.by_turn.insert(turn_id.to_string(), snap.clone());
        Ok(snap)
    }

    pub fn apply_stream_event(&self, turn_id: &str, event: &AgentStreamEvent) {
        let mut guard = self.inner.lock();
        let Some(snap) = guard.by_turn.get_mut(turn_id) else {
            return;
        };
        let now = Utc::now().to_rfc3339();
        snap.updated_at = now.clone();
        match event {
            AgentStreamEvent::Phase { label, .. } => {
                snap.active_phase = Some(label.clone());
            }
            AgentStreamEvent::ThinkingDelta { text, .. } => {
                append_capped(&mut snap.streaming_thinking, text, MAX_STREAMING_THINKING_BYTES);
            }
            AgentStreamEvent::TextDelta { text, .. } => {
                append_capped(&mut snap.streaming_text, text, MAX_STREAMING_TEXT_BYTES);
            }
            AgentStreamEvent::ToolCall {
                tool_name,
                state,
                detail,
                sender_alias,
                ..
            } => {
                let norm_state = normalize_activity_state(state);
                if norm_state != "running" {
                    if let Some(existing) = snap.live_activity_steps.iter_mut().rev().find(|s| {
                        s.state == "running"
                            && s.label == *tool_name
                            && s.sender_alias == *sender_alias
                    }) {
                        existing.state = norm_state.to_string();
                        if detail.is_some() {
                            existing.detail = detail.clone();
                        }
                        return;
                    }
                }
                if snap.live_activity_steps.len() < MAX_LIVE_ACTIVITY_STEPS {
                    snap.live_activity_steps.push(AgentActivityStepRecord {
                        kind: "tool".to_string(),
                        label: tool_name.clone(),
                        detail: detail.clone(),
                        state: norm_state.to_string(),
                        sender_alias: sender_alias.clone(),
                        timestamp: now,
                    });
                }
            }
            AgentStreamEvent::StepMessage {
                sender_alias,
                provider_id,
                model,
                turn_kind,
                text,
                thinking_text,
                activity_steps,
                review_verdict,
                duration_seconds,
                usage_tokens,
                ..
            } => {
                let resolved_steps: Vec<AgentActivityStepRecord> = if !activity_steps.is_empty() {
                    activity_steps
                        .iter()
                        .map(|a| AgentActivityStepRecord {
                            kind: a.kind.clone(),
                            label: a.label.clone(),
                            detail: a.detail.clone(),
                            state: a.state.clone(),
                            sender_alias: a.sender_alias.clone(),
                            timestamp: now.clone(),
                        })
                        .collect()
                } else {
                    std::mem::take(&mut snap.live_activity_steps)
                };
                if snap.live_steps.len() < MAX_LIVE_STEP_MESSAGES {
                    snap.live_steps.push(AgentChatMessageRecord {
                        id: format!("{}-live-{}", snap.turn_id, snap.live_steps.len()),
                        chat_id: snap.chat_id.clone(),
                        role: "assistant".to_string(),
                        sender_alias: sender_alias.clone(),
                        provider_id: provider_id.clone(),
                        model: model.clone(),
                        turn_kind: turn_kind.clone(),
                        review_verdict: review_verdict.map(|v| v.as_str().to_string()),
                        text: text.clone(),
                        thinking_text: thinking_text.clone(),
                        activity_steps: resolved_steps,
                        duration_seconds: *duration_seconds,
                        usage_tokens: AgentTokenUsage {
                            input_tokens: usage_tokens.input_tokens,
                            output_tokens: usage_tokens.output_tokens,
                            thinking_tokens: usage_tokens.thinking_tokens,
                            cache_read_tokens: usage_tokens.cache_read_tokens,
                            total_tokens: usage_tokens.total_tokens,
                        },
                        created_at: now,
                        orchestrator_trace: None,
                        browser_warning: None,
                    });
                }
                snap.streaming_text.clear();
                snap.streaming_thinking.clear();
                snap.live_activity_steps.clear();
            }
            AgentStreamEvent::BrowserSetupRequired { message, .. } => {
                snap.browser_warning = Some(message.clone());
            }
            AgentStreamEvent::Error { message, .. } => {
                snap.error = Some(message.clone());
            }
            AgentStreamEvent::Init { .. }
            | AgentStreamEvent::Usage { .. }
            | AgentStreamEvent::Done { .. } => {}
        }
    }

    pub fn finish_turn(
        &self,
        turn_id: &str,
        status: &str,
        error: Option<String>,
    ) -> Option<ActiveAgentTurnSnapshot> {
        let mut guard = self.inner.lock();
        let mut removed = guard.by_turn.remove(turn_id)?;
        guard
            .by_chat
            .remove(&(removed.project_key.clone(), removed.chat_id.clone()));
        removed.status = status.to_string();
        if error.is_some() {
            removed.error = error;
        }
        removed.updated_at = Utc::now().to_rfc3339();
        Some(removed)
    }

    pub fn get_active_turn(
        &self,
        project_key: &str,
        chat_id: Option<&str>,
    ) -> Option<ActiveAgentTurnSnapshot> {
        let norm_proj = normalize_project_key(project_key);
        let guard = self.inner.lock();
        if let Some(cid) = chat_id.map(str::trim).filter(|s| !s.is_empty()) {
            let turn_id = guard.by_chat.get(&(norm_proj, cid.to_string()))?;
            return guard.by_turn.get(turn_id).cloned();
        }
        guard
            .by_turn
            .values()
            .filter(|t| t.project_key == norm_proj)
            .max_by(|a, b| a.updated_at.cmp(&b.updated_at))
            .cloned()
    }

    pub fn list_active_turns(&self, project_key: Option<&str>) -> Vec<ActiveAgentTurnSnapshot> {
        let norm_filter = project_key.map(normalize_project_key);
        let guard = self.inner.lock();
        guard
            .by_turn
            .values()
            .filter(|t| norm_filter.as_deref().is_none_or(|p| t.project_key == p))
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ensemble_third_party_agents_integration::{AgentActivityStep, ReviewVerdict, TokenUsageCounts};

    #[test]
    fn begin_turn_prevents_duplicate_per_chat_but_allows_distinct_chats() {
        let rt = AgentSessionRuntime::new();
        assert!(rt
            .begin_turn("harbor-rain", "chat-a", "turn-1", "antigravity", "haa2a", None)
            .is_ok());
        assert!(rt
            .begin_turn("harbor-rain", "chat-a", "turn-2", "antigravity", "haa2a", None)
            .is_err());
        assert!(rt
            .begin_turn("harbor-rain", "chat-b", "turn-2", "codex", "chat", None)
            .is_ok());
        assert!(rt
            .begin_turn("other-proj", "chat-a", "turn-3", "antigravity", "chat", None)
            .is_ok());
        assert_eq!(rt.list_active_turns(Some("harbor-rain")).len(), 2);
        assert_eq!(rt.list_active_turns(None).len(), 3);
    }

    #[test]
    fn apply_stream_event_tracks_phase_thinking_tools_and_haa2a_step_reset() {
        let rt = AgentSessionRuntime::new();
        rt.begin_turn(
            "harbor-rain",
            "chat-room",
            "turn-haa2a",
            "antigravity",
            "haa2a",
            Some("Lead is speaking...".into()),
        )
        .expect("begin");

        rt.apply_stream_event(
            "turn-haa2a",
            &AgentStreamEvent::ThinkingDelta {
                turn_id: "turn-haa2a".into(),
                text: "Checking chapters".into(),
                sender_alias: Some("Lead".into()),
            },
        );
        rt.apply_stream_event(
            "turn-haa2a",
            &AgentStreamEvent::ToolCall {
                turn_id: "turn-haa2a".into(),
                tool_name: "get_chapter".into(),
                state: "running".into(),
                detail: Some("chapterIndex: 0".into()),
                sender_alias: Some("Lead".into()),
            },
        );
        rt.apply_stream_event(
            "turn-haa2a",
            &AgentStreamEvent::ToolCall {
                turn_id: "turn-haa2a".into(),
                tool_name: "get_chapter".into(),
                state: "completed".into(),
                detail: Some("chapterIndex: 0".into()),
                sender_alias: Some("Lead".into()),
            },
        );
        rt.apply_stream_event(
            "turn-haa2a",
            &AgentStreamEvent::TextDelta {
                turn_id: "turn-haa2a".into(),
                text: "Drafting summary".into(),
            },
        );

        let mid = rt
            .get_active_turn("harbor-rain", Some("chat-room"))
            .expect("mid snapshot");
        assert_eq!(mid.streaming_thinking, "Checking chapters");
        assert_eq!(mid.streaming_text, "Drafting summary");
        assert_eq!(mid.live_activity_steps.len(), 1);
        assert_eq!(mid.live_activity_steps[0].state, "completed");

        rt.apply_stream_event(
            "turn-haa2a",
            &AgentStreamEvent::StepMessage {
                turn_id: "turn-haa2a".into(),
                sender_alias: "Lead".into(),
                provider_id: "antigravity".into(),
                model: "gemini-4-neon-high".into(),
                turn_kind: "haa2a".into(),
                text: "Chapter 1 summary ready.".into(),
                thinking_text: Some("Checking chapters".into()),
                activity_steps: vec![AgentActivityStep {
                    kind: "tool".into(),
                    label: "get_chapter".into(),
                    detail: Some("chapterIndex: 0".into()),
                    state: "completed".into(),
                    sender_alias: Some("Lead".into()),
                }],
                review_verdict: Some(ReviewVerdict::Approved),
                duration_seconds: 1.5,
                usage_tokens: TokenUsageCounts {
                    total_tokens: 320,
                    ..Default::default()
                },
            },
        );

        let after_step = rt
            .get_active_turn("harbor-rain", Some("chat-room"))
            .expect("after step");
        assert_eq!(after_step.live_steps.len(), 1);
        assert_eq!(after_step.live_steps[0].sender_alias, "Lead");
        assert_eq!(after_step.live_steps[0].review_verdict.as_deref(), Some("approved"));
        assert_eq!(after_step.live_steps[0].activity_steps.len(), 1);
        assert!(after_step.streaming_text.is_empty());
        assert!(after_step.streaming_thinking.is_empty());
        assert!(after_step.live_activity_steps.is_empty());
    }

    #[test]
    fn get_active_turn_reattaches_and_finish_turn_frees_memory() {
        let rt = AgentSessionRuntime::new();
        rt.begin_turn("harbor-rain", "chat-1", "t1", "antigravity", "chat", None)
            .expect("begin");
        assert!(rt.get_active_turn("harbor-rain", None).is_some());
        assert!(rt.get_active_turn("harbor-rain", Some("chat-1")).is_some());
        assert!(rt.get_active_turn("harbor-rain", Some("chat-other")).is_none());

        let finished = rt.finish_turn("t1", "completed", None).expect("finished");
        assert_eq!(finished.status, "completed");
        assert!(rt.get_active_turn("harbor-rain", Some("chat-1")).is_none());
        assert!(rt.list_active_turns(None).is_empty());
    }
}
