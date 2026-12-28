use chrono::{DateTime, Utc};
use ensemble_core::AppPaths;
use parking_lot::Mutex;
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

/// Hardcoded, non-negotiable 10-minute window for per-tool temporary grants.
pub const TEN_MINUTE_GRANT_DURATION: Duration = Duration::from_secs(600);
pub const MAX_PENDING_APPROVALS: usize = 16;
pub const APPROVAL_TIMEOUT: Duration = Duration::from_secs(120);
pub const CLIENT_SAFE_APPROVAL_TIMEOUT: Duration = Duration::from_secs(55);
pub const APPROVAL_PROGRESS_INTERVAL: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum McpAccessMode {
    #[default]
    AskBeforeWrite,
    AlwaysAllow,
    ReadOnly,
}

fn default_true() -> bool {
    true
}

fn default_chapter_read_limit() -> u32 {
    3
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpSecurityConfig {
    pub allow_mcp_access: bool,
    pub access_mode: McpAccessMode,
    pub allow_disk_reload: bool,
    pub require_chapter_revision: bool,
    pub http_enabled: bool,
    #[serde(default = "default_true")]
    pub auto_snapshot_on_write: bool,
    #[serde(default = "default_chapter_read_limit")]
    pub chapter_read_limit: u32,
    #[serde(default)]
    pub allow_full_chapter_read: bool,
}

impl Default for McpSecurityConfig {
    fn default() -> Self {
        Self {
            allow_mcp_access: true,
            access_mode: McpAccessMode::AskBeforeWrite,
            allow_disk_reload: false,
            require_chapter_revision: false,
            http_enabled: false,
            auto_snapshot_on_write: true,
            chapter_read_limit: default_chapter_read_limit(),
            allow_full_chapter_read: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ApprovalDecision {
    Deny,
    AllowOnce,
    #[serde(rename = "allow-tool-10m")]
    AllowToolFor10Minutes,
    AllowSession,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ApprovalRiskLevel {
    Normal,
    Destructive,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingApprovalRequest {
    pub request_id: String,
    pub session_id: String,
    pub agent_name: String,
    pub agent_model: String,
    pub transport: String,
    pub tool_name: String,
    pub plain_action_summary: String,
    pub target_label: String,
    pub impact_summary: String,
    pub has_unsaved_edits: bool,
    pub risk_level: ApprovalRiskLevel,
    pub diff_preview: String,
    pub raw_params_json: String,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveGrantInfo {
    pub id: String,
    pub session_id: String,
    pub agent_name: String,
    pub scope_kind: String,
    pub tool_name: Option<String>,
    pub plain_label: String,
    pub remaining_seconds: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct ApprovalPromptSpec {
    pub session_id: String,
    pub agent_name: String,
    pub agent_model: String,
    pub transport: String,
    pub tool_name: String,
    pub plain_action_summary: String,
    pub target_label: String,
    pub impact_summary: String,
    pub has_unsaved_edits: bool,
    pub risk_level: ApprovalRiskLevel,
    pub diff_preview: String,
    pub raw_params_json: String,
}

#[derive(Debug, Clone)]
struct ToolGrantEntry {
    expires_at: Instant,
    agent_name: String,
    plain_label: String,
}

struct PendingEntry {
    request: PendingApprovalRequest,
    responder: oneshot::Sender<ApprovalDecision>,
}

#[derive(Default)]
struct BrokerState {
    tool_grants: HashMap<(String, String), ToolGrantEntry>,
    session_grants: HashMap<String, String>,
    chapter_read_session_grants: HashMap<String, String>,
    chapter_read_10m_grants: HashMap<String, ToolGrantEntry>,
    session_read_chapters: HashMap<String, HashSet<usize>>,
    pending: HashMap<String, PendingEntry>,
}

type ApprovalRequestedCallbacks = Mutex<Vec<Arc<dyn Fn(&PendingApprovalRequest) + Send + Sync>>>;
type ApprovalResolvedCallbacks = Mutex<Vec<Arc<dyn Fn(&str) + Send + Sync>>>;
type GrantsChangedCallbacks = Mutex<Vec<Arc<dyn Fn() + Send + Sync>>>;

pub struct ApprovalBroker {
    state: Mutex<BrokerState>,
    on_requested: ApprovalRequestedCallbacks,
    on_resolved: ApprovalResolvedCallbacks,
    on_grants_changed: GrantsChangedCallbacks,
}

impl Default for ApprovalBroker {
    fn default() -> Self {
        Self::new()
    }
}

impl ApprovalBroker {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(BrokerState::default()),
            on_requested: Mutex::new(Vec::new()),
            on_resolved: Mutex::new(Vec::new()),
            on_grants_changed: Mutex::new(Vec::new()),
        }
    }

    pub fn on_approval_requested<F>(&self, callback: F)
    where
        F: Fn(&PendingApprovalRequest) + Send + Sync + 'static,
    {
        self.on_requested.lock().push(Arc::new(callback));
    }

    pub fn on_approval_resolved<F>(&self, callback: F)
    where
        F: Fn(&str) + Send + Sync + 'static,
    {
        self.on_resolved.lock().push(Arc::new(callback));
    }

    pub fn on_grants_changed<F>(&self, callback: F)
    where
        F: Fn() + Send + Sync + 'static,
    {
        self.on_grants_changed.lock().push(Arc::new(callback));
    }

    fn emit_requested(&self, req: &PendingApprovalRequest) {
        let listeners = self.on_requested.lock().clone();
        for cb in listeners {
            cb(req);
        }
    }

    fn emit_resolved(&self, request_id: &str) {
        let listeners = self.on_resolved.lock().clone();
        for cb in listeners {
            cb(request_id);
        }
    }

    fn emit_grants_changed(&self) {
        let listeners = self.on_grants_changed.lock().clone();
        for cb in listeners {
            cb();
        }
    }

    fn prune_expired_locked(st: &mut BrokerState) -> bool {
        let now = Instant::now();
        let before = st.tool_grants.len() + st.chapter_read_10m_grants.len();
        st.tool_grants.retain(|_, entry| entry.expires_at > now);
        st.chapter_read_10m_grants
            .retain(|_, entry| entry.expires_at > now);
        (st.tool_grants.len() + st.chapter_read_10m_grants.len()) != before
    }

    pub fn has_chapter_read_grant(&self, session_id: &str) -> Option<&'static str> {
        let mut st = self.state.lock();
        let pruned = Self::prune_expired_locked(&mut st);
        if st.chapter_read_session_grants.contains_key(session_id) {
            if pruned {
                drop(st);
                self.emit_grants_changed();
            }
            return Some("read_session");
        }
        if st
            .chapter_read_10m_grants
            .get(session_id)
            .is_some_and(|e| e.expires_at > Instant::now())
        {
            if pruned {
                drop(st);
                self.emit_grants_changed();
            }
            return Some("read_10m");
        }
        if pruned {
            drop(st);
            self.emit_grants_changed();
        }
        None
    }

    pub fn is_chapter_read_within_limit(
        &self,
        session_id: &str,
        chapter_index: usize,
        is_active_chapter: bool,
        limit: u32,
    ) -> (bool, usize) {
        let mut st = self.state.lock();
        let set = st
            .session_read_chapters
            .entry(session_id.to_string())
            .or_default();
        if is_active_chapter || set.contains(&chapter_index) {
            set.insert(chapter_index);
            return (true, set.len());
        }
        let max_allowed = limit.max(1) as usize;
        if set.len() < max_allowed {
            set.insert(chapter_index);
            return (true, set.len());
        }
        (false, set.len())
    }

    pub fn record_chapter_read(&self, session_id: &str, chapter_index: usize) {
        self.state
            .lock()
            .session_read_chapters
            .entry(session_id.to_string())
            .or_default()
            .insert(chapter_index);
    }

    pub fn has_active_grant(&self, session_id: &str, tool_name: &str) -> Option<&'static str> {
        let mut st = self.state.lock();
        let pruned = Self::prune_expired_locked(&mut st);
        if st.session_grants.contains_key(session_id) {
            if pruned {
                drop(st);
                self.emit_grants_changed();
            }
            return Some("session");
        }
        if st
            .tool_grants
            .get(&(session_id.to_string(), tool_name.to_string()))
            .is_some_and(|e| e.expires_at > Instant::now())
        {
            if pruned {
                drop(st);
                self.emit_grants_changed();
            }
            return Some("tool_10m");
        }
        if pruned {
            drop(st);
            self.emit_grants_changed();
        }
        None
    }

    pub async fn request_approval(
        &self,
        spec: ApprovalPromptSpec,
        cancel_token: CancellationToken,
    ) -> Result<ApprovalDecision, String> {
        self.request_approval_with_timeout(spec, cancel_token, APPROVAL_TIMEOUT)
            .await
    }

    pub async fn request_approval_with_timeout(
        &self,
        spec: ApprovalPromptSpec,
        cancel_token: CancellationToken,
        timeout_duration: Duration,
    ) -> Result<ApprovalDecision, String> {
        let is_read_expansion = spec.tool_name == "get_chapter";
        if is_read_expansion {
            if self.has_chapter_read_grant(&spec.session_id).is_some() {
                return Ok(ApprovalDecision::AllowOnce);
            }
        } else if let Some(_scope) = self.has_active_grant(&spec.session_id, &spec.tool_name) {
            return Ok(ApprovalDecision::AllowOnce);
        }

        let now_utc = Utc::now();
        let expires_utc = now_utc
            + chrono::Duration::from_std(timeout_duration)
                .unwrap_or_else(|_| chrono::Duration::seconds(120));
        let request_id = uuid::Uuid::new_v4().to_string();

        let request = PendingApprovalRequest {
            request_id: request_id.clone(),
            session_id: spec.session_id,
            agent_name: spec.agent_name,
            agent_model: spec.agent_model,
            transport: spec.transport,
            tool_name: spec.tool_name,
            plain_action_summary: spec.plain_action_summary,
            target_label: spec.target_label,
            impact_summary: spec.impact_summary,
            has_unsaved_edits: spec.has_unsaved_edits,
            risk_level: spec.risk_level,
            diff_preview: spec.diff_preview,
            raw_params_json: spec.raw_params_json,
            created_at: now_utc,
            expires_at: expires_utc,
        };

        let (tx, rx) = oneshot::channel();
        {
            let mut st = self.state.lock();
            if st.pending.len() >= MAX_PENDING_APPROVALS {
                return Err(
                    "Too many pending agent approval requests (max 16). Please resolve or deny existing prompts in Ensemble first."
                        .to_string(),
                );
            }
            st.pending.insert(
                request_id.clone(),
                PendingEntry {
                    request: request.clone(),
                    responder: tx,
                },
            );
        }

        self.emit_requested(&request);

        let decision = tokio::select! {
            _ = cancel_token.cancelled() => {
                self.cleanup_pending(&request_id);
                return Err("Request cancelled before approval.".to_string());
            }
            _ = tokio::time::sleep(timeout_duration) => {
                self.cleanup_pending(&request_id);
                if timeout_duration < APPROVAL_TIMEOUT {
                    return Err(format!(
                        "Timed out after {}s waiting for author approval in Ensemble (client did not provide _meta.progressToken to extend past 60s).",
                        timeout_duration.as_secs()
                    ));
                }
                return Err("Timed out waiting for author approval in Ensemble.".to_string());
            }
            res = rx => {
                match res {
                    Ok(dec) => dec,
                    Err(_) => ApprovalDecision::Deny,
                }
            }
        };

        Ok(decision)
    }

    fn cleanup_pending(&self, request_id: &str) {
        let removed = self.state.lock().pending.remove(request_id).is_some();
        if removed {
            self.emit_resolved(request_id);
        }
    }

    pub fn resolve(&self, request_id: &str, decision: ApprovalDecision) -> bool {
        let entry_opt = {
            let mut st = self.state.lock();
            let entry = st.pending.remove(request_id);
            if let Some(ref e) = entry {
                let is_read_expansion = e.request.tool_name == "get_chapter";
                match decision {
                    ApprovalDecision::AllowToolFor10Minutes => {
                        let expires_at = Instant::now() + TEN_MINUTE_GRANT_DURATION;
                        let grant_entry = ToolGrantEntry {
                            expires_at,
                            agent_name: e.request.agent_name.clone(),
                            plain_label: e.request.plain_action_summary.clone(),
                        };
                        if is_read_expansion {
                            st.chapter_read_10m_grants
                                .insert(e.request.session_id.clone(), grant_entry);
                        } else {
                            st.tool_grants.insert(
                                (e.request.session_id.clone(), e.request.tool_name.clone()),
                                grant_entry,
                            );
                        }
                    }
                    ApprovalDecision::AllowSession => {
                        if is_read_expansion {
                            st.chapter_read_session_grants
                                .insert(e.request.session_id.clone(), e.request.agent_name.clone());
                        } else {
                            st.session_grants
                                .insert(e.request.session_id.clone(), e.request.agent_name.clone());
                        }
                    }
                    ApprovalDecision::AllowOnce | ApprovalDecision::Deny => {}
                }
            }
            entry
        };

        if let Some(entry) = entry_opt {
            let _ = entry.responder.send(decision);
            self.emit_resolved(request_id);
            if matches!(
                decision,
                ApprovalDecision::AllowToolFor10Minutes | ApprovalDecision::AllowSession
            ) {
                self.emit_grants_changed();
            }
            true
        } else {
            false
        }
    }

    pub fn revoke_grant(&self, grant_id: &str) -> bool {
        let removed = {
            let mut st = self.state.lock();
            Self::prune_expired_locked(&mut st);
            if let Some(session_id) = grant_id.strip_prefix("session:") {
                st.session_grants.remove(session_id).is_some()
            } else if let Some(session_id) = grant_id.strip_prefix("read-session:") {
                st.chapter_read_session_grants.remove(session_id).is_some()
            } else if let Some(session_id) = grant_id.strip_prefix("read-10m:") {
                st.chapter_read_10m_grants.remove(session_id).is_some()
            } else if let Some(rest) = grant_id.strip_prefix("tool:") {
                if let Some((session_id, tool_name)) = rest.split_once(':') {
                    st.tool_grants
                        .remove(&(session_id.to_string(), tool_name.to_string()))
                        .is_some()
                } else {
                    false
                }
            } else {
                false
            }
        };
        if removed {
            self.emit_grants_changed();
        }
        removed
    }

    pub fn revoke_session(&self, session_id: &str) {
        let mut removed_ids = Vec::new();
        let mut changed = false;
        {
            let mut st = self.state.lock();
            if st.session_grants.remove(session_id).is_some() {
                changed = true;
            }
            if st.chapter_read_session_grants.remove(session_id).is_some() {
                changed = true;
            }
            if st.chapter_read_10m_grants.remove(session_id).is_some() {
                changed = true;
            }
            st.session_read_chapters.remove(session_id);
            let tool_len_before = st.tool_grants.len();
            st.tool_grants.retain(|(sid, _), _| sid != session_id);
            if st.tool_grants.len() != tool_len_before {
                changed = true;
            }
            let pending_ids: Vec<String> = st
                .pending
                .iter()
                .filter(|(_, e)| e.request.session_id == session_id)
                .map(|(k, _)| k.clone())
                .collect();
            for pid in pending_ids {
                if let Some(entry) = st.pending.remove(&pid) {
                    let _ = entry.responder.send(ApprovalDecision::Deny);
                    removed_ids.push(pid);
                }
            }
        }
        for pid in removed_ids {
            self.emit_resolved(&pid);
        }
        if changed {
            self.emit_grants_changed();
        }
    }

    pub fn revoke_all(&self) {
        let mut removed_ids = Vec::new();
        let mut changed = false;
        {
            let mut st = self.state.lock();
            if !st.session_grants.is_empty()
                || !st.tool_grants.is_empty()
                || !st.chapter_read_session_grants.is_empty()
                || !st.chapter_read_10m_grants.is_empty()
            {
                changed = true;
            }
            st.session_grants.clear();
            st.tool_grants.clear();
            st.chapter_read_session_grants.clear();
            st.chapter_read_10m_grants.clear();
            st.session_read_chapters.clear();
            let all_pending: Vec<String> = st.pending.keys().cloned().collect();
            for pid in all_pending {
                if let Some(entry) = st.pending.remove(&pid) {
                    let _ = entry.responder.send(ApprovalDecision::Deny);
                    removed_ids.push(pid);
                }
            }
        }
        for pid in removed_ids {
            self.emit_resolved(&pid);
        }
        if changed {
            self.emit_grants_changed();
        }
    }

    pub fn list_active_grants(&self) -> Vec<ActiveGrantInfo> {
        let mut st = self.state.lock();
        let pruned = Self::prune_expired_locked(&mut st);
        let now = Instant::now();
        let mut out = Vec::new();

        for (session_id, agent_name) in &st.session_grants {
            out.push(ActiveGrantInfo {
                id: format!("session:{}", session_id),
                session_id: session_id.clone(),
                agent_name: agent_name.clone(),
                scope_kind: "session".to_string(),
                tool_name: None,
                plain_label: format!("Session access for {}", agent_name),
                remaining_seconds: None,
            });
        }

        for ((session_id, tool_name), entry) in &st.tool_grants {
            let rem = entry.expires_at.saturating_duration_since(now).as_secs();
            out.push(ActiveGrantInfo {
                id: format!("tool:{}:{}", session_id, tool_name),
                session_id: session_id.clone(),
                agent_name: entry.agent_name.clone(),
                scope_kind: "tool_10m".to_string(),
                tool_name: Some(tool_name.clone()),
                plain_label: entry.plain_label.clone(),
                remaining_seconds: Some(rem),
            });
        }

        for (session_id, agent_name) in &st.chapter_read_session_grants {
            out.push(ActiveGrantInfo {
                id: format!("read-session:{}", session_id),
                session_id: session_id.clone(),
                agent_name: agent_name.clone(),
                scope_kind: "read_session".to_string(),
                tool_name: Some("get_chapter".to_string()),
                plain_label: format!("Full chapter read access for {} (read-only)", agent_name),
                remaining_seconds: None,
            });
        }

        for (session_id, entry) in &st.chapter_read_10m_grants {
            let rem = entry.expires_at.saturating_duration_since(now).as_secs();
            out.push(ActiveGrantInfo {
                id: format!("read-10m:{}", session_id),
                session_id: session_id.clone(),
                agent_name: entry.agent_name.clone(),
                scope_kind: "read_10m".to_string(),
                tool_name: Some("get_chapter".to_string()),
                plain_label: format!("Extended chapter read for {} (read-only)", entry.agent_name),
                remaining_seconds: Some(rem),
            });
        }

        if pruned {
            drop(st);
            self.emit_grants_changed();
        }

        out.sort_by(|a, b| a.id.cmp(&b.id));
        out
    }

    pub fn list_pending_requests(&self) -> Vec<PendingApprovalRequest> {
        let st = self.state.lock();
        let mut list: Vec<PendingApprovalRequest> =
            st.pending.values().map(|e| e.request.clone()).collect();
        list.sort_by_key(|r| r.created_at);
        list
    }
}

pub struct McpAuditLog {
    lock: Mutex<()>,
}

impl Default for McpAuditLog {
    fn default() -> Self {
        Self::new()
    }
}

impl McpAuditLog {
    pub fn new() -> Self {
        Self {
            lock: Mutex::new(()),
        }
    }

    pub fn log_file_path() -> PathBuf {
        if let Ok(override_dir) = std::env::var("ENSEMBLE_MCP_CONFIG_DIR") {
            if !override_dir.trim().is_empty() {
                return PathBuf::from(override_dir).join("mcp_activity.log");
            }
        }
        AppPaths::app_data_dir().join("mcp_activity.log")
    }

    pub fn record(&self, event_kind: &str, actor: &str, tool: &str, detail: &str) {
        let _guard = self.lock.lock();
        let path = Self::log_file_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let clean_detail = sanitize_audit_detail(detail);
        let line = format!(
            "{} | {} | actor={} | tool={} | {}\n",
            Utc::now().to_rfc3339(),
            event_kind,
            actor,
            tool,
            clean_detail
        );
        if let Ok(mut file) = open_append_secure(&path) {
            let _ = file.write_all(line.as_bytes());
        }
    }
}

pub fn sanitize_audit_detail(detail: &str) -> String {
    let mut sanitized = detail.replace(['\r', '\n'], " ");
    for var in ["HOME", "USERPROFILE"] {
        if let Ok(home) = std::env::var(var) {
            let trimmed = home.trim();
            if trimmed.len() >= 2 && sanitized.contains(trimmed) {
                sanitized = sanitized.replace(trimmed, "~");
            }
        }
    }
    const MAX_AUDIT_DETAIL_CHARS: usize = 256;
    if sanitized.chars().count() > MAX_AUDIT_DETAIL_CHARS {
        let mut out: String = sanitized.chars().take(MAX_AUDIT_DETAIL_CHARS).collect();
        out.push_str("...");
        out
    } else {
        sanitized
    }
}

pub struct ChapterWriteGuard {
    in_flight: Arc<Mutex<HashMap<String, String>>>,
    session_id: String,
}

impl Drop for ChapterWriteGuard {
    fn drop(&mut self) {
        self.in_flight.lock().remove(&self.session_id);
    }
}

pub struct McpSecurityManager {
    config: Mutex<McpSecurityConfig>,
    pub broker: ApprovalBroker,
    pub audit: McpAuditLog,
    chapter_writes_in_flight: Arc<Mutex<HashMap<String, String>>>,
}

impl Default for McpSecurityManager {
    fn default() -> Self {
        Self::new(McpSecurityConfig::default())
    }
}

impl McpSecurityManager {
    pub fn new(config: McpSecurityConfig) -> Self {
        Self {
            config: Mutex::new(config),
            broker: ApprovalBroker::new(),
            audit: McpAuditLog::new(),
            chapter_writes_in_flight: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn try_acquire_chapter_write_slot(
        &self,
        session_id: &str,
        actor: &str,
        tool_name: &str,
        target_label: &str,
    ) -> Result<ChapterWriteGuard, String> {
        let mut active = self.chapter_writes_in_flight.lock();
        if let Some(current_target) = active.get(session_id) {
            let detail = format!(
                "Blocked concurrent chapter write '{}' while '{}' is still in flight",
                target_label, current_target
            );
            self.audit
                .record("bulk_write_blocked", actor, tool_name, &detail);
            return Err(format!(
                "Bulk or parallel chapter writes are blocked. Only one chapter change is allowed at a time (currently modifying {}). Finish the active chapter change before submitting the next.",
                current_target
            ));
        }
        active.insert(session_id.to_string(), target_label.to_string());
        Ok(ChapterWriteGuard {
            in_flight: Arc::clone(&self.chapter_writes_in_flight),
            session_id: session_id.to_string(),
        })
    }

    pub async fn authorize_chapter_read_with_timeout(
        &self,
        chapter_index: usize,
        is_active_chapter: bool,
        prompt: ApprovalPromptSpec,
        cancel_token: CancellationToken,
        approval_timeout: Duration,
    ) -> Result<(), String> {
        let cfg = self.config();
        if !cfg.allow_mcp_access {
            self.audit.record(
                "policy_blocked",
                &prompt.agent_name,
                "get_chapter",
                "MCP workspace access is disabled",
            );
            return Err("MCP workspace access is disabled in Ensemble Settings.".to_string());
        }

        if cfg.allow_full_chapter_read || cfg.access_mode == McpAccessMode::AlwaysAllow {
            self.broker.record_chapter_read(&prompt.session_id, chapter_index);
            return Ok(());
        }

        let (within_limit, seen_count) = self.broker.is_chapter_read_within_limit(
            &prompt.session_id,
            chapter_index,
            is_active_chapter,
            cfg.chapter_read_limit,
        );
        if within_limit {
            return Ok(());
        }

        if let Some(scope) = self.broker.has_chapter_read_grant(&prompt.session_id) {
            self.broker.record_chapter_read(&prompt.session_id, chapter_index);
            self.audit.record(
                "read_grant_used",
                &prompt.agent_name,
                "get_chapter",
                &format!("Matched {} grant for {}", scope, prompt.target_label),
            );
            return Ok(());
        }

        self.audit.record(
            "chapter_read_prompted",
            &prompt.agent_name,
            "get_chapter",
            &format!(
                "Requested {} beyond limit ({}/{})",
                prompt.target_label,
                seen_count,
                cfg.chapter_read_limit.max(1)
            ),
        );

        match self
            .broker
            .request_approval_with_timeout(prompt.clone(), cancel_token, approval_timeout)
            .await
        {
            Ok(ApprovalDecision::Deny) => {
                self.audit.record(
                    "chapter_read_denied",
                    &prompt.agent_name,
                    "get_chapter",
                    &prompt.target_label,
                );
                Err(format!(
                    "Denied by author in Ensemble. Agent reached the {}-chapter read allowance.",
                    cfg.chapter_read_limit.max(1)
                ))
            }
            Ok(dec) => {
                self.broker.record_chapter_read(&prompt.session_id, chapter_index);
                self.audit.record(
                    "chapter_read_allowed",
                    &prompt.agent_name,
                    "get_chapter",
                    &format!("Decision {:?} for {}", dec, prompt.target_label),
                );
                Ok(())
            }
            Err(reason) => {
                self.audit.record(
                    "chapter_read_failed",
                    &prompt.agent_name,
                    "get_chapter",
                    &reason,
                );
                Err(reason)
            }
        }
    }

    pub fn config(&self) -> McpSecurityConfig {
        self.config.lock().clone()
    }

    pub fn update_config(&self, next: McpSecurityConfig) {
        let should_clear = !next.allow_mcp_access || next.access_mode == McpAccessMode::ReadOnly;
        *self.config.lock() = next;
        if should_clear {
            self.broker.revoke_all();
            self.audit.record(
                "grants_cleared",
                "user",
                "-",
                "Cleared all active MCP grants after access mode change",
            );
        }
    }

    pub fn check_read_allowed(&self, actor: &str, target: &str) -> Result<(), String> {
        let cfg = self.config();
        if !cfg.allow_mcp_access {
            self.audit.record("policy_blocked", actor, target, "MCP workspace access is disabled");
            return Err("MCP workspace access is disabled in Ensemble Settings.".to_string());
        }
        Ok(())
    }

    pub fn check_disk_reload_allowed(&self, actor: &str) -> Result<(), String> {
        let cfg = self.config();
        if !cfg.allow_mcp_access {
            self.audit.record(
                "policy_blocked",
                actor,
                "reload_project",
                "MCP workspace access is disabled",
            );
            return Err("MCP workspace access is disabled in Ensemble Settings.".to_string());
        }
        if !cfg.allow_disk_reload {
            self.audit.record(
                "policy_blocked",
                actor,
                "reload_project",
                "Disk reload blocked (mcp_allow_disk_reload is off)",
            );
            return Err(
                "Disk reload via MCP is disabled by default. Enable 'Allow disk reload' in Settings or call reload_project with fromDisk: false to refresh the UI."
                    .to_string(),
            );
        }
        Ok(())
    }

    pub fn require_chapter_revision(&self) -> bool {
        self.config.lock().require_chapter_revision
    }

    pub async fn authorize_write(
        &self,
        prompt: ApprovalPromptSpec,
        cancel_token: CancellationToken,
    ) -> Result<(), String> {
        self.authorize_write_with_timeout(prompt, cancel_token, APPROVAL_TIMEOUT)
            .await
    }

    pub async fn authorize_write_with_timeout(
        &self,
        prompt: ApprovalPromptSpec,
        cancel_token: CancellationToken,
        approval_timeout: Duration,
    ) -> Result<(), String> {
        let cfg = self.config();
        if !cfg.allow_mcp_access {
            self.audit.record(
                "policy_blocked",
                &prompt.agent_name,
                &prompt.tool_name,
                "MCP workspace access is disabled",
            );
            return Err("MCP workspace access is disabled in Ensemble Settings.".to_string());
        }

        match cfg.access_mode {
            McpAccessMode::ReadOnly => {
                self.audit.record(
                    "policy_blocked",
                    &prompt.agent_name,
                    &prompt.tool_name,
                    "Blocked write in Read-Only mode",
                );
                Err("MCP access is currently set to Read-Only in Ensemble Settings.".to_string())
            }
            McpAccessMode::AlwaysAllow => {
                self.audit.record(
                    "tool_authorized",
                    &prompt.agent_name,
                    &prompt.tool_name,
                    &format!("AlwaysAllow mode: {}", prompt.target_label),
                );
                Ok(())
            }
            McpAccessMode::AskBeforeWrite => {
                if let Some(grant_scope) = self
                    .broker
                    .has_active_grant(&prompt.session_id, &prompt.tool_name)
                {
                    self.audit.record(
                        "grant_used",
                        &prompt.agent_name,
                        &prompt.tool_name,
                        &format!("Matched {} grant for {}", grant_scope, prompt.target_label),
                    );
                    return Ok(());
                }

                self.audit.record(
                    "approval_prompted",
                    &prompt.agent_name,
                    &prompt.tool_name,
                    &prompt.plain_action_summary,
                );
                match self
                    .broker
                    .request_approval_with_timeout(prompt.clone(), cancel_token, approval_timeout)
                    .await
                {
                    Ok(ApprovalDecision::Deny) => {
                        self.audit.record(
                            "approval_denied",
                            &prompt.agent_name,
                            &prompt.tool_name,
                            &prompt.target_label,
                        );
                        Err("Denied by author in Ensemble.".to_string())
                    }
                    Ok(dec) => {
                        self.audit.record(
                            "approval_allowed",
                            &prompt.agent_name,
                            &prompt.tool_name,
                            &format!("Decision {:?} for {}", dec, prompt.target_label),
                        );
                        Ok(())
                    }
                    Err(reason) => {
                        self.audit.record(
                            "approval_failed",
                            &prompt.agent_name,
                            &prompt.tool_name,
                            &reason,
                        );
                        Err(reason)
                    }
                }
            }
        }
    }
}

/// Generates a 256-bit cryptographically random hex token (64 hex chars).
pub fn generate_bearer_token() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    let mut hex = String::with_capacity(64);
    for b in bytes {
        hex.push_str(&format!("{:02x}", b));
    }
    hex
}

/// Constant-time comparison of two bearer tokens.
pub fn verify_bearer_token(expected: &str, provided: &str) -> bool {
    let a = expected.as_bytes();
    let b = provided.as_bytes();
    if a.is_empty() || a.len() != b.len() {
        return false;
    }
    bool::from(a.ct_eq(b))
}

pub fn ensure_secure_dir(dir: &Path) -> std::io::Result<()> {
    ensemble_core::fs_secure::ensure_private_dir(dir)
}

pub fn write_secure_file(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    ensemble_core::fs_secure::write_private_file(path, contents)
}

fn open_append_secure(path: &Path) -> std::io::Result<fs::File> {
    ensemble_core::fs_secure::open_private_append(path)
}
