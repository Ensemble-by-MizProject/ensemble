use crate::error::{AppError, AppResult};
use crate::state::RecentProjectEntry;
use ensemble_core::AppPaths;
use ensemble_mcp::McpAgentInstaller;
use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

pub const MAX_PROJECT_FILE_BYTES: u64 = 128 * 1024 * 1024;
pub const MAX_PLUGIN_FILE_BYTES: u64 = 2 * 1024 * 1024;
pub const MAX_SKILL_FILE_BYTES: u64 = 512 * 1024;
pub const MAX_SKILL_ARCHIVE_BYTES: u64 = ensemble_mcp::MAX_SKILL_ARCHIVE_BYTES;

#[derive(Debug, Default)]
pub struct ApprovedPathStore {
    project_read_paths: HashSet<PathBuf>,
    project_write_paths: HashSet<PathBuf>,
    plugin_paths: HashSet<PathBuf>,
    skill_paths: HashSet<PathBuf>,
}

impl ApprovedPathStore {
    pub fn approve_project_open(&mut self, path: &Path) {
        if let Ok(canon) = fs::canonicalize(path) {
            self.project_read_paths.insert(canon.clone());
            self.project_write_paths.insert(canon);
        }
    }

    pub fn approve_project_save(&mut self, path: &Path) {
        if let Some(norm) = canonicalize_save_target(path) {
            self.project_write_paths.insert(norm.clone());
            self.project_read_paths.insert(norm);
        }
    }

    pub fn approve_plugin_file(&mut self, path: &Path) {
        if let Ok(canon) = fs::canonicalize(path) {
            self.plugin_paths.insert(canon);
        }
    }

    pub fn approve_skill_file(&mut self, path: &Path) {
        if let Ok(canon) = fs::canonicalize(path) {
            self.skill_paths.insert(canon);
        }
    }

    pub fn is_project_read_approved(&self, canon: &Path) -> bool {
        self.project_read_paths.contains(canon)
    }

    pub fn is_project_write_approved(&self, norm: &Path) -> bool {
        self.project_write_paths.contains(norm)
    }

    pub fn is_plugin_approved(&self, canon: &Path) -> bool {
        self.plugin_paths.contains(canon)
    }

    pub fn is_skill_approved(&self, canon: &Path) -> bool {
        self.skill_paths.contains(canon)
    }
}

pub fn canonicalize_save_target(path: &Path) -> Option<PathBuf> {
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty())?;
    let file_name = path.file_name()?;
    let canon_parent = fs::canonicalize(parent).ok()?;
    Some(canon_parent.join(file_name))
}

fn has_extension(path: &Path, allowed: &[&str]) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    allowed.iter().any(|a| ext.eq_ignore_ascii_case(a))
}

pub fn is_sensitive_path(path: &Path) -> bool {
    let raw = path.to_string_lossy();
    if raw.contains('\0') {
        return true;
    }

    let blocked_unix_prefixes = ["/etc/shadow", "/etc/passwd", "/etc/sudoers", "/proc", "/sys"];
    let lower_full = raw.to_ascii_lowercase();
    for prefix in blocked_unix_prefixes {
        if lower_full == prefix || lower_full.starts_with(&format!("{}/", prefix)) {
            return true;
        }
    }

    let blocked_components = [
        ".ssh",
        ".gnupg",
        ".aws",
        ".kube",
        ".docker",
        ".npmrc",
        ".netrc",
        ".git-credentials",
        ".pypirc",
        "id_rsa",
        "id_ed25519",
        "authorized_keys",
        "known_hosts",
    ];
    for comp in path.components() {
        if let Component::Normal(os_str) = comp {
            let name = os_str.to_string_lossy().to_ascii_lowercase();
            if blocked_components.contains(&name.as_str()) {
                return true;
            }
        }
    }
    false
}

pub fn validate_project_open_path(
    raw_path: &str,
    approved: &ApprovedPathStore,
    recent_projects: &[RecentProjectEntry],
    active_project_path: Option<&str>,
) -> AppResult<PathBuf> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation(
            "Project file path cannot be empty".to_string(),
        ));
    }
    if trimmed.contains('\0') {
        return Err(AppError::Validation("Invalid project path".to_string()));
    }

    let candidate = Path::new(trimmed);
    if !has_extension(candidate, &["ao3proj", "ao3projasve", "eff", "json"]) {
        return Err(AppError::Validation(
            "Only .ao3proj, .ao3projasve, or .eff project files may be opened.".to_string(),
        ));
    }

    let symlink_meta = fs::symlink_metadata(candidate)
        .map_err(|_| AppError::Validation("Project file not found.".to_string()))?;
    if symlink_meta.file_type().is_symlink() {
        return Err(AppError::Validation(
            "Refusing to open symbolic link as project archive.".to_string(),
        ));
    }

    let canon = fs::canonicalize(candidate)
        .map_err(|e| AppError::Validation(format!("Invalid project path: {}", e)))?;
    if is_sensitive_path(&canon) || !has_extension(&canon, &["ao3proj", "ao3projasve", "eff", "json"]) {
        return Err(AppError::Validation(
            "Project path points to a restricted or unsupported file.".to_string(),
        ));
    }

    let meta = fs::metadata(&canon)
        .map_err(|e| AppError::Validation(format!("Could not stat project file: {}", e)))?;
    if !meta.is_file() {
        return Err(AppError::Validation(
            "Project path is not a regular file.".to_string(),
        ));
    }
    if meta.len() > MAX_PROJECT_FILE_BYTES {
        return Err(AppError::Validation(format!(
            "Project file exceeds maximum supported size ({} bytes).",
            MAX_PROJECT_FILE_BYTES
        )));
    }

    let is_active = active_project_path
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .and_then(|p| fs::canonicalize(p).ok())
        .map(|p| p == canon)
        .unwrap_or(false);

    let is_recent = recent_projects.iter().any(|entry| {
        let p = Path::new(&entry.path);
        p == candidate
            || fs::canonicalize(p)
                .map(|c| c == canon)
                .unwrap_or(false)
    });

    if !is_active && !is_recent && !approved.is_project_read_approved(&canon) {
        return Err(AppError::Validation(
            "Project path was not selected through the Ensemble file picker or recent projects."
                .to_string(),
        ));
    }

    Ok(canon)
}

pub fn validate_project_save_path(
    raw_path: &str,
    approved: &ApprovedPathStore,
    active_project_path: Option<&str>,
) -> AppResult<PathBuf> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation(
            "No target file path specified for saving project".to_string(),
        ));
    }
    if trimmed.contains('\0') {
        return Err(AppError::Validation("Invalid save target path".to_string()));
    }

    let target = Path::new(trimmed);
    if !has_extension(target, &["ao3proj", "eff"]) {
        return Err(AppError::Validation(
            "Projects must be saved with a .ao3proj or .eff extension.".to_string(),
        ));
    }

    if let Ok(existing_meta) = fs::symlink_metadata(target) {
        if existing_meta.file_type().is_symlink() {
            return Err(AppError::Validation(
                "Refusing to overwrite a symbolic link.".to_string(),
            ));
        }
    }

    let normalized = canonicalize_save_target(target).ok_or_else(|| {
        AppError::Validation(
            "Target save directory does not exist or cannot be accessed.".to_string(),
        )
    })?;
    if is_sensitive_path(&normalized) {
        return Err(AppError::Validation(
            "Refusing to save project inside a restricted system directory.".to_string(),
        ));
    }

    let matches_active = active_project_path
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .and_then(|p| canonicalize_save_target(Path::new(p)))
        .map(|p| p == normalized)
        .unwrap_or(false);

    if !matches_active && !approved.is_project_write_approved(&normalized) {
        return Err(AppError::Validation(
            "Save destination must be chosen via the Save As dialog or match the active project."
                .to_string(),
        ));
    }

    Ok(normalized)
}

pub fn validate_plugin_file_path(
    raw_path: &str,
    approved: &ApprovedPathStore,
) -> AppResult<PathBuf> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation("Plugin path cannot be empty".to_string()));
    }
    if trimmed.contains('\0') {
        return Err(AppError::Validation("Invalid plugin path".to_string()));
    }

    let candidate = Path::new(trimmed);
    if !has_extension(candidate, &["er"]) {
        return Err(AppError::Validation(
            "Only .er plugin script files are supported.".to_string(),
        ));
    }

    let symlink_meta = fs::symlink_metadata(candidate)
        .map_err(|_| AppError::Validation("Plugin file not found.".to_string()))?;
    if symlink_meta.file_type().is_symlink() {
        return Err(AppError::Validation(
            "Refusing to load symbolic link as plugin script.".to_string(),
        ));
    }

    let canon = fs::canonicalize(candidate)
        .map_err(|e| AppError::Validation(format!("Invalid plugin path: {}", e)))?;
    if is_sensitive_path(&canon) || !has_extension(&canon, &["er"]) {
        return Err(AppError::Validation(
            "Plugin path points to a restricted or invalid file.".to_string(),
        ));
    }

    let meta = fs::metadata(&canon)
        .map_err(|e| AppError::Validation(format!("Could not stat plugin file: {}", e)))?;
    if !meta.is_file() {
        return Err(AppError::Validation(
            "Plugin path is not a regular file.".to_string(),
        ));
    }
    if meta.len() > MAX_PLUGIN_FILE_BYTES {
        return Err(AppError::Validation(format!(
            "Plugin file exceeds maximum allowed size ({} bytes).",
            MAX_PLUGIN_FILE_BYTES
        )));
    }

    let in_plugins_dir = fs::canonicalize(AppPaths::plugins_dir())
        .map(|dir| canon.starts_with(&dir))
        .unwrap_or(false);
    if !in_plugins_dir && !approved.is_plugin_approved(&canon) {
        return Err(AppError::Validation(
            "Plugin path must be selected via the Ensemble plugin file picker.".to_string(),
        ));
    }

    Ok(canon)
}

pub fn validate_skill_file_path(
    raw_path: &str,
    approved: &ApprovedPathStore,
) -> AppResult<PathBuf> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation("Skill path cannot be empty".to_string()));
    }
    if trimmed.contains('\0') {
        return Err(AppError::Validation("Invalid skill path".to_string()));
    }

    let candidate = Path::new(trimmed);
    let Some(format) = ensemble_mcp::skill_package_format(candidate) else {
        return Err(AppError::Validation(
            "Only Markdown (.md) or skill bundle archives (.tar.gz, .tgz, .zip) are supported."
                .to_string(),
        ));
    };

    let symlink_meta = fs::symlink_metadata(candidate)
        .map_err(|_| AppError::Validation("Skill file not found.".to_string()))?;
    if symlink_meta.file_type().is_symlink() {
        return Err(AppError::Validation(
            "Refusing to read symbolic link as skill file.".to_string(),
        ));
    }

    let canon = fs::canonicalize(candidate)
        .map_err(|e| AppError::Validation(format!("Invalid skill path: {}", e)))?;
    if is_sensitive_path(&canon) || !ensemble_mcp::is_supported_skill_package_path(&canon) {
        return Err(AppError::Validation(
            "Skill path points to a restricted or invalid file.".to_string(),
        ));
    }

    let meta = fs::metadata(&canon)
        .map_err(|e| AppError::Validation(format!("Could not stat skill file: {}", e)))?;
    if !meta.is_file() {
        return Err(AppError::Validation(
            "Skill path is not a regular file.".to_string(),
        ));
    }
    let max_bytes = if format == "md" {
        MAX_SKILL_FILE_BYTES
    } else {
        MAX_SKILL_ARCHIVE_BYTES
    };
    if meta.len() > max_bytes {
        return Err(AppError::Validation(format!(
            "Skill package exceeds maximum allowed size ({} bytes).",
            max_bytes
        )));
    }

    let in_skills_dir = fs::canonicalize(McpAgentInstaller::local_skills_root())
        .map(|dir| canon.starts_with(&dir))
        .unwrap_or(false);
    if !in_skills_dir && !approved.is_skill_approved(&canon) {
        return Err(AppError::Validation(
            "Skill path must be selected via the Ensemble skill file picker.".to_string(),
        ));
    }

    Ok(canon)
}
