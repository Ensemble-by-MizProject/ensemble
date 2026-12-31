use crate::activity::{push_bounded_activity, AgentActivityEvent, AgentActivityType};
use crate::resources::{
    list_project_resource_templates, list_project_resources, read_project_resource,
};
use crate::security::{
    generate_bearer_token, write_secure_file, ActiveGrantInfo, ApprovalDecision,
    McpSecurityConfig, McpSecurityManager, PendingApprovalRequest,
};
use crate::tools::build_tool_router;
use crate::transport::{http, ipc};
use crate::workspace::McpWorkspaceState;
use chrono::{DateTime, Utc};
use ensemble_core::chapter::Chapter;
use ensemble_core::project::Ao3Project;
use ensemble_core::serializer::ProjectSerializer;
use parking_lot::Mutex;
use rmcp::handler::server::tool::{ToolCallContext, ToolRouter};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, CancelledNotificationParam,
    ContentBlock, Implementation, InitializeRequestParams, InitializeResult,
    ListResourceTemplatesResult, ListResourcesResult, PaginatedRequestParams,
    ReadResourceRequestParams, ReadResourceResponse, ServerCapabilities, ServerConfig,
};
use rmcp::service::{NotificationContext, RequestContext, RoleServer};
use rmcp::{tool_handler, ErrorData as McpError, ServerHandler};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio_util::sync::CancellationToken;

pub const DEFAULT_MCP_PORT: u16 = 26303;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpAgentSession {
    pub id: String,
    pub name: String,
    pub model: String,
    pub role: String,
    pub status: String,
    pub transport: String,
    pub connected_at: DateTime<Utc>,
    pub last_active_at: DateTime<Utc>,
    pub tool_call_count: i32,
}

impl Default for McpAgentSession {
    fn default() -> Self {
        let now = Utc::now();
        Self {
            id: String::new(),
            name: String::new(),
            model: String::new(),
            role: "co-author".to_string(),
            status: "Connected".to_string(),
            transport: "local-ipc".to_string(),
            connected_at: now,
            last_active_at: now,
            tool_call_count: 0,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpTestResult {
    pub success: bool,
    pub server_running: bool,
    pub ipc_reachable: bool,
    pub loopback_reachable: bool,
    pub http_enabled: bool,
    pub http_auth_enforced: bool,
    pub discovery_file_exists: bool,
    pub ipc_path: String,
    pub port: u16,
    pub url: String,
    pub discovery_path: String,
    pub latency_ms: i64,
    pub status_message: String,
    pub error_details: String,
}

#[derive(Default)]
pub struct ServerSharedState {
    pub running: bool,
    pub ipc_path: String,
    pub http_enabled: bool,
    pub actual_port: u16,
    pub auth_token: String,
    pub sessions: HashMap<String, McpAgentSession>,
}

type ActivityListeners = Mutex<Vec<Arc<dyn Fn(&AgentActivityEvent) + Send + Sync>>>;
type SimpleListeners = Mutex<Vec<Arc<dyn Fn() + Send + Sync>>>;
type ChapterDeletedListeners = Mutex<Vec<Arc<dyn Fn(usize, Chapter) + Send + Sync>>>;

pub struct McpHandler {
    pub chat_images: crate::chat_images::ImageStore,
    pub preview: crate::preview::PreviewRenderer,
    server_state: Arc<Mutex<ServerSharedState>>,
    workspace: Arc<Mutex<McpWorkspaceState>>,
    security: Arc<McpSecurityManager>,
    activity_listeners: ActivityListeners,
    ui_refresh_listeners: SimpleListeners,
    status_changed_listeners: SimpleListeners,
    chapter_deleted_listeners: ChapterDeletedListeners,
}

impl McpHandler {
    pub fn new(server: &McpServer) -> Arc<Self> {
        Self::new_with_config(server, McpSecurityConfig::default())
    }

    pub fn new_with_config(server: &McpServer, config: McpSecurityConfig) -> Arc<Self> {
        let handler = Arc::new(Self {
            chat_images: Default::default(),
            preview: Default::default(),
            server_state: Arc::clone(&server.state),
            workspace: Arc::new(Mutex::new(McpWorkspaceState::default())),
            security: Arc::new(McpSecurityManager::new(config)),
            activity_listeners: Mutex::new(Vec::new()),
            ui_refresh_listeners: Mutex::new(Vec::new()),
            status_changed_listeners: Mutex::new(Vec::new()),
            chapter_deleted_listeners: Mutex::new(Vec::new()),
        });
        server.attach_handler(Arc::clone(&handler));
        handler
    }

    pub fn workspace(&self) -> Arc<Mutex<McpWorkspaceState>> {
        Arc::clone(&self.workspace)
    }

    pub fn security(&self) -> Arc<McpSecurityManager> {
        Arc::clone(&self.security)
    }

    pub fn on_agent_activity<F>(&self, callback: F)
    where
        F: Fn(&AgentActivityEvent) + Send + Sync + 'static,
    {
        self.activity_listeners.lock().push(Arc::new(callback));
    }

    pub fn on_ui_refresh<F>(&self, callback: F)
    where
        F: Fn() + Send + Sync + 'static,
    {
        self.ui_refresh_listeners.lock().push(Arc::new(callback));
    }

    pub fn on_status_changed<F>(&self, callback: F)
    where
        F: Fn() + Send + Sync + 'static,
    {
        self.status_changed_listeners.lock().push(Arc::new(callback));
    }

    pub fn on_chapter_deleted<F>(&self, callback: F)
    where
        F: Fn(usize, Chapter) + Send + Sync + 'static,
    {
        self.chapter_deleted_listeners
            .lock()
            .push(Arc::new(callback));
    }

    pub fn on_approval_requested<F>(&self, callback: F)
    where
        F: Fn(&PendingApprovalRequest) + Send + Sync + 'static,
    {
        self.security.broker.on_approval_requested(callback);
    }

    pub fn on_approval_resolved<F>(&self, callback: F)
    where
        F: Fn(&str) + Send + Sync + 'static,
    {
        self.security.broker.on_approval_resolved(callback);
    }

    pub fn on_grants_changed<F>(&self, callback: F)
    where
        F: Fn() + Send + Sync + 'static,
    {
        self.security.broker.on_grants_changed(callback);
    }

    pub fn emit_activity(&self, event: AgentActivityEvent) {
        {
            let mut ws = self.workspace.lock();
            push_bounded_activity(&mut ws.activity_events, event.clone());
        }
        let listeners = self.activity_listeners.lock().clone();
        for listener in listeners {
            listener(&event);
        }
    }

    pub fn notify_ui_refresh(&self) {
        let listeners = self.ui_refresh_listeners.lock().clone();
        for listener in listeners {
            listener();
        }
    }

    pub fn notify_status_changed(&self) {
        let listeners = self.status_changed_listeners.lock().clone();
        for listener in listeners {
            listener();
        }
    }

    pub fn notify_chapter_deleted(&self, index: usize, chapter: Chapter) {
        let listeners = self.chapter_deleted_listeners.lock().clone();
        for listener in listeners {
            listener(index, chapter.clone());
        }
    }

    pub fn update_security_config(&self, config: McpSecurityConfig) {
        self.security.update_config(config);
        self.notify_status_changed();
    }

    pub fn resolve_approval(&self, request_id: &str, decision: ApprovalDecision) -> bool {
        let ok = self.security.broker.resolve(request_id, decision);
        if ok {
            self.notify_status_changed();
        }
        ok
    }

    pub fn revoke_grant(&self, grant_id: &str) -> bool {
        let ok = self.security.broker.revoke_grant(grant_id);
        if ok {
            self.security.audit.record(
                "grant_revoked",
                "user",
                "-",
                &format!("Revoked grant '{}'", grant_id),
            );
            self.notify_status_changed();
        }
        ok
    }

    pub fn revoke_all_grants(&self) {
        self.security.broker.revoke_all();
        self.security
            .audit
            .record("grant_revoked", "user", "-", "Revoked all active MCP grants");
        self.notify_status_changed();
    }

    pub fn active_grants(&self) -> Vec<ActiveGrantInfo> {
        self.security.broker.list_active_grants()
    }

    pub fn pending_approvals(&self) -> Vec<PendingApprovalRequest> {
        self.security.broker.list_pending_requests()
    }

    pub fn has_active_project(&self) -> bool {
        self.workspace.lock().project.is_some()
    }

    pub fn open_new_project(&self) {
        let proj = Ao3Project::new();
        {
            let mut ws = self.workspace.lock();
            ws.project = Some(proj);
        }
        self.security.broker.revoke_all();
        self.notify_status_changed();
    }

    pub fn set_project(&self, project: Option<Ao3Project>) {
        let mut project = project;
        if let Some(proj) = project.as_mut() {
            proj.offload_inactive_chapters();
        }
        {
            let mut ws = self.workspace.lock();
            ws.project = project;
        }
        self.security.broker.revoke_all();
        self.notify_status_changed();
    }

    pub fn open_project_file(&self, path: &str) -> bool {
        let mut proj = Ao3Project::new();
        let report = ProjectSerializer::load_with_validation(Path::new(path), &mut proj, None);
        if report.success {
            proj.dirty = false;
            proj.active_chapter_index = 0;
            proj.mark_all_chapters_saved();
            proj.offload_inactive_chapters();
            {
                let mut ws = self.workspace.lock();
                ws.project = Some(proj);
            }
            self.security.broker.revoke_all();
            self.notify_ui_refresh();
            self.notify_status_changed();
            true
        } else {
            false
        }
    }

    pub fn save_project_file(&self, path: &str) -> bool {
        let mut ws = self.workspace.lock();
        let Some(proj) = ws.project.as_mut() else {
            return false;
        };
        let target = if path.trim().is_empty() {
            proj.file_path.clone()
        } else {
            path.trim().to_string()
        };
        if target.is_empty() {
            return false;
        }
        if ProjectSerializer::save(Path::new(&target), proj).is_ok() {
            proj.file_path = target;
            proj.mark_all_chapters_saved();
            true
        } else {
            false
        }
    }

    pub fn with_project<F, R>(&self, f: F) -> Option<R>
    where
        F: FnOnce(&Ao3Project) -> R,
    {
        let ws = self.workspace.lock();
        ws.project.as_ref().map(f)
    }

    pub fn with_project_mut<F, R>(&self, f: F) -> Option<R>
    where
        F: FnOnce(&mut Ao3Project) -> R,
    {
        let mut ws = self.workspace.lock();
        ws.project.as_mut().map(f)
    }

    pub fn activity_events(&self) -> Vec<AgentActivityEvent> {
        self.workspace.lock().activity_events.clone()
    }

    pub fn clear_activity_events(&self) {
        self.workspace.lock().activity_events.clear();
    }

    pub fn connected_client_count(&self) -> usize {
        self.server_state.lock().sessions.len()
    }

    pub fn connected_agents(&self) -> Vec<McpAgentSession> {
        self.server_state.lock().sessions.values().cloned().collect()
    }

    pub fn register_agent_session(
        &self,
        session_id: &str,
        transport: &str,
        name: &str,
        model: &str,
        role: &str,
        status: &str,
    ) {
        let mut guard = self.server_state.lock();
        let next_num = guard.sessions.len() + 1;
        let entry = guard
            .sessions
            .entry(session_id.to_string())
            .or_insert_with(|| McpAgentSession {
                id: session_id.to_string(),
                name: format!("Agent #{}", next_num),
                model: "unknown".to_string(),
                transport: transport.to_string(),
                ..Default::default()
            });
        if !name.trim().is_empty() {
            entry.name = name.trim().to_string();
        }
        if !model.trim().is_empty() {
            entry.model = model.trim().to_string();
        }
        if !role.trim().is_empty() {
            entry.role = role.trim().to_string();
        }
        if !status.trim().is_empty() {
            entry.status = status.trim().to_string();
        }
        if !transport.trim().is_empty() {
            entry.transport = transport.to_string();
        }
        entry.last_active_at = Utc::now();
    }

    pub fn increment_tool_calls(&self, session_id: &str) {
        let mut guard = self.server_state.lock();
        if let Some(sess) = guard.sessions.get_mut(session_id) {
            sess.last_active_at = Utc::now();
            sess.tool_call_count += 1;
        }
    }

    pub fn agent_session(&self, session_id: &str) -> McpAgentSession {
        self.server_state
            .lock()
            .sessions
            .get(session_id)
            .cloned()
            .unwrap_or_else(|| McpAgentSession {
                id: session_id.to_string(),
                name: "AI Agent".to_string(),
                model: "unknown".to_string(),
                role: "co-author".to_string(),
                status: "Active".to_string(),
                ..Default::default()
            })
    }

    pub fn service_for_session(self: &Arc<Self>, transport_label: &str) -> EnsembleMcpService {
        EnsembleMcpService::new(Arc::clone(self), transport_label)
    }

    pub async fn test_connection(&self) -> McpTestResult {
        let (running, ipc_path, http_enabled, port, token) = {
            let st = self.server_state.lock();
            (
                st.running,
                st.ipc_path.clone(),
                st.http_enabled,
                st.actual_port,
                st.auth_token.clone(),
            )
        };
        probe_connection(running, &ipc_path, http_enabled, port, &token).await
    }
}

struct SessionDropGuard {
    session_id: String,
    handler: Arc<McpHandler>,
}

impl Drop for SessionDropGuard {
    fn drop(&mut self) {
        let removed = self
            .handler
            .server_state
            .lock()
            .sessions
            .remove(&self.session_id)
            .is_some();
        self.handler.security.broker.revoke_session(&self.session_id);
        if removed {
            self.handler.notify_status_changed();
        }
    }
}

#[derive(Clone)]
pub struct EnsembleMcpService {
    pub session_id: String,
    pub transport_label: String,
    pub handler: Arc<McpHandler>,
    tool_router: ToolRouter<Self>,
    _drop_guard: Arc<SessionDropGuard>,
}

impl EnsembleMcpService {
    pub fn new(handler: Arc<McpHandler>, transport_label: impl Into<String>) -> Self {
        static NEXT_SESSION_ID: AtomicU64 = AtomicU64::new(1);
        let id = NEXT_SESSION_ID.fetch_add(1, Ordering::Relaxed);
        let session_id = format!("agent-{}", id);
        let transport = transport_label.into();

        handler.register_agent_session(&session_id, &transport, "", "", "co-author", "Connected");
        handler.notify_status_changed();

        let drop_guard = Arc::new(SessionDropGuard {
            session_id: session_id.clone(),
            handler: Arc::clone(&handler),
        });

        Self {
            session_id,
            transport_label: transport,
            handler,
            tool_router: build_tool_router(),
            _drop_guard: drop_guard,
        }
    }

    pub fn caller_session(&self) -> McpAgentSession {
        self.handler.agent_session(&self.session_id)
    }

    pub fn resolve_caller_model(&self, explicit_model: Option<&str>) -> String {
        if let Some(m) = explicit_model.map(str::trim) {
            if !m.is_empty() && !m.eq_ignore_ascii_case("unknown") {
                return m.to_string();
            }
        }
        let caller = self.caller_session();
        let cm = caller.model.trim();
        if !cm.is_empty() && !cm.eq_ignore_ascii_case("unknown") {
            return cm.to_string();
        }
        if !caller.name.trim().is_empty() {
            return caller.name.trim().to_string();
        }
        "mcp-agent".to_string()
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for EnsembleMcpService {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_tool_list_changed()
                .enable_resources()
                .enable_resources_list_changed()
                .build(),
        )
        .with_protocol_version(rmcp::model::ProtocolVersion::LATEST_WITH_INITIALIZE)
        .with_server_info(Implementation::new(
            "ensemble-ao3-typewriter",
            ensemble_core::APP_VERSION,
        ))
        .with_instructions(
            "Ensemble AO3 writing studio MCP server. Reading chapters beyond the author's configured chapter allowance prompts for read-only permission unless full chapter read access is enabled. Chapter writes are strictly one chapter at a time (never issue parallel or bulk chapter write calls in a single action block) and follow the author's configured access mode.",
        )
    }

    async fn initialize(
        &self,
        request: InitializeRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<InitializeResult, McpError> {
        let name = request.client_info.name.trim();
        let ver = request.client_info.version.trim();
        if !name.is_empty() {
            let model = if ver.is_empty() { "mcp-client" } else { ver };
            self.handler.register_agent_session(
                &self.session_id,
                &self.transport_label,
                name,
                model,
                "co-author",
                "Initialized",
            );
            self.handler.emit_activity(AgentActivityEvent {
                id: uuid::Uuid::new_v4().to_string(),
                timestamp: Utc::now(),
                event_type: AgentActivityType::Presence,
                agent_name: name.to_string(),
                agent_role: "co-author".to_string(),
                agent_model: model.to_string(),
                category: "initialize".to_string(),
                summary: format!("{} connected via {} ({})", name, self.transport_label, model),
                details: "Initialized MCP session".to_string(),
                chapter_index: -1,
                word_count_delta: 0,
                error_message: String::new(),
            });
            self.handler.notify_status_changed();
        }
        Ok(self.get_info())
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        let tool_name = request.name.as_ref().to_string();
        self.handler.increment_tool_calls(&self.session_id);

        if tool_name == "load_project" || tool_name == "save_project" {
            let caller = self.caller_session();
            self.handler.security().audit.record(
                "deprecated_tool_blocked",
                &caller.name,
                &tool_name,
                "Blocked deprecated filesystem project tool",
            );
            return Ok(CallToolResult::error(vec![ContentBlock::text(format!(
                "Tool '{}' is deprecated and disabled for security. Open and save .ao3proj archives directly in the Ensemble desktop UI.",
                tool_name
            ))]).into());
        }

        let tcc = ToolCallContext::new(self, request, context);
        let res = self.tool_router.call(tcc).await;

        if let Ok(CallToolResponse::Complete(ref r)) = res {
            if r.is_error == Some(true) {
                let err_text = r
                    .content
                    .first()
                    .and_then(|c| c.as_text())
                    .map(|t| t.text.clone())
                    .unwrap_or_else(|| "Tool execution returned an error.".to_string());
                if !matches!(
                    tool_name.as_str(),
                    "get_project_summary"
                        | "list_chapters"
                        | "get_chapter"
                        | "get_workskin_css"
                        | "get_problems"
                        | "get_preview_screenshot"
                ) {
                    let caller = self.caller_session();
                    self.handler.emit_activity(AgentActivityEvent {
                        id: uuid::Uuid::new_v4().to_string(),
                        timestamp: Utc::now(),
                        event_type: AgentActivityType::Error,
                        agent_name: caller.name,
                        agent_role: caller.role,
                        agent_model: self.resolve_caller_model(None),
                        category: tool_name.clone(),
                        summary: format!("Tool '{}' reported an error", tool_name),
                        details: err_text.clone(),
                        chapter_index: -1,
                        word_count_delta: 0,
                        error_message: err_text,
                    });
                }
            }
        }

        res
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, McpError> {
        let caller = self.caller_session();
        self.handler
            .security()
            .check_read_allowed(&caller.name, "resources/list")
            .map_err(|msg| McpError::invalid_request(msg, None))?;
        Ok(ListResourcesResult::with_all_items(list_project_resources()))
    }

    async fn list_resource_templates(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourceTemplatesResult, McpError> {
        let caller = self.caller_session();
        self.handler
            .security()
            .check_read_allowed(&caller.name, "resources/templates/list")
            .map_err(|msg| McpError::invalid_request(msg, None))?;
        Ok(ListResourceTemplatesResult::with_all_items(
            list_project_resource_templates(),
        ))
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, McpError> {
        let caller = self.caller_session();
        read_project_resource(&self.handler, &caller.name, &request.uri).map(Into::into)
    }

    async fn on_cancelled(
        &self,
        notification: CancelledNotificationParam,
        _context: NotificationContext<RoleServer>,
    ) {
        log::debug!(
            "MCP client cancelled request {:?}: {:?}",
            notification.request_id,
            notification.reason
        );
    }
}

pub struct McpServer {
    pub(crate) state: Arc<Mutex<ServerSharedState>>,
    handler_slot: Mutex<Option<Arc<McpHandler>>>,
    shutdown_token: Mutex<Option<CancellationToken>>,
    http_shutdown_token: Mutex<Option<CancellationToken>>,
    worker_handle: Mutex<Option<std::thread::JoinHandle<()>>>,
    runtime_handle: Mutex<Option<tokio::runtime::Handle>>,
}

impl Default for McpServer {
    fn default() -> Self {
        Self::new()
    }
}

impl McpServer {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(ServerSharedState::default())),
            handler_slot: Mutex::new(None),
            shutdown_token: Mutex::new(None),
            http_shutdown_token: Mutex::new(None),
            worker_handle: Mutex::new(None),
            runtime_handle: Mutex::new(None),
        }
    }

    pub fn attach_handler(&self, handler: Arc<McpHandler>) {
        *self.handler_slot.lock() = Some(handler);
    }

    fn ensure_handler(&self) -> Arc<McpHandler> {
        if let Some(h) = self.handler_slot.lock().as_ref().cloned() {
            return h;
        }
        let h = Arc::new(McpHandler {
            chat_images: Default::default(),
            preview: Default::default(),
            server_state: Arc::clone(&self.state),
            workspace: Arc::new(Mutex::new(McpWorkspaceState::default())),
            security: Arc::new(McpSecurityManager::default()),
            activity_listeners: Mutex::new(Vec::new()),
            ui_refresh_listeners: Mutex::new(Vec::new()),
            status_changed_listeners: Mutex::new(Vec::new()),
            chapter_deleted_listeners: Mutex::new(Vec::new()),
        });
        *self.handler_slot.lock() = Some(Arc::clone(&h));
        h
    }

    pub fn default_ipc_path() -> String {
        ipc::default_ipc_path()
    }

    pub fn is_running(&self) -> bool {
        self.state.lock().running
    }

    pub fn is_http_enabled(&self) -> bool {
        self.state.lock().http_enabled
    }

    pub fn ipc_path(&self) -> String {
        self.state.lock().ipc_path.clone()
    }

    pub fn actual_port(&self) -> u16 {
        self.state.lock().actual_port
    }

    pub fn auth_token(&self) -> String {
        self.state.lock().auth_token.clone()
    }

    pub fn url(&self) -> String {
        let st = self.state.lock();
        if !st.running || !st.http_enabled || st.actual_port == 0 {
            return String::new();
        }
        format!("http://127.0.0.1:{}/mcp", st.actual_port)
    }

    pub fn connected_client_count(&self) -> usize {
        self.state.lock().sessions.len()
    }

    pub fn connected_agents(&self) -> Vec<McpAgentSession> {
        self.state.lock().sessions.values().cloned().collect()
    }

    pub fn start(&self, preferred_port: u16) -> bool {
        self.start_with_options(preferred_port, false)
    }

    pub fn start_with_options(&self, preferred_port: u16, http_enabled: bool) -> bool {
        if self.is_running() {
            self.stop();
        }

        let handler = self.ensure_handler();
        let ipc_path = Self::default_ipc_path();
        let master_ct = CancellationToken::new();
        *self.shutdown_token.lock() = Some(master_ct.clone());

        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(u16, String, tokio::runtime::Handle), String>>();
        let state_arc = Arc::clone(&self.state);
        let ipc_for_thread = ipc_path.clone();
        let thread_ct = master_ct.clone();
        let http_token_slot = self.http_shutdown_token.lock().take();
        drop(http_token_slot);

        let initial_token = if http_enabled {
            generate_bearer_token()
        } else {
            String::new()
        };
        let initial_token_for_thread = initial_token.clone();

        let (http_ct_tx, http_ct_rx) = std::sync::mpsc::channel::<Option<CancellationToken>>();
        let handler_for_thread = Arc::clone(&handler);

        let handle = std::thread::Builder::new()
            .name("ensemble-mcp-server".to_string())
            .spawn(move || {
                let rt = match tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt,
                    Err(e) => {
                        let _ = ready_tx.send(Err(format!("Tokio runtime error: {}", e)));
                        let _ = http_ct_tx.send(None);
                        return;
                    }
                };
                let rt_handle = rt.handle().clone();

                rt.block_on(async move {
                    let mut bound_port = 0u16;
                    let mut http_task = None;
                    let mut http_ct_opt = None;

                    if http_enabled {
                        match http::bind_loopback_http(preferred_port, DEFAULT_MCP_PORT).await {
                            Ok((listener, port)) => {
                                bound_port = port;
                                let h_ct = thread_ct.child_token();
                                http_ct_opt = Some(h_ct.clone());
                                let h_handler = Arc::clone(&handler_for_thread);
                                let h_tok = initial_token_for_thread.clone();
                                http_task = Some(tokio::spawn(async move {
                                    if let Err(e) = http::serve_streamable_http(
                                        h_handler,
                                        listener,
                                        port,
                                        h_tok,
                                        h_ct,
                                    )
                                    .await
                                    {
                                        log::warn!("Streamable HTTP server stopped: {}", e);
                                    }
                                }));
                            }
                            Err(e) => {
                                let _ = ready_tx.send(Err(e));
                                let _ = http_ct_tx.send(None);
                                return;
                            }
                        }
                    }

                    let _ = http_ct_tx.send(http_ct_opt);

                    let ipc_ct = thread_ct.child_token();
                    let ipc_handler = Arc::clone(&handler_for_thread);
                    let ipc_path_clone = ipc_for_thread.clone();

                    // Bind IPC inside task and wait for listener bind/creation result
                    let (ipc_ready_tx, ipc_ready_rx) =
                        tokio::sync::oneshot::channel::<Result<(), String>>();
                    let ipc_task = tokio::spawn(async move {
                        if let Err(e) =
                            ipc::serve_ipc(ipc_handler, ipc_path_clone, ipc_ct, Some(ipc_ready_tx))
                                .await
                        {
                            log::warn!("MCP IPC listener exited: {}", e);
                        }
                    });
                    match ipc_ready_rx.await {
                        Ok(Ok(())) => {}
                        Ok(Err(e)) => {
                            let _ = ready_tx.send(Err(e));
                            thread_ct.cancel();
                            if let Some(ht) = http_task {
                                let _ = tokio::join!(ipc_task, ht);
                            } else {
                                let _ = ipc_task.await;
                            }
                            return;
                        }
                        Err(_) => {
                            let _ = ready_tx
                                .send(Err("MCP IPC task terminated before signaling readiness.".to_string()));
                            thread_ct.cancel();
                            if let Some(ht) = http_task {
                                let _ = tokio::join!(ipc_task, ht);
                            } else {
                                let _ = ipc_task.await;
                            }
                            return;
                        }
                    }

                    {
                        let mut st = state_arc.lock();
                        st.running = true;
                        st.ipc_path = ipc_for_thread.clone();
                        st.http_enabled = http_enabled;
                        st.actual_port = bound_port;
                        st.auth_token = initial_token_for_thread.clone();
                        st.sessions.clear();
                    }

                    let _ = ready_tx.send(Ok((bound_port, initial_token_for_thread, rt_handle)));

                    if let Some(ht) = http_task {
                        let _ = tokio::join!(ipc_task, ht);
                    } else {
                        let _ = ipc_task.await;
                    }
                });
            })
            .ok();

        if handle.is_none() {
            return false;
        }

        match ready_rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok((actual_port, token, rt_handle))) => {
                *self.worker_handle.lock() = handle;
                *self.runtime_handle.lock() = Some(rt_handle);
                if let Ok(opt) = http_ct_rx.recv_timeout(Duration::from_secs(1)) {
                    *self.http_shutdown_token.lock() = opt;
                }
                self.write_discovery_file(&ipc_path, http_enabled, actual_port, &token);
                handler.notify_status_changed();
                true
            }
            Ok(Err(e)) => {
                log::warn!("MCP server failed to start: {}", e);
                master_ct.cancel();
                if let Some(h) = handle {
                    let _ = h.join();
                }
                false
            }
            Err(_) => {
                master_ct.cancel();
                if let Some(h) = handle {
                    let _ = h.join();
                }
                false
            }
        }
    }

    pub fn set_http_enabled(&self, enabled: bool, preferred_port: u16) -> bool {
        let currently_running = self.is_running();
        let current_http = self.is_http_enabled();
        if !currently_running {
            return true;
        }
        if current_http == enabled {
            return true;
        }

        let Some(rt) = self.runtime_handle.lock().clone() else {
            return false;
        };
        let handler = self.ensure_handler();

        if !enabled {
            if let Some(ct) = self.http_shutdown_token.lock().take() {
                ct.cancel();
            }
            let (ipc_path, pid) = {
                let mut st = self.state.lock();
                st.http_enabled = false;
                st.actual_port = 0;
                st.auth_token.clear();
                (st.ipc_path.clone(), std::process::id())
            };
            let _ = pid;
            self.write_discovery_file(&ipc_path, false, 0, "");
            handler.notify_status_changed();
            return true;
        }

        let Some(master_ct) = self.shutdown_token.lock().clone() else {
            return false;
        };
        let h_ct = master_ct.child_token();
        let token = generate_bearer_token();
        let token_clone = token.clone();
        let h_handler = Arc::clone(&handler);
        let ct_clone = h_ct.clone();

        let bind_res = rt.block_on(async move {
            let (listener, port) = http::bind_loopback_http(preferred_port, DEFAULT_MCP_PORT).await?;
            tokio::spawn(async move {
                if let Err(e) = http::serve_streamable_http(
                    h_handler,
                    listener,
                    port,
                    token_clone,
                    ct_clone,
                )
                .await
                {
                    log::warn!("Streamable HTTP server stopped: {}", e);
                }
            });
            Ok::<u16, String>(port)
        });

        match bind_res {
            Ok(port) => {
                *self.http_shutdown_token.lock() = Some(h_ct);
                let ipc_path = {
                    let mut st = self.state.lock();
                    st.http_enabled = true;
                    st.actual_port = port;
                    st.auth_token = token.clone();
                    st.ipc_path.clone()
                };
                self.write_discovery_file(&ipc_path, true, port, &token);
                handler.notify_status_changed();
                true
            }
            Err(e) => {
                log::warn!("Failed to enable Streamable HTTP transport: {}", e);
                false
            }
        }
    }

    pub fn rotate_http_token(&self, preferred_port: u16) -> bool {
        if !self.is_running() || !self.is_http_enabled() {
            return true;
        }
        if let Some(ct) = self.http_shutdown_token.lock().take() {
            ct.cancel();
        }
        std::thread::sleep(Duration::from_millis(25));

        let Some(rt) = self.runtime_handle.lock().clone() else {
            return false;
        };
        let Some(master_ct) = self.shutdown_token.lock().clone() else {
            return false;
        };
        let handler = self.ensure_handler();
        let h_ct = master_ct.child_token();
        let token = generate_bearer_token();
        let token_clone = token.clone();
        let h_handler = Arc::clone(&handler);
        let ct_clone = h_ct.clone();

        let bind_res = rt.block_on(async move {
            let (listener, port) = http::bind_loopback_http(preferred_port, DEFAULT_MCP_PORT).await?;
            tokio::spawn(async move {
                if let Err(e) = http::serve_streamable_http(
                    h_handler,
                    listener,
                    port,
                    token_clone,
                    ct_clone,
                )
                .await
                {
                    log::warn!("Streamable HTTP server stopped: {}", e);
                }
            });
            Ok::<u16, String>(port)
        });

        match bind_res {
            Ok(port) => {
                *self.http_shutdown_token.lock() = Some(h_ct);
                let ipc_path = {
                    let mut st = self.state.lock();
                    st.http_enabled = true;
                    st.actual_port = port;
                    st.auth_token = token.clone();
                    st.ipc_path.clone()
                };
                self.write_discovery_file(&ipc_path, true, port, &token);
                handler.security.audit.record(
                    "http_token_rotated",
                    "user",
                    "-",
                    "Rotated Streamable HTTP Bearer token and restarted HTTP sessions",
                );
                handler.notify_status_changed();
                true
            }
            Err(e) => {
                log::warn!("Failed to rotate Streamable HTTP Bearer token: {}", e);
                false
            }
        }
    }

    pub fn stop(&self) {
        let (was_running, ipc_path_before_stop, port_before_stop) = {
            let mut st = self.state.lock();
            if !st.running {
                return;
            }
            let p = st.actual_port;
            let ipc = st.ipc_path.clone();
            st.running = false;
            st.http_enabled = false;
            st.actual_port = 0;
            st.auth_token.clear();
            st.sessions.clear();
            (true, ipc, p)
        };
        let _ = was_running;

        if let Some(ct) = self.http_shutdown_token.lock().take() {
            ct.cancel();
        }
        if let Some(ct) = self.shutdown_token.lock().take() {
            ct.cancel();
        }
        *self.runtime_handle.lock() = None;

        if let Some(handle) = self.worker_handle.lock().take() {
            let _ = handle.join();
        }

        #[cfg(unix)]
        if !ipc_path_before_stop.is_empty() {
            let _ = fs::remove_file(&ipc_path_before_stop);
        }

        self.remove_discovery_file(port_before_stop, &ipc_path_before_stop);

        if let Some(h) = self.handler_slot.lock().as_ref().cloned() {
            h.security.broker.revoke_all();
            h.notify_status_changed();
        }
    }

    pub fn discovery_file_path() -> String {
        if let Ok(override_dir) = std::env::var("ENSEMBLE_MCP_CONFIG_DIR") {
            let p = PathBuf::from(override_dir);
            let _ = crate::security::ensure_secure_dir(&p);
            return p.join("mcp.json").to_string_lossy().to_string();
        }
        let base = ensemble_core::paths::AppPaths::app_config_dir();
        let _ = crate::security::ensure_secure_dir(&base);
        base.join("mcp.json").to_string_lossy().to_string()
    }

    pub fn read_discovery_file() -> Value {
        let path = Self::discovery_file_path();
        let content = match fs::read_to_string(&path) {
            Ok(c) => c,
            Err(_) => return json!({}),
        };
        match serde_json::from_str::<Value>(&content) {
            Ok(Value::Object(map)) => Value::Object(map),
            _ => json!({}),
        }
    }

    fn write_discovery_file(&self, ipc_path: &str, http_enabled: bool, port: u16, token: &str) {
        let path = Self::discovery_file_path();
        let exe_path = std::env::current_exe()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| "ensemble".to_string());

        let mut obj = serde_json::Map::new();
        obj.insert("name".to_string(), json!("ensemble-ao3-typewriter"));
        obj.insert("version".to_string(), json!(ensemble_core::APP_VERSION));
        obj.insert("protocol".to_string(), json!("mcp"));
        obj.insert(
            "transport".to_string(),
            json!(if http_enabled { "ipc+streamable-http" } else { "ipc" }),
        );
        obj.insert("ipcPath".to_string(), json!(ipc_path));
        obj.insert("httpEnabled".to_string(), json!(http_enabled));
        obj.insert("pid".to_string(), json!(std::process::id()));
        obj.insert("executablePath".to_string(), json!(exe_path));
        obj.insert("bridgeArgs".to_string(), json!(["--mcp-bridge"]));
        obj.insert("startedAt".to_string(), json!(Utc::now().to_rfc3339()));

        if http_enabled && port > 0 {
            obj.insert("host".to_string(), json!("127.0.0.1"));
            obj.insert("port".to_string(), json!(port));
            obj.insert(
                "url".to_string(),
                json!(format!("http://127.0.0.1:{}/mcp", port)),
            );
            if !token.is_empty() {
                obj.insert("authToken".to_string(), json!(token));
            }
        }

        if let Ok(serialized) = serde_json::to_string_pretty(&Value::Object(obj)) {
            let _ = write_secure_file(Path::new(&path), serialized.as_bytes());
        }
    }

    fn remove_discovery_file(&self, expected_port: u16, expected_ipc: &str) {
        let path = Self::discovery_file_path();
        if Path::new(&path).exists() {
            let existing = Self::read_discovery_file();
            let file_port = existing.get("port").and_then(|v| v.as_u64()).unwrap_or(0) as u16;
            let file_ipc = existing.get("ipcPath").and_then(|v| v.as_str()).unwrap_or("");
            let port_matches = expected_port == 0 || file_port == 0 || file_port == expected_port;
            let ipc_matches = expected_ipc.is_empty() || file_ipc.is_empty() || file_ipc == expected_ipc;
            if port_matches && ipc_matches {
                let _ = fs::remove_file(&path);
            }
        }
    }

    pub fn test_connection(&self) -> McpTestResult {
        let (running, ipc_path, http_enabled, port, token) = {
            let st = self.state.lock();
            (
                st.running,
                st.ipc_path.clone(),
                st.http_enabled,
                st.actual_port,
                st.auth_token.clone(),
            )
        };

        if let Some(rt) = self.runtime_handle.lock().clone() {
            return rt.block_on(probe_connection(
                running,
                &ipc_path,
                http_enabled,
                port,
                &token,
            ));
        }

        if let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            return rt.block_on(probe_connection(
                running,
                &ipc_path,
                http_enabled,
                port,
                &token,
            ));
        }

        McpTestResult {
            server_running: running,
            ipc_path,
            http_enabled,
            port,
            status_message: "Failed to initialize diagnostic runtime.".to_string(),
            ..Default::default()
        }
    }

    pub fn test_loopback(&self) -> McpTestResult {
        self.test_connection()
    }
}

impl Drop for McpServer {
    fn drop(&mut self) {
        self.stop();
    }
}

pub async fn probe_connection(
    running: bool,
    ipc_path: &str,
    http_enabled: bool,
    port: u16,
    token: &str,
) -> McpTestResult {
    let disc_path = McpServer::discovery_file_path();
    let disc_exists = Path::new(&disc_path).exists();
    let url = if running && http_enabled && port > 0 {
        format!("http://127.0.0.1:{}/mcp", port)
    } else {
        String::new()
    };

    let mut res = McpTestResult {
        server_running: running,
        http_enabled,
        discovery_file_exists: disc_exists,
        ipc_path: ipc_path.to_string(),
        port,
        url: url.clone(),
        discovery_path: disc_path,
        ..Default::default()
    };

    if !running || ipc_path.is_empty() {
        res.status_message = "MCP Server is not currently running.".to_string();
        res.error_details = "Enable the MCP server in Settings -> AI & MCP Server first.".to_string();
        return res;
    }

    let start = Instant::now();
    let ipc_ok = match tokio::time::timeout(Duration::from_millis(2000), ipc::connect_ipc(ipc_path)).await {
        Ok(Ok(stream)) => {
            let (read_half, mut write_half) = tokio::io::split(stream);
            let mut reader = BufReader::new(read_half);
            let init_msg = json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": {},
                    "clientInfo": { "name": "ensemble-self-probe", "version": ensemble_core::APP_VERSION }
                }
            });
            let mut payload = init_msg.to_string();
            payload.push('\n');
            if write_half.write_all(payload.as_bytes()).await.is_ok() && write_half.flush().await.is_ok() {
                let mut reply = String::new();
                if let Ok(Ok(n)) = tokio::time::timeout(Duration::from_millis(2000), reader.read_line(&mut reply)).await {
                    n > 0 && reply.contains("ensemble-ao3-typewriter")
                } else {
                    false
                }
            } else {
                false
            }
        }
        _ => false,
    };

    res.latency_ms = start.elapsed().as_millis() as i64;
    res.ipc_reachable = ipc_ok;
    res.loopback_reachable = ipc_ok;

    if http_enabled && port > 0 {
        let unauth_rejected = probe_http_status(port, None).await == Some(401);
        let auth_ok = if !token.is_empty() {
            matches!(probe_http_status(port, Some(token)).await, Some(200..=299))
        } else {
            false
        };
        res.http_auth_enforced = unauth_rejected;
        res.loopback_reachable = ipc_ok && auth_ok;
    }

    res.success = ipc_ok && (!http_enabled || res.loopback_reachable);
    if res.success {
        res.status_message = if http_enabled {
            format!(
                "Local IPC and authenticated Streamable HTTP verified ({} ms).",
                res.latency_ms
            )
        } else {
            format!(
                "Local OS IPC socket verified ({} ms). Zero TCP ports exposed.",
                res.latency_ms
            )
        };
    } else {
        res.status_message = "MCP diagnostic probe failed.".to_string();
        res.error_details = if !ipc_ok {
            format!("Could not complete MCP initialize handshake over IPC '{}'.", ipc_path)
        } else {
            format!("Streamable HTTP health check failed on 127.0.0.1:{}.", port)
        };
    }

    res
}

async fn probe_http_status(port: u16, bearer: Option<&str>) -> Option<u16> {
    let addr: std::net::SocketAddr = ([127, 0, 0, 1], port).into();
    let mut stream = tokio::time::timeout(Duration::from_millis(1500), tokio::net::TcpStream::connect(addr))
        .await
        .ok()?
        .ok()?;
    let body = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "ensemble-http-probe", "version": "1.0" }
        }
    })
    .to_string();
    let auth_header = bearer
        .map(|t| format!("Authorization: Bearer {}\r\n", t))
        .unwrap_or_default();
    let req = format!(
        "POST /mcp HTTP/1.1\r\n\
         Host: 127.0.0.1:{port}\r\n\
         Content-Type: application/json\r\n\
         Accept: application/json, text/event-stream\r\n\
         {auth_header}\
         Content-Length: {len}\r\n\
         Connection: close\r\n\r\n\
         {body}",
        port = port,
        auth_header = auth_header,
        len = body.len(),
        body = body
    );
    stream.write_all(req.as_bytes()).await.ok()?;
    stream.flush().await.ok()?;
    let mut reader = BufReader::new(stream);
    let mut status_line = String::new();
    tokio::time::timeout(Duration::from_millis(1500), reader.read_line(&mut status_line))
        .await
        .ok()?
        .ok()?;
    status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
}
