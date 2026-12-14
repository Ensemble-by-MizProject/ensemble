use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::Path;

/// Ensures `dir` exists and restricts directory permissions to owner-only (`0700`) on Unix.
pub fn ensure_private_dir(dir: &Path) -> std::io::Result<()> {
    if !dir.as_os_str().is_empty() {
        fs::create_dir_all(dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
        }
    }
    Ok(())
}

/// Applies `0600` permissions on Unix to an existing file.
pub fn set_private_file_permissions(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}

/// Atomically creates or truncates `path` with owner-only (`0600`) permissions on Unix
/// and writes `bytes` to it.
pub fn write_private_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        ensure_private_dir(parent)?;
    }

    let mut opts = OpenOptions::new();
    opts.create(true).write(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }

    let mut file = opts.open(path)?;
    file.write_all(bytes)?;
    file.flush()?;
    let _ = set_private_file_permissions(path);
    Ok(())
}

/// Opens `path` for create+write+truncate with owner-only (`0600`) permissions on Unix.
pub fn open_private_truncate(path: &Path) -> std::io::Result<File> {
    if let Some(parent) = path.parent() {
        ensure_private_dir(parent)?;
    }

    let mut opts = OpenOptions::new();
    opts.create(true).write(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }

    let file = opts.open(path)?;
    let _ = set_private_file_permissions(path);
    Ok(file)
}

/// Opens `path` for create+append with owner-only (`0600`) permissions on Unix.
pub fn open_private_append(path: &Path) -> std::io::Result<File> {
    if let Some(parent) = path.parent() {
        ensure_private_dir(parent)?;
    }

    let mut opts = OpenOptions::new();
    opts.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }

    let file = opts.open(path)?;
    let _ = set_private_file_permissions(path);
    Ok(file)
}
