use crate::{
    archive::MAX_ARCHIVE_ENTRY_BYTES, diff::DiffUtil, lore::LoreManager, Ao3Project, Chapter,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
};

mod legacy;

// History, AO3 publishing links, plugin files, and private agent data stay with
// the open project. A story never contains another copy of its own history.
#[derive(Serialize, Deserialize)]
struct Story {
    version: u8,
    title: String,
    author: String,
    rating: String,
    archive_warnings: Vec<String>,
    categories: Vec<String>,
    fandoms: Vec<String>,
    relationships: Vec<String>,
    characters: Vec<String>,
    tags: Vec<String>,
    work_skin_css: String,
    lore: LoreManager,
    chapters: Vec<Chapter>,
    active: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestorePreview {
    pub revision: String,
    pub chapters_only: bool,
    pub diff_text: String,
}

impl Story {
    fn capture(project: &Ao3Project) -> Result<Self, String> {
        let mut chapters = project.chapters.clone();
        for ch in &mut chapters {
            if ch.unloaded {
                ch.html = ch.try_html_for_save().map_err(|_| {
                    "Cannot read an offloaded chapter. Restore its cache before continuing."
                })?;
                ch.unloaded = false;
            }
        }
        Ok(Self {
            version: 1,
            title: project.title.clone(),
            author: project.author.clone(),
            rating: project.rating.clone(),
            archive_warnings: project.archive_warnings.clone(),
            categories: project.categories.clone(),
            fandoms: project.fandoms.clone(),
            relationships: project.relationships.clone(),
            characters: project.characters.clone(),
            tags: project.tags.clone(),
            work_skin_css: project.work_skin_css.clone(),
            lore: project.lore.clone(),
            chapters,
            active: project.active_chapter_index,
        })
    }

    fn decode(data: &[u8]) -> Result<Self, String> {
        let invalid = "Snapshot data is incomplete or unsupported.";
        let mut decoder = zstd::Decoder::new(data).map_err(|_| invalid)?;
        decoder.window_log_max(26).map_err(|_| invalid)?;
        let mut raw = Vec::new();
        decoder
            .take(MAX_ARCHIVE_ENTRY_BYTES as u64 + 1)
            .read_to_end(&mut raw)
            .map_err(|_| invalid)?;
        if raw.len() > MAX_ARCHIVE_ENTRY_BYTES {
            return Err(invalid.into());
        }
        let story: Self = serde_json::from_slice(&raw).map_err(|_| invalid)?;
        let mut ids = BTreeSet::new();
        if story.version != 1
            || story.chapters.is_empty()
            || story.chapters.iter().any(|ch| !ids.insert(ch.id))
        {
            return Err(invalid.into());
        }
        Ok(story)
    }

    fn install(self, project: &mut Ao3Project) {
        project.title = self.title;
        project.author = self.author;
        project.rating = self.rating;
        project.archive_warnings = self.archive_warnings;
        project.categories = self.categories;
        project.fandoms = self.fandoms;
        project.relationships = self.relationships;
        project.characters = self.characters;
        project.tags = self.tags;
        project.work_skin_css = self.work_skin_css;
        project.lore = self.lore;
        project.chapters = self.chapters;
        project.active_chapter_index = self.active.min(project.chapters.len().saturating_sub(1));
    }
}

impl Ao3Project {
    pub(crate) fn encode_story(&self) -> Result<Vec<u8>, String> {
        let raw = serde_json::to_vec(&Story::capture(self)?).map_err(|e| e.to_string())?;
        if raw.len() > MAX_ARCHIVE_ENTRY_BYTES {
            return Err("Story is too large for a checkpoint.".into());
        }
        zstd::encode_all(raw.as_slice(), 1).map_err(|e| e.to_string())
    }

    fn snapshot_story(&self, hash: &str) -> Result<(Story, bool), String> {
        if !self
            .history_log
            .lines()
            .any(|line| line.strip_prefix("commit ") == Some(hash))
        {
            return Err("Snapshot no longer exists in this project.".into());
        }
        if let Some(data) = self.snapshot_stories.get(hash) {
            return Story::decode(data).map(|story| (story, false));
        }
        let chapters = legacy::reconstruct(self, hash)
            .ok_or("This snapshot has an incomplete history. Its diff is still available.")?;
        let mut story = Story::capture(self)?;
        story.chapters = chapters;
        Ok((story, true))
    }

    pub fn snapshot_state(&self, hash: &str) -> Result<BTreeMap<String, String>, String> {
        if !self.snapshot_stories.contains_key(hash) {
            return Err(
                "Full comparison requires a complete snapshot. Check its saved diff instead."
                    .into(),
            );
        }
        let (story, _) = self.snapshot_story(hash)?;
        let mut project = Self::new();
        story.install(&mut project);
        Ok(project.current_project_state())
    }

    pub(crate) fn rebuild_snapshot_baseline(&mut self) {
        let head = self.latest_commit_hash();
        self.last_snapshot_state = self
            .snapshot_state(&head)
            .unwrap_or_else(|_| self.current_project_state());
    }

    fn planned_restore(&self, hash: &str) -> Result<(RestorePreview, Story), String> {
        let (story, chapters_only) = self.snapshot_story(hash)?;
        let mut draft = Self::new();
        let mut fingerprint = Sha256::new();
        fingerprint.update(self.latest_commit_hash());
        fingerprint.update(hash);
        fingerprint.update(self.created_date.to_rfc3339());
        if let Some(data) = self.snapshot_stories.get(hash) {
            fingerprint.update(data);
        }
        fingerprint.update(self.encode_story()?);
        story.install(&mut draft);
        let next = draft.current_project_state();
        let diff_text = DiffUtil::create_project_diff(&self.current_project_state(), &next, 3);
        fingerprint.update(diff_text.as_bytes());
        let preview = RestorePreview {
            revision: format!("{:x}", fingerprint.finalize()),
            chapters_only,
            diff_text,
        };
        Ok((preview, Story::capture(&draft)?))
    }

    pub fn preview_restore(&self, hash: &str) -> Result<RestorePreview, String> {
        self.planned_restore(hash).map(|(preview, _)| preview)
    }

    pub fn restore_snapshot(&mut self, hash: &str, revision: &str) -> Result<String, String> {
        let (preview, story) = self.planned_restore(hash)?;
        if preview.revision != revision {
            return Err("The draft changed. Review the restore again.".into());
        }
        if preview.diff_text.is_empty() {
            return Err("The draft already matches this snapshot.".into());
        }
        // Prepare both records before changing the live draft or any chapter cache.
        let mut next = self.clone();
        let author = self.author.clone();
        if self
            .snapshot_stories
            .get(&self.latest_commit_hash())
            .is_none_or(|data| Story::decode(data).is_err())
            || self.last_snapshot_state != self.current_project_state()
        {
            next.try_append_history_commit(&author, &format!("Backup before restoring {hash}"))?;
        }
        story.install(&mut next);
        for (index, chapter) in next.chapters.iter_mut().enumerate() {
            chapter.order = index as i32;
            chapter.dirty_chapter = true;
            chapter.cached_byte_len = chapter.html.len();
            chapter.cached_word_count = None;
        }
        let id = next.try_append_history_commit(&author, &format!("Restored snapshot {hash}"))?;
        next.mark_dirty_by("user");
        *self = next;
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ProjectSaveFormat, ProjectSaveOptions, ProjectSerializer, ZstdArchive};

    #[test]
    fn direct_restore_round_trips_without_erasing_later_work() -> Result<(), String> {
        let root = tempfile::tempdir().unwrap();
        for format in [ProjectSaveFormat::Ao3Proj, ProjectSaveFormat::Eff] {
            for use_zstd in [true, false] {
                let path = root.path().join("draft.ao3proj");
                let copy = root.path().join("shared.ao3proj");
                let options = ProjectSaveOptions { use_zstd, format };
                let mut p = Ao3Project::new();
                p.author = "A".into();
                p.title = "Opening".into();
                p.tags = vec!["comma, inside".into(), "two".into()];
                p.work_skin_css = "#workskin { color: red; }".into();
                p.chapters[0].set_html_modified("初稿\nwith a second line".into());
                p.chapters.push(Chapter::new("Another", 1));
                p.active_chapter_index = 1;
                let original_id = p.chapters[0].id;
                let opening = p.try_append_history_commit("A", "First")?;
                for i in 0..6 {
                    p.chapters[0].set_html_modified(format!("draft {i}"));
                    p.try_append_history_commit("A", "Intermediate")?;
                }
                p.chapters.remove(0);
                p.title = "Uncommitted".into();
                p.tags.clear();
                p.work_skin_css.clear();
                p.ao3_work_url = "https://archiveofourown.org/works/1".into();
                p.active_chapter_index = 0;
                ProjectSerializer::save_with_options(&path, &p, options)?;
                std::fs::copy(&path, &copy).unwrap();
                let mut loaded = Ao3Project::new();
                ProjectSerializer::load(&copy, &mut loaded)?;
                assert_ne!(loaded.last_snapshot_state, loaded.current_project_state());
                let preview = loaded.preview_restore(&opening)?;
                assert!(!preview.chapters_only);
                assert!(preview.diff_text.contains("初稿"));
                let previous = loaded.snapshot_diffs.len();
                let old_url = loaded.ao3_work_url.clone();
                let restored = loaded.restore_snapshot(&opening, &preview.revision)?;
                assert_eq!(loaded.ao3_work_url, old_url);
                assert_eq!(loaded.title, "Opening");
                assert_eq!(loaded.tags, ["comma, inside", "two"]);
                assert_eq!(loaded.chapters.len(), 2);
                assert_eq!(loaded.chapters[0].id, original_id);
                assert_eq!(loaded.active_chapter_index, 1);
                assert!(loaded.dirty);
                assert!(loaded.work_skin_css.contains("red"));
                assert_eq!(loaded.snapshot_diffs.len(), previous + 2);
                assert_eq!(loaded.latest_commit_hash(), restored);
                let backup = loaded
                    .history_log
                    .lines()
                    .filter_map(|s| s.strip_prefix("commit "))
                    .nth(1)
                    .unwrap()
                    .to_string();
                assert!(loaded.snapshot_diff(&backup).contains("Uncommitted"));
                ProjectSerializer::save_with_options(&copy, &loaded, options)?;
                ProjectSerializer::load(&copy, &mut loaded)?;
                let preview = loaded.preview_restore(&backup)?;
                loaded.restore_snapshot(&backup, &preview.revision)?;
                assert_eq!(loaded.title, "Uncommitted");
                assert_eq!(loaded.chapters.len(), 1);
                assert_eq!(loaded.snapshot_diffs.len(), previous + 3);
                assert!(loaded.snapshot_diffs.contains_key(&restored));
            }
        }
        Ok(())
    }

    #[test]
    fn failed_or_stale_previews_leave_the_draft_and_history_untouched() {
        let mut p = Ao3Project::new();
        let id = p.latest_commit_hash();
        p.title = "new".into();
        let preview = p.preview_restore(&id).unwrap();
        p.title = "newer".into();
        assert!(p.restore_snapshot(&id, &preview.revision).is_err());
        assert!(p.preview_restore(&id[..6]).is_err());
        p.snapshot_stories.insert(id.clone(), vec![0, 1, 2].into());
        assert!(p.preview_restore(&id).is_err());
        p.snapshot_stories.clear();
        assert!(p.preview_restore(&id).is_err());
        assert_eq!(p.title, "newer");
        assert_eq!(p.snapshot_diffs.len(), 1);
    }

    #[test]
    fn captures_offloaded_chapters_and_requires_readable_buffers() -> Result<(), String> {
        let mut p = Ao3Project::new();
        p.chapters[0].set_html_modified("offloaded draft".into());
        p.chapters[0].unload_from_memory();
        assert!(p.chapters[0].unloaded);
        let id = p.try_append_history_commit("Author", "First")?;
        p.chapters[0].remove_cache_files();
        p.chapters[0].ensure_loaded();
        assert!(p.try_append_history_commit("Author", "Second").is_err());
        assert!(p.preview_restore(&id).is_err());
        assert_eq!(p.latest_commit_hash(), id);
        p.chapters[0].set_html_modified("new".into());
        let preview = p.preview_restore(&id)?;
        p.restore_snapshot(&id, &preview.revision)?;
        assert_eq!(p.chapters[0].html, "offloaded draft");
        Ok(())
    }

    #[test]
    fn restores_lore_and_distinct_tags_without_intermediate_diffs() -> Result<(), String> {
        let mut p = Ao3Project::new();
        p.tags = vec!["one, two".into()];
        p.lore.default_graph.title = "Original lore".into();
        let original = p.try_append_history_commit("A", "Opening")?;
        p.snapshot_diffs.clear();
        p.tags = vec!["one".into(), "two".into()];
        let preview = p.preview_restore(&original)?;
        assert!(preview.diff_text.contains("Tags:"));
        p.lore.default_graph.title = "Revised lore".into();
        assert!(p.restore_snapshot(&original, &preview.revision).is_err());
        let preview = p.preview_restore(&original)?;
        p.restore_snapshot(&original, &preview.revision)?;
        assert_eq!(p.tags, ["one, two"]);
        assert_eq!(p.lore.default_graph.title, "Original lore");
        Ok(())
    }

    #[test]
    fn old_diffs_rebuild_chapters_and_reject_broken_history() -> Result<(), String> {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("legacy.ao3proj");
        let mut p = Ao3Project::new();
        let first = p.latest_commit_hash();
        p.chapters[0].set_html_modified((0..30).map(|i| format!("line {i}\n")).collect());
        p.chapters.push(Chapter::new("Title (2)", 1));
        p.try_append_history_commit("A", "one")?;
        let exact = p.chapters[0]
            .html
            .replace("line 1\n", "new\n")
            .replace("line 26\n", "end\n");
        p.chapters[0].set_html_modified(exact.clone());
        p.chapters[1].title = "Changed".into();
        let second = p.try_append_history_commit("A", "two")?;
        p.title = "Live metadata".into();
        p.chapters.clear();
        p.chapters.push(Chapter::new("Live", 0));
        p.try_append_history_commit("A", "three")?;
        ProjectSerializer::save(&path, &p)?;
        let mut entries = ZstdArchive::decompress_archive(&path)?;
        entries.retain(|key, _| !key.ends_with(".story"));
        for (name, value) in &mut entries {
            if name.ends_with(".diff") {
                *value = String::from_utf8_lossy(value)
                    .replace("# Format:   story-v1\n", "")
                    .into_bytes();
            }
        }
        ZstdArchive::compress_archive(&path, &entries)?;
        ProjectSerializer::load(&path, &mut p)?;
        let preview = p.preview_restore(&second)?;
        assert!(preview.chapters_only);
        p.restore_snapshot(&second, &preview.revision)?;
        assert_eq!(p.title, "Live metadata");
        assert_eq!(p.chapters[0].html, exact);
        assert_eq!(p.chapters[1].title, "Changed");
        p.snapshot_diffs.remove(&first);
        assert!(p.preview_restore(&second).is_err());
        Ok(())
    }
}
