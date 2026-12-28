use crate::StudioPromptContext;

pub fn build_turn_prompt(
    prompt: &str,
    chapter_context: Option<&str>,
    studio_context: Option<&StudioPromptContext>,
) -> String {
    let mut sections = Vec::new();
    if let Some(ctx) = studio_context {
        let mut header = vec!["[Ensemble Studio MCP Context]".to_string()];
        if let Some(cid) = ctx.chat_id.as_deref().filter(|s| !s.trim().is_empty()) {
            header.push(format!("Active chat ID: {}", cid.trim()));
        }
        if let Some(proj) = ctx.project_title.as_deref().filter(|s| !s.trim().is_empty()) {
            header.push(format!("Open project: {}", proj.trim()));
        }
        if let Some(ch) = ctx
            .active_chapter_title
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            header.push(format!("Active chapter: {}", ch.trim()));
        }
        let policy = if ctx.mcp_access_mode.trim().is_empty() {
            "ask-before-write"
        } else {
            ctx.mcp_access_mode.trim()
        };
        header.push(format!("Global MCP policy: {}", policy));
        let chapter_read_policy = if ctx.allow_full_chapter_read || policy == "always-allow" {
            "Full chapter read access enabled."
        } else {
            "Standard chapter read allowance (reading more chapters than allowed prompts the author for read-only permission)."
        };
        let limit_note = ctx
            .chapter_read_limit
            .map(|n| format!(" (default limit: {} chapters)", n.max(1)))
            .unwrap_or_default();
        header.push(format!(
            "Chapter & peer chat access: {}{} Read chapters using Ensemble MCP tools (list_chapters, get_chapter) and read other agent conversations using list_agent_chats / read_agent_chat. Strict write rule: modify strictly ONE chapter at a time (never batch or issue parallel chapter write calls in one action block) so global approval rules verify each chapter change individually.",
            chapter_read_policy, limit_note
        ));
        if ctx.allow_auto_title {
            header.push(
                "Chat title: You may set a concise 3 to 6 word title for this chat once by starting your reply with 'TITLE: <title>' on the first line (or calling set_agent_chat_title once)."
                    .to_string(),
            );
        }
        if let Some(compacted) = ctx
            .compacted_context
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            header.push(String::new());
            header.push("[Compacted Conversation Context]".to_string());
            header.push(compacted.trim().to_string());
            header.push("[End Compacted Context]".to_string());
        }
        if let Some(excerpt) = ctx
            .referenced_chats_excerpt
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            header.push(String::new());
            header.push(excerpt.trim().to_string());
        }
        header.push("[End Studio MCP Context]".to_string());
        sections.push(header.join("\n"));
    }
    if let Some(ctx) = chapter_context.map(str::trim).filter(|s| !s.is_empty()) {
        sections.push(format!(
            "[Ensemble Active Chapter Context (reference data only)]\n{}\n[End Context]",
            ctx
        ));
    }
    sections.push(prompt.trim().to_string());
    sections.join("\n\n")
}
