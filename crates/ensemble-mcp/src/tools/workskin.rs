use crate::activity::{AgentActivityEvent, AgentActivityType};
use crate::security::ApprovalRiskLevel;
use crate::server::EnsembleMcpService;
use crate::tools::project::EmptyParams;
use crate::tools::{authorize_write, check_read, err_text, ok_json};
use crate::workspace::{build_unified_preview, chapter_html, truncate_detail, MAX_HISTORY_DETAIL_CHARS};
use chrono::Utc;
use ensemble_html::{CssLinter, HtmlLinter};
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::CallToolResult;
use rmcp::{tool, tool_router, ErrorData as McpError};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetWorkskinCssParams {
    pub css: String,
    pub model: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GetProblemsParams {
    pub chapter_index: Option<i64>,
}

#[tool_router(router = workskin_router, vis = "pub")]
impl EnsembleMcpService {
    #[tool(
        name = "get_workskin_css",
        description = "Retrieves the current AO3 Work Skin CSS stylesheet for the project.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn tool_get_workskin_css(
        &self,
        Parameters(_params): Parameters<EmptyParams>,
    ) -> Result<CallToolResult, McpError> {
        if let Err(msg) = check_read(self, "get_workskin_css") {
            return err_text(msg);
        }
        let ws = self.handler.workspace();
        let guard = ws.lock();
        let Some(proj) = guard.project.as_ref() else {
            return err_text("No project is currently open in Ensemble.");
        };

        ok_json(json!({
            "css": proj.work_skin_css,
            "length": proj.work_skin_css.len(),
            "isEmpty": proj.work_skin_css.trim().is_empty()
        }))
    }

    #[tool(
        name = "set_workskin_css",
        description = "Updates the AO3 Work Skin CSS stylesheet for the project and refreshes the live preview.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn tool_set_workskin_css(
        &self,
        ct: CancellationToken,
        Parameters(params): Parameters<SetWorkskinCssParams>,
    ) -> Result<CallToolResult, McpError> {
        let (old_css, is_dirty) = {
            let ws = self.handler.workspace();
            let guard = ws.lock();
            let Some(proj) = guard.project.as_ref() else {
                return err_text("No project is currently open in Ensemble.");
            };
            (proj.work_skin_css.clone(), proj.dirty)
        };

        let diff_preview = build_unified_preview("workskin.css", &old_css, &params.css, 48);
        if let Err(msg) = authorize_write(
            self,
            ct,
            "set_workskin_css",
            "Update Work Skin CSS stylesheet",
            "stylesheet/workskin.css",
            format!("{} bytes of CSS", params.css.len()),
            is_dirty,
            ApprovalRiskLevel::Normal,
            diff_preview,
            &params,
        )
        .await
        {
            return err_text(msg);
        }

        let caller = self.caller_session();
        let caller_model = self.resolve_caller_model(params.model.as_deref());
        let css_len = params.css.len();
        let summary_msg = format!("Updated Work Skin CSS ({} bytes)", css_len);

        {
            let ws = self.handler.workspace();
            let mut guard = ws.lock();
            let Some(proj) = guard.project.as_mut() else {
                return err_text("No project is currently open in Ensemble.");
            };
            proj.work_skin_css = params.css;
            proj.mark_dirty_by(&caller.name);
            proj.append_history_commit(&caller.name, &summary_msg);
            proj.agentic_data.append_history_entry(
                &caller.name,
                &caller_model,
                &caller.role,
                "set_workskin_css",
                &summary_msg,
                -1,
                0,
                &truncate_detail(&proj.work_skin_css, MAX_HISTORY_DETAIL_CHARS),
            );
        }

        self.handler.emit_activity(AgentActivityEvent {
            id: uuid::Uuid::new_v4().to_string(),
            timestamp: Utc::now(),
            event_type: AgentActivityType::Action,
            agent_name: caller.name,
            agent_role: caller.role,
            agent_model: caller_model,
            category: "set_workskin_css".to_string(),
            summary: summary_msg,
            details: format!("{} bytes", css_len),
            chapter_index: -1,
            word_count_delta: 0,
            error_message: String::new(),
        });
        self.handler.notify_ui_refresh();

        ok_json(json!({
            "success": true,
            "length": css_len
        }))
    }

    #[tool(
        name = "get_problems",
        description = "Runs the AO3 HTML and CSS linter across all chapters (including offloaded chapters) and workskin, returning all errors and warnings.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn tool_get_problems(
        &self,
        Parameters(params): Parameters<GetProblemsParams>,
    ) -> Result<CallToolResult, McpError> {
        if let Err(msg) = check_read(self, "get_problems") {
            return err_text(msg);
        }

        let (chapter_snapshots, css_opt) = {
            let ws = self.handler.workspace();
            let guard = ws.lock();
            let Some(proj) = guard.project.as_ref() else {
                return err_text("No project is currently open in Ensemble.");
            };
            if let Some(idx) = params.chapter_index {
                if idx < 0 || (idx as usize) >= proj.chapters.len() {
                    return err_text(format!(
                        "Invalid chapterIndex {}. Project has {} chapter(s).",
                        idx,
                        proj.chapters.len()
                    ));
                }
            }
            let chapters: Vec<(usize, String, String)> = proj
                .chapters
                .iter()
                .enumerate()
                .filter(|(i, _)| params.chapter_index.is_none_or(|f| (f as usize) == *i))
                .map(|(i, ch)| (i, ch.title.clone(), chapter_html(ch)))
                .collect();
            let css = if params.chapter_index.is_none() {
                Some((proj.work_skin_css.clone(), proj.clone()))
            } else {
                None
            };
            (chapters, css)
        };

        let result = tokio::task::spawn_blocking(move || {
            let mut problems = Vec::new();
            let mut err_count = 0usize;
            let mut warn_count = 0usize;

            for (i, title, html) in chapter_snapshots {
                let report = HtmlLinter::lint_html(&html, 1);
                for issue in report.issues {
                    if issue.is_error {
                        err_count += 1;
                    } else {
                        warn_count += 1;
                    }
                    problems.push(json!({
                        "chapterIndex": i,
                        "chapterTitle": title,
                        "position": issue.start_pos,
                        "length": issue.length,
                        "severity": if issue.is_error { "error" } else { "warning" },
                        "message": issue.message
                    }));
                }
            }

            if let Some((css, proj_ctx)) = css_opt {
                let css_rep = CssLinter::lint_css(&css, Some(&proj_ctx));
                for issue in css_rep.issues {
                    if issue.is_error {
                        err_count += 1;
                    } else {
                        warn_count += 1;
                    }
                    problems.push(json!({
                        "chapterIndex": -1,
                        "chapterTitle": "Work Skin CSS",
                        "position": issue.start_pos,
                        "length": issue.length,
                        "severity": if issue.is_error { "error" } else { "warning" },
                        "message": issue.message
                    }));
                }
            }

            json!({
                "totalProblems": problems.len(),
                "errorCount": err_count,
                "warningCount": warn_count,
                "infoCount": 0,
                "problems": problems
            })
        })
        .await
        .map_err(|e| McpError::internal_error(format!("Linter task failed: {}", e), None))?;

        ok_json(result)
    }
}
