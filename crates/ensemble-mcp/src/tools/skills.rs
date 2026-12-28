use super::{check_read, err_text, ok_json};
use crate::installer::McpAgentInstaller;
use crate::server::EnsembleMcpService;
use crate::skill_security::{format_community_skill_uri, validate_skill_slug};
use crate::skills_bundle::{list_available_skills, resolve_skill_for_mcp};
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::CallToolResult;
use rmcp::{tool, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ListSkillsArgs {
    /// Optional filter by origin: 'all' (default), 'bundled', or 'community' (includes local imports).
    pub source: Option<String>,
    /// Include disabled skills in results with enabled: false (default: false).
    pub include_disabled: Option<bool>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FetchSkillArgs {
    /// Full canonical MCP skill URI, e.g. 'ensemble://skills/community/<author>/<skill-name>' or 'ensemble://guide/studio'.
    pub uri: Option<String>,
    /// Author namespace when fetching a community/custom skill without passing full 'uri' (e.g. 'local' or '<author>').
    pub author: Option<String>,
    /// Skill folder/slug name when fetching without passing full 'uri'.
    pub skill_name: Option<String>,
}

#[tool_router(router = skills_tool_router, vis = "pub(crate)")]
impl EnsembleMcpService {
    #[tool(
        description = "Lists bundled offline Ensemble skills (ensemble://guide/*) and installed custom/community skills (ensemble://skills/community/<author>/<skill-name>), omitting disabled skills unless includeDisabled is true.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn list_skills(&self, Parameters(args): Parameters<ListSkillsArgs>) -> CallToolResult {
        if let Err(err) = check_read(self, "list_skills") {
            return err;
        }

        let include_disabled = args.include_disabled.unwrap_or(false);
        let source_filter = args
            .source
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_ascii_lowercase)
            .unwrap_or_else(|| "all".to_string());

        let skills_root = McpAgentInstaller::local_skills_root();
        let all = list_available_skills(&skills_root);

        let filtered: Vec<Value> = all
            .into_iter()
            .filter(|s| {
                if !include_disabled && !s.enabled {
                    return false;
                }
                match source_filter.as_str() {
                    "bundled" => s.source == "bundled",
                    "community" | "custom" | "local" => s.source == "community" || s.source == "local",
                    _ => true,
                }
            })
            .map(|s| {
                json!({
                    "uri": s.uri,
                    "slug": s.slug,
                    "author": s.author,
                    "title": s.title,
                    "description": s.description,
                    "source": s.source,
                    "enabled": s.enabled,
                    "securityPassed": s.security_passed,
                    "version": s.version,
                    "category": s.category,
                    "subcategory": s.subcategory,
                    "fandom": s.fandom,
                    "tags": s.tags,
                    "byteSize": s.byte_size,
                    "lineCount": s.line_count
                })
            })
            .collect();

        ok_json(json!({
            "count": filtered.len(),
            "communityUriTemplate": "ensemble://skills/community/{author}/{skillName}",
            "skills": filtered
        }))
    }

    #[tool(
        description = "Fetches the Markdown body and metadata for an enabled, security-verified Ensemble skill by canonical URI ('ensemble://skills/community/<author>/<skill-name>' or 'ensemble://guide/<slug>'), or by author + skillName.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn fetch_skill(&self, Parameters(args): Parameters<FetchSkillArgs>) -> CallToolResult {
        if let Err(err) = check_read(self, "fetch_skill") {
            return err;
        }

        let target = if let Some(uri) = args.uri.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            uri.to_string()
        } else if let Some(skill_name) = args
            .skill_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let clean_skill = match validate_skill_slug(skill_name) {
                Ok(v) => v,
                Err(e) => return err_text(e),
            };
            if let Some(author) = args
                .author
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let clean_author = match validate_skill_slug(author) {
                    Ok(v) => v,
                    Err(e) => return err_text(e),
                };
                format_community_skill_uri(&clean_author, &clean_skill)
            } else {
                clean_skill
            }
        } else {
            return err_text(
                "Provide either 'uri' (e.g. ensemble://skills/community/<author>/<skill-name>) or 'skillName'.",
            );
        };

        let skills_root = McpAgentInstaller::local_skills_root();
        match resolve_skill_for_mcp(&skills_root, &target) {
            Ok(resolved) => ok_json(json!({
                "uri": resolved.uri,
                "slug": resolved.slug,
                "author": resolved.author,
                "title": resolved.title,
                "description": resolved.description,
                "source": resolved.source,
                "enabled": resolved.enabled,
                "securityPassed": resolved.security_passed,
                "version": resolved.version,
                "category": resolved.category,
                "subcategory": resolved.subcategory,
                "fandom": resolved.fandom,
                "tags": resolved.tags,
                "sha256Hex": resolved.sha256_hex,
                "markdown": resolved.markdown
            })),
            Err(msg) => err_text(msg),
        }
    }
}
