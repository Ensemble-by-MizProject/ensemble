use crate::error::{AppError, AppResult};
use crate::path_guard::{validate_project_open_path, validate_project_save_path};
use crate::state::{AppState, DeletedChapterEntry, RecentProjectEntry};
use ensemble_core::{
    Ao3Project, Chapter, ProjectLoadOptions, ProjectSaveFormat, ProjectSaveOptions,
    ProjectSerializer,
};
use ensemble_mcp::McpWorkspaceState;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_dialog::{DialogExt, FilePath};
use uuid::Uuid;

fn dialog_file_path_to_pathbuf(fp: FilePath) -> Option<PathBuf> {
    match fp {
        FilePath::Path(p) => Some(p),
        FilePath::Url(u) => u.to_file_path().ok(),
    }
}

#[tauri::command]
pub async fn pick_open_project_file(
    app_handle: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<Option<String>> {
    let settings = ensemble_theme::ThemeManager::instance().settings().clone();
    let mut allowed_exts: Vec<&str> = vec!["ao3proj", "ao3projasve"];
    if settings.flag_eff_format_preview {
        allowed_exts.push("eff");
    }
    if settings.flag_legacy_json_ao3proj {
        allowed_exts.push("json");
    }

    let (tx, rx) = tokio::sync::oneshot::channel::<Option<FilePath>>();
    app_handle
        .dialog()
        .file()
        .add_filter("Ensemble Projects", &allowed_exts)
        .pick_file(move |picked| {
            let _ = tx.send(picked);
        });

    let selected = rx.await.unwrap_or(None);
    let Some(path_buf) = selected.and_then(dialog_file_path_to_pathbuf) else {
        return Ok(None);
    };
    state.approved_paths.lock().approve_project_open(&path_buf);
    Ok(Some(path_buf.to_string_lossy().to_string()))
}

#[tauri::command]
pub async fn pick_save_project_file(
    default_name: Option<String>,
    app_handle: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<Option<String>> {
    let settings = ensemble_theme::ThemeManager::instance().settings().clone();
    let default_ext = if settings.flag_eff_format_preview {
        "eff"
    } else {
        "ao3proj"
    };
    let file_name = default_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("{}.{}", s, default_ext))
        .unwrap_or_else(|| format!("Untitled Work.{}", default_ext));

    let (tx, rx) = tokio::sync::oneshot::channel::<Option<FilePath>>();
    let mut dialog = app_handle.dialog().file().set_file_name(file_name);
    if settings.flag_eff_format_preview {
        dialog = dialog
            .add_filter("Ensemble Fanfic File (.eff)", &["eff"])
            .add_filter("Ensemble Project (.ao3proj)", &["ao3proj"]);
    } else {
        dialog = dialog.add_filter("Ensemble Project (.ao3proj)", &["ao3proj"]);
    }
    dialog.save_file(move |picked| {
        let _ = tx.send(picked);
    });

    let selected = rx.await.unwrap_or(None);
    let Some(mut path_buf) = selected.and_then(dialog_file_path_to_pathbuf) else {
        return Ok(None);
    };
    let has_valid_ext = path_buf
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| {
            e.eq_ignore_ascii_case("ao3proj")
                || (settings.flag_eff_format_preview && e.eq_ignore_ascii_case("eff"))
        })
        .unwrap_or(false);
    if !has_valid_ext {
        path_buf.set_extension(default_ext);
    }
    state.approved_paths.lock().approve_project_save(&path_buf);
    Ok(Some(path_buf.to_string_lossy().to_string()))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterSummaryDto {
    pub id: String,
    pub title: String,
    pub order: i32,
    pub word_count: usize,
    pub unloaded: bool,
    pub dirty: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterDetailDto {
    pub id: String,
    pub index: usize,
    pub title: String,
    pub html: String,
    pub word_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectMetadataDto {
    pub title: String,
    pub author: String,
    pub rating: String,
    pub archive_warnings: Vec<String>,
    pub categories: Vec<String>,
    pub fandoms: Vec<String>,
    pub relationships: Vec<String>,
    pub characters: Vec<String>,
    pub tags: Vec<String>,
    pub created_date: String,
    pub modified_date: String,
    pub last_modified_by: String,
    pub file_path: String,
    pub dirty: bool,
    pub is_legacy_format: bool,
    pub work_skin_css: String,
    pub total_words: usize,
    pub ao3_work_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProjectMetadataUpdateDto {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub rating: Option<String>,
    #[serde(default)]
    pub archive_warnings: Option<Vec<String>>,
    #[serde(default)]
    pub categories: Option<Vec<String>>,
    #[serde(default)]
    pub fandoms: Option<Vec<String>>,
    #[serde(default)]
    pub relationships: Option<Vec<String>>,
    #[serde(default)]
    pub characters: Option<Vec<String>>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    #[serde(default)]
    pub work_skin_css: Option<String>,
    #[serde(default)]
    pub ao3_work_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceStateDto {
    pub has_project: bool,
    pub metadata: Option<ProjectMetadataDto>,
    pub chapters: Vec<ChapterSummaryDto>,
    pub active_chapter_index: usize,
    pub active_chapter: Option<ChapterDetailDto>,
    pub recent_projects: Vec<RecentProjectEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeletedChapterRestoreDto {
    pub restored_index: usize,
    pub title: String,
    pub workspace: WorkspaceStateDto,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotSummaryDto {
    pub hash: String,
    pub author: String,
    pub date: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotDiffDto {
    pub hash: String,
    pub diff_text: String,
}

pub(super) fn build_workspace_state(ws: &mut McpWorkspaceState) -> AppResult<WorkspaceStateDto> {
    let recent_projects = AppState::load_recent_projects();
    let Some(proj) = ws.project.as_mut() else {
        return Ok(WorkspaceStateDto {
            has_project: false,
            metadata: None,
            chapters: Vec::new(),
            active_chapter_index: 0,
            active_chapter: None,
            recent_projects,
        });
    };

    let active_idx = if proj.chapters.is_empty() {
        0
    } else {
        proj.active_chapter_index.min(proj.chapters.len() - 1)
    };
    proj.active_chapter_index = active_idx;

    if let Some(chapter) = proj.chapters.get_mut(active_idx) {
        chapter
            .load_from_project(&proj.file_path)
            .map_err(AppError::Project)?;
    }
    proj.offload_inactive_chapters();

    let mut total_words = 0usize;
    let chapters = proj
        .chapters
        .iter()
        .map(|ch| {
            let wc = ch.word_count();
            total_words += wc;
            ChapterSummaryDto {
                id: ch.id_string(),
                title: ch.title.clone(),
                order: ch.order,
                word_count: wc,
                unloaded: ch.unloaded,
                dirty: ch.dirty_chapter,
            }
        })
        .collect();

    let active_chapter = proj.chapters.get(active_idx).map(|ch| ChapterDetailDto {
        id: ch.id_string(),
        index: active_idx,
        title: ch.title.clone(),
        html: ch.html.clone(),
        word_count: ch.word_count(),
    });

    let metadata = ProjectMetadataDto {
        title: proj.title.clone(),
        author: proj.author.clone(),
        rating: proj.rating.clone(),
        archive_warnings: proj.archive_warnings.clone(),
        categories: proj.categories.clone(),
        fandoms: proj.fandoms.clone(),
        relationships: proj.relationships.clone(),
        characters: proj.characters.clone(),
        tags: proj.tags.clone(),
        created_date: proj.created_date.to_rfc3339(),
        modified_date: proj.modified_date.to_rfc3339(),
        last_modified_by: proj.last_modified_by.clone(),
        file_path: proj.file_path.clone(),
        dirty: proj.dirty,
        is_legacy_format: proj.is_legacy_format,
        work_skin_css: proj.work_skin_css.clone(),
        total_words,
        ao3_work_url: proj.ao3_work_url.clone(),
    };

    Ok(WorkspaceStateDto {
        has_project: true,
        metadata: Some(metadata),
        chapters,
        active_chapter_index: active_idx,
        active_chapter,
        recent_projects,
    })
}

fn clear_deleted_chapter_undo(undo: &parking_lot::Mutex<Vec<DeletedChapterEntry>>) {
    for entry in std::mem::take(&mut *undo.lock()) {
        entry.chapter.remove_cache_files();
    }
}

fn install_opened_project(
    ws: &mut McpWorkspaceState,
    undo: &parking_lot::Mutex<Vec<DeletedChapterEntry>>,
    mut project: Ao3Project,
) -> AppResult<WorkspaceStateDto> {
    // Reopening a project reuses chapter IDs, including IDs in the undo list.
    // Remove the old files before writing any replacement buffers.
    if let Some(prev) = ws.project.as_ref() {
        prev.cleanup_chapter_caches();
    }
    clear_deleted_chapter_undo(undo);
    if let Some(active) = project.active_chapter_mut() {
        active.mark_saved();
    }
    ws.project = Some(project);
    build_workspace_state(ws)
}

fn parse_history_log(history_log: &str) -> Vec<SnapshotSummaryDto> {
    let mut entries = Vec::new();
    let mut current: Option<SnapshotSummaryDto> = None;

    for raw_line in history_log.lines() {
        let trimmed = raw_line.trim();
        if let Some(hash_part) = raw_line.strip_prefix("commit ") {
            if let Some(prev) = current.take() {
                if !prev.hash.is_empty() {
                    entries.push(prev);
                }
            }
            current = Some(SnapshotSummaryDto {
                hash: hash_part.trim().to_string(),
                author: "Unknown".to_string(),
                date: String::new(),
                message: String::new(),
            });
            continue;
        }

        if let Some(ref mut entry) = current {
            if let Some(author_part) = raw_line.strip_prefix("Author:") {
                entry.author = author_part.trim().to_string();
            } else if let Some(date_part) = raw_line.strip_prefix("Date:") {
                entry.date = date_part.trim().to_string();
            } else if !trimmed.is_empty() {
                if !entry.message.is_empty() {
                    entry.message.push(' ');
                }
                entry.message.push_str(trimmed);
            }
        }
    }

    if let Some(last) = current {
        if !last.hash.is_empty() {
            entries.push(last);
        }
    }

    entries
}

fn emit_workspace_updated(app_handle: &AppHandle) {
    let _ = app_handle.emit("workspace-updated", ());
}

#[tauri::command]
pub async fn get_workspace_state(state: State<'_, AppState>) -> AppResult<WorkspaceStateDto> {
    let workspace = state.handler.workspace();
    tokio::task::spawn_blocking(move || build_workspace_state(&mut workspace.lock()))
        .await
        .map_err(|e| AppError::Project(e.to_string()))?
}

#[tauri::command]
pub fn create_new_project(
    state: State<'_, AppState>,
    app_handle: AppHandle,
) -> AppResult<WorkspaceStateDto> {
    {
        let ws_arc = state.handler.workspace();
        let ws = ws_arc.lock();
        if let Some(prev) = ws.project.as_ref() {
            prev.cleanup_chapter_caches();
        }
    }
    state.handler.open_new_project();
    clear_deleted_chapter_undo(&state.deleted_chapters_undo);

    let dto = {
        let ws_arc = state.handler.workspace();
        let mut ws = ws_arc.lock();
        build_workspace_state(&mut ws)?
    };
    emit_workspace_updated(&app_handle);
    Ok(dto)
}

#[tauri::command]
pub async fn open_project_file(
    path: String,
    state: State<'_, AppState>,
    app_handle: AppHandle,
) -> AppResult<WorkspaceStateDto> {
    let active_path = {
        let ws_arc = state.handler.workspace();
        let ws = ws_arc.lock();
        ws.project.as_ref().map(|p| p.file_path.clone())
    };
    let recent = AppState::load_recent_projects();
    let load_path = {
        let approved = state.approved_paths.lock();
        validate_project_open_path(&path, &approved, &recent, active_path.as_deref())?
    };

    let load_options = {
        let s = ensemble_theme::ThemeManager::instance().settings().clone();
        ProjectLoadOptions {
            allow_legacy_json: s.flag_legacy_json_ao3proj,
            allow_eff: s.flag_eff_format_preview,
        }
    };

    let loaded_proj = tokio::task::spawn_blocking(move || -> AppResult<Ao3Project> {
        let mut proj = Ao3Project::new();
        let report =
            ProjectSerializer::load_with_options(&load_path, &mut proj, None, load_options);
        if !report.success {
            return Err(AppError::Project(report.summary_error));
        }
        proj.dirty = false;
        proj.active_chapter_index = 0;
        Ok(proj)
    })
    .await
    .map_err(|e| AppError::Project(format!("Background project load task failed: {}", e)))??;

    let title = loaded_proj.title.clone();
    let file_path = loaded_proj.file_path.clone();
    let chapter_count = loaded_proj.chapters.len();
    let total_words: usize = loaded_proj.chapters.iter().map(|c| c.word_count()).sum();

    if !file_path.trim().is_empty() {
        state
            .approved_paths
            .lock()
            .approve_project_open(Path::new(&file_path));
    }
    AppState::record_recent_project(&file_path, &title, chapter_count, total_words);
    let workspace = state.handler.workspace();
    let undo = state.deleted_chapters_undo.clone();
    let dto = tokio::task::spawn_blocking(move || {
        install_opened_project(&mut workspace.lock(), &undo, loaded_proj)
    })
    .await
    .map_err(|e| AppError::Project(e.to_string()))??;

    emit_workspace_updated(&app_handle);
    Ok(dto)
}

#[tauri::command]
pub async fn save_project(
    path: Option<String>,
    state: State<'_, AppState>,
    app_handle: AppHandle,
) -> AppResult<WorkspaceStateDto> {
    let (target_path, proj_snapshot, active_path) = {
        let ws_arc = state.handler.workspace();
        let ws = ws_arc.lock();
        let proj = ws.project.as_ref().ok_or(AppError::NoActiveProject)?;

        let resolved = match path {
            Some(ref p) if !p.trim().is_empty() => p.trim().to_string(),
            _ => proj.file_path.clone(),
        };
        if resolved.is_empty() {
            return Err(AppError::Validation(
                "No target file path specified for saving project".to_string(),
            ));
        }
        (resolved, proj.clone(), proj.file_path.clone())
    };

    let validated_save_path = {
        let approved = state.approved_paths.lock();
        validate_project_save_path(&target_path, &approved, Some(&active_path))?
    };
    let canonical_target_str = validated_save_path.to_string_lossy().to_string();
    let is_eff_target = validated_save_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("eff"))
        .unwrap_or(false);

    let save_options = {
        let s = ensemble_theme::ThemeManager::instance().settings().clone();
        if is_eff_target && !s.flag_eff_format_preview {
            return Err(AppError::Validation(
                "Saving as .eff requires enabling 'Ensemble Fanfic File (.eff) Format (Beta Preview)' in Settings > Flags."
                    .to_string(),
            ));
        }
        ProjectSaveOptions {
            use_zstd: s.flag_zstd_project_compression,
            format: if is_eff_target {
                ProjectSaveFormat::Eff
            } else {
                ProjectSaveFormat::Ao3Proj
            },
        }
    };

    let saved_revision = (proj_snapshot.created_date, proj_snapshot.modified_date, proj_snapshot.latest_commit_hash());
    tokio::task::spawn_blocking(move || -> AppResult<()> {
        ProjectSerializer::save_with_options(&validated_save_path, &proj_snapshot, save_options)
            .map_err(AppError::Project)
    })
    .await
    .map_err(|e| AppError::Project(format!("Background project save task failed: {}", e)))??;

    let (title, chapter_count, total_words, dto) = {
        let ws_arc = state.handler.workspace();
        let mut ws = ws_arc.lock();
        let proj = ws.project.as_mut().ok_or(AppError::NoActiveProject)?;
        // A restore or another edit can finish while the archive is being written.
        if saved_revision != (proj.created_date, proj.modified_date, proj.latest_commit_hash()) {
            return Err(AppError::Project(
                "An earlier revision was saved. Save again to include the latest changes.".into(),
            ));
        }
        proj.file_path = canonical_target_str.clone();
        proj.is_legacy_format = false;
        proj.mark_all_chapters_saved();

        let title = proj.title.clone();
        let chapter_count = proj.chapters.len();
        let total_words: usize = proj.chapters.iter().map(|c| c.word_count()).sum();
        let dto = build_workspace_state(&mut ws)?;
        (title, chapter_count, total_words, dto)
    };

    state
        .approved_paths
        .lock()
        .approve_project_save(Path::new(&canonical_target_str));
    AppState::record_recent_project(&canonical_target_str, &title, chapter_count, total_words);

    // Re-read recentProjects after recording the newly saved file.
    let mut final_dto = dto;
    final_dto.recent_projects = AppState::load_recent_projects();

    emit_workspace_updated(&app_handle);
    Ok(final_dto)
}

#[tauri::command]
pub fn close_project_to_welcome(
    state: State<'_, AppState>,
    app_handle: AppHandle,
) -> AppResult<WorkspaceStateDto> {
    {
        let ws_arc = state.handler.workspace();
        let ws = ws_arc.lock();
        if let Some(proj) = ws.project.as_ref() {
            proj.cleanup_chapter_caches();
        }
    }
    state.handler.set_project(None);
    clear_deleted_chapter_undo(&state.deleted_chapters_undo);

    let dto = {
        let ws_arc = state.handler.workspace();
        let mut ws = ws_arc.lock();
        build_workspace_state(&mut ws)?
    };
    emit_workspace_updated(&app_handle);
    Ok(dto)
}

#[tauri::command]
pub fn update_project_metadata(
    metadata: ProjectMetadataUpdateDto,
    state: State<'_, AppState>,
    app_handle: AppHandle,
) -> AppResult<WorkspaceStateDto> {
    let dto = {
        let ws_arc = state.handler.workspace();
        let mut ws = ws_arc.lock();
        let proj = ws.project.as_mut().ok_or(AppError::NoActiveProject)?;

        if let Some(title) = metadata.title {
            let trimmed = title.trim();
            if trimmed.is_empty() {
                return Err(AppError::Validation(
                    "Work title cannot be empty".to_string(),
                ));
            }
            proj.title = trimmed.to_string();
        }
        if let Some(author) = metadata.author {
            proj.author = author.trim().to_string();
        }
        if let Some(rating) = metadata.rating {
            proj.rating = rating;
        }
        if let Some(archive_warnings) = metadata.archive_warnings {
            proj.archive_warnings = archive_warnings;
        }
        if let Some(categories) = metadata.categories {
            proj.categories = categories;
        }
        if let Some(fandoms) = metadata.fandoms {
            proj.fandoms = fandoms;
        }
        if let Some(relationships) = metadata.relationships {
            proj.relationships = relationships;
        }
        if let Some(characters) = metadata.characters {
            proj.characters = characters;
        }
        if let Some(tags) = metadata.tags {
            proj.tags = tags;
        }
        if let Some(work_skin_css) = metadata.work_skin_css {
            proj.work_skin_css = work_skin_css;
        }
        if let Some(ao3_work_url) = metadata.ao3_work_url {
            let trimmed = ao3_work_url.trim();
            if trimmed != proj.ao3_work_url.trim() {
                let flag_enabled = ensemble_theme::ThemeManager::instance()
                    .settings()
                    .flag_ao3_direct_upload;
                if !flag_enabled {
                    return Err(AppError::Validation(
                        "Enable 'Allow Upload of Fanworks to Archive of Our Own Directly (Beta)' in Settings > Flags to modify the AO3 work URL.".to_string(),
                    ));
                }
                if trimmed.is_empty() {
                    proj.ao3_work_url.clear();
                } else {
                    let parsed = ensemble_to_ao3::parse_ao3_work_url(trimmed)
                        .map_err(|e| AppError::Validation(e.to_string()))?;
                    proj.ao3_work_url = parsed.canonical_url;
                }
            }
        }

        proj.mark_dirty_by("user");
        build_workspace_state(&mut ws)?
    };

    emit_workspace_updated(&app_handle);
    Ok(dto)
}

#[tauri::command]
pub fn update_work_skin_css(
    css: String,
    state: State<'_, AppState>,
    app_handle: AppHandle,
) -> AppResult<WorkspaceStateDto> {
    let dto = {
        let ws_arc = state.handler.workspace();
        let mut ws = ws_arc.lock();
        let proj = ws.project.as_mut().ok_or(AppError::NoActiveProject)?;
        proj.work_skin_css = css;
        proj.mark_dirty_by("user");
        build_workspace_state(&mut ws)?
    };

    emit_workspace_updated(&app_handle);
    Ok(dto)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SearchBatch {
    active_id: Uuid,
    edits: Vec<SearchEdit>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SearchEdit {
    chapter_id: Option<Uuid>,
    before: String,
    after: String,
}

impl SearchBatch {
    fn apply(self, project: &mut Ao3Project) -> AppResult<()> {
        let stale = || AppError::Validation("The draft changed. Search again.".into());
        if project.active_chapter().map(|ch| ch.id) != Some(self.active_id) || self.edits.is_empty() {
            return Err(stale());
        }
        // Resolve and verify every target before touching either history or the draft.
        let mut seen = std::collections::HashSet::new();
        let mut changes = Vec::with_capacity(self.edits.len());
        for edit in self.edits {
            if !seen.insert(edit.chapter_id) {
                return Err(stale());
            }
            let index = if let Some(id) = edit.chapter_id {
                let i = project.chapters.iter().position(|ch| ch.id == id).ok_or_else(stale)?;
                if project.chapters[i].try_html_for_save()? != edit.before {
                    return Err(stale());
                }
                Some(i)
            } else {
                if project.work_skin_css != edit.before {
                    return Err(stale());
                }
                None
            };
            if edit.before != edit.after {
                changes.push((index, edit.after));
            }
        }
        if changes.is_empty() {
            return Err(stale());
        }
        project.try_append_history_commit("", "Before project replace").map_err(AppError::Project)?;
        for (index, value) in changes {
            if let Some(i) = index {
                project.chapters[i].set_html_modified(value);
            } else {
                project.work_skin_css = value;
            }
        }
        project.offload_inactive_chapters();
        project.mark_dirty_by("user");
        Ok(())
    }
}

#[tauri::command]
pub async fn apply_search_edits(
    request: tauri::ipc::Request<'_>,
    state: State<'_, AppState>,
    app_handle: AppHandle,
) -> AppResult<WorkspaceStateDto> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err(AppError::Validation("Expected a search edit batch.".into()));
    };
    let payload = bytes.clone();
    let workspace = state.handler.workspace();
    let dto = tokio::task::spawn_blocking(move || -> AppResult<WorkspaceStateDto> {
        let batch: SearchBatch = serde_json::from_slice(&payload)?;
        let mut ws = workspace.lock();
        batch.apply(ws.project.as_mut().ok_or(AppError::NoActiveProject)?)?;
        build_workspace_state(&mut ws)
    })
    .await
    .map_err(|e| AppError::Project(e.to_string()))??;
    emit_workspace_updated(&app_handle);
    Ok(dto)
}

#[tauri::command]
pub async fn read_search_chapter(
    chapter_id: String,
    state: State<'_, AppState>,
) -> AppResult<tauri::ipc::Response> {
    let id = Uuid::parse_str(&chapter_id)
        .map_err(|_| AppError::Validation("Invalid chapter ID.".into()))?;
    let workspace = state.handler.workspace();
    tokio::task::spawn_blocking(move || {
        // Release the workspace before reading an offloaded chapter from its cache.
        let chapter = {
            let ws = workspace.lock();
            let project = ws.project.as_ref().ok_or(AppError::NoActiveProject)?;
            project.chapters.iter().find(|ch| ch.id == id).cloned()
                .ok_or_else(|| AppError::Project("Chapter no longer exists.".into()))?
        };
        let html = if chapter.unloaded {
            chapter.try_html_for_save()?
        } else {
            chapter.html
        };
        Ok(tauri::ipc::Response::new(html.into_bytes()))
    })
    .await
    .map_err(|e| AppError::Project(e.to_string()))?
}

#[tauri::command]
pub async fn select_chapter(
    index: usize,
    state: State<'_, AppState>,
    app_handle: AppHandle,
) -> AppResult<WorkspaceStateDto> {
    let workspace = state.handler.workspace();
    let dto = tokio::task::spawn_blocking(move || {
        let mut ws = workspace.lock();
        let proj = ws.project.as_mut().ok_or(AppError::NoActiveProject)?;
        if index >= proj.chapters.len() {
            return Err(AppError::InvalidChapterIndex(index));
        }
        proj.try_switch_chapter_with_offload(index)
            .map_err(AppError::Project)?;
        build_workspace_state(&mut ws)
    })
    .await
    .map_err(|e| AppError::Project(e.to_string()))??;

    emit_workspace_updated(&app_handle);
    Ok(dto)
}

#[tauri::command]
pub fn add_chapter(
    title: String,
    state: State<'_, AppState>,
    app_handle: AppHandle,
) -> AppResult<WorkspaceStateDto> {
    let dto = {
        let ws_arc = state.handler.workspace();
        let mut ws = ws_arc.lock();
        let proj = ws.project.as_mut().ok_or(AppError::NoActiveProject)?;
        proj.add_chapter(title.trim());
        proj.offload_inactive_chapters();
        proj.mark_dirty_by("user");
        build_workspace_state(&mut ws)?
    };

    emit_workspace_updated(&app_handle);
    Ok(dto)
}

#[tauri::command]
pub fn rename_chapter(
    index: usize,
    title: String,
    state: State<'_, AppState>,
    app_handle: AppHandle,
) -> AppResult<WorkspaceStateDto> {
    let trimmed = title.trim().to_string();
    if trimmed.is_empty() {
        return Err(AppError::Validation(
            "Chapter title cannot be empty".to_string(),
        ));
    }

    let dto = {
        let ws_arc = state.handler.workspace();
        let mut ws = ws_arc.lock();
        let proj = ws.project.as_mut().ok_or(AppError::NoActiveProject)?;
        let ch = proj
            .chapters
            .get_mut(index)
            .ok_or(AppError::InvalidChapterIndex(index))?;
        ch.title = trimmed;
        ch.dirty_chapter = true;
        proj.mark_dirty_by("user");
        build_workspace_state(&mut ws)?
    };

    emit_workspace_updated(&app_handle);
    Ok(dto)
}

#[tauri::command]
pub fn update_chapter_html(
    index: usize,
    html: String,
    state: State<'_, AppState>,
) -> AppResult<WorkspaceStateDto> {
    let ws_arc = state.handler.workspace();
    let mut ws = ws_arc.lock();
    let proj = ws.project.as_mut().ok_or(AppError::NoActiveProject)?;
    let ch = proj
        .chapters
        .get_mut(index)
        .ok_or(AppError::InvalidChapterIndex(index))?;

    ch.set_html_modified(html);
    proj.mark_dirty_by("user");
    build_workspace_state(&mut ws)
}

#[tauri::command]
pub fn delete_chapter(
    index: usize,
    state: State<'_, AppState>,
    app_handle: AppHandle,
) -> AppResult<WorkspaceStateDto> {
    let dto = {
        let ws_arc = state.handler.workspace();
        let mut ws = ws_arc.lock();
        let proj = ws.project.as_mut().ok_or(AppError::NoActiveProject)?;

        let mut chapter_snapshot = proj
            .chapters
            .get(index)
            .ok_or(AppError::InvalidChapterIndex(index))?
            .clone();
        if index == proj.active_chapter_index && proj.chapters.len() > 1 {
            let next = if index + 1 < proj.chapters.len() { index + 1 } else { index - 1 };
            proj.chapters[next]
                .load_from_project(&proj.file_path)
                .map_err(AppError::Project)?;
        }
        chapter_snapshot.unload_from_memory();

        {
            let mut undo = state.deleted_chapters_undo.lock();
            undo.push(DeletedChapterEntry {
                index,
                chapter: chapter_snapshot,
            });
        }

        proj.remove_chapter(index);
        proj.offload_inactive_chapters();
        proj.mark_dirty_by("user");
        build_workspace_state(&mut ws)?
    };

    emit_workspace_updated(&app_handle);
    Ok(dto)
}

#[tauri::command]
pub fn restore_deleted_chapter(
    state: State<'_, AppState>,
    app_handle: AppHandle,
) -> AppResult<DeletedChapterRestoreDto> {
    let dto = {
        let ws_arc = state.handler.workspace();
        let mut ws = ws_arc.lock();
        let proj = ws.project.as_mut().ok_or(AppError::NoActiveProject)?;

        let mut undo = state.deleted_chapters_undo.lock();
        undo.last_mut()
            .ok_or(AppError::NothingToUndo)?
            .chapter
            .load_from_project(&proj.file_path)
            .map_err(AppError::Project)?;
        let entry = undo.pop().ok_or(AppError::NothingToUndo)?;

        let insert_at = entry.index.min(proj.chapters.len());
        let mut restored_chapter = entry.chapter;
        restored_chapter.dirty_chapter = true;
        let title = restored_chapter.title.clone();

        proj.chapters.insert(insert_at, restored_chapter);
        for (i, ch) in proj.chapters.iter_mut().enumerate() {
            ch.order = i as i32;
        }
        proj.active_chapter_index = insert_at;
        proj.offload_inactive_chapters();
        proj.mark_dirty_by("user");

        DeletedChapterRestoreDto {
            restored_index: insert_at,
            title,
            workspace: build_workspace_state(&mut ws)?,
        }
    };

    emit_workspace_updated(&app_handle);
    Ok(dto)
}

#[tauri::command]
pub fn duplicate_chapter(
    index: usize,
    state: State<'_, AppState>,
    app_handle: AppHandle,
) -> AppResult<WorkspaceStateDto> {
    let dto = {
        let ws_arc = state.handler.workspace();
        let mut ws = ws_arc.lock();
        let proj = ws.project.as_mut().ok_or(AppError::NoActiveProject)?;
        let src = proj
            .chapters
            .get(index)
            .ok_or(AppError::InvalidChapterIndex(index))?;
        let dup_title = format!("{} (Copy)", src.title);
        let dup_html = src
            .try_html_for_save()
            .map_err(|error| AppError::Project(format!("Could not duplicate chapter: {error}")))?;
        let insert_at = index + 1;

        let mut new_ch = Chapter::with_id(Uuid::new_v4(), dup_title, insert_at as i32, dup_html);
        new_ch.dirty_chapter = true;
        proj.chapters.insert(insert_at, new_ch);
        for (i, ch) in proj.chapters.iter_mut().enumerate() {
            ch.order = i as i32;
        }
        proj.try_switch_chapter_with_offload(insert_at)
            .map_err(AppError::Project)?;
        proj.mark_dirty_by("user");
        build_workspace_state(&mut ws)?
    };

    emit_workspace_updated(&app_handle);
    Ok(dto)
}

#[tauri::command]
pub fn reorder_chapter(
    from_index: usize,
    to_index: usize,
    state: State<'_, AppState>,
    app_handle: AppHandle,
) -> AppResult<WorkspaceStateDto> {
    let dto = {
        let ws_arc = state.handler.workspace();
        let mut ws = ws_arc.lock();
        let proj = ws.project.as_mut().ok_or(AppError::NoActiveProject)?;
        let len = proj.chapters.len();
        if from_index >= len {
            return Err(AppError::InvalidChapterIndex(from_index));
        }
        if to_index >= len {
            return Err(AppError::InvalidChapterIndex(to_index));
        }
        proj.move_chapter(from_index, to_index);
        proj.mark_dirty_by("user");
        build_workspace_state(&mut ws)?
    };

    emit_workspace_updated(&app_handle);
    Ok(dto)
}

#[tauri::command]
pub fn list_snapshots(state: State<'_, AppState>) -> AppResult<Vec<SnapshotSummaryDto>> {
    let ws_arc = state.handler.workspace();
    let ws = ws_arc.lock();
    let proj = ws.project.as_ref().ok_or(AppError::NoActiveProject)?;
    Ok(parse_history_log(&proj.history_log))
}

#[tauri::command]
pub async fn create_snapshot(
    message: String,
    state: State<'_, AppState>,
    app_handle: AppHandle,
) -> AppResult<SnapshotSummaryDto> {
    let ws_arc = state.handler.workspace();
    let snapshot = tokio::task::spawn_blocking(move || -> AppResult<SnapshotSummaryDto> {
        let mut ws = ws_arc.lock();
        let proj = ws.project.as_mut().ok_or(AppError::NoActiveProject)?;

        let msg = if message.trim().is_empty() {
            "Manual snapshot".to_string()
        } else {
            message.trim().to_string()
        };
        let author = if proj.author.trim().is_empty() {
            "Anonymous".to_string()
        } else {
            proj.author.clone()
        };

        let hash = proj.try_append_history_commit(&author, &msg).map_err(AppError::Project)?;
        proj.mark_dirty_by("user");

        Ok(parse_history_log(&proj.history_log)
            .into_iter()
            .find(|entry| entry.hash == hash)
            .unwrap_or(SnapshotSummaryDto {
                hash,
                author,
                date: chrono::Utc::now().to_rfc3339(),
                message: msg,
            }))
    })
    .await
    .map_err(|e| AppError::Project(e.to_string()))??;

    emit_workspace_updated(&app_handle);
    Ok(snapshot)
}

#[tauri::command]
pub fn get_snapshot_diff(
    hash: String,
    state: State<'_, AppState>,
) -> AppResult<SnapshotDiffDto> {
    let trimmed_hash = hash.trim().to_string();
    if trimmed_hash.is_empty() {
        return Err(AppError::Validation(
            "Snapshot hash cannot be empty".to_string(),
        ));
    }

    let ws_arc = state.handler.workspace();
    let ws = ws_arc.lock();
    let proj = ws.project.as_ref().ok_or(AppError::NoActiveProject)?;

    let short: String = trimmed_hash.chars().take(12).collect();
    let diff_text = proj
        .snapshot_diffs
        .get(&trimmed_hash)
        .or_else(|| proj.snapshot_diffs.get(&short))
        .or_else(|| {
            proj.snapshot_diffs
                .iter()
                .find(|(k, _)| k.starts_with(&trimmed_hash))
                .map(|(_, v)| v)
        })
        .cloned()
        .unwrap_or_default();

    Ok(SnapshotDiffDto {
        hash: trimmed_hash,
        diff_text,
    })
}

#[tauri::command]
pub async fn preview_snapshot_restore(
    hash: String,
    state: State<'_, AppState>,
) -> AppResult<ensemble_core::snapshots::RestorePreview> {
    let workspace = state.handler.workspace();
    tokio::task::spawn_blocking(move || {
        let project = workspace.lock().project.clone().ok_or(AppError::NoActiveProject)?;
        project.preview_restore(&hash).map_err(AppError::Project)
    })
    .await
    .map_err(|e| AppError::Project(e.to_string()))?
}

#[tauri::command]
pub async fn restore_snapshot(
    hash: String,
    revision: String,
    state: State<'_, AppState>,
    app_handle: AppHandle,
) -> AppResult<WorkspaceStateDto> {
    let workspace = state.handler.workspace();
    let undo = state.deleted_chapters_undo.clone();
    let dto = tokio::task::spawn_blocking(move || -> AppResult<WorkspaceStateDto> {
        let mut ws = workspace.lock();
        let project = ws.project.as_mut().ok_or(AppError::NoActiveProject)?;
        project.restore_snapshot(&hash, &revision).map_err(AppError::Project)?;
        clear_deleted_chapter_undo(&undo);
        build_workspace_state(&mut ws)
    })
    .await
    .map_err(|e| AppError::Project(e.to_string()))??;

    state.staged_ao3_upload.lock().take();
    emit_workspace_updated(&app_handle);
    Ok(dto)
}

#[cfg(test)]
mod search_tests {
    use super::*;

    #[test]
    fn stale_css_rejects_the_entire_batch_before_creating_history() {
        let mut project = Ao3Project::new();
        let active_id = project.chapters[0].id;
        let original = project.chapters[0].html.clone();
        let history = project.history_log.clone();
        let batch = SearchBatch {
            active_id,
            edits: vec![
                SearchEdit {
                    chapter_id: Some(active_id),
                    before: original.clone(),
                    after: "changed".into(),
                },
                SearchEdit {
                    chapter_id: None,
                    before: "old css".into(),
                    after: "changed".into(),
                },
            ],
        };
        assert!(batch.apply(&mut project).is_err());
        assert_eq!(project.chapters[0].html, original);
        assert_eq!(project.history_log, history);
    }

    #[test]
    fn workspace_state_offloads_inactive_chapters() {
        let mut project = Ao3Project::new();
        project.chapters[0].set_html_modified("<p>one</p>".into());
        project.add_chapter("Second");
        project.chapters[1].set_html_modified("<p>two</p>".into());
        project.chapters[0].ensure_loaded();

        let mut ws = McpWorkspaceState {
            project: Some(project),
            activity_events: Vec::new(),
        };
        let dto = build_workspace_state(&mut ws).unwrap();
        assert_eq!(
            dto.active_chapter.as_ref().map(|ch| ch.html.as_str()),
            Some("<p>two</p>")
        );
        let stored = ws.project.expect("project");
        assert!(stored.chapters[0].unloaded);
        assert!(!stored.chapters[1].unloaded);
        assert_eq!(
            stored.chapters[0].try_html_for_save().unwrap(),
            "<p>one</p>"
        );
        stored.cleanup_chapter_caches();
    }

    #[test]
    fn workspace_repairs_blank_memory_without_marking_the_chapter_dirty() {
        let mut project = Ao3Project::new();
        project.chapters[0].set_html_modified("<p>cached words remain</p>".into());
        project.mark_all_chapters_saved();
        project.chapters[0].html.clear();
        let mut ws = McpWorkspaceState {
            project: Some(project),
            activity_events: Vec::new(),
        };
        let dto = build_workspace_state(&mut ws).unwrap();
        assert_eq!(dto.active_chapter.unwrap().html, "<p>cached words remain</p>");
        assert!(!dto.chapters[0].dirty);
        assert!(!dto.metadata.unwrap().dirty);

        let chapter = &mut ws.project.as_mut().unwrap().chapters[0];
        chapter.remove_cache_files();
        chapter.html.clear();
        assert!(build_workspace_state(&mut ws).is_err());
    }

    #[test]
    fn reopening_replaces_old_workspace_and_undo_caches_before_offloading() {
        let mut previous = Ao3Project::new();
        previous.add_chapter("Second");
        previous.chapters[1].set_html_modified("<p>discard this version</p>".into());
        previous.add_chapter("Third");
        let mut replacement = previous.clone();
        replacement.active_chapter_index = 0;
        replacement.chapters[1] = Chapter::with_id(previous.chapters[1].id, "Second", 1, "saved text");
        replacement.chapters[2] = Chapter::with_id(previous.chapters[2].id, "Third", 2, "restored text");
        let mut deleted = previous.remove_chapter(2).unwrap();
        deleted.unload_from_memory();
        let undo = parking_lot::Mutex::new(vec![DeletedChapterEntry { index: 2, chapter: deleted }]);
        previous.active_chapter_index = 0;
        previous.offload_inactive_chapters();
        let mut ws = McpWorkspaceState {
            project: Some(previous),
            activity_events: Vec::new(),
        };
        let dto = install_opened_project(&mut ws, &undo, replacement).unwrap();
        assert!(undo.lock().is_empty());
        assert!(dto.chapters[1].unloaded && dto.chapters[2].unloaded);
        let project = ws.project.unwrap();
        assert_eq!(project.chapters[1].try_html_for_save().unwrap(), "saved text");
        assert_eq!(project.chapters[2].try_html_for_save().unwrap(), "restored text");
        project.cleanup_chapter_caches();
    }

    #[test]
    fn replacing_an_offloaded_chapter_and_css_keeps_a_restore_point() {
        let mut project = Ao3Project::new();
        let chapter_id = project.chapters[0].id;
        project.chapters[0].set_html_modified("<p>before</p>".into());
        project.add_chapter("Second");
        project.switch_chapter_with_offload(1);
        let active_id = project.chapters[1].id;
        let css = project.work_skin_css.clone();
        let batch: SearchBatch = serde_json::from_value(serde_json::json!({
            "activeId": active_id,
            "edits": [
                {"chapterId": chapter_id, "before": "<p>before</p>", "after": "<p>after</p>"},
                {"chapterId": null, "before": css, "after": "p {}"}
            ]
        })).unwrap();
        batch.apply(&mut project).unwrap();
        assert_eq!(project.active_chapter_index, 1);
        assert!(project.chapters[0].unloaded);
        assert_eq!(project.chapters[0].try_html_for_save().unwrap(), "<p>after</p>");
        assert_eq!(project.work_skin_css, "p {}");
        let hash = project.latest_commit_hash();
        let preview = project.preview_restore(&hash).unwrap();
        project.restore_snapshot(&hash, &preview.revision).unwrap();
        assert_eq!(project.chapters[0].try_html_for_save().unwrap(), "<p>before</p>");
        assert_eq!(project.work_skin_css, css);
        project.cleanup_chapter_caches();
    }
}
