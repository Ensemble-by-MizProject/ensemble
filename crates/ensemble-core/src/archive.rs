use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Cursor, Read, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub const EFF_MAGIC: [u8; 12] = *b"EFF\x01TAKO03\r\n";
pub const EFF_MIME_TYPE: &str = "application/vnd.ensemble.takoluka+eff";
pub const ZSTD_MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];
pub const ZIP_MAGIC: [u8; 4] = [0x50, 0x4B, 0x03, 0x04];
pub const ZIP_EMPTY_MAGIC: [u8; 4] = [0x50, 0x4B, 0x05, 0x06];
pub const ZIP_SPANNED_MAGIC: [u8; 4] = [0x50, 0x4B, 0x07, 0x08];

pub const MAX_COMPRESSED_ARCHIVE_BYTES: usize = 128 * 1024 * 1024;
pub const MAX_DECOMPRESSED_ARCHIVE_BYTES: usize = 256 * 1024 * 1024;
pub const MAX_ARCHIVE_ENTRY_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_ARCHIVE_ENTRIES: usize = 4096;
pub const MAX_DECOMPRESSION_RATIO: usize = 100;
const RATIO_CHECK_MIN_BYTES: usize = 1024 * 1024;

fn is_zip_symlink(unix_mode: Option<u32>) -> bool {
    unix_mode
        .map(|mode| (mode & 0o170000) == 0o120000)
        .unwrap_or(false)
}

fn validate_archive_entry_path(raw: &str) -> Result<String, String> {
    if raw.contains('\0') || raw.chars().any(|c| c.is_control()) {
        return Err("Archive contains entry with control characters".to_string());
    }
    let normalized = raw.replace('\\', "/");
    if normalized.starts_with('/') {
        return Err(format!("Archive entry uses absolute path: '{}'", raw));
    }
    let bytes = normalized.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(format!("Archive entry uses drive prefix: '{}'", raw));
    }
    let trimmed = normalized.trim_start_matches("./");
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    for segment in trimmed.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(format!("Archive entry contains invalid path segment: '{}'", raw));
        }
    }
    Ok(trimmed.to_string())
}

fn read_bounded_stream<R: Read>(
    reader: &mut R,
    max_bytes: usize,
    compressed_len: Option<usize>,
    label: &str,
) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("Failed reading {}: {}", label, e))?;
        if n == 0 {
            break;
        }
        let next_len = out.len().saturating_add(n);
        if next_len > max_bytes {
            return Err(format!(
                "{} exceeded maximum allowed size ({} bytes)",
                label, max_bytes
            ));
        }
        if let Some(comp_len) = compressed_len {
            if next_len > RATIO_CHECK_MIN_BYTES
                && next_len > comp_len.max(1).saturating_mul(MAX_DECOMPRESSION_RATIO)
            {
                return Err(format!(
                    "{} exceeded maximum decompression ratio ({}x)",
                    label, MAX_DECOMPRESSION_RATIO
                ));
            }
        }
        out.extend_from_slice(&buf[..n]);
    }
    Ok(out)
}

/// Pure-Rust in-memory archive handler for `.ao3proj`, `.ao3projasve`, and `.eff` containers.
/// Supports Ensemble Fanfic File (`EFF\x01TAKO03\r\n`), native Zstandard tar frames (`0x28B52FFD`),
/// and standard PKZIP (`0x504B0304`), with zero external subprocesses.
pub struct ZstdArchive;

impl ZstdArchive {
    pub fn is_eff_archive(path: impl AsRef<Path>) -> bool {
        let Ok(mut f) = File::open(path.as_ref()) else {
            return false;
        };
        let mut header = [0u8; EFF_MAGIC.len()];
        let Ok(n) = f.read(&mut header) else {
            return false;
        };
        n == EFF_MAGIC.len() && header == EFF_MAGIC
    }

    pub fn is_zstd_archive(path: impl AsRef<Path>) -> bool {
        let Ok(mut f) = File::open(path.as_ref()) else {
            return false;
        };
        let mut header = [0u8; 64];
        let Ok(n) = f.read(&mut header) else {
            return false;
        };
        if n < 4 {
            return false;
        }
        if n >= EFF_MAGIC.len() && header[..EFF_MAGIC.len()] == EFF_MAGIC {
            return true;
        }
        let h4 = &header[..4];
        h4 == ZSTD_MAGIC || h4 == ZIP_MAGIC || h4 == ZIP_EMPTY_MAGIC || h4 == ZIP_SPANNED_MAGIC
    }

    // A growing history must never replace the last save with an unreadable archive.
    fn validate_output(entries: &BTreeMap<String, Vec<u8>>, raw: usize, encoded: usize) -> Result<(), String> {
        if entries.len() > MAX_ARCHIVE_ENTRIES
            || entries.values().any(|v| v.len() > MAX_ARCHIVE_ENTRY_BYTES)
            || raw > MAX_DECOMPRESSED_ARCHIVE_BYTES
            || encoded > MAX_COMPRESSED_ARCHIVE_BYTES
            || (raw > RATIO_CHECK_MIN_BYTES && raw > encoded.saturating_mul(MAX_DECOMPRESSION_RATIO))
        {
            return Err("Project and history exceed archive limits. The previous file was kept.".into());
        }
        Ok(())
    }

    fn encode_tar_zstd(file_entries: &BTreeMap<String, Vec<u8>>) -> Result<Vec<u8>, String> {
        let mut tar_buf = Vec::new();
        {
            let mut builder = tar::Builder::new(&mut tar_buf);
            for (rel_path, data) in file_entries {
                let clean_path = rel_path.trim_start_matches("./").replace('\\', "/");
                let mut header = tar::Header::new_gnu();
                header.set_size(data.len() as u64);
                header.set_mode(0o644);
                header.set_cksum();
                builder
                    .append_data(&mut header, &clean_path, Cursor::new(data))
                    .map_err(|e| format!("Failed to append '{}' to tar builder: {}", clean_path, e))?;
            }
            builder
                .finish()
                .map_err(|e| format!("Failed to finalize tar container: {}", e))?;
        }
        let raw = tar_buf.len();
        let encoded = zstd::stream::encode_all(Cursor::new(tar_buf), 3)
            .map_err(|e| format!("Zstandard compression failed: {}", e))?;
        Self::validate_output(file_entries, raw, encoded.len())?;
        Ok(encoded)
    }

    fn encode_zip(file_entries: &BTreeMap<String, Vec<u8>>) -> Result<Vec<u8>, String> {
        let mut zip_buf = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut zip_buf);
            let options = SimpleFileOptions::default()
                .compression_method(CompressionMethod::Deflated)
                .unix_permissions(0o600);
            for (rel_path, data) in file_entries {
                let clean_path = rel_path.trim_start_matches("./").replace('\\', "/");
                zip.start_file(&clean_path, options)
                    .map_err(|e| format!("ZIP start_file failed: {}", e))?;
                zip.write_all(data)
                    .map_err(|e| format!("ZIP write_all failed: {}", e))?;
            }
            zip.finish()
                .map_err(|e| format!("ZIP finish failed: {}", e))?;
        }
        let raw = file_entries.values().map(Vec::len).sum();
        Self::validate_output(file_entries, raw, zip_buf.get_ref().len())?;
        Ok(zip_buf.into_inner())
    }

    /// Compresses `file_entries` into `dest_path` using a Zstandard-compressed TAR container (`0x28B52FFD`).
    pub fn compress_archive(
        dest_path: impl AsRef<Path>,
        file_entries: &BTreeMap<String, Vec<u8>>,
    ) -> Result<(), String> {
        let compressed = Self::encode_tar_zstd(file_entries)?;
        let dest = dest_path.as_ref();
        crate::fs_secure::write_private_file(dest, &compressed)
            .map_err(|e| format!("Could not write archive '{}': {}", dest.display(), e))
    }

    /// Compresses `file_entries` into a standard PKZIP Deflate container (`0x504B0304`).
    pub fn compress_zip_archive(
        dest_path: impl AsRef<Path>,
        file_entries: &BTreeMap<String, Vec<u8>>,
    ) -> Result<(), String> {
        let zip_bytes = Self::encode_zip(file_entries)?;
        let dest = dest_path.as_ref();
        crate::fs_secure::write_private_file(dest, &zip_bytes)
            .map_err(|e| format!("Could not write ZIP archive '{}': {}", dest.display(), e))
    }

    /// Compresses `file_entries` into an Ensemble Fanfic File (`.eff`) container prefixed with `EFF_MAGIC`
    /// and embedding `mimetype` = `application/vnd.ensemble.takoluka+eff`.
    pub fn compress_eff_archive(
        dest_path: impl AsRef<Path>,
        file_entries: &BTreeMap<String, Vec<u8>>,
        use_zstd: bool,
    ) -> Result<(), String> {
        let mut eff_entries = file_entries.clone();
        eff_entries.insert("mimetype".to_string(), EFF_MIME_TYPE.as_bytes().to_vec());

        let inner_bytes = if use_zstd {
            Self::encode_tar_zstd(&eff_entries)?
        } else {
            Self::encode_zip(&eff_entries)?
        };

        if inner_bytes.len() + EFF_MAGIC.len() > MAX_COMPRESSED_ARCHIVE_BYTES {
            return Err("Project exceeds the EFF archive size limit.".into());
        }
        let mut output = Vec::with_capacity(EFF_MAGIC.len() + inner_bytes.len());
        output.extend_from_slice(&EFF_MAGIC);
        output.extend_from_slice(&inner_bytes);

        let dest = dest_path.as_ref();
        crate::fs_secure::write_private_file(dest, &output)
            .map_err(|e| format!("Could not write .eff archive '{}': {}", dest.display(), e))
    }

    /// Decompresses an `.eff` container, Zstandard frame (`0x28B52FFD`), or PKZIP archive (`0x504B0304`) into `BTreeMap`.
    pub fn decompress_archive(
        src_path: impl AsRef<Path>,
    ) -> Result<BTreeMap<String, Vec<u8>>, String> {
        let src = src_path.as_ref();
        let meta = std::fs::metadata(src)
            .map_err(|e| format!("Could not stat archive '{}': {}", src.display(), e))?;
        if meta.len() > MAX_COMPRESSED_ARCHIVE_BYTES as u64 {
            return Err(format!(
                "Archive '{}' exceeds maximum compressed size ({} bytes)",
                src.display(),
                MAX_COMPRESSED_ARCHIVE_BYTES
            ));
        }

        let archive_bytes = std::fs::read(src)
            .map_err(|e| format!("Could not read archive '{}': {}", src.display(), e))?;
        if archive_bytes.len() < 4 {
            return Err("Archive is smaller than 4-byte magic header".to_string());
        }
        if archive_bytes.len() > MAX_COMPRESSED_ARCHIVE_BYTES {
            return Err(format!(
                "Archive '{}' exceeds maximum compressed size ({} bytes)",
                src.display(),
                MAX_COMPRESSED_ARCHIVE_BYTES
            ));
        }

        let payload = if archive_bytes.len() >= EFF_MAGIC.len()
            && archive_bytes[..EFF_MAGIC.len()] == EFF_MAGIC
        {
            &archive_bytes[EFF_MAGIC.len()..]
        } else {
            &archive_bytes[..]
        };

        if payload.len() < 4 {
            return Err("Archive payload is smaller than 4-byte magic header".to_string());
        }

        let h4 = &payload[..4];
        if h4 == ZSTD_MAGIC {
            let mut decoder = zstd::stream::read::Decoder::new(Cursor::new(payload))
                .map_err(|e| format!("Zstandard decoder init failed: {}", e))?;
            let decompressed = read_bounded_stream(
                &mut decoder,
                MAX_DECOMPRESSED_ARCHIVE_BYTES,
                Some(payload.len()),
                "Zstandard archive stream",
            )?;
            if decompressed.len() >= 4 && decompressed[..4] == ZIP_MAGIC {
                return Self::extract_zip_bytes(&decompressed, Some(payload.len()));
            }
            return Self::extract_tar_bytes(&decompressed);
        }

        if h4 == ZIP_MAGIC || h4 == ZIP_EMPTY_MAGIC || h4 == ZIP_SPANNED_MAGIC {
            return Self::extract_zip_bytes(payload, Some(payload.len()));
        }

        Err(format!(
            "Unrecognized archive signature for '{}'",
            src.display()
        ))
    }

    fn extract_tar_bytes(bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, String> {
        let mut archive = tar::Archive::new(Cursor::new(bytes));
        let mut out_entries = BTreeMap::new();
        let mut total_bytes = 0usize;
        let mut entry_count = 0usize;
        let entries = archive
            .entries()
            .map_err(|e| format!("Invalid TAR stream: {}", e))?;
        for entry_res in entries {
            entry_count += 1;
            if entry_count > MAX_ARCHIVE_ENTRIES {
                return Err(format!(
                    "TAR archive exceeds maximum entry count ({})",
                    MAX_ARCHIVE_ENTRIES
                ));
            }
            let mut entry = entry_res.map_err(|e| format!("Corrupt TAR entry: {}", e))?;
            let entry_type = entry.header().entry_type();
            if entry_type.is_dir() {
                continue;
            }
            if !entry_type.is_file() {
                return Err("TAR archive contains unsupported non-regular entry (symlink/special)".to_string());
            }
            let path_str = entry
                .path()
                .map_err(|e| format!("Invalid TAR entry path: {}", e))?
                .to_string_lossy()
                .to_string();
            let clean_path = validate_archive_entry_path(&path_str)?;
            if clean_path.is_empty() {
                continue;
            }
            let declared_size = entry.size();
            if declared_size > MAX_ARCHIVE_ENTRY_BYTES as u64 {
                return Err(format!(
                    "TAR entry '{}' exceeds per-entry size cap ({} bytes)",
                    clean_path, MAX_ARCHIVE_ENTRY_BYTES
                ));
            }
            let mut limited = (&mut entry).take((MAX_ARCHIVE_ENTRY_BYTES + 1) as u64);
            let data = read_bounded_stream(&mut limited, MAX_ARCHIVE_ENTRY_BYTES, None, &clean_path)?;
            total_bytes = total_bytes
                .checked_add(data.len())
                .ok_or_else(|| "TAR extracted size overflow".to_string())?;
            if total_bytes > MAX_DECOMPRESSED_ARCHIVE_BYTES {
                return Err(format!(
                    "TAR extracted contents exceed maximum allowed size ({} bytes)",
                    MAX_DECOMPRESSED_ARCHIVE_BYTES
                ));
            }
            out_entries.insert(clean_path, data);
        }
        if out_entries.is_empty() {
            return Err("Extracted TAR archive contained no files".to_string());
        }
        Ok(out_entries)
    }

    fn extract_zip_bytes(
        bytes: &[u8],
        compressed_len: Option<usize>,
    ) -> Result<BTreeMap<String, Vec<u8>>, String> {
        let mut zip = ZipArchive::new(Cursor::new(bytes))
            .map_err(|e| format!("Invalid ZIP archive: {}", e))?;
        if zip.len() > MAX_ARCHIVE_ENTRIES {
            return Err(format!(
                "ZIP archive exceeds maximum entry count ({})",
                MAX_ARCHIVE_ENTRIES
            ));
        }
        // Check LFH vs CDFH consistency, duplicate names, overlaps, and unlisted local headers (CVE-2026-115905).
        zip.validate_header_consistency()
            .map_err(|e| format!("ZIP header consistency check failed: {}", e))?;
        let mut out_entries = BTreeMap::new();
        let mut total_bytes = 0usize;
        for i in 0..zip.len() {
            let mut file = zip
                .by_index(i)
                .map_err(|e| format!("Corrupt ZIP entry #{}: {}", i, e))?;
            let raw_name = file
                .name()
                .map_err(|e| format!("Invalid ZIP entry filename #{}: {}", i, e))?
                .into_owned();
            if file.is_symlink() || is_zip_symlink(file.unix_mode()) {
                return Err(format!("ZIP entry '{}' is a symlink (not allowed)", raw_name));
            }
            if file.is_dir() {
                continue;
            }
            let clean_path = validate_archive_entry_path(&raw_name)?;
            if clean_path.is_empty() {
                continue;
            }
            if file.size() > MAX_ARCHIVE_ENTRY_BYTES as u64 {
                return Err(format!(
                    "ZIP entry '{}' exceeds per-entry size cap ({} bytes)",
                    clean_path, MAX_ARCHIVE_ENTRY_BYTES
                ));
            }
            let mut limited = (&mut file).take((MAX_ARCHIVE_ENTRY_BYTES + 1) as u64);
            let data = read_bounded_stream(&mut limited, MAX_ARCHIVE_ENTRY_BYTES, None, &clean_path)?;
            total_bytes = total_bytes
                .checked_add(data.len())
                .ok_or_else(|| "ZIP extracted size overflow".to_string())?;
            if total_bytes > MAX_DECOMPRESSED_ARCHIVE_BYTES {
                return Err(format!(
                    "ZIP extracted contents exceed maximum allowed size ({} bytes)",
                    MAX_DECOMPRESSED_ARCHIVE_BYTES
                ));
            }
            if let Some(comp_len) = compressed_len {
                if total_bytes > RATIO_CHECK_MIN_BYTES
                    && total_bytes > comp_len.max(1).saturating_mul(MAX_DECOMPRESSION_RATIO)
                {
                    return Err(format!(
                        "ZIP archive exceeded maximum decompression ratio ({}x)",
                        MAX_DECOMPRESSION_RATIO
                    ));
                }
            }
            out_entries.insert(clean_path, data);
        }
        if out_entries.is_empty() {
            return Err("Extracted ZIP archive contained no files".to_string());
        }
        Ok(out_entries)
    }
}
