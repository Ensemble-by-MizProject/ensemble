use crate::installer::McpAgentInstaller;
use crate::server::McpHandler;
use crate::skills_bundle::{
    compiled_legacy_guide_markdown_for_root, list_available_skills, resolve_skill_for_mcp,
};
use crate::workspace::{
    generate_metadata_xml, parse_history_commits, total_word_count,
};
use ensemble_html::{CssLinter, HtmlLinter};
use rmcp::model::{ReadResourceResult, Resource, ResourceContents, ResourceTemplate};
use rmcp::ErrorData as McpError;
use serde_json::{json, Value};

pub fn list_project_resources() -> Vec<Resource> {
    let mut resources = vec![
        Resource::new("ensemble://project/summary", "Project Summary")
            .with_description("Metadata and chapter overview of the currently open AO3 project.")
            .with_mime_type("application/json"),
        Resource::new("ensemble://project/workskin.css", "Work Skin CSS")
            .with_description("Current AO3 Work Skin CSS stylesheet for the open project.")
            .with_mime_type("text/css"),
        Resource::new("ensemble://project/problems", "AO3 Linter Problems")
            .with_description("Current HTML and CSS compatibility diagnostics for the open project.")
            .with_mime_type("application/json"),
        Resource::new("ensemble://project/history", "Project Revision History")
            .with_description("Git-style revision commits stored inside the .ao3proj archive.")
            .with_mime_type("application/json"),
        Resource::new("ensemble://project/agentic", "Agentic Workspace Summary")
            .with_description("Summary of the project's encrypted agentic workspace and instructions.")
            .with_mime_type("application/json"),
        Resource::new("ensemble://project/lore_graph", "Story Lore Graph (.grph)")
            .with_description("The project's narrative lore graph in .grph DSL syntax.")
            .with_mime_type("text/plain"),
        Resource::new("ensemble://project/lore", "Story Lore Database")
            .with_description("Structured JSON of all story lore entities, history, conflicts, plans, and references.")
            .with_mime_type("application/json"),
        Resource::new("ensemble://project/metadata.xml", "AO3 Project Metadata XML")
            .with_description("Standard AO3 metadata XML manifest for the open project.")
            .with_mime_type("application/xml"),
        Resource::new("ensemble://guide/co-authoring", "Ensemble Co-Authoring Guide")
            .with_description("Compiled co-authoring rules and MCP guidelines for older/fileless MCP harnesses.")
            .with_mime_type("text/markdown"),
    ];

    let available_skills = list_available_skills(&McpAgentInstaller::local_skills_root());
    for skill in available_skills {
        if !skill.enabled || !skill.security_passed {
            continue;
        }
        let desc = match (skill.category.as_deref(), skill.subcategory.as_deref()) {
            (Some(cat), Some(sub)) => format!("[{}/{}] {}", cat, sub, skill.description),
            (Some(cat), None) => format!("[{}] {}", cat, skill.description),
            _ => skill.description,
        };
        resources.push(
            Resource::new(skill.uri, skill.title)
                .with_description(desc)
                .with_mime_type("text/markdown"),
        );
    }

    resources
}

pub fn list_project_resource_templates() -> Vec<ResourceTemplate> {
    vec![
        ResourceTemplate::new(
            "ensemble://skills/community/{author}/{skillName}",
            "Community / Custom Ensemble Skill",
        )
        .with_description(
            "Fetches an enabled, security-validated custom or community skill installed in Ensemble.",
        )
        .with_mime_type("text/markdown"),
    ]
}

pub fn read_project_resource(
    handler: &McpHandler,
    actor: &str,
    uri: &str,
) -> Result<ReadResourceResult, McpError> {
    handler
        .security()
        .check_read_allowed(actor, uri)
        .map_err(|msg| McpError::invalid_request(msg, None))?;

    let trimmed = uri.trim();
    if trimmed.is_empty() {
        return Err(McpError::invalid_params("Missing resource 'uri'", None));
    }

    let (mime_type, text) = match trimmed {
        "ensemble://project/summary" => {
            let text = handler
                .with_project(|proj| {
                    let file_name = std::path::Path::new(&proj.file_path)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_string();
                    serde_json::to_string_pretty(&json!({
                        "title": proj.title,
                        "author": proj.author,
                        "rating": proj.rating,
                        "chapterCount": proj.chapters.len(),
                        "totalWordCount": total_word_count(proj),
                        "activeChapterIndex": proj.active_chapter_index,
                        "isDirty": proj.dirty,
                        "fileName": file_name,
                        "hasSavedFile": !proj.file_path.trim().is_empty(),
                        "hasWorkSkin": !proj.work_skin_css.trim().is_empty(),
                        "workSkinLength": proj.work_skin_css.len(),
                        "historyCommitCount": proj.snapshot_diffs.len()
                    }))
                    .unwrap_or_else(|_| "{}".to_string())
                })
                .unwrap_or_else(|| {
                    json!({ "error": "No project is currently open in Ensemble." }).to_string()
                });
            ("application/json", text)
        }
        "ensemble://project/workskin.css" => {
            let css = handler
                .with_project(|p| p.work_skin_css.clone())
                .unwrap_or_default();
            ("text/css", css)
        }
        "ensemble://project/problems" => {
            let text = handler
                .with_project(|proj| {
                    let mut problems = Vec::new();
                    let mut err_count = 0usize;
                    let mut warn_count = 0usize;
                    for (i, ch) in proj.chapters.iter().enumerate() {
                        let html = ch.html_for_save();
                        let report = HtmlLinter::lint_html(&html, 1);
                        for issue in report.issues {
                            if issue.is_error {
                                err_count += 1;
                            } else {
                                warn_count += 1;
                            }
                            problems.push(json!({
                                "chapterIndex": i,
                                "chapterTitle": ch.title,
                                "position": issue.start_pos,
                                "length": issue.length,
                                "severity": if issue.is_error { "error" } else { "warning" },
                                "message": issue.message
                            }));
                        }
                    }
                    let css_rep = CssLinter::lint_css(&proj.work_skin_css, Some(proj));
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
                    serde_json::to_string_pretty(&json!({
                        "totalProblems": problems.len(),
                        "errorCount": err_count,
                        "warningCount": warn_count,
                        "infoCount": 0,
                        "problems": problems
                    }))
                    .unwrap_or_else(|_| "{}".to_string())
                })
                .unwrap_or_else(|| {
                    json!({ "error": "No project is currently open in Ensemble." }).to_string()
                });
            ("application/json", text)
        }
        "ensemble://project/history" => {
            let text = handler
                .with_project(|proj| {
                    let commits = parse_history_commits(proj);
                    serde_json::to_string_pretty(&json!({
                        "commitCount": commits.len(),
                        "commits": commits.into_iter().take(50).collect::<Vec<Value>>()
                    }))
                    .unwrap_or_else(|_| "{}".to_string())
                })
                .unwrap_or_else(|| {
                    json!({ "error": "No project is currently open in Ensemble." }).to_string()
                });
            ("application/json", text)
        }
        "ensemble://project/agentic" => {
            let text = handler
                .with_project(|proj| {
                    let ad = &proj.agentic_data;
                    let files = ad.shared_file_list();
                    let read_len = |key: &str| ad.shared_file(key).map(|b| b.len()).unwrap_or(0);
                    serde_json::to_string_pretty(&json!({
                        "hasContent": ad.total_shared_bytes() > 0 || !ad.history_entries().is_empty(),
                        "instructionsLength": read_len("instructions.md"),
                        "styleGuideLength": read_len("style_guide.md"),
                        "outlineLength": read_len("outline.md"),
                        "characterNotesLength": read_len("character_notes.md"),
                        "researchLength": read_len("research.md"),
                        "historyEntryCount": ad.history_entries().len(),
                        "sharedFiles": files,
                    }))
                    .unwrap_or_else(|_| "{}".to_string())
                })
                .unwrap_or_else(|| {
                    json!({ "error": "No project is currently open in Ensemble." }).to_string()
                });
            ("application/json", text)
        }
        "ensemble://project/lore_graph" => {
            let dsl = handler
                .with_project(|p| {
                    p.lore
                        .graph("data")
                        .map(|g| g.to_dsl())
                        .unwrap_or_default()
                })
                .unwrap_or_default();
            ("text/plain", dsl)
        }
        "ensemble://project/lore" => {
            let text = handler
                .with_project(|proj| {
                    let lore = &proj.lore;
                    serde_json::to_string_pretty(&json!({
                        "entities": lore.entities,
                        "historyEvents": lore.history_events,
                        "conflicts": lore.conflicts,
                        "resolvedConflicts": lore.resolved_conflicts,
                        "plans": lore.plans,
                        "references": lore.references,
                    }))
                    .unwrap_or_else(|_| "{}".to_string())
                })
                .unwrap_or_else(|| {
                    json!({ "error": "No project is currently open in Ensemble." }).to_string()
                });
            ("application/json", text)
        }
        "ensemble://project/metadata.xml" => {
            let xml = handler
                .with_project(generate_metadata_xml)
                .unwrap_or_default();
            ("application/xml", xml)
        }
        "ensemble://guide/co-authoring" => (
            "text/markdown",
            compiled_legacy_guide_markdown_for_root(&McpAgentInstaller::local_skills_root()),
        ),
        other => {
            if other.starts_with("ensemble://guide/")
                || other.starts_with("ensemble://skills/community/")
            {
                match resolve_skill_for_mcp(&McpAgentInstaller::local_skills_root(), other) {
                    Ok(resolved) => ("text/markdown", resolved.markdown),
                    Err(msg) => {
                        let lower = msg.to_ascii_lowercase();
                        if lower.contains("disabled") || lower.contains("security") {
                            return Err(McpError::invalid_request(msg, None));
                        }
                        return Err(McpError::resource_not_found(msg, None));
                    }
                }
            } else {
                return Err(McpError::resource_not_found(
                    format!("Resource not found: {}", trimmed),
                    None,
                ));
            }
        }
    };

    Ok(ReadResourceResult::new(vec![
        ResourceContents::TextResourceContents {
            uri: trimmed.to_string(),
            mime_type: Some(mime_type.to_string()),
            text,
            meta: None,
        },
    ]))
}
