use chrono::{DateTime, Utc};
use ensemble_core::fs_secure::{ensure_private_dir, write_private_file};
use ensemble_core::paths::AppPaths;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

pub const MAX_VFS_FILE_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_VFS_TOTAL_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_VFS_FILE_COUNT: usize = 64;
pub const MAX_VFS_TEXT_READ_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_VFS_BASE64_READ_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_VFS_FILENAME_CHARS: usize = 96;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VfsMount {
    Picked,
    Storage,
    Project,
}

impl VfsMount {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Picked => "picked",
            Self::Storage => "storage",
            Self::Project => "project",
        }
    }

    pub fn parse_name(raw: &str) -> Result<Self, String> {
        let cleaned = raw.trim().trim_matches('/').to_ascii_lowercase();
        match cleaned.as_str() {
            "picked" => Ok(Self::Picked),
            "storage" => Ok(Self::Storage),
            "project" => Ok(Self::Project),
            _ => Err(format!(
                "SecurityError: invalid virtual mount '{}'. Expected '/picked', '/storage', or '/project'",
                raw
            )),
        }
    }

    pub fn virtual_path(self, safe_name: &str) -> String {
        format!("/{}/{}", self.as_str(), safe_name)
    }
}

/// Sanitized metadata entry exposed to plugins and frontend UI.
/// Intentionally carries zero host filesystem paths or OS directory details.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginVfsEntry {
    pub virtual_path: String,
    pub mount: VfsMount,
    pub name: String,
    pub size_bytes: usize,
    pub mime_type: String,
    pub sha256: String,
    pub modified_at: String,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{:02x}", b)).collect()
}

pub fn guess_mime_type(filename: &str) -> &'static str {
    let ext = Path::new(filename)
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "avif" => "image/avif",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "pdf" => "application/pdf",
        "txt" | "log" => "text/plain; charset=utf-8",
        "md" | "markdown" => "text/markdown; charset=utf-8",
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "csv" => "text/csv; charset=utf-8",
        "xml" => "application/xml",
        _ => "application/octet-stream",
    }
}

/// Converts any supplied filename (host basename or virtual name) into a flat, safe
/// ASCII filename with no leading dots, separators, traversal tokens, or control chars.
pub fn sanitize_vfs_filename(raw: &str) -> Result<String, String> {
    if raw.contains('\0') || raw.chars().any(|c| c.is_control()) {
        return Err("SecurityError: filename contains control characters".to_string());
    }
    if raw.contains('/') || raw.contains('\\') || raw.contains("..") {
        return Err(
            "SecurityError: path traversal or directory separators are forbidden in virtual filenames"
                .to_string(),
        );
    }
    let cleaned_raw: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned_raw.trim_start_matches('.').trim_matches('_');
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return Err("SecurityError: filename is empty or invalid".to_string());
    }

    let capped = if trimmed.len() <= MAX_VFS_FILENAME_CHARS {
        trimmed.to_string()
    } else if let Some(dot) = trimmed.rfind('.') {
        let ext = &trimmed[dot..];
        if ext.len() < 16 {
            let keep_stem = MAX_VFS_FILENAME_CHARS.saturating_sub(ext.len());
            format!("{}{}", &trimmed[..keep_stem], ext)
        } else {
            trimmed[..MAX_VFS_FILENAME_CHARS].to_string()
        }
    } else {
        trimmed[..MAX_VFS_FILENAME_CHARS].to_string()
    };

    if capped.is_empty() || capped.starts_with('.') || capped.contains("..") {
        return Err("SecurityError: sanitized filename is invalid".to_string());
    }
    Ok(capped)
}

/// Strictly validates a plugin virtual path. Only exact two-segment paths under
/// `/picked/<file>`, `/storage/<file>`, or `/project/<file>` are accepted.
pub fn parse_virtual_path(raw: &str) -> Result<(VfsMount, String), String> {
    if raw.contains('\0') || raw.chars().any(|c| c.is_control()) {
        return Err("SecurityError: virtual path contains control characters".to_string());
    }
    if raw.contains('\\') || raw.contains(':') {
        return Err(
            "SecurityError: Windows separators, drive prefixes, and schemes are forbidden in virtual paths"
                .to_string(),
        );
    }
    let trimmed = raw.trim();
    if !trimmed.starts_with('/') {
        return Err(format!(
            "SecurityError: virtual path '{}' must start with '/picked/', '/storage/', or '/project/'",
            trimmed
        ));
    }
    let rest = &trimmed[1..];
    if rest.contains("..") {
        return Err("SecurityError: path traversal ('..') is forbidden in virtual paths".to_string());
    }
    let mut parts = rest.split('/');
    let Some(mount_seg) = parts.next() else {
        return Err("SecurityError: missing virtual mount segment".to_string());
    };
    let Some(file_seg) = parts.next() else {
        return Err(
            "SecurityError: virtual path must specify a filename under /picked/, /storage/, or /project/"
                .to_string(),
        );
    };
    if parts.next().is_some() {
        return Err(
            "SecurityError: nested subdirectories are not supported inside the plugin pseudo-FS"
                .to_string(),
        );
    }
    let mount = VfsMount::parse_name(mount_seg)?;
    let safe_name = sanitize_vfs_filename(file_seg)?;
    if safe_name != file_seg {
        return Err(format!(
            "SecurityError: filename '{}' contains disallowed characters",
            file_seg
        ));
    }
    Ok((mount, safe_name))
}

fn sanitize_host_basename(host_path: &Path) -> Result<String, String> {
    let raw_name = host_path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "Selected file has no valid UTF-8 filename.".to_string())?;
    let cleaned_raw: String = raw_name
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned_raw
        .replace("..", "_")
        .trim_start_matches('.')
        .to_string();
    let safe = if trimmed.is_empty() {
        "file.bin".to_string()
    } else {
        trimmed
    };
    sanitize_vfs_filename(&safe)
}

fn dedupe_filename(dir: &Path, desired: &str) -> Result<String, String> {
    if !dir.join(desired).exists() {
        return Ok(desired.to_string());
    }
    let (stem, ext) = match desired.rfind('.') {
        Some(idx) if idx > 0 && idx + 1 < desired.len() => (&desired[..idx], &desired[idx..]),
        _ => (desired, ""),
    };
    for n in 2..=999u32 {
        let suffix = format!("-{}{}", n, ext);
        let max_stem = MAX_VFS_FILENAME_CHARS.saturating_sub(suffix.len());
        let clipped_stem = &stem[..stem.len().min(max_stem)];
        let candidate = format!("{}{}", clipped_stem, suffix);
        if !dir.join(&candidate).exists() {
            return Ok(candidate);
        }
    }
    Err("Too many files with the same name in sandbox.".to_string())
}

fn read_regular_file_bounded(path: &Path, max_bytes: usize) -> Result<Vec<u8>, String> {
    let meta = fs::symlink_metadata(path)
        .map_err(|e| format!("Could not inspect file metadata: {}", e))?;
    if meta.file_type().is_symlink() {
        return Err("SecurityError: symbolic links are blocked inside the plugin pseudo-FS.".to_string());
    }
    if !meta.is_file() {
        return Err("SecurityError: only regular files are allowed inside the plugin pseudo-FS.".to_string());
    }
    if meta.len() > max_bytes as u64 {
        return Err(format!(
            "ResourceError: file exceeds maximum allowed size ({} bytes)",
            max_bytes
        ));
    }
    let file = fs::File::open(path).map_err(|e| format!("Could not open file: {}", e))?;
    let mut out = Vec::with_capacity(meta.len().min(64 * 1024) as usize);
    let mut limited = file.take((max_bytes + 1) as u64);
    limited
        .read_to_end(&mut out)
        .map_err(|e| format!("Could not read file bytes: {}", e))?;
    if out.len() > max_bytes {
        return Err(format!(
            "ResourceError: file exceeded maximum allowed size ({} bytes)",
            max_bytes
        ));
    }
    Ok(out)
}

fn build_entry(mount: VfsMount, name: &str, bytes: &[u8], modified_at: String) -> PluginVfsEntry {
    PluginVfsEntry {
        virtual_path: mount.virtual_path(name),
        mount,
        name: name.to_string(),
        size_bytes: bytes.len(),
        mime_type: guess_mime_type(name).to_string(),
        sha256: sha256_hex(bytes),
        modified_at,
    }
}

/// Disk-backed per-plugin virtual pseudo-FS rooted at
/// `<plugin_store_dir>/<secret_uidp>/vfs/{picked,storage}`.
pub struct PluginVfsStore {
    root_dir: PathBuf,
}

impl PluginVfsStore {
    pub fn for_secret(secret_uidp: &str) -> Self {
        let root_dir = AppPaths::plugin_store_dir().join(secret_uidp).join("vfs");
        Self { root_dir }
    }

    pub fn from_root(root_dir: PathBuf) -> Self {
        Self { root_dir }
    }

    fn mount_dir(&self, mount: VfsMount) -> Result<PathBuf, String> {
        let sub = match mount {
            VfsMount::Picked => "picked",
            VfsMount::Storage => "storage",
            VfsMount::Project => {
                return Err("Project mount is stored in the active project archive.".to_string());
            }
        };
        let dir = self.root_dir.join(sub);
        ensure_private_dir(&self.root_dir)
            .map_err(|e| format!("Could not initialize plugin sandbox folder: {}", e))?;
        ensure_private_dir(&dir)
            .map_err(|e| format!("Could not initialize plugin virtual mount: {}", e))?;
        Ok(dir)
    }

    pub fn disk_usage(&self) -> (usize, usize) {
        let mut total_bytes = 0usize;
        let mut count = 0usize;
        for mount in [VfsMount::Picked, VfsMount::Storage] {
            let sub = match mount {
                VfsMount::Picked => "picked",
                VfsMount::Storage => "storage",
                VfsMount::Project => continue,
            };
            let dir = self.root_dir.join(sub);
            if let Ok(entries) = fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if let Ok(meta) = fs::symlink_metadata(&path) {
                        if meta.is_file() && !meta.file_type().is_symlink() {
                            total_bytes = total_bytes.saturating_add(meta.len() as usize);
                            count += 1;
                        }
                    }
                }
            }
        }
        (total_bytes, count)
    }

    /// Copies a user-picked host file into `/picked/<safe_name>`.
    /// Never leaks the source host path in the returned `PluginVfsEntry`.
    pub fn import_host_file_into_picked(&self, host_path: &Path) -> Result<PluginVfsEntry, String> {
        let bytes = read_regular_file_bounded(host_path, MAX_VFS_FILE_BYTES)?;
        let (used_bytes, file_count) = self.disk_usage();
        if file_count >= MAX_VFS_FILE_COUNT {
            return Err(format!(
                "ResourceError: sandbox file limit reached ({} files).",
                MAX_VFS_FILE_COUNT
            ));
        }
        if used_bytes.saturating_add(bytes.len()) > MAX_VFS_TOTAL_BYTES {
            return Err(format!(
                "ResourceError: sandbox storage quota exceeded ({} bytes max).",
                MAX_VFS_TOTAL_BYTES
            ));
        }

        let dir = self.mount_dir(VfsMount::Picked)?;
        let base_name = sanitize_host_basename(host_path)?;
        let final_name = dedupe_filename(&dir, &base_name)?;
        let target = dir.join(&final_name);
        write_private_file(&target, &bytes)
            .map_err(|e| format!("Could not copy file into plugin sandbox: {}", e))?;

        Ok(build_entry(
            VfsMount::Picked,
            &final_name,
            &bytes,
            Utc::now().to_rfc3339(),
        ))
    }

    pub fn list_disk_entries(&self, mount_filter: Option<VfsMount>) -> Vec<PluginVfsEntry> {
        let mut out = Vec::new();
        let mounts = match mount_filter {
            Some(VfsMount::Picked) => vec![VfsMount::Picked],
            Some(VfsMount::Storage) => vec![VfsMount::Storage],
            Some(VfsMount::Project) => return out,
            None => vec![VfsMount::Picked, VfsMount::Storage],
        };

        for mount in mounts {
            let sub = mount.as_str();
            let dir = self.root_dir.join(sub);
            let Ok(read_dir) = fs::read_dir(dir) else {
                continue;
            };
            for item in read_dir.flatten() {
                let path = item.path();
                let Ok(meta) = fs::symlink_metadata(&path) else {
                    continue;
                };
                if meta.file_type().is_symlink() || !meta.is_file() {
                    continue;
                }
                let Some(raw_name) = path.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                let Ok(safe_name) = sanitize_vfs_filename(raw_name) else {
                    continue;
                };
                let Ok(bytes) = read_regular_file_bounded(&path, MAX_VFS_FILE_BYTES) else {
                    continue;
                };
                let modified_at = meta
                    .modified()
                    .ok()
                    .map(|t| DateTime::<Utc>::from(t).to_rfc3339())
                    .unwrap_or_else(|| Utc::now().to_rfc3339());
                out.push(build_entry(mount, &safe_name, &bytes, modified_at));
            }
        }
        out.sort_by(|a, b| a.virtual_path.cmp(&b.virtual_path));
        out
    }

    pub fn read_disk_bytes(&self, mount: VfsMount, name: &str) -> Result<Vec<u8>, String> {
        if mount == VfsMount::Project {
            return Err("Project mount cannot be read from disk store.".to_string());
        }
        let safe = sanitize_vfs_filename(name)?;
        let dir = self.root_dir.join(mount.as_str());
        let target = dir.join(&safe);
        if !target.exists() {
            return Err(format!(
                "FileNotFoundError: '{}' does not exist in plugin sandbox.",
                mount.virtual_path(&safe)
            ));
        }
        read_regular_file_bounded(&target, MAX_VFS_FILE_BYTES)
    }

    pub fn stat_disk_entry(&self, mount: VfsMount, name: &str) -> Result<Option<PluginVfsEntry>, String> {
        if mount == VfsMount::Project {
            return Ok(None);
        }
        let safe = sanitize_vfs_filename(name)?;
        let dir = self.root_dir.join(mount.as_str());
        let target = dir.join(&safe);
        if !target.exists() {
            return Ok(None);
        }
        let meta = fs::symlink_metadata(&target)
            .map_err(|e| format!("Could not stat sandbox file: {}", e))?;
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err("SecurityError: invalid entry in plugin sandbox.".to_string());
        }
        let bytes = read_regular_file_bounded(&target, MAX_VFS_FILE_BYTES)?;
        let modified_at = meta
            .modified()
            .ok()
            .map(|t| DateTime::<Utc>::from(t).to_rfc3339())
            .unwrap_or_else(|| Utc::now().to_rfc3339());
        Ok(Some(build_entry(mount, &safe, &bytes, modified_at)))
    }

    pub fn write_storage_bytes(&self, name: &str, bytes: &[u8]) -> Result<PluginVfsEntry, String> {
        let safe = sanitize_vfs_filename(name)?;
        if bytes.len() > MAX_VFS_FILE_BYTES {
            return Err(format!(
                "ResourceError: file exceeds maximum allowed size ({} bytes).",
                MAX_VFS_FILE_BYTES
            ));
        }
        let dir = self.mount_dir(VfsMount::Storage)?;
        let target = dir.join(&safe);
        let replacing_existing = target.exists();
        let existing_size = if replacing_existing {
            fs::symlink_metadata(&target)
                .map(|m| m.len() as usize)
                .unwrap_or(0)
        } else {
            0
        };
        let (used_bytes, file_count) = self.disk_usage();
        if !replacing_existing && file_count >= MAX_VFS_FILE_COUNT {
            return Err(format!(
                "ResourceError: sandbox file limit reached ({} files).",
                MAX_VFS_FILE_COUNT
            ));
        }
        let next_total = used_bytes
            .saturating_sub(existing_size)
            .saturating_add(bytes.len());
        if next_total > MAX_VFS_TOTAL_BYTES {
            return Err(format!(
                "ResourceError: sandbox storage quota exceeded ({} bytes max).",
                MAX_VFS_TOTAL_BYTES
            ));
        }

        write_private_file(&target, bytes)
            .map_err(|e| format!("Could not write sandbox storage file: {}", e))?;
        Ok(build_entry(
            VfsMount::Storage,
            &safe,
            bytes,
            Utc::now().to_rfc3339(),
        ))
    }

    pub fn delete_disk_file(&self, mount: VfsMount, name: &str) -> Result<bool, String> {
        if mount == VfsMount::Project {
            return Err("Project mount cannot be deleted from disk store.".to_string());
        }
        let safe = sanitize_vfs_filename(name)?;
        let target = self.root_dir.join(mount.as_str()).join(&safe);
        if !target.exists() {
            return Ok(false);
        }
        let meta = fs::symlink_metadata(&target)
            .map_err(|e| format!("Could not inspect sandbox file: {}", e))?;
        if meta.file_type().is_symlink() {
            return Err("SecurityError: refusing to follow symbolic link.".to_string());
        }
        fs::remove_file(&target).map_err(|e| format!("Could not delete sandbox file: {}", e))?;
        Ok(true)
    }

    pub fn project_entry(name: &str, bytes: &[u8]) -> Result<PluginVfsEntry, String> {
        let safe = sanitize_vfs_filename(name)?;
        Ok(build_entry(
            VfsMount::Project,
            &safe,
            bytes,
            Utc::now().to_rfc3339(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn parse_virtual_path_enforces_strict_pseudo_fs_roots() {
        assert_eq!(
            parse_virtual_path("/picked/cover.png").unwrap(),
            (VfsMount::Picked, "cover.png".to_string())
        );
        assert_eq!(
            parse_virtual_path("/storage/notes_1.txt").unwrap(),
            (VfsMount::Storage, "notes_1.txt".to_string())
        );
        assert_eq!(
            parse_virtual_path("/project/banner-2.webp").unwrap(),
            (VfsMount::Project, "banner-2.webp".to_string())
        );

        for bad in [
            "/picked/../storage/secret.txt",
            "../../etc/passwd",
            "/etc/passwd",
            r"C:\Windows\win.ini",
            r"/picked\cover.png",
            "/picked/sub/cover.png",
            "/picked/.env",
            "/picked/",
            "picked/cover.png",
            "/unknown/file.txt",
            "/picked/a\0b.png",
            "/picked/space name.png",
        ] {
            assert!(
                parse_virtual_path(bad).is_err(),
                "expected virtual path '{}' to be rejected",
                bad
            );
        }
    }

    #[test]
    fn import_dedupes_hides_host_paths_and_rejects_symlinks() {
        let host_dir = tempdir().expect("host tmpdir");
        let vfs_dir = tempdir().expect("vfs tmpdir");
        let src_file = host_dir.path().join("my cover image.png");
        fs::write(&src_file, b"\x89PNG\r\n\x1a\nstub").expect("write png");

        let store = PluginVfsStore::from_root(vfs_dir.path().to_path_buf());
        let first = store
            .import_host_file_into_picked(&src_file)
            .expect("first import");
        assert_eq!(first.virtual_path, "/picked/my_cover_image.png");
        assert_eq!(first.mount, VfsMount::Picked);
        assert_eq!(first.mime_type, "image/png");
        assert_eq!(first.sha256.len(), 64);

        let serialized = serde_json::to_string(&first).expect("serialize entry");
        let host_str = host_dir.path().to_string_lossy();
        assert!(
            !serialized.contains(host_str.as_ref()),
            "entry JSON must never leak host path"
        );

        let second = store
            .import_host_file_into_picked(&src_file)
            .expect("second import dedupes");
        assert_eq!(second.virtual_path, "/picked/my_cover_image-2.png");

        let storage_entry = store
            .write_storage_bytes("copy.png", b"\x89PNG\r\n\x1a\nstub")
            .expect("write storage");
        assert_eq!(storage_entry.virtual_path, "/storage/copy.png");
        assert_eq!(store.list_disk_entries(None).len(), 3);
        assert!(store.delete_disk_file(VfsMount::Picked, &first.name).unwrap());
        assert_eq!(store.list_disk_entries(Some(VfsMount::Picked)).len(), 1);

        #[cfg(unix)]
        {
            let link = host_dir.path().join("link.png");
            std::os::unix::fs::symlink(&src_file, &link).expect("create symlink");
            let err = store
                .import_host_file_into_picked(&link)
                .expect_err("symlink import must fail");
            assert!(err.contains("symbolic link"));
        }
    }

    #[test]
    fn write_storage_enforces_per_file_cap_and_rejects_picked_writes() {
        let vfs_dir = tempdir().expect("vfs tmpdir");
        let store = PluginVfsStore::from_root(vfs_dir.path().to_path_buf());
        let oversized = vec![b'A'; MAX_VFS_FILE_BYTES + 1];
        let err = store
            .write_storage_bytes("huge.bin", &oversized)
            .expect_err("oversized write must fail");
        assert!(err.contains("ResourceError"));
        assert!(store.read_disk_bytes(VfsMount::Project, "x.txt").is_err());
    }
}
