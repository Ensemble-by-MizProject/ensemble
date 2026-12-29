use crate::paths::AppPaths;
use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{self, Read};
use std::path::PathBuf;
use uuid::Uuid;

static TAG_STRIP_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"<[^>]*>").unwrap());

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chapter {
    pub id: Uuid,
    pub title: String,
    pub order: i32,
    pub html: String,
    #[serde(skip)]
    pub unloaded: bool,
    #[serde(skip)]
    pub dirty_chapter: bool,
    #[serde(skip)]
    pub cached_word_count: Option<usize>,
    #[serde(skip)]
    pub cached_byte_len: usize,
    #[serde(skip)]
    cache_digest: Option<[u8; 32]>,
}

impl Default for Chapter {
    fn default() -> Self {
        Self::new("Untitled Chapter", 0)
    }
}

impl Chapter {
    pub fn new(title: impl Into<String>, order: i32) -> Self {
        let html = "<p></p>".to_string();
        let len = html.len();
        Self {
            id: Uuid::new_v4(),
            title: title.into(),
            order,
            html,
            unloaded: false,
            dirty_chapter: false,
            cached_word_count: Some(0),
            cached_byte_len: len,
            cache_digest: None,
        }
    }

    pub fn with_id(
        id: Uuid,
        title: impl Into<String>,
        order: i32,
        html: impl Into<String>,
    ) -> Self {
        let html_str = html.into();
        let wc = Self::fast_word_count(&html_str);
        let len = html_str.len();
        Self {
            id,
            title: title.into(),
            order,
            html: html_str,
            unloaded: false,
            dirty_chapter: false,
            cached_word_count: Some(wc),
            cached_byte_len: len,
            cache_digest: None,
        }
    }

    pub fn id_string(&self) -> String {
        self.id.hyphenated().to_string()
    }

    pub fn clean_cache_path(&self) -> PathBuf {
        AppPaths::autosave_dir().join(format!("ch_{}_clean.html", self.id.simple()))
    }

    pub fn autosave_cache_path(&self) -> PathBuf {
        AppPaths::autosave_dir().join(format!("ch_{}_autosave.html", self.id.simple()))
    }

    /// Removes disk cache and autosave files associated with this chapter.
    pub fn remove_cache_files(&self) {
        let _ = fs::remove_file(self.clean_cache_path());
        let _ = fs::remove_file(self.autosave_cache_path());
    }

    /// Single-pass zero-allocation HTML word counter.
    /// Avoids allocating multiple multi-megabyte intermediate Strings on large chapters.
    pub fn fast_word_count(html: &str) -> usize {
        Self::count_words_up_to(html, usize::MAX)
    }

    fn count_words_up_to(html: &str, limit: usize) -> usize {
        let bytes = html.as_bytes();
        let mut in_tag = false;
        let mut in_word = false;
        let mut count = 0usize;
        let mut i = 0;

        while i < bytes.len() {
            let b = bytes[i];
            if b == b'<' {
                in_tag = true;
                in_word = false;
                i += 1;
                continue;
            }
            if b == b'>' {
                in_tag = false;
                in_word = false;
                i += 1;
                continue;
            }
            if !in_tag {
                // Treat &nbsp; as whitespace separator
                if b == b'&' && bytes[i..].starts_with(b"&nbsp;") {
                    in_word = false;
                    i += 6;
                    continue;
                }
                if b.is_ascii_whitespace() {
                    in_word = false;
                } else if !in_word {
                    in_word = true;
                    count += 1;
                    if count == limit {
                        break;
                    }
                }
            }
            i += 1;
        }
        count
    }

    /// Offloads this chapter's HTML out of RAM.
    /// - If `dirty_chapter` is true (unsaved changes), writes to the autosave file on disk.
    /// - If `dirty_chapter` is false (changes were saved), ensures the clean cache exists on disk and unloads.
    pub fn unload_from_memory(&mut self) {
        if self.unloaded || self.missing_content() {
            return;
        }

        let cache = if self.dirty_chapter {
            self.autosave_cache_path()
        } else {
            self.clean_cache_path()
        };
        if crate::fs_secure::write_private_file(&cache, self.html.as_bytes()).is_err() {
            return;
        }
        self.record_cache();
        if !self.dirty_chapter {
            let _ = fs::remove_file(self.autosave_cache_path());
        }

        self.html.clear();
        self.html.shrink_to_fit();
        self.unloaded = true;
    }

    /// Reloads this chapter's HTML back into memory from autosave (if dirty) or clean disk cache.
    pub fn ensure_loaded(&mut self) {
        if let Err(error) = self.try_ensure_loaded() {
            log::warn!("{error}");
        }
    }

    fn record_cache(&mut self) {
        self.cached_word_count = Some(Self::fast_word_count(&self.html));
        self.cached_byte_len = self.html.len();
        self.cache_digest = Some(Sha256::digest(self.html.as_bytes()).into());
    }

    fn missing_content(&self) -> bool {
        (self.cache_digest.is_some() && self.html.len() != self.cached_byte_len)
            || (self.cached_word_count.unwrap_or(0) > 0
                && Self::count_words_up_to(&self.html, 1) == 0)
    }

    // A previous save can have exactly the same length and word count as the current draft.
    fn matches_cache(&self, html: &str) -> bool {
        html.len() == self.cached_byte_len
            && self.cache_digest.is_some_and(|expected| {
                <[u8; 32]>::from(Sha256::digest(html.as_bytes())) == expected
            })
    }

    pub fn try_ensure_loaded(&mut self) -> io::Result<()> {
        if self.unloaded || self.missing_content() {
            self.html = self.read_cache()?;
            self.unloaded = false;
        }
        Ok(())
    }

    pub fn load_from_project(&mut self, path: &str) -> Result<(), String> {
        if self.try_ensure_loaded().is_ok() {
            return Ok(());
        }
        let recovered = if path.is_empty() || self.cache_digest.is_none() {
            None
        } else {
            crate::ProjectSerializer::recover_chapter_html_from_archive(path, self.id)
        };
        if let Some(html) = recovered.filter(|html| self.matches_cache(html)) {
            self.html = html;
            self.unloaded = false;
            return Ok(());
        }
        Err(format!(
            "Could not verify the current text of “{}”. Check the project file and select the chapter again.",
            self.title
        ))
    }

    /// Returns the chapter's HTML for saving to `.ao3proj` without forcing permanent RAM retention.
    pub fn html_for_save(&self) -> String {
        match self.try_html_for_save() {
            Ok(html) => html,
            Err(error) => {
                log::warn!("Could not read chapter {}: {error}", self.id);
                String::new()
            }
        }
    }

    fn read_cache_file(&self, autosave: bool) -> io::Result<String> {
        let path = if autosave {
            self.autosave_cache_path()
        } else {
            self.clean_cache_path()
        };
        let mut content = String::new();
        fs::File::open(path)?
            .take(self.cached_byte_len as u64 + 1)
            .read_to_string(&mut content)?;
        if !self.matches_cache(&content) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Chapter cache does not match the current draft.",
            ));
        }
        Ok(content)
    }

    fn read_cache(&self) -> io::Result<String> {
        // Renaming an offloaded chapter dirties its title while the body stays in the clean cache.
        self.read_cache_file(self.dirty_chapter)
            .or_else(|err| self.read_cache_file(!self.dirty_chapter).map_err(|_| err))
    }

    pub fn try_html_for_save(&self) -> io::Result<String> {
        if self.unloaded || self.missing_content() {
            self.read_cache()
        } else {
            Ok(self.html.clone())
        }
    }

    fn refresh_clean_cache(&mut self) -> io::Result<()> {
        let clean = self.clean_cache_path();
        if self.unloaded || self.missing_content() {
            if self.read_cache_file(false).is_err() {
                let html = self.read_cache_file(true)?;
                crate::fs_secure::write_private_file(&clean, html.as_bytes())?;
            }
        } else {
            crate::fs_secure::write_private_file(&clean, self.html.as_bytes())?;
            self.record_cache();
        }
        Ok(())
    }

    /// Keep the autosave if the clean cache could not be refreshed.
    pub fn mark_saved(&mut self) {
        if self.unloaded && !self.dirty_chapter {
            return;
        }
        if let Err(error) = self.refresh_clean_cache() {
            log::warn!("Could not refresh chapter cache {}: {error}", self.id);
            return;
        }
        let _ = fs::remove_file(self.autosave_cache_path());
        self.dirty_chapter = false;
    }

    pub fn set_html_modified(&mut self, new_html: String) {
        self.cache_digest = None;
        let wc = Self::fast_word_count(&new_html);
        self.cached_byte_len = new_html.len();
        self.cached_word_count = Some(wc);
        self.html = new_html;
        self.unloaded = false;
        self.dirty_chapter = true;
    }

    pub fn to_plain_text(&self) -> String {
        let source = self.html_for_save();
        let with_newlines = source
            .replace("</p>", "\n")
            .replace("<br>", "\n")
            .replace("<br/>", "\n")
            .replace("<br />", "\n")
            .replace("</blockquote>", "\n");
        let stripped = TAG_STRIP_RE.replace_all(&with_newlines, "");
        stripped
            .replace("&nbsp;", " ")
            .replace("&amp;", "&")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&#39;", "'")
            .trim()
            .to_string()
    }

    pub fn word_count(&self) -> usize {
        if self.unloaded {
            return self.cached_word_count.unwrap_or(0);
        }
        if let Some(wc) = self.cached_word_count {
            if self.cached_byte_len == self.html.len() {
                return wc;
            }
        }
        Self::fast_word_count(&self.html)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renamed_offloaded_chapter_still_loads_its_content() {
        let mut chapter = Chapter::new("Original", 0);
        chapter.set_html_modified("<p>alpha beta gamma</p>".into());
        chapter.mark_saved();
        chapter.unload_from_memory();
        assert!(chapter.unloaded);

        chapter.title = "Renamed".into();
        chapter.dirty_chapter = true;
        assert_eq!(
            chapter.try_html_for_save().unwrap(),
            "<p>alpha beta gamma</p>"
        );
        chapter.mark_saved();
        assert!(chapter.unloaded && !chapter.dirty_chapter);
        chapter.try_ensure_loaded().unwrap();
        assert_eq!(chapter.html, "<p>alpha beta gamma</p>");
        chapter.remove_cache_files();
    }

    #[test]
    fn missing_autosave_rejects_stale_clean_cache_even_with_identical_counts() {
        let mut chapter = Chapter::new("Fallback", 0);
        chapter.set_html_modified("<p>one two three</p>".into());
        chapter.mark_saved();
        chapter.set_html_modified("<p>two one three</p>".into());
        chapter.unload_from_memory();
        fs::remove_file(chapter.autosave_cache_path()).unwrap();

        assert!(chapter.try_ensure_loaded().is_err());
        assert!(chapter.try_html_for_save().is_err());
        assert!(chapter.unloaded && chapter.dirty_chapter);
        chapter.remove_cache_files();
    }

    #[test]
    fn empty_cache_does_not_masquerade_as_a_blank_chapter() {
        let mut chapter = Chapter::new("Expected content", 0);
        chapter.set_html_modified("<p>words still exist</p>".into());
        chapter.mark_saved();
        chapter.unload_from_memory();
        for bad in ["", "<p></p>", "  ", "<p>words</p>"] {
            fs::write(chapter.clean_cache_path(), bad).unwrap();
            let error = chapter.try_ensure_loaded().unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
            assert!(chapter.try_html_for_save().is_err());
            assert_eq!(chapter.word_count(), 3);
            assert!(chapter.unloaded);
        }
        chapter.remove_cache_files();
    }

    #[test]
    fn intentional_deletions_and_media_only_chapters_survive_offload() {
        let mut chapter = Chapter::new("Draft", 0);
        for html in ["", "<p></p>", "<p>&nbsp;</p>", "<img src=\"cover.png\">"] {
            chapter.set_html_modified("<p>old words</p>".into());
            chapter.mark_saved();
            chapter.set_html_modified(html.into());
            chapter.unload_from_memory();
            assert!(chapter.unloaded);
            chapter.try_ensure_loaded().unwrap();
            assert_eq!(chapter.html, html);
            assert_eq!(chapter.word_count(), 0);
            assert!(chapter.dirty_chapter);
        }
        chapter.remove_cache_files();
    }
}
