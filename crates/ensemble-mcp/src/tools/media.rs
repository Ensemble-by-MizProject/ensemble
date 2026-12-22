use super::{authorize_write, check_read, emit_tool_activity, err_text, ok_json, WriteAuthSpec};
use crate::security::ApprovalRiskLevel;
use crate::server::EnsembleMcpService;
use crate::workspace::{
    build_safe_image_embed_html, build_unified_preview, chapter_html, check_chapter_revision,
    commit_auto_snapshot, prepare_auto_snapshot, write_chapter_html,
};
use once_cell::sync::Lazy;
use regex::Regex;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::CallToolResult;
use rmcp::{tool, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use rmcp::service::RequestContext;
use rmcp::RoleServer;

static RE_IMG: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)<img\b([^>]*?)/?>").expect("valid img regex"));
static RE_SRC: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"(?i)src\s*=\s*["']([^"']+)["']"#).expect("valid src regex"));
static RE_ALT: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"(?i)alt\s*=\s*["']([^"']*)["']"#).expect("valid alt regex"));
static RE_TITLE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"(?i)title\s*=\s*["']([^"']*)["']"#).expect("valid title regex"));
static RE_WIDTH: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"(?i)width\s*=\s*["']?(\d+)["']?"#).expect("valid width regex"));
static RE_HEIGHT: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"(?i)height\s*=\s*["']?(\d+)["']?"#).expect("valid height regex"));

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ListImageEmbedsArgs {
    /// Optional 0-based chapter index to filter image embeds.
    pub chapter_index: Option<usize>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct InsertImageEmbedArgs {
    /// The 0-based index of the chapter.
    pub chapter_index: usize,
    /// Public http:// or https:// URL of the image.
    pub url: String,
    pub alt: Option<String>,
    pub title: Option<String>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    /// Alignment ('center', 'inline', 'left', 'right'; default 'center').
    pub alignment: Option<String>,
    /// Whether to wrap the <img> in an <a> link (default: true).
    pub wrap_in_link: Option<bool>,
    /// Position ('append' or 'prepend'; default 'append').
    pub position: Option<String>,
    /// Optional chapter revision hash returned by get_chapter.
    pub expected_revision: Option<String>,
    /// Optional AI model identifier.
    pub model: Option<String>,
}

#[tool_router(router = media_tool_router, vis = "pub(crate)")]
impl EnsembleMcpService {
    #[tool(
        description = "Lists external image embeds across all chapters or a single specified chapter.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn list_image_embeds(
        &self,
        Parameters(args): Parameters<ListImageEmbedsArgs>,
    ) -> CallToolResult {
        if let Err(err) = check_read(self, "list_image_embeds") {
            return err;
        }
        let ws = self.handler.workspace();
        let guard = ws.lock();
        let Some(proj) = guard.project.as_ref() else {
            return err_text("No project is currently open in Ensemble.");
        };

        let mut embeds = Vec::new();
        for (i, ch) in proj.chapters.iter().enumerate() {
            if let Some(target_idx) = args.chapter_index {
                if target_idx != i {
                    continue;
                }
            }
            let html = chapter_html(ch);
            for cap in RE_IMG.captures_iter(&html) {
                let raw_tag = cap.get(0).map(|m| m.as_str()).unwrap_or("");
                let attrs = cap.get(1).map(|m| m.as_str()).unwrap_or("");
                let Some(src) = RE_SRC
                    .captures(attrs)
                    .and_then(|c| c.get(1))
                    .map(|m| m.as_str().trim())
                else {
                    continue;
                };
                let mut item = serde_json::Map::new();
                item.insert("chapterIndex".to_string(), json!(i));
                item.insert("chapterTitle".to_string(), json!(ch.title));
                item.insert("url".to_string(), json!(src));
                if let Some(m) = RE_ALT.captures(attrs).and_then(|c| c.get(1)) {
                    item.insert("alt".to_string(), json!(m.as_str()));
                }
                if let Some(m) = RE_TITLE.captures(attrs).and_then(|c| c.get(1)) {
                    item.insert("title".to_string(), json!(m.as_str()));
                }
                if let Some(w) = RE_WIDTH
                    .captures(attrs)
                    .and_then(|c| c.get(1))
                    .and_then(|m| m.as_str().parse::<i32>().ok())
                {
                    item.insert("width".to_string(), json!(w));
                }
                if let Some(h) = RE_HEIGHT
                    .captures(attrs)
                    .and_then(|c| c.get(1))
                    .and_then(|m| m.as_str().parse::<i32>().ok())
                {
                    item.insert("height".to_string(), json!(h));
                }
                item.insert("rawTag".to_string(), json!(raw_tag));
                embeds.push(Value::Object(item));
            }
        }

        ok_json(json!({
            "totalImageEmbeds": embeds.len(),
            "imageEmbeds": embeds
        }))
    }

    #[tool(
        description = "Inserts an escaped, AO3-compliant external image embed tag into a chapter.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn insert_image_embed(
        &self,
        Parameters(args): Parameters<InsertImageEmbedArgs>,
        context: RequestContext<RoleServer>,
    ) -> CallToolResult {
        let (block_tag, normalized_url) = match build_safe_image_embed_html(
            &args.url,
            args.alt.as_deref().unwrap_or(""),
            args.title.as_deref().unwrap_or(""),
            args.width.unwrap_or(0),
            args.height.unwrap_or(0),
            args.alignment.as_deref().unwrap_or("center"),
            args.wrap_in_link.unwrap_or(true),
        ) {
            Ok(pair) => pair,
            Err(msg) => return err_text(msg),
        };

        let require_rev = self.handler.security().require_chapter_revision();
        let prepend = args
            .position
            .as_deref()
            .is_some_and(|p| p.trim().eq_ignore_ascii_case("prepend"));

        let (target_label, updated_html, diff_preview, has_unsaved) = {
            let ws = self.handler.workspace();
            let guard = ws.lock();
            let Some(proj) = guard.project.as_ref() else {
                return err_text("No project is currently open in Ensemble.");
            };
            let Some(ch) = proj.chapters.get(args.chapter_index) else {
                return err_text(format!(
                    "Invalid chapterIndex {}. Project has {} chapter(s).",
                    args.chapter_index,
                    proj.chapters.len()
                ));
            };
            if let Err(rev_err) =
                check_chapter_revision(ch, args.expected_revision.as_deref(), require_rev)
            {
                return err_text(rev_err);
            }
            let current = chapter_html(ch);
            let trimmed = current.trim();
            let next_html = if trimmed.is_empty() {
                block_tag.clone()
            } else if prepend {
                format!("{}\n\n{}", block_tag, trimmed)
            } else {
                format!("{}\n\n{}", trimmed, block_tag)
            };
            let label = format!("Chapter {} ({})", args.chapter_index + 1, ch.title);
            let diff = build_unified_preview(&ch.title, &current, &next_html, 60);
            (label, next_html, diff, ch.dirty_chapter)
        };

        let raw_params = serde_json::to_value(&args).unwrap_or_else(|_| json!({}));
        if let Err(err) = authorize_write(
            self,
            WriteAuthSpec {
                tool_name: "insert_image_embed".to_string(),
                plain_action_summary: format!("Insert image embed into {}", target_label),
                target_label: target_label.clone(),
                impact_summary: format!("Inserts escaped <img> embed for {}", normalized_url),
                has_unsaved_edits: has_unsaved,
                risk_level: ApprovalRiskLevel::Normal,
                diff_preview: diff_preview.clone(),
                raw_params,
            },
            context,
        )
        .await
        {
            return err;
        }

        let caller = self.caller_session();
        let caller_model = self.resolve_caller_model(args.model.as_deref());
        let auto_snap = self.handler.security().config().auto_snapshot_on_write;

        let outcome = {
            let ws = self.handler.workspace();
            let mut guard = ws.lock();
            let Some(proj) = guard.project.as_mut() else {
                return err_text("No project is currently open in Ensemble.");
            };
            prepare_auto_snapshot(
                proj,
                auto_snap,
                &caller.name,
                &format!("insert image in chapter {}", args.chapter_index + 1),
            );
            let out = match write_chapter_html(proj, args.chapter_index, updated_html, None) {
                Ok(o) => o,
                Err(e) => return err_text(e),
            };
            proj.mark_dirty_by(&caller.name);
            commit_auto_snapshot(
                proj,
                auto_snap,
                &caller.name,
                &format!("Embedded image in Chapter {}", args.chapter_index + 1),
            );
            proj.agentic_data.append_history_entry(
                &caller.name,
                &caller_model,
                &caller.role,
                "insert_image_embed",
                &format!("Embedded image in Chapter {}: {}", args.chapter_index + 1, normalized_url),
                args.chapter_index as i32,
                0,
                &block_tag,
            );
            out
        };

        emit_tool_activity(
            self,
            "insert_image_embed",
            format!("Embedded image in '{}'", outcome.title),
            block_tag.clone(),
            args.chapter_index as i32,
            0,
            args.model.as_deref(),
        );
        self.handler.notify_ui_refresh();

        ok_json(json!({
            "success": true,
            "chapterIndex": args.chapter_index,
            "chapterTitle": outcome.title,
            "embeddedHtml": block_tag,
            "url": normalized_url,
            "revision": outcome.revision
        }))
    }
}
