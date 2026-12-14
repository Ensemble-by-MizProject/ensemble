use crate::activity::{AgentActivityEvent, AgentActivityType};
use crate::security::ApprovalRiskLevel;
use crate::server::EnsembleMcpService;
use crate::tools::{authorize_write, check_read, err_text, ok_json};
use crate::workspace::{compute_snapshot_diff, parse_history_commits};
use chrono::Utc;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::CallToolResult;
use rmcp::{tool, tool_router, ErrorData as McpError};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Deserialize, Serialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GetProjectHistoryParams {
    pub limit: Option<u64>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AddHistoryCommitParams {
    pub message: String,
    pub author: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GetSnapshotDiffParams {
    pub commit_id: String,
    pub base_commit_id: Option<String>,
}

#[tool_router(router = history_router, vis = "pub")]
impl EnsembleMcpService {
    #[tool(
        name = "get_project_history",
        description = "Retrieves the git-style revision history commits recorded inside the .ao3proj archive.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn tool_get_project_history(
        &self,
        Parameters(params): Parameters<GetProjectHistoryParams>,
    ) -> Result<CallToolResult, McpError> {
        if let Err(msg) = check_read(self, "get_project_history") {
            return err_text(msg);
        }
        let ws = self.handler.workspace();
        let guard = ws.lock();
        let Some(proj) = guard.project.as_ref() else {
            return err_text("No project is currently open in Ensemble.");
        };

        let limit = params.limit.unwrap_or(50) as usize;
        let all_commits = parse_history_commits(proj);
        let total = all_commits.len();
        let commits: Vec<_> = all_commits.into_iter().take(limit).collect();

        ok_json(json!({
            "commitCount": total,
            "commits": commits
        }))
    }

    #[tool(
        name = "add_history_commit",
        description = "Appends a new git-style revision commit snapshot to the project's internal history log.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn tool_add_history_commit(
        &self,
        ct: CancellationToken,
        Parameters(params): Parameters<AddHistoryCommitParams>,
    ) -> Result<CallToolResult, McpError> {
        let message = params.message.trim().to_string();
        if message.is_empty() {
            return err_text("Missing required 'message' parameter.");
        }

        let proj_title = {
            let ws = self.handler.workspace();
            let guard = ws.lock();
            let Some(proj) = guard.project.as_ref() else {
                return err_text("No project is currently open in Ensemble.");
            };
            proj.title.clone()
        };

        if let Err(msg) = authorize_write(
            self,
            ct,
            "add_history_commit",
            "Create revision snapshot commit",
            format!("Project '{}'", proj_title),
            format!("Commit message: {}", message),
            false,
            ApprovalRiskLevel::Normal,
            format!("Snapshot message: {}", message),
            &params,
        )
        .await
        {
            return err_text(msg);
        }

        let caller = self.caller_session();
        let author = params
            .author
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&caller.name)
            .to_string();

        let (commit_hash, commits) = {
            let ws = self.handler.workspace();
            let mut guard = ws.lock();
            let Some(proj) = guard.project.as_mut() else {
                return err_text("No project is currently open in Ensemble.");
            };
            let commit_hash = proj.append_history_commit(&author, &message);
            proj.mark_dirty_by(&author);
            let commits = parse_history_commits(proj);
            (commit_hash, commits)
        };

        self.handler.emit_activity(AgentActivityEvent {
            id: uuid::Uuid::new_v4().to_string(),
            timestamp: Utc::now(),
            event_type: AgentActivityType::Action,
            agent_name: caller.name,
            agent_role: caller.role,
            agent_model: self.resolve_caller_model(None),
            category: "add_history_commit".to_string(),
            summary: format!("Recorded snapshot '{}': {}", commit_hash, message),
            details: String::new(),
            chapter_index: -1,
            word_count_delta: 0,
            error_message: String::new(),
        });
        self.handler.notify_ui_refresh();

        ok_json(json!({
            "success": true,
            "commitId": commit_hash,
            "commitCount": commits.len(),
            "latestCommit": commits.first().cloned()
        }))
    }

    #[tool(
        name = "get_snapshot_diff",
        description = "Computes unified diffs across chapters, workskin, and metadata for a commit or between two snapshot commits.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn tool_get_snapshot_diff(
        &self,
        Parameters(params): Parameters<GetSnapshotDiffParams>,
    ) -> Result<CallToolResult, McpError> {
        if let Err(msg) = check_read(self, "get_snapshot_diff") {
            return err_text(msg);
        }
        let commit_id = params.commit_id.trim();
        if commit_id.is_empty() {
            return err_text("Missing required 'commitId' parameter.");
        }

        let ws = self.handler.workspace();
        let guard = ws.lock();
        let Some(proj) = guard.project.as_ref() else {
            return err_text("No project is currently open in Ensemble.");
        };

        match compute_snapshot_diff(proj, commit_id, params.base_commit_id.as_deref()) {
            Ok(data) => ok_json(data),
            Err(msg) => err_text(msg),
        }
    }
}
