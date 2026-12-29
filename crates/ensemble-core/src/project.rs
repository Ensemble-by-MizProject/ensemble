use crate::agentic::AgenticData;
use crate::chapter::Chapter;
use crate::diff::DiffUtil;
use crate::lore::LoreManager;
use chrono::{DateTime, Utc};
use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::BTreeMap;
use uuid::Uuid;

static COMMIT_HASH_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"commit ([0-9a-fA-F\-]+)").unwrap());
static NON_ALNUM_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[^a-zA-Z0-9_]").unwrap());

pub const DEFAULT_WORK_SKIN_CSS: &str =
    include_str!("../../../resources/default-work-skin.css");

const LEGACY_INDENTED_WORK_SKIN_CSS: &str = "/* Default work skin \u{2014} readable typography baseline */\n#chapter-content {\n  max-width: 45em;\n}\n\n#chapter-content p {\n  margin: 0 0 1em 0;\n  text-indent: 1.5em;\n}\n\n#chapter-content p:first-child,\n#chapter-content h1 + p,\n#chapter-content h2 + p,\n#chapter-content h3 + p,\n#chapter-content h4 + p,\n#chapter-content h5 + p,\n#chapter-content h6 + p,\n#chapter-content blockquote + p,\n#chapter-content hr + p {\n  text-indent: 0;\n}\n\n#chapter-content h1, #chapter-content h2, #chapter-content h3,\n#chapter-content h4, #chapter-content h5, #chapter-content h6 {\n  font-family: \"Lucida Grande\", \"Lucida Sans Unicode\", Helvetica, Arial, sans-serif;\n  margin: 1.5em 0 0.5em 0;\n}\n\n#chapter-content em {\n  font-style: italic;\n}\n\n#chapter-content strong {\n  font-weight: bold;\n}";

/// Upgrades only the exact unmodified legacy default Work Skin CSS that injected
/// `text-indent: 1.5em` on paragraphs; leaves any author-customized stylesheet untouched.
pub fn migrate_legacy_default_work_skin_css(css: &str) -> String {
    let normalized = css.replace("\r\n", "\n").replace('\r', "\n");
    if normalized.trim() == LEGACY_INDENTED_WORK_SKIN_CSS.trim() {
        DEFAULT_WORK_SKIN_CSS.to_string()
    } else {
        css.to_string()
    }
}

#[derive(Debug, Clone)]
pub struct Ao3Project {
    pub title: String,
    pub author: String,
    pub rating: String,
    pub archive_warnings: Vec<String>,
    pub categories: Vec<String>,
    pub fandoms: Vec<String>,
    pub relationships: Vec<String>,
    pub characters: Vec<String>,
    pub tags: Vec<String>,
    pub created_date: DateTime<Utc>,
    pub modified_date: DateTime<Utc>,
    pub last_modified_by: String,
    pub last_modified_at: Option<DateTime<Utc>>,
    pub history_log: String,
    pub snapshot_diffs: BTreeMap<String, String>,
    pub(crate) snapshot_stories: BTreeMap<String, std::sync::Arc<[u8]>>,
    pub last_snapshot_state: BTreeMap<String, String>,
    pub work_skin_css: String,
    pub agentic_data: AgenticData,
    pub lore: LoreManager,
    pub plugin_assets: BTreeMap<String, Vec<u8>>,
    pub chapters: Vec<Chapter>,
    pub active_chapter_index: usize,
    pub dirty: bool,
    pub is_legacy_format: bool,
    pub file_path: String,
    pub ao3_work_url: String,
}

impl Default for Ao3Project {
    fn default() -> Self {
        Self::new()
    }
}

impl Ao3Project {
    pub fn new() -> Self {
        let now = Utc::now();
        let mut p = Self {
            title: "Untitled Work".to_string(),
            author: "Anonymous".to_string(),
            rating: "Not Rated".to_string(),
            archive_warnings: Vec::new(),
            categories: Vec::new(),
            fandoms: Vec::new(),
            relationships: Vec::new(),
            characters: Vec::new(),
            tags: Vec::new(),
            created_date: now,
            modified_date: now,
            last_modified_by: String::new(),
            last_modified_at: None,
            history_log: String::new(),
            snapshot_diffs: BTreeMap::new(),
            snapshot_stories: BTreeMap::new(),
            last_snapshot_state: BTreeMap::new(),
            work_skin_css: DEFAULT_WORK_SKIN_CSS.to_string(),
            agentic_data: AgenticData::new(),
            lore: LoreManager::new(),
            plugin_assets: BTreeMap::new(),
            chapters: Vec::new(),
            active_chapter_index: 0,
            dirty: false,
            is_legacy_format: false,
            file_path: String::new(),
            ao3_work_url: String::new(),
        };
        p.reset_to_new();
        p
    }

    pub fn reset_to_new(&mut self) {
        let now = Utc::now();
        self.title = "Untitled Work".to_string();
        self.author = "Anonymous".to_string();
        self.rating = "Not Rated".to_string();
        self.archive_warnings.clear();
        self.categories.clear();
        self.fandoms.clear();
        self.relationships.clear();
        self.characters.clear();
        self.tags.clear();
        self.created_date = now;
        self.modified_date = now;
        self.last_modified_by.clear();
        self.last_modified_at = None;
        self.history_log.clear();
        self.snapshot_diffs.clear();
        self.snapshot_stories.clear();
        self.last_snapshot_state.clear();
        self.file_path.clear();
        self.ao3_work_url.clear();
        self.dirty = false;
        self.is_legacy_format = false;
        self.active_chapter_index = 0;
        self.chapters.clear();
        self.agentic_data.clear();
        self.lore.clear();
        self.lore.ensure_defaults();
        self.plugin_assets.clear();
        self.work_skin_css = DEFAULT_WORK_SKIN_CSS.to_string();

        let mut ch = Chapter::new("Chapter 1", 0);
        ch.html = "<p></p>".to_string();
        self.chapters.push(ch);

        let author = self.author.clone();
        self.append_history_commit(&author, "Initial project creation");
    }

    pub fn add_character(&mut self, character: &str) {
        if !character.is_empty() && !self.characters.iter().any(|c| c == character) {
            self.characters.push(character.to_string());
        }
    }

    pub fn add_relationship(&mut self, rel: &str) {
        if !rel.is_empty() && !self.relationships.iter().any(|r| r == rel) {
            self.relationships.push(rel.to_string());
        }
    }

    pub fn add_fandom(&mut self, fandom: &str) {
        if !fandom.is_empty() && !self.fandoms.iter().any(|f| f == fandom) {
            self.fandoms.push(fandom.to_string());
        }
    }

    pub fn add_tag(&mut self, tag: &str) {
        if !tag.is_empty() && !self.tags.iter().any(|t| t == tag) {
            self.tags.push(tag.to_string());
        }
    }

    pub const MAX_PLUGIN_ASSET_FILE_BYTES: usize = 16 * 1024 * 1024;
    pub const MAX_PLUGIN_ASSETS_TOTAL_BYTES: usize = 64 * 1024 * 1024;
    pub const MAX_PLUGIN_ASSET_FILENAME_CHARS: usize = 96;

    pub fn validate_plugin_asset_rel_path(plugin_id: &str, filename: &str) -> Result<String, String> {
        let pid = plugin_id.trim();
        if pid.is_empty()
            || pid.len() > 64
            || pid.starts_with('.')
            || !pid
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err(format!("Invalid plugin id for project asset: '{}'", plugin_id));
        }

        let name = filename.trim();
        if name.is_empty()
            || name.len() > Self::MAX_PLUGIN_ASSET_FILENAME_CHARS
            || name.starts_with('.')
            || name == "."
            || name == ".."
            || name.contains("..")
            || name.contains('/')
            || name.contains('\\')
            || name.contains('\0')
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        {
            return Err(format!("Invalid filename for project plugin asset: '{}'", filename));
        }

        Ok(format!("plugin-assets/{}/{}", pid, name))
    }

    pub fn put_plugin_asset(
        &mut self,
        plugin_id: &str,
        filename: &str,
        bytes: Vec<u8>,
    ) -> Result<String, String> {
        let key = Self::validate_plugin_asset_rel_path(plugin_id, filename)?;
        if bytes.len() > Self::MAX_PLUGIN_ASSET_FILE_BYTES {
            return Err(format!(
                "Plugin asset '{}' exceeds per-file limit ({} bytes)",
                filename,
                Self::MAX_PLUGIN_ASSET_FILE_BYTES
            ));
        }
        let existing_len = self.plugin_assets.get(&key).map(Vec::len).unwrap_or(0);
        let current_total: usize = self.plugin_assets.values().map(Vec::len).sum();
        let next_total = current_total
            .saturating_sub(existing_len)
            .checked_add(bytes.len())
            .ok_or_else(|| "Plugin asset size overflow".to_string())?;
        if next_total > Self::MAX_PLUGIN_ASSETS_TOTAL_BYTES {
            return Err(format!(
                "Project plugin assets exceed total quota ({} bytes)",
                Self::MAX_PLUGIN_ASSETS_TOTAL_BYTES
            ));
        }
        self.plugin_assets.insert(key.clone(), bytes);
        Ok(key)
    }

    pub fn remove_plugin_asset(&mut self, plugin_id: &str, filename: &str) -> bool {
        let Ok(key) = Self::validate_plugin_asset_rel_path(plugin_id, filename) else {
            return false;
        };
        self.plugin_assets.remove(&key).is_some()
    }

    pub fn plugin_assets_for(&self, plugin_id: &str) -> BTreeMap<String, Vec<u8>> {
        let prefix = format!("plugin-assets/{}/", plugin_id.trim());
        let mut out = BTreeMap::new();
        for (key, bytes) in &self.plugin_assets {
            if let Some(name) = key.strip_prefix(&prefix) {
                if !name.contains('/') {
                    out.insert(name.to_string(), bytes.clone());
                }
            }
        }
        out
    }

    pub fn active_chapter(&self) -> Option<&Chapter> {
        self.chapters.get(self.active_chapter_index)
    }

    pub fn active_chapter_mut(&mut self) -> Option<&mut Chapter> {
        self.chapters.get_mut(self.active_chapter_index)
    }

    pub fn add_chapter(&mut self, title: &str) {
        let order = self.chapters.len() as i32;
        let chapter_title = if title.is_empty() {
            format!("Chapter {}", self.chapters.len() + 1)
        } else {
            title.to_string()
        };
        self.chapters.push(Chapter::new(chapter_title, order));
        self.active_chapter_index = self.chapters.len() - 1;
        self.dirty = true;
    }

    pub fn remove_chapter(&mut self, index: usize) -> Option<Chapter> {
        if index >= self.chapters.len() {
            return None;
        }
        let ch = self.chapters.remove(index);
        for (i, c) in self.chapters.iter_mut().enumerate() {
            c.order = i as i32;
        }
        if self.chapters.is_empty() {
            self.active_chapter_index = 0;
        } else if self.active_chapter_index >= self.chapters.len() {
            self.active_chapter_index = self.chapters.len() - 1;
        } else if self.active_chapter_index > index {
            self.active_chapter_index -= 1;
        }
        self.dirty = true;
        Some(ch)
    }

    pub fn move_chapter(&mut self, from: usize, to: usize) {
        if from >= self.chapters.len() || to >= self.chapters.len() || from == to {
            return;
        }
        let ch = self.chapters.remove(from);
        self.chapters.insert(to, ch);
        for (i, c) in self.chapters.iter_mut().enumerate() {
            c.order = i as i32;
        }
        if self.active_chapter_index == from {
            self.active_chapter_index = to;
        } else if from < self.active_chapter_index && to >= self.active_chapter_index {
            self.active_chapter_index -= 1;
        } else if from > self.active_chapter_index && to <= self.active_chapter_index {
            self.active_chapter_index += 1;
        }
        self.dirty = true;
    }

    pub fn sort_chapters_by_order(&mut self) {
        self.chapters.sort_by_key(|c| c.order);
    }

    pub fn mark_dirty_by(&mut self, modifier: &str) {
        self.dirty = true;
        self.last_modified_by = if modifier.is_empty() {
            "user".to_string()
        } else {
            modifier.to_string()
        };
        let now = Utc::now();
        self.last_modified_at = Some(now);
        self.modified_date = now;
    }

    pub fn latest_commit_hash(&self) -> String {
        COMMIT_HASH_RE
            .captures(&self.history_log)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().trim().to_string())
            .unwrap_or_default()
    }

    pub fn current_project_state(&self) -> BTreeMap<String, String> {
        let mut state = BTreeMap::new();
        // A single tag containing a comma must remain distinguishable from two tags.
        fn list(items: &[String]) -> String {
            if items.iter().any(|item| item.contains([',', '\n', '"']) || item.is_empty()) {
                return serde_json::to_string(items).unwrap_or_else(|_| items.join(", "));
            }
            items.join(", ")
        }

        let mut meta_text = String::new();
        meta_text.push_str(&format!("Title: {}\n", self.title));
        meta_text.push_str(&format!("Author: {}\n", self.author));
        meta_text.push_str(&format!("Rating: {}\n", self.rating));
        meta_text.push_str(&format!(
            "Archive Warnings: {}\n",
            list(&self.archive_warnings)
        ));
        meta_text.push_str(&format!("Categories: {}\n", list(&self.categories)));
        meta_text.push_str(&format!("Fandoms: {}\n", list(&self.fandoms)));
        meta_text.push_str(&format!(
            "Relationships: {}\n",
            list(&self.relationships)
        ));
        meta_text.push_str(&format!("Characters: {}\n", list(&self.characters)));
        meta_text.push_str(&format!("Tags: {}\n", list(&self.tags)));
        state.insert("metadata.txt".to_string(), meta_text);

        state.insert(
            "stylesheet/workskin.css".to_string(),
            self.work_skin_css.clone(),
        );

        for (i, ch) in self.chapters.iter().enumerate() {
            let simplified = ch.title.split_whitespace().collect::<Vec<_>>().join(" ");
            let safe_title = NON_ALNUM_RE.replace_all(&simplified, "_");
            let ch_key = format!("chapters/{:03}_{}.html", i + 1, safe_title);
            let ch_content = format!("<!-- Title: {} -->\n{}", ch.title, ch.html_for_save());
            state.insert(ch_key, ch_content);
        }

        let default_graph = &self.lore.default_graph;
        if !default_graph.nodes.is_empty()
            || !default_graph.connectors.is_empty()
            || !default_graph.boxes.is_empty()
            || !default_graph.followups.is_empty()
        {
            state.insert("lore/graphs/data.grph".to_string(), default_graph.to_dsl());
        }

        for (name, graph) in &self.lore.named_graphs {
            state.insert(format!("lore/graphs/{}.grph", name), graph.to_dsl());
        }

        if !self.lore.entities.is_empty()
            || !self.lore.history_events.is_empty()
            || !self.lore.conflicts.is_empty()
            || !self.lore.resolved_conflicts.is_empty()
            || !self.lore.plans.is_empty()
            || !self.lore.references.is_empty()
        {
            let lore_snapshot = serde_json::json!({
                "entities": self.lore.entities,
                "historyEvents": self.lore.history_events,
                "conflicts": self.lore.conflicts,
                "resolvedConflicts": self.lore.resolved_conflicts,
                "plans": self.lore.plans,
                "references": self.lore.references,
            });
            if let Ok(pretty) = serde_json::to_string_pretty(&lore_snapshot) {
                state.insert("lore/lore_data.json".to_string(), pretty);
            }
        }

        state
    }

    /// Unloads all chapters except `active_chapter_index` out of memory onto disk cache / autosave.
    pub fn offload_inactive_chapters(&mut self) {
        let active = self.active_chapter_index.min(self.chapters.len().saturating_sub(1));
        for (idx, ch) in self.chapters.iter_mut().enumerate() {
            if idx == active {
                ch.ensure_loaded();
            } else {
                ch.unload_from_memory();
            }
        }
    }

    /// Switches active chapter while unloading the previous chapter out of RAM
    /// (to autosave if unsaved, or clean unload if saved) and loading the target chapter.
    pub fn switch_chapter_with_offload(&mut self, new_index: usize) {
        if self.try_switch_chapter_with_offload(new_index).is_err() {
            log::warn!("Could not switch to chapter {new_index}");
        }
    }

    /// Verify the target before releasing the current chapter so a failed switch can be retried.
    pub fn try_switch_chapter_with_offload(&mut self, new_index: usize) -> Result<(), String> {
        if new_index >= self.chapters.len() {
            return Err(format!(
                "Invalid chapter index {new_index} for a project with {} chapters.",
                self.chapters.len()
            ));
        }
        self.chapters[new_index].load_from_project(&self.file_path)?;
        let prev = self.active_chapter_index;
        if prev != new_index {
            if let Some(prev_ch) = self.chapters.get_mut(prev) {
                prev_ch.unload_from_memory();
            }
        }
        self.active_chapter_index = new_index;
        Ok(())
    }

    pub fn mark_all_chapters_saved(&mut self) {
        self.dirty = false;
        for ch in &mut self.chapters {
            ch.mark_saved();
        }
    }

    /// Removes chapter clean/autosave cache files when closing a project.
    pub fn cleanup_chapter_caches(&self) {
        for ch in &self.chapters {
            ch.remove_cache_files();
        }
    }

    pub fn memory_stats(&self) -> ProjectMemoryStats {
        let mut loaded_chapters = 0usize;
        let mut offloaded_chapters = 0usize;
        let mut autosaved_dirty_chapters = 0usize;
        let mut active_chapter_ram_bytes = 0usize;
        let mut offloaded_disk_bytes = 0usize;

        for ch in &self.chapters {
            if ch.unloaded {
                offloaded_chapters += 1;
                offloaded_disk_bytes += ch.cached_byte_len;
            } else {
                loaded_chapters += 1;
                active_chapter_ram_bytes += ch.html.capacity().max(ch.html.len());
            }
            if ch.dirty_chapter {
                autosaved_dirty_chapters += 1;
            }
        }

        let work_skin_css_bytes = self.work_skin_css.capacity().max(self.work_skin_css.len());
        let mut metadata_and_snapshots_bytes = self.title.len()
            + self.author.len()
            + self.history_log.len();
        for (k, v) in &self.snapshot_stories {
            metadata_and_snapshots_bytes += k.len() + v.len();
        }
        for (k, v) in &self.snapshot_diffs {
            metadata_and_snapshots_bytes += k.len() + v.len();
        }
        for (k, v) in &self.last_snapshot_state {
            metadata_and_snapshots_bytes += k.len() + v.len();
        }

        let lore_and_agentic_bytes = self.agentic_data.total_shared_bytes()
            + self.agentic_data.total_localized_bytes()
            + (self.lore.entities.len() * 256);

        ProjectMemoryStats {
            loaded_chapters,
            offloaded_chapters,
            autosaved_dirty_chapters,
            active_chapter_ram_bytes,
            offloaded_disk_bytes,
            work_skin_css_bytes,
            metadata_and_snapshots_bytes,
            lore_and_agentic_bytes,
        }
    }

    pub fn append_history_commit(&mut self, author: &str, message: &str) -> String {
        self.try_append_history_commit(author, message).unwrap_or_else(|error| {
            log::warn!("Could not record snapshot: {error}");
            String::new()
        })
    }

    pub fn try_append_history_commit(&mut self, author: &str, message: &str) -> Result<String, String> {
        let story = self.encode_story()?;
        let parent_hash = self.latest_commit_hash();
        let full_uuid = Uuid::new_v4().hyphenated().to_string();
        let commit_hash = full_uuid.chars().take(12).collect::<String>();
        let timestamp = Utc::now().to_rfc3339();

        let commit_author = if author.trim().is_empty() {
            let base = if self.author.is_empty() {
                "Anonymous"
            } else {
                &self.author
            };
            DiffUtil::default_author_tag(base)
        } else if !author.contains('@') {
            DiffUtil::default_author_tag(author.trim())
        } else {
            author.trim().to_string()
        };

        let commit_author = commit_author.replace(['\r', '\n'], " ");
        let message = message.replace(['\r', '\n'], " ");
        let current_state = self.current_project_state();
        let diff_body = if self.last_snapshot_state.is_empty() && self.snapshot_diffs.is_empty() {
            let empty_state = BTreeMap::new();
            DiffUtil::create_project_diff(&empty_state, &current_state, 3)
        } else {
            DiffUtil::create_project_diff(&self.last_snapshot_state, &current_state, 3)
        };

        let mut full_diff = String::new();
        full_diff.push_str(&format!("# Snapshot: {}\n", commit_hash));
        if !parent_hash.is_empty() {
            full_diff.push_str(&format!("# Parent:   {}\n", parent_hash));
        }
        full_diff.push_str("# Format:   story-v1\n");
        full_diff.push_str(&format!("# Author:   {}\n", commit_author));
        full_diff.push_str(&format!("# Date:     {}\n", timestamp));
        full_diff.push_str(&format!("# Message:  {}\n\n", message.trim()));
        full_diff.push_str(&diff_body);

        self.snapshot_stories.insert(commit_hash.clone(), story.into());
        self.snapshot_diffs.insert(commit_hash.clone(), full_diff);
        self.last_snapshot_state = current_state;

        let entry = format!(
            "commit {}\nAuthor: {}\nDate:   {}\n\n    {}\n\n",
            commit_hash,
            commit_author,
            timestamp,
            message.trim()
        );
        self.history_log = format!("{}{}", entry, self.history_log);
        Ok(commit_hash)
    }

    pub fn snapshot_diff(&self, hash: &str) -> String {
        self.snapshot_diffs.get(hash).cloned().unwrap_or_default()
    }

    /// Captures a baseline commit before an automated plugin or MCP mutation
    /// only when the current project state differs from the last snapshot.
    pub fn ensure_pre_automation_baseline(
        &mut self,
        actor_label: &str,
        action_summary: &str,
    ) -> Option<String> {
        let current = self.current_project_state();
        if self.last_snapshot_state == current {
            return None;
        }
        let msg = format!("Baseline before {}: {}", actor_label, action_summary);
        self.try_append_history_commit("Baseline", &msg).ok()
    }

    /// Captures a post-mutation commit after an automated plugin or MCP edit
    /// only when the project state actually changed from the last snapshot.
    pub fn commit_post_automation_snapshot(
        &mut self,
        actor: &str,
        message: &str,
    ) -> Option<String> {
        let current = self.current_project_state();
        if self.last_snapshot_state == current {
            return None;
        }
        self.try_append_history_commit(actor, message).ok()
    }
}

#[derive(Debug, Clone, Default)]
pub struct ProjectMemoryStats {
    pub loaded_chapters: usize,
    pub offloaded_chapters: usize,
    pub autosaved_dirty_chapters: usize,
    pub active_chapter_ram_bytes: usize,
    pub offloaded_disk_bytes: usize,
    pub work_skin_css_bytes: usize,
    pub metadata_and_snapshots_bytes: usize,
    pub lore_and_agentic_bytes: usize,
}

#[cfg(test)]
mod chapter_load_tests {
    use super::*;
    use crate::{ProjectSerializer, ZstdArchive};

    #[test]
    fn archive_distinguishes_an_empty_chapter_from_a_missing_file() -> Result<(), String> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("empty.ao3proj");
        let mut project = Ao3Project::new();
        project.chapters[0].set_html_modified(String::new());
        ProjectSerializer::save(&path, &project)?;
        let mut loaded = Ao3Project::new();
        ProjectSerializer::load(&path, &mut loaded)?;
        assert!(loaded.chapters[0].html.is_empty());
        let mut entries = ZstdArchive::decompress_archive(&path)?;
        entries.remove("chapters/chapter_1.html");
        ZstdArchive::compress_archive(&path, &entries)?;
        let error = ProjectSerializer::load(&path, &mut loaded).unwrap_err();
        assert!(error.contains("missing the file for chapter 1"));
        Ok(())
    }

    #[test]
    fn switch_recovers_missing_or_truncated_buffers_by_id_after_reordering() -> Result<(), String> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery.ao3proj");
        let mut project = Ao3Project::new();
        project.chapters[0].set_html_modified("<p>recover these words</p>".into());
        project.add_chapter("Second");
        project.chapters[1].set_html_modified("<p>other chapter</p>".into());
        project.file_path = path.to_string_lossy().into_owned();
        ProjectSerializer::save(&path, &project)?;
        project.mark_all_chapters_saved();
        project.offload_inactive_chapters();
        project.move_chapter(0, 1);
        project.chapters[1].remove_cache_files();
        project.try_switch_chapter_with_offload(1)?;
        assert_eq!(project.chapters[1].html, "<p>recover these words</p>");
        assert!(project.chapters[0].unloaded);
        assert!(!project.chapters[1].dirty_chapter);

        std::fs::write(project.chapters[0].clean_cache_path(), "<p></p>").unwrap();
        project.try_switch_chapter_with_offload(0)?;
        assert_eq!(project.chapters[0].html, "<p>other chapter</p>");
        assert!(project.chapters[1].unloaded);
        project.cleanup_chapter_caches();
        Ok(())
    }

    #[test]
    fn failed_switch_keeps_current_chapter_and_does_not_save_an_older_draft() -> Result<(), String> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("draft.ao3proj");
        let mut project = Ao3Project::new();
        project.chapters[0].set_html_modified("<p>old words</p>".into());
        project.file_path = path.to_string_lossy().into_owned();
        ProjectSerializer::save(&path, &project)?;
        let before = std::fs::read(&path).unwrap();
        project.mark_all_chapters_saved();
        project.chapters[0].set_html_modified("<p>new words</p>".into());
        project.add_chapter("Second");
        project.chapters[1].set_html_modified("<p>current text</p>".into());
        project.offload_inactive_chapters();
        project.chapters[0].remove_cache_files();

        assert!(project.try_switch_chapter_with_offload(0).is_err());
        assert_eq!(project.active_chapter_index, 1);
        assert_eq!(project.chapters[1].html, "<p>current text</p>");
        assert!(project.chapters[0].unloaded && project.chapters[0].dirty_chapter);
        assert!(ProjectSerializer::save(&path, &project).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        std::fs::write(project.chapters[0].autosave_cache_path(), "<p>new words</p>").unwrap();
        project.try_switch_chapter_with_offload(0)?;
        assert_eq!(project.chapters[0].html, "<p>new words</p>");
        project.cleanup_chapter_caches();
        Ok(())
    }
}
