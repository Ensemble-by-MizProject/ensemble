use crate::activity::AgentActivityEvent;
use chrono::Utc;
use ensemble_core::chapter::Chapter;
use ensemble_core::diff::DiffUtil;
use ensemble_core::project::Ao3Project;
use quick_xml::events::{BytesDecl, BytesEnd, BytesStart, BytesText, Event};
use quick_xml::Writer;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use similar::TextDiff;
use std::collections::BTreeMap;
use std::io::Cursor;

pub const MAX_HISTORY_DETAIL_CHARS: usize = 512;

#[derive(Default)]
pub struct McpWorkspaceState {
    pub project: Option<Ao3Project>,
    pub activity_events: Vec<AgentActivityEvent>,
}

#[derive(Debug, Clone)]
pub struct ChapterWriteOutcome {
    pub chapter_index: usize,
    pub title: String,
    pub old_words: i32,
    pub new_words: i32,
    pub word_delta: i32,
    pub revision: String,
    pub has_unsaved_edits: bool,
}

/// Returns a chapter's HTML safely without forcing offloaded chapters to stay in RAM.
pub fn chapter_html(ch: &Chapter) -> String {
    ch.html_for_save()
}

/// Computes a deterministic 16-hex-char content revision tag for optimistic concurrency checks.
pub fn chapter_revision(ch: &Chapter) -> String {
    let html = ch.html_for_save();
    let mut hasher = Sha256::new();
    hasher.update(ch.title.as_bytes());
    hasher.update(b"\n");
    hasher.update(html.as_bytes());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(16);
    for b in &digest[..8] {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

/// Validates an optional `expectedRevision` against a chapter's current content hash.
pub fn check_chapter_revision(
    ch: &Chapter,
    expected: Option<&str>,
    require_revision: bool,
) -> Result<String, String> {
    let current = chapter_revision(ch);
    match expected.map(str::trim).filter(|s| !s.is_empty()) {
        Some(exp) if exp != current => Err(format!(
            "Chapter revision conflict: expected '{}', current is '{}'. Re-read the chapter with get_chapter before applying edits.",
            exp, current
        )),
        None if require_revision => Err(format!(
            "Missing required 'expectedRevision' (current chapter revision is '{}'). Read the chapter with get_chapter first and pass expectedRevision.",
            current
        )),
        _ => Ok(current),
    }
}

/// Writes chapter HTML safely across both loaded and disk-offloaded chapters.
/// Inactive chapters are re-offloaded to their dirty autosave cache after modification.
pub fn write_chapter_html(
    proj: &mut Ao3Project,
    idx: usize,
    new_html: String,
    new_title: Option<&str>,
) -> Result<ChapterWriteOutcome, String> {
    let active_idx = proj.active_chapter_index;
    let chapter_count = proj.chapters.len();
    let ch = proj
        .chapters
        .get_mut(idx)
        .ok_or_else(|| format!("Invalid chapterIndex {}. Project has {} chapter(s).", idx, chapter_count))?;

    let had_unsaved = ch.dirty_chapter;
    let old_words = ch.word_count() as i32;
    ch.set_html_modified(new_html);
    if let Some(t) = new_title.map(str::trim).filter(|s| !s.is_empty()) {
        ch.title = t.to_string();
    }

    let new_words = ch.word_count() as i32;
    let word_delta = new_words - old_words;
    let title = ch.title.clone();
    let revision = chapter_revision(ch);

    if idx != active_idx {
        ch.unload_from_memory();
    }

    Ok(ChapterWriteOutcome {
        chapter_index: idx,
        title,
        old_words,
        new_words,
        word_delta,
        revision,
        has_unsaved_edits: had_unsaved,
    })
}

pub fn total_word_count(proj: &Ao3Project) -> usize {
    proj.chapters.iter().map(|c| c.word_count()).sum()
}

pub fn truncate_detail(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    let prefix: String = s.chars().take(max_chars).collect();
    format!("{}... [truncated, {} chars total]", prefix, s.chars().count())
}

pub fn escape_html_attr(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
pub fn build_safe_image_embed_html(
    raw_url: &str,
    alt: &str,
    title: &str,
    width: i64,
    height: i64,
    alignment: &str,
    wrap_in_link: bool,
) -> Result<(String, String), String> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        return Err("Error: 'url' must not be empty.".to_string());
    }
    let parsed = url::Url::parse(trimmed)
        .map_err(|e| format!("Invalid image URL '{}': {}", trimmed, e))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(
            "Error: 'url' must use http:// or https:// for AO3 compliance.".to_string(),
        );
    }

    let safe_url = escape_html_attr(parsed.as_str());
    let mut img_tag = format!("<img src=\"{}\"", safe_url);
    if !alt.trim().is_empty() {
        img_tag.push_str(&format!(" alt=\"{}\"", escape_html_attr(alt.trim())));
    }
    if !title.trim().is_empty() {
        img_tag.push_str(&format!(" title=\"{}\"", escape_html_attr(title.trim())));
    }
    if width > 0 {
        img_tag.push_str(&format!(" width=\"{}\"", width));
    }
    if height > 0 {
        img_tag.push_str(&format!(" height=\"{}\"", height));
    }
    img_tag.push_str(" />");

    if wrap_in_link {
        img_tag = format!("<a href=\"{}\">{}</a>", safe_url, img_tag);
    }

    let block_tag = match alignment.trim().to_ascii_lowercase().as_str() {
        "center" => format!("<p align=\"center\">{}</p>", img_tag),
        "left" => format!("<p align=\"left\">{}</p>", img_tag),
        "right" => format!("<p align=\"right\">{}</p>", img_tag),
        _ => img_tag,
    };

    Ok((block_tag, parsed.as_str().to_string()))
}

pub fn generate_metadata_xml(proj: &Ao3Project) -> String {
    let mut writer = Writer::new_with_indent(Cursor::new(Vec::new()), b' ', 2);
    let _ = writer.write_event(Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), None)));
    let _ = writer.write_event(Event::Start(BytesStart::new("ao3-project")));

    write_xml_text(&mut writer, "title", &proj.title);
    write_xml_text(&mut writer, "author", &proj.author);
    write_xml_text(&mut writer, "rating", &proj.rating);
    write_xml_list(&mut writer, "archiveWarnings", "warning", &proj.archive_warnings);
    write_xml_list(&mut writer, "categories", "category", &proj.categories);
    write_xml_list(&mut writer, "fandoms", "fandom", &proj.fandoms);
    write_xml_list(&mut writer, "relationships", "relationship", &proj.relationships);
    write_xml_list(&mut writer, "characters", "character", &proj.characters);
    write_xml_list(&mut writer, "tags", "tag", &proj.tags);

    let _ = writer.write_event(Event::End(BytesEnd::new("ao3-project")));
    String::from_utf8(writer.into_inner().into_inner()).unwrap_or_default()
}

fn write_xml_text(writer: &mut Writer<Cursor<Vec<u8>>>, tag: &str, text: &str) {
    let _ = writer.write_event(Event::Start(BytesStart::new(tag)));
    let _ = writer.write_event(Event::Text(BytesText::new(text)));
    let _ = writer.write_event(Event::End(BytesEnd::new(tag)));
}

fn write_xml_list(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    wrapper: &str,
    item_tag: &str,
    items: &[String],
) {
    let _ = writer.write_event(Event::Start(BytesStart::new(wrapper)));
    for item in items {
        write_xml_text(writer, item_tag, item);
    }
    let _ = writer.write_event(Event::End(BytesEnd::new(wrapper)));
}

pub fn build_unified_preview(
    label: &str,
    old_text: &str,
    new_text: &str,
    max_lines: usize,
) -> String {
    if old_text == new_text {
        return format!("No content changes in {}.", label);
    }
    let diff = TextDiff::from_lines(old_text, new_text);
    let rendered = diff
        .unified_diff()
        .context_radius(2)
        .header(&format!("before/{}", label), &format!("after/{}", label))
        .to_string();
    let lines: Vec<&str> = rendered.lines().collect();
    if lines.len() <= max_lines {
        rendered
    } else {
        let mut head = lines[..max_lines].join("\n");
        head.push_str(&format!("\n... ({} more lines)", lines.len() - max_lines));
        head
    }
}

pub fn parse_history_commits(proj: &Ao3Project) -> Vec<Value> {
    let mut commits = Vec::new();
    for block in proj.history_log.split("\ncommit ") {
        let trimmed = block.trim();
        if trimmed.is_empty() {
            continue;
        }
        let normalized = trimmed.strip_prefix("commit ").unwrap_or(trimmed);
        let mut lines = normalized.lines();
        let id = lines.next().unwrap_or("").trim().to_string();
        if id.is_empty() {
            continue;
        }
        let mut author = String::new();
        let mut timestamp = String::new();
        let mut msg_lines = Vec::new();
        for line in lines {
            if let Some(a) = line.strip_prefix("Author:") {
                author = a.trim().to_string();
            } else if let Some(d) = line.strip_prefix("Date:") {
                timestamp = d.trim().to_string();
            } else if !line.trim().is_empty() {
                msg_lines.push(line.trim());
            }
        }
        commits.push(json!({
            "id": id,
            "author": author,
            "timestamp": timestamp,
            "message": msg_lines.join(" "),
            "hasSnapshot": proj.snapshot_diffs.contains_key(&id)
        }));
    }
    commits
}

pub fn compute_snapshot_diff(
    proj: &Ao3Project,
    commit_id: &str,
    base_commit_id: Option<&str>,
) -> Result<Value, String> {
    let raw_diff = match base_commit_id.map(str::trim).filter(|s| !s.is_empty()) {
        None => {
            let d = proj.snapshot_diff(commit_id);
            if d.is_empty() {
                return Err(format!("Commit '{}' not found in project history.", commit_id));
            }
            d
        }
        Some(base) if base.eq_ignore_ascii_case("live") || base.eq_ignore_ascii_case("working") => {
            if !proj.snapshot_diffs.contains_key(commit_id) {
                return Err(format!("Commit '{}' not found in project history.", commit_id));
            }
            let live_state = proj.current_project_state();
            if commit_id == proj.latest_commit_hash() {
                let d = DiffUtil::create_project_diff(&proj.last_snapshot_state, &live_state, 3);
                if d.is_empty() {
                    "# No changes between latest snapshot and live working state.\n".to_string()
                } else {
                    d
                }
            } else {
                proj.snapshot_diff(commit_id)
            }
        }
        Some(base) => {
            if !proj.snapshot_diffs.contains_key(commit_id) {
                return Err(format!("Commit '{}' not found in project history.", commit_id));
            }
            if !proj.snapshot_diffs.contains_key(base) {
                return Err(format!(
                    "Base commit '{}' not found in project history.",
                    base
                ));
            }
            if base == commit_id {
                "# Identical commits: no diff.\n".to_string()
            } else {
                // history_log stores newest commits first; reverse to chronological order.
                let chronological: Vec<String> = parse_history_commits(proj)
                    .into_iter()
                    .filter_map(|v| v.get("id").and_then(|s| s.as_str()).map(String::from))
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect();

                let base_pos = chronological.iter().position(|id| id == base);
                let target_pos = chronological.iter().position(|id| id == commit_id);

                match (base_pos, target_pos) {
                    (Some(b), Some(t)) if b < t => {
                        let mut combined = String::new();
                        for id in &chronological[(b + 1)..=t] {
                            let d = proj.snapshot_diff(id);
                            if !d.is_empty() {
                                combined.push_str(&d);
                                if !combined.ends_with('\n') {
                                    combined.push('\n');
                                }
                            }
                        }
                        combined
                    }
                    _ => proj.snapshot_diff(commit_id),
                }
            }
        }
    };

    let mut added = 0usize;
    let mut removed = 0usize;
    for line in raw_diff.lines() {
        if line.starts_with('+') && !line.starts_with("+++") {
            added += 1;
        } else if line.starts_with('-') && !line.starts_with("---") {
            removed += 1;
        }
    }

    let file_sections = split_diff_sections(&raw_diff);
    let mut chapter_diffs = Vec::new();
    for (file_path, section_text) in &file_sections {
        if let Some(ch_part) = file_path.strip_prefix("chapters/") {
            let idx_guess = ch_part
                .split('_')
                .next()
                .and_then(|num| num.parse::<usize>().ok())
                .map(|one_based| one_based.saturating_sub(1));
            let title = idx_guess
                .and_then(|i| proj.chapters.get(i))
                .map(|c| c.title.clone())
                .unwrap_or_else(|| ch_part.to_string());
            chapter_diffs.push(json!({
                "chapterIndex": idx_guess,
                "file": file_path,
                "title": title,
                "status": "modified",
                "unifiedDiff": section_text
            }));
        }
    }

    Ok(json!({
        "commitId": commit_id,
        "baseCommitId": base_commit_id,
        "rawDiff": raw_diff,
        "chapterDiffs": chapter_diffs,
        "workSkinChanged": file_sections.contains_key("stylesheet/workskin.css"),
        "metadataChanged": file_sections.contains_key("metadata.txt"),
        "summary": {
            "addedLines": added,
            "removedLines": removed
        }
    }))
}

fn split_diff_sections(raw_diff: &str) -> BTreeMap<String, String> {
    let mut sections: BTreeMap<String, String> = BTreeMap::new();
    let mut current_key: Option<String> = None;
    let mut current_buf = String::new();

    for line in raw_diff.lines() {
        if let Some(rest) = line.strip_prefix("--- a/") {
            if let Some(prev_key) = current_key.take() {
                sections
                    .entry(prev_key)
                    .and_modify(|existing| {
                        existing.push('\n');
                        existing.push_str(&current_buf);
                    })
                    .or_insert_with(|| std::mem::take(&mut current_buf));
            }
            current_key = Some(rest.trim().to_string());
            current_buf.clear();
            current_buf.push_str(line);
            current_buf.push('\n');
        } else if line.starts_with('#') && current_key.is_none() {
            continue;
        } else if current_key.is_some() {
            current_buf.push_str(line);
            current_buf.push('\n');
        }
    }

    if let Some(last_key) = current_key {
        sections
            .entry(last_key)
            .and_modify(|existing| {
                existing.push('\n');
                existing.push_str(&current_buf);
            })
            .or_insert(current_buf);
    }

    sections
}

/// Ensures an internal auto-snapshot is created before a destructive MCP mutation.
pub fn record_pre_mutation_snapshot(proj: &mut Ao3Project, actor: &str, reason: &str) -> String {
    let msg = format!("Auto-snapshot before {}: {}", actor, reason);
    proj.append_history_commit(actor, &msg)
}

/// Captures a baseline snapshot before an automated MCP write when auto-snapshotting is enabled.
pub fn prepare_auto_snapshot(
    proj: &mut Ao3Project,
    enabled: bool,
    actor: &str,
    reason: &str,
) -> Option<String> {
    if !enabled {
        return None;
    }
    let actor_label = format!("MCP ({})", actor);
    proj.ensure_pre_automation_baseline(&actor_label, reason)
}

/// Captures a post-change snapshot after an automated MCP write when auto-snapshotting is enabled.
pub fn commit_auto_snapshot(
    proj: &mut Ao3Project,
    enabled: bool,
    actor: &str,
    summary: &str,
) -> Option<String> {
    if !enabled {
        return None;
    }
    let actor_tag = format!("MCP ({})", actor);
    let msg = format!("[Auto · MCP] {}: {}", actor, summary);
    proj.commit_post_automation_snapshot(&actor_tag, &msg)
}

pub fn normalize_agentic_filename(file: &str) -> String {
    let cleaned = ensemble_core::agentic::AgenticData::sanitize_path(file.trim());
    let key_norm = cleaned
        .trim_end_matches(".md")
        .trim_end_matches(".txt")
        .to_ascii_lowercase();
    match key_norm.as_str() {
        "instructions" => "instructions.md".to_string(),
        "style_guide" | "styleguide" => "style_guide.md".to_string(),
        "outline" => "outline.md".to_string(),
        "character_notes" | "characternotes" => "character_notes.md".to_string(),
        "research" => "research.md".to_string(),
        _ => cleaned,
    }
}

pub fn default_new_project_title_or_now(proj: &mut Ao3Project) {
    proj.modified_date = Utc::now();
}
