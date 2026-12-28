use crate::community_registry::{
    detect_skill_collision, load_community_sources, load_revocations_cache, match_skill_revocation,
    save_community_sources, CommunitySkillProvenance, RevocationAdvisoryDto,
};
use crate::skill_security::{
    format_community_skill_uri, validate_semver, validate_skill_markdown, validate_skill_slug,
    SkillSecurityReport, MAX_SKILL_BYTES,
};
use crate::skills_bundle::parse_skill_metadata;
use chrono::Utc;
use ensemble_core::fs_secure::write_private_file;
use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::{Cursor, Read};
use std::path::{Component, Path};
use tar::{Archive as TarArchive, EntryType};
use zip::ZipArchive;

pub const MAX_SKILL_ARCHIVE_BYTES: u64 = 5 * 1024 * 1024;
pub const MAX_SKILL_ARCHIVE_UNCOMPRESSED_BYTES: usize = 10 * 1024 * 1024;
pub const MAX_SKILL_ARCHIVE_ENTRIES: usize = 512;
pub const MAX_SKILLS_IN_ARCHIVE: usize = 100;
const MAX_ARCHIVE_JSON_BYTES: usize = 1024 * 1024;
const MIN_DESCRIPTION_LEN: usize = 10;

pub const SKILL_CATEGORIES: &[&str] = &["craft", "canon", "lore", "publishing", "utility"];

const FORBIDDEN_SCRIPT_EXTENSIONS: &[&str] = &[
    "sh", "py", "js", "mjs", "cjs", "ts", "ps1", "psm1", "bat", "cmd", "exe", "dll", "so", "dylib",
    "rb", "pl", "php", "lua", "jar",
];

pub fn skill_subcategories_for(category: &str) -> &'static [&'static str] {
    match category.trim().to_ascii_lowercase().as_str() {
        "craft" => &[
            "prose-and-dialogue",
            "pacing-and-structure",
            "character-and-relationships",
            "genre-and-tone",
        ],
        "canon" => &[
            "fandom-mechanics",
            "fandom-dossier",
            "timeline-and-continuity",
            "crossover-integration",
        ],
        "lore" => &[
            "descriptive-world",
            "magic-and-power-systems",
            "factions-and-politics",
            "lore-graph-templates",
        ],
        "publishing" => &[
            "workskin-and-layout",
            "tagging-and-metadata",
            "html-and-accessibility",
        ],
        "utility" => &[
            "beta-and-proofing",
            "research-and-intake",
            "localization-and-scripts",
        ],
        _ => &[],
    }
}

pub fn is_valid_skill_category(category: &str) -> bool {
    let clean = category.trim().to_ascii_lowercase();
    SKILL_CATEGORIES.contains(&clean.as_str())
}

pub fn is_valid_skill_subcategory(category: &str, subcategory: &str) -> bool {
    let clean_sub = subcategory.trim().to_ascii_lowercase();
    skill_subcategories_for(category).contains(&clean_sub.as_str())
}

/// Checks whether a filename uses one of the supported skill package extensions:
/// `.md`, `.tar.gz`, `.tgz`, or `.zip` (rejecting bare non-tar `.gz`).
pub fn skill_package_format(path: &Path) -> Option<&'static str> {
    let name = path.file_name()?.to_str()?.trim().to_ascii_lowercase();
    if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        Some("tar.gz")
    } else if name.ends_with(".zip") {
        Some("zip")
    } else if name.ends_with(".md") {
        Some("md")
    } else {
        None
    }
}

pub fn is_supported_skill_package_path(path: &Path) -> bool {
    skill_package_format(path).is_some()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrontmatterValidationResult {
    pub metadata_valid: bool,
    pub metadata_errors: Vec<String>,
    pub metadata_warnings: Vec<String>,
    pub slug: String,
    pub author: String,
    pub uri: String,
    pub title: String,
    pub description: String,
    pub version: Option<String>,
    pub category: Option<String>,
    pub subcategory: Option<String>,
    pub tags: Vec<String>,
    pub fandom: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalSkillPackageCandidate {
    pub slug: String,
    pub author: String,
    pub uri: String,
    pub title: String,
    pub description: String,
    pub version: Option<String>,
    pub category: Option<String>,
    pub subcategory: Option<String>,
    pub tags: Vec<String>,
    pub fandom: Option<String>,
    pub byte_size: usize,
    pub sha256_hex: String,
    pub selectable: bool,
    pub passed_security: bool,
    pub metadata_valid: bool,
    pub metadata_errors: Vec<String>,
    pub metadata_warnings: Vec<String>,
    pub revoked: bool,
    pub revocation_advisory_id: Option<String>,
    pub revocation_reason: Option<String>,
    pub sha_mismatch: bool,
    pub collision_message: Option<String>,
    pub report: SkillSecurityReport,
}

#[derive(Debug, Clone)]
pub struct StagedLocalSkillCandidate {
    pub slug: String,
    pub author: String,
    pub uri: String,
    pub version: String,
    pub category: Option<String>,
    pub subcategory: Option<String>,
    pub repo: String,
    pub release_tag: Option<String>,
    pub commit_sha: String,
    pub install_mode: String,
    pub sha256_hex: String,
    pub markdown: String,
}

#[derive(Debug, Clone)]
pub struct LocalSkillPackageInspection {
    pub source_name: String,
    pub package_format: String,
    pub archive_verified_ci: bool,
    pub archive_version_id: Option<String>,
    pub archive_repository: Option<String>,
    pub archive_verdict: Option<String>,
    pub archive_errors: Vec<String>,
    pub candidates: Vec<LocalSkillPackageCandidate>,
    pub staged_candidates: BTreeMap<String, StagedLocalSkillCandidate>,
}

#[derive(Debug, Clone)]
pub struct LocalSkillPackageInstallOutcome {
    pub installed_slugs: Vec<String>,
    pub installed_uris: Vec<String>,
    pub skipped_messages: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ArchivePackageMeta {
    #[serde(default)]
    version_id: Option<String>,
    #[serde(default)]
    tag_name: Option<String>,
    #[serde(default)]
    commit_sha: Option<String>,
    #[serde(default)]
    repository: Option<String>,
    #[serde(default)]
    verdict: Option<String>,
    #[serde(default)]
    content_sha256: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ArchiveSkillManifestEntry {
    slug: String,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    sha256: Option<String>,
    #[serde(default)]
    verdict: Option<String>,
    #[serde(default)]
    final_verdict: Option<String>,
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    subcategory: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ArchiveSkillsIndexOrManifest {
    #[serde(default)]
    version_id: Option<String>,
    #[serde(default)]
    tag_name: Option<String>,
    #[serde(default)]
    commit_sha: Option<String>,
    #[serde(default)]
    repository: Option<String>,
    #[serde(default)]
    verdict: Option<String>,
    #[serde(default)]
    content_sha256: Option<String>,
    #[serde(default)]
    skills: Vec<ArchiveSkillManifestEntry>,
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(out, "{:02x}", b);
    }
    out
}

fn compute_content_sha256(entries: &[(String, String)]) -> String {
    let mut pairs: Vec<(&str, String)> = entries
        .iter()
        .map(|(slug, sha)| (slug.as_str(), sha.to_ascii_lowercase()))
        .collect();
    pairs.sort_by(|a, b| a.0.cmp(b.0).then_with(|| a.1.cmp(&b.1)));
    let mut input = String::new();
    for (slug, sha) in pairs {
        input.push_str(slug);
        input.push('\t');
        input.push_str(&sha);
        input.push('\n');
    }
    sha256_hex(input.as_bytes())
}

fn extract_raw_frontmatter(raw: &str) -> Option<&str> {
    let trimmed = raw.trim_start();
    trimmed
        .strip_prefix("---\r\n")
        .and_then(|rest| rest.find("\r\n---").map(|idx| &rest[..idx]))
        .or_else(|| {
            trimmed
                .strip_prefix("---\n")
                .and_then(|rest| rest.find("\n---").map(|idx| &rest[..idx]))
        })
}

fn extract_fm_scalar(fm: &str, key: &str) -> Option<String> {
    let prefix = format!("{}:", key);
    for line in fm.lines() {
        let clean = line.trim();
        if clean.is_empty() || clean.starts_with('#') {
            continue;
        }
        if let Some(rest) = clean.strip_prefix(&prefix) {
            let val = rest.trim().trim_matches('"').trim_matches('\'').trim();
            if !val.is_empty() {
                return Some(val.to_string());
            }
            return None;
        }
    }
    None
}

fn normalize_slug_value(raw: &str) -> String {
    raw.trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches(|c| c == '-' || c == '_')
        .to_string()
}

/// Validates required bundled YAML frontmatter (`name`, `author`, `version`, `description`)
/// and optional `category` / `subcategory` taxonomy values for local `.md`, `.tar.gz`, and `.zip`
/// imports so every imported skill gets a deterministic canonical MCP URI handle.
pub fn validate_bundled_skill_frontmatter(
    markdown: &str,
    fallback_author: Option<&str>,
    fallback_slug: Option<&str>,
) -> FrontmatterValidationResult {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    let Some(fm) = extract_raw_frontmatter(markdown) else {
        errors.push(
            "Missing YAML frontmatter block (`--- ... ---`) with required fields: name, author, version, and description."
                .to_string(),
        );
        let slug = fallback_slug
            .and_then(|s| validate_skill_slug(s).ok())
            .unwrap_or_else(|| "invalid-skill".to_string());
        let author = fallback_author
            .and_then(|a| validate_skill_slug(&normalize_slug_value(a)).ok())
            .unwrap_or_else(|| "local".to_string());
        return FrontmatterValidationResult {
            metadata_valid: false,
            metadata_errors: errors,
            metadata_warnings: warnings,
            uri: format_community_skill_uri(&author, &slug),
            slug,
            author,
            title: "Untitled Skill".to_string(),
            description: String::new(),
            version: None,
            category: None,
            subcategory: None,
            tags: Vec::new(),
            fandom: None,
        };
    };

    let raw_name = extract_fm_scalar(fm, "name");
    let raw_author = extract_fm_scalar(fm, "author");
    let raw_version = extract_fm_scalar(fm, "version");
    let raw_desc = extract_fm_scalar(fm, "description");
    let parsed = parse_skill_metadata(
        markdown,
        raw_name.as_deref().or(fallback_slug).unwrap_or("skill"),
    );

    let slug = match raw_name.as_deref() {
        Some(n) => match validate_skill_slug(n) {
            Ok(valid) => valid,
            Err(err) => {
                errors.push(format!("Invalid frontmatter 'name' ({}): {}", n, err));
                fallback_slug
                    .and_then(|s| validate_skill_slug(s).ok())
                    .unwrap_or_else(|| "invalid-skill".to_string())
            }
        },
        None => match fallback_slug.and_then(|s| validate_skill_slug(s).ok()) {
            Some(valid) => {
                errors.push(
                    "Missing required frontmatter field 'name' (lowercase slug, 2 to 64 chars)."
                        .to_string(),
                );
                valid
            }
            None => {
                errors.push(
                    "Missing required frontmatter field 'name' (lowercase slug, 2 to 64 chars)."
                        .to_string(),
                );
                "invalid-skill".to_string()
            }
        },
    };

    let author = match raw_author.as_deref() {
        Some(a) => {
            let normalized = normalize_slug_value(a);
            match validate_skill_slug(&normalized) {
                Ok(valid) => valid,
                Err(err) => {
                    errors.push(format!("Invalid frontmatter 'author' ({}): {}", a, err));
                    "local".to_string()
                }
            }
        }
        None => match fallback_author
            .map(normalize_slug_value)
            .and_then(|s| validate_skill_slug(&s).ok())
        {
            Some(valid) => valid,
            None => {
                errors.push(
                    "Missing required frontmatter field 'author' (author handle slug, 2 to 64 chars)."
                        .to_string(),
                );
                "local".to_string()
            }
        },
    };

    let version = match raw_version.as_deref() {
        Some(v) => match validate_semver(v) {
            Ok(valid) => Some(valid),
            Err(err) => {
                errors.push(format!("Invalid frontmatter 'version': {}", err));
                Some(v.to_string())
            }
        },
        None => {
            errors.push(
                "Missing required frontmatter field 'version' (strict SemVer MAJOR.MINOR.PATCH)."
                    .to_string(),
            );
            None
        }
    };

    let description = raw_desc.unwrap_or_default();
    if description.trim().chars().count() < MIN_DESCRIPTION_LEN {
        errors.push(format!(
            "Missing or too short frontmatter field 'description' (minimum {} characters).",
            MIN_DESCRIPTION_LEN
        ));
    }

    let category = parsed.category.clone();
    let subcategory = parsed.subcategory.clone();
    match (category.as_deref(), subcategory.as_deref()) {
        (Some(cat), Some(sub)) => {
            if !is_valid_skill_category(cat) {
                warnings.push(format!(
                    "Unrecognized skill category '{}'. Valid values: {}.",
                    cat,
                    SKILL_CATEGORIES.join(", ")
                ));
            } else if !is_valid_skill_subcategory(cat, sub) {
                warnings.push(format!(
                    "Subcategory '{}' does not belong to category '{}'. Valid values: {}.",
                    sub,
                    cat,
                    skill_subcategories_for(cat).join(", ")
                ));
            }
        }
        (Some(cat), None) => {
            if !is_valid_skill_category(cat) {
                warnings.push(format!(
                    "Unrecognized skill category '{}'. Valid values: {}.",
                    cat,
                    SKILL_CATEGORIES.join(", ")
                ));
            } else {
                warnings.push(
                    "Optional frontmatter field 'subcategory' is omitted; marketplace filters will group under category only."
                        .to_string(),
                );
            }
        }
        (None, Some(sub)) => {
            warnings.push(format!(
                "Frontmatter sets 'subcategory: {}' without a 'category'. Add one of: {}.",
                sub,
                SKILL_CATEGORIES.join(", ")
            ));
        }
        (None, None) => {
            warnings.push(
                "Optional frontmatter fields 'category' and 'subcategory' are omitted."
                    .to_string(),
            );
        }
    }

    let uri = format_community_skill_uri(&author, &slug);
    FrontmatterValidationResult {
        metadata_valid: errors.is_empty(),
        metadata_errors: errors,
        metadata_warnings: warnings,
        slug,
        author,
        uri,
        title: parsed.title,
        description,
        version,
        category,
        subcategory,
        tags: parsed.tags,
        fandom: parsed.fandom,
    }
}

fn validate_archive_entry_path(raw: &str) -> Result<Vec<String>, String> {
    if raw.is_empty() || raw.contains('\0') || raw.contains('\\') || raw.starts_with('/') {
        return Err(format!("Unsafe archive entry path '{}'.", raw));
    }
    let mut parts = Vec::new();
    for seg in raw.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            return Err(format!("Blocked path traversal in archive entry '{}'.", raw));
        }
        parts.push(seg.to_string());
    }
    Ok(parts)
}

fn is_forbidden_script_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let Some((_, ext)) = lower.rsplit_once('.') else {
        return false;
    };
    FORBIDDEN_SCRIPT_EXTENSIONS.contains(&ext)
}

fn read_bounded_reader<R: Read>(reader: R, max_bytes: usize, label: &str) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    let mut limited = reader.take((max_bytes + 1) as u64);
    limited
        .read_to_end(&mut buf)
        .map_err(|e| format!("Failed reading {}: {}", label, e))?;
    if buf.len() > max_bytes {
        return Err(format!(
            "{} exceeds maximum allowed size of {} bytes.",
            label, max_bytes
        ));
    }
    Ok(buf)
}

struct ExtractedArchiveContents {
    package_meta: Option<ArchivePackageMeta>,
    skills_index: Option<ArchiveSkillsIndexOrManifest>,
    bundle_manifest: Option<ArchiveSkillsIndexOrManifest>,
    skills: BTreeMap<String, (String, Vec<u8>)>,
    archive_errors: Vec<String>,
}

fn collect_archive_entry(
    parts: &[String],
    bytes: Vec<u8>,
    out: &mut ExtractedArchiveContents,
    raw_name: &str,
) {
    if parts.is_empty() {
        return;
    }
    let file_name = parts.last().map(String::as_str).unwrap_or("");
    if is_forbidden_script_name(file_name) {
        out.archive_errors.push(format!(
            "Forbidden executable or script file '{}' found inside archive.",
            raw_name
        ));
        return;
    }

    let lowered_name = file_name.to_ascii_lowercase();
    if parts.len() == 1 {
        match lowered_name.as_str() {
            "package-meta.json" => {
                if bytes.len() <= MAX_ARCHIVE_JSON_BYTES {
                    match serde_json::from_slice::<ArchivePackageMeta>(&bytes) {
                        Ok(meta) => out.package_meta = Some(meta),
                        Err(e) => out
                            .archive_errors
                            .push(format!("Invalid package-meta.json: {}", e)),
                    }
                } else {
                    out.archive_errors
                        .push("package-meta.json exceeds 1 MiB limit.".to_string());
                }
            }
            "skills-index.json" => {
                if bytes.len() <= MAX_ARCHIVE_JSON_BYTES {
                    match serde_json::from_slice::<ArchiveSkillsIndexOrManifest>(&bytes) {
                        Ok(idx) => out.skills_index = Some(idx),
                        Err(e) => out
                            .archive_errors
                            .push(format!("Invalid skills-index.json: {}", e)),
                    }
                } else {
                    out.archive_errors
                        .push("skills-index.json exceeds 1 MiB limit.".to_string());
                }
            }
            "bundle-manifest.json" => {
                if bytes.len() <= MAX_ARCHIVE_JSON_BYTES {
                    match serde_json::from_slice::<ArchiveSkillsIndexOrManifest>(&bytes) {
                        Ok(mf) => out.bundle_manifest = Some(mf),
                        Err(e) => out
                            .archive_errors
                            .push(format!("Invalid bundle-manifest.json: {}", e)),
                    }
                } else {
                    out.archive_errors
                        .push("bundle-manifest.json exceeds 1 MiB limit.".to_string());
                }
            }
            _ => {}
        }
        return;
    }

    if parts.len() == 2 && lowered_name == "skill.md" {
        if out.skills.len() >= MAX_SKILLS_IN_ARCHIVE {
            out.archive_errors.push(format!(
                "Archive exceeds maximum of {} skills.",
                MAX_SKILLS_IN_ARCHIVE
            ));
            return;
        }
        let slug_raw = &parts[0];
        match validate_skill_slug(slug_raw) {
            Ok(slug) => {
                if bytes.len() > MAX_SKILL_BYTES {
                    out.archive_errors.push(format!(
                        "Skill '{}/SKILL.md' exceeds maximum size of {} bytes.",
                        slug, MAX_SKILL_BYTES
                    ));
                    return;
                }
                out.skills.insert(slug, (raw_name.to_string(), bytes));
            }
            Err(err) => {
                out.archive_errors.push(format!(
                    "Invalid skill folder name '{}' in archive: {}",
                    slug_raw, err
                ));
            }
        }
    }
}

fn strip_single_wrapper_dir(raw_entries: Vec<(Vec<String>, Vec<u8>, String)>) -> Vec<(Vec<String>, Vec<u8>, String)> {
    let has_top_level_known = raw_entries.iter().any(|(parts, _, _)| {
        parts.len() == 1
            && matches!(
                parts[0].to_ascii_lowercase().as_str(),
                "package-meta.json" | "skills-index.json" | "bundle-manifest.json"
            )
    });
    let has_top_level_skill = raw_entries
        .iter()
        .any(|(parts, _, _)| parts.len() == 2 && parts[1].eq_ignore_ascii_case("SKILL.md"));
    if has_top_level_known || has_top_level_skill {
        return raw_entries;
    }

    let roots: BTreeSet<&str> = raw_entries
        .iter()
        .filter_map(|(parts, _, _)| parts.first().map(String::as_str))
        .collect();
    if roots.len() != 1 {
        return raw_entries;
    }

    raw_entries
        .into_iter()
        .filter_map(|(parts, bytes, raw_name)| {
            if parts.len() <= 1 {
                None
            } else {
                Some((parts[1..].to_vec(), bytes, raw_name))
            }
        })
        .collect()
}

fn extract_tar_gz_bytes(archive_bytes: &[u8]) -> Result<ExtractedArchiveContents, String> {
    let decoder = GzDecoder::new(Cursor::new(archive_bytes));
    let mut tar = TarArchive::new(decoder);
    let mut total_uncompressed: usize = 0;
    let mut entry_count: usize = 0;
    let mut raw_entries = Vec::new();
    let mut errors = Vec::new();

    let entries = tar
        .entries()
        .map_err(|e| format!("Invalid .tar.gz archive: {}", e))?;
    for entry_res in entries {
        entry_count += 1;
        if entry_count > MAX_SKILL_ARCHIVE_ENTRIES {
            return Err(format!(
                "Archive exceeds maximum of {} entries.",
                MAX_SKILL_ARCHIVE_ENTRIES
            ));
        }
        let entry = entry_res.map_err(|e| format!("Failed reading .tar.gz entry: {}", e))?;
        let raw_name = entry
            .path()
            .map_err(|e| format!("Invalid .tar.gz entry path: {}", e))?
            .to_string_lossy()
            .to_string();
        let entry_type = entry.header().entry_type();
        if matches!(entry_type, EntryType::Symlink | EntryType::Link) {
            return Err(format!(
                "Blocked symlink or hardlink entry '{}' in archive.",
                raw_name
            ));
        }
        let parts = validate_archive_entry_path(&raw_name)?;
        if entry_type.is_dir() || parts.is_empty() {
            continue;
        }
        if !entry_type.is_file() {
            errors.push(format!("Skipped unsupported archive entry '{}'.", raw_name));
            continue;
        }

        let remaining = MAX_SKILL_ARCHIVE_UNCOMPRESSED_BYTES.saturating_sub(total_uncompressed);
        let bytes = read_bounded_reader(entry, remaining.min(MAX_ARCHIVE_JSON_BYTES), &raw_name)?;
        total_uncompressed = total_uncompressed.saturating_add(bytes.len());
        if total_uncompressed > MAX_SKILL_ARCHIVE_UNCOMPRESSED_BYTES {
            return Err(format!(
                "Archive exceeds total uncompressed limit of {} bytes.",
                MAX_SKILL_ARCHIVE_UNCOMPRESSED_BYTES
            ));
        }
        raw_entries.push((parts, bytes, raw_name));
    }

    let mut out = ExtractedArchiveContents {
        package_meta: None,
        skills_index: None,
        bundle_manifest: None,
        skills: BTreeMap::new(),
        archive_errors: errors,
    };
    for (parts, bytes, raw_name) in strip_single_wrapper_dir(raw_entries) {
        collect_archive_entry(&parts, bytes, &mut out, &raw_name);
    }
    Ok(out)
}

fn is_zip_symlink(unix_mode: Option<u32>) -> bool {
    unix_mode
        .map(|mode| (mode & 0o170000) == 0o120000)
        .unwrap_or(false)
}

fn extract_zip_bytes(archive_bytes: &[u8]) -> Result<ExtractedArchiveContents, String> {
    let mut archive = ZipArchive::new(Cursor::new(archive_bytes))
        .map_err(|e| format!("Invalid .zip archive: {}", e))?;
    if archive.len() > MAX_SKILL_ARCHIVE_ENTRIES {
        return Err(format!(
            "Archive exceeds maximum of {} entries.",
            MAX_SKILL_ARCHIVE_ENTRIES
        ));
    }
    archive
        .validate_header_consistency()
        .map_err(|e| format!("ZIP header consistency check failed: {}", e))?;

    let mut total_uncompressed: usize = 0;
    let mut raw_entries = Vec::new();
    let errors = Vec::new();

    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| format!("Failed reading .zip entry #{}: {}", i, e))?;
        let raw_name = entry
            .name()
            .map_err(|e| format!("Invalid .zip entry filename #{}: {}", i, e))?
            .into_owned();
        if entry.is_symlink() || is_zip_symlink(entry.unix_mode()) {
            return Err(format!("Blocked symlink entry '{}' in archive.", raw_name));
        }
        let parts = validate_archive_entry_path(&raw_name)?;
        if entry.is_dir() || parts.is_empty() {
            continue;
        }
        let remaining = MAX_SKILL_ARCHIVE_UNCOMPRESSED_BYTES.saturating_sub(total_uncompressed);
        let bytes = read_bounded_reader(entry, remaining.min(MAX_ARCHIVE_JSON_BYTES), &raw_name)?;
        total_uncompressed = total_uncompressed.saturating_add(bytes.len());
        if total_uncompressed > MAX_SKILL_ARCHIVE_UNCOMPRESSED_BYTES {
            return Err(format!(
                "Archive exceeds total uncompressed limit of {} bytes.",
                MAX_SKILL_ARCHIVE_UNCOMPRESSED_BYTES
            ));
        }
        raw_entries.push((parts, bytes, raw_name));
    }

    let mut out = ExtractedArchiveContents {
        package_meta: None,
        skills_index: None,
        bundle_manifest: None,
        skills: BTreeMap::new(),
        archive_errors: errors,
    };
    for (parts, bytes, raw_name) in strip_single_wrapper_dir(raw_entries) {
        collect_archive_entry(&parts, bytes, &mut out, &raw_name);
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn evaluate_extracted_skill(
    skills_root: &Path,
    advisories: &[RevocationAdvisoryDto],
    file_name: &str,
    markdown: &str,
    raw_bytes: &[u8],
    fallback_author: Option<&str>,
    fallback_slug: Option<&str>,
    expected_sha256: Option<&str>,
    archive_verdict_ok: bool,
    archive_repo: Option<&str>,
    archive_release_tag: Option<&str>,
    archive_commit_sha: Option<&str>,
    install_mode: &str,
    manifest_category: Option<&str>,
    manifest_subcategory: Option<&str>,
    has_archive_errors: bool,
) -> (LocalSkillPackageCandidate, Option<StagedLocalSkillCandidate>) {
    let computed_sha = sha256_hex(raw_bytes);
    let report = validate_skill_markdown(file_name, markdown);
    let fm = validate_bundled_skill_frontmatter(markdown, fallback_author, fallback_slug);

    let sha_mismatch = expected_sha256
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .is_some_and(|exp| !exp.eq_ignore_ascii_case(&computed_sha));

    let repo_label = archive_repo
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| format!("local/{}", fm.author));

    let revocation = match_skill_revocation(
        &computed_sha,
        archive_commit_sha,
        Some(&repo_label),
        None,
        advisories,
    );

    let collision_message = detect_skill_collision(skills_root, &fm.author, &fm.slug, &repo_label);

    let category = fm
        .category
        .clone()
        .or_else(|| manifest_category.map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty()));
    let subcategory = fm.subcategory.clone().or_else(|| {
        manifest_subcategory
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
    });

    let selectable = report.allowed
        && fm.metadata_valid
        && revocation.is_none()
        && !sha_mismatch
        && archive_verdict_ok
        && !has_archive_errors;

    let staged = if selectable {
        fm.version.clone().map(|version| StagedLocalSkillCandidate {
            slug: fm.slug.clone(),
            author: fm.author.clone(),
            uri: fm.uri.clone(),
            version,
            category: category.clone(),
            subcategory: subcategory.clone(),
            repo: repo_label,
            release_tag: archive_release_tag.map(str::to_string),
            commit_sha: archive_commit_sha.unwrap_or("local").to_string(),
            install_mode: install_mode.to_string(),
            sha256_hex: computed_sha.clone(),
            markdown: markdown.to_string(),
        })
    } else {
        None
    };

    let candidate = LocalSkillPackageCandidate {
        slug: fm.slug,
        author: fm.author,
        uri: fm.uri,
        title: fm.title,
        description: fm.description,
        version: fm.version,
        category,
        subcategory,
        tags: fm.tags,
        fandom: fm.fandom,
        byte_size: raw_bytes.len(),
        sha256_hex: computed_sha,
        selectable,
        passed_security: report.allowed,
        metadata_valid: fm.metadata_valid,
        metadata_errors: fm.metadata_errors,
        metadata_warnings: fm.metadata_warnings,
        revoked: revocation.is_some(),
        revocation_advisory_id: revocation.map(|a| a.advisory_id.clone()),
        revocation_reason: revocation.map(|a| a.reason.clone()),
        sha_mismatch,
        collision_message,
        report,
    };

    (candidate, staged)
}

/// Inspects a local `.md`, `.tar.gz`/`.tgz`, or `.zip` skill package without writing to `skills_root`.
pub fn inspect_local_skill_package(
    source_path: &Path,
    skills_root: &Path,
    local_dev: bool,
) -> Result<LocalSkillPackageInspection, String> {
    if source_path
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err("Skill package path cannot contain '..' traversal segments.".to_string());
    }
    let meta = fs::symlink_metadata(source_path)
        .map_err(|e| format!("Failed accessing skill package {}: {}", source_path.display(), e))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err("Skill package path must be a regular file (symlinks rejected).".to_string());
    }

    let format = skill_package_format(source_path).ok_or_else(|| {
        "Unsupported skill package format. Expected .md, .tar.gz, .tgz, or .zip.".to_string()
    })?;
    let source_name = source_path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "skill-package".to_string());

    let advisories = load_revocations_cache(skills_root, local_dev)
        .map(|c| c.revocations.advisories)
        .unwrap_or_default();

    if format == "md" {
        if meta.len() > MAX_SKILL_BYTES as u64 {
            return Err(format!(
                "Skill Markdown file exceeds maximum allowed size ({} bytes).",
                MAX_SKILL_BYTES
            ));
        }
        let mut file = OpenOptions::new()
            .read(true)
            .open(source_path)
            .map_err(|e| format!("Failed opening skill file: {}", e))?;
        let raw_bytes = read_bounded_reader(&mut file, MAX_SKILL_BYTES, &source_name)?;
        let markdown = String::from_utf8(raw_bytes.clone())
            .map_err(|_| "Skill file must be valid UTF-8 Markdown text.".to_string())?;
        let fallback_slug = source_path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(normalize_slug_value)
            .filter(|s| !s.is_empty());

        let (cand, staged) = evaluate_extracted_skill(
            skills_root,
            &advisories,
            &source_name,
            &markdown,
            &raw_bytes,
            None,
            fallback_slug.as_deref(),
            None,
            true,
            None,
            None,
            None,
            "local-md",
            None,
            None,
            false,
        );
        let mut staged_map = BTreeMap::new();
        if let Some(s) = staged {
            staged_map.insert(s.slug.clone(), s);
        }
        return Ok(LocalSkillPackageInspection {
            source_name,
            package_format: "md".to_string(),
            archive_verified_ci: false,
            archive_version_id: None,
            archive_repository: None,
            archive_verdict: None,
            archive_errors: Vec::new(),
            candidates: vec![cand],
            staged_candidates: staged_map,
        });
    }

    if meta.len() > MAX_SKILL_ARCHIVE_BYTES {
        return Err(format!(
            "Skill archive exceeds maximum compressed size of {} bytes.",
            MAX_SKILL_ARCHIVE_BYTES
        ));
    }
    let mut file = OpenOptions::new()
        .read(true)
        .open(source_path)
        .map_err(|e| format!("Failed opening skill archive: {}", e))?;
    let archive_bytes =
        read_bounded_reader(&mut file, MAX_SKILL_ARCHIVE_BYTES as usize, &source_name)?;

    let extracted = if format == "tar.gz" {
        extract_tar_gz_bytes(&archive_bytes)?
    } else {
        extract_zip_bytes(&archive_bytes)?
    };

    let mut archive_errors = extracted.archive_errors;
    if extracted.skills.is_empty() {
        archive_errors.push(
            "No '<slug>/SKILL.md' entries were found inside the archive.".to_string(),
        );
    }

    let manifest_ref = extracted
        .bundle_manifest
        .as_ref()
        .or(extracted.skills_index.as_ref());
    let archive_version_id = extracted
        .package_meta
        .as_ref()
        .and_then(|m| m.version_id.clone().or_else(|| m.tag_name.clone()))
        .or_else(|| manifest_ref.and_then(|m| m.version_id.clone().or_else(|| m.tag_name.clone())));
    let archive_repository = extracted
        .package_meta
        .as_ref()
        .and_then(|m| m.repository.clone())
        .or_else(|| manifest_ref.and_then(|m| m.repository.clone()));
    let archive_commit_sha = extracted
        .package_meta
        .as_ref()
        .and_then(|m| m.commit_sha.clone())
        .or_else(|| manifest_ref.and_then(|m| m.commit_sha.clone()));
    let archive_verdict = extracted
        .package_meta
        .as_ref()
        .and_then(|m| m.verdict.clone())
        .or_else(|| manifest_ref.and_then(|m| m.verdict.clone()))
        .map(|v| v.trim().to_ascii_uppercase());

    let archive_repo_owner = archive_repository
        .as_deref()
        .and_then(|repo| repo.split_once('/').map(|(owner, _)| owner));

    let has_ci_metadata = extracted.package_meta.is_some()
        || extracted.skills_index.is_some()
        || extracted.bundle_manifest.is_some();

    let archive_verdict_ok = match archive_verdict.as_deref() {
        Some("PASS") | Some("WARN") | None => true,
        Some(other) => {
            archive_errors.push(format!(
                "Archive CI verdict '{}' is not allowed (must be PASS or WARN).",
                other
            ));
            false
        }
    };

    let mut manifest_entries: BTreeMap<String, &ArchiveSkillManifestEntry> = BTreeMap::new();
    if let Some(ref idx) = extracted.skills_index {
        for entry in &idx.skills {
            manifest_entries.insert(entry.slug.to_ascii_lowercase(), entry);
        }
    }
    if let Some(ref mf) = extracted.bundle_manifest {
        for entry in &mf.skills {
            manifest_entries
                .entry(entry.slug.to_ascii_lowercase())
                .or_insert(entry);
        }
    }

    let expected_content_sha = extracted
        .package_meta
        .as_ref()
        .and_then(|m| m.content_sha256.as_deref())
        .or_else(|| manifest_ref.and_then(|m| m.content_sha256.as_deref()));

    if let Some(expected_sha) = expected_content_sha.filter(|s| !s.trim().is_empty()) {
        let pairs: Vec<(String, String)> = extracted
            .skills
            .iter()
            .map(|(slug, (_, bytes))| (slug.clone(), sha256_hex(bytes)))
            .collect();
        let actual_sha = compute_content_sha256(&pairs);
        if !actual_sha.eq_ignore_ascii_case(expected_sha.trim()) {
            archive_errors.push(format!(
                "Archive contentSha256 mismatch (expected {}, computed {}).",
                expected_sha.trim(),
                actual_sha
            ));
        }
    }

    let has_errors = !archive_errors.is_empty();
    let mut candidates = Vec::new();
    let mut staged_candidates = BTreeMap::new();

    for (slug_key, (raw_name, raw_bytes)) in &extracted.skills {
        let markdown = match std::str::from_utf8(raw_bytes) {
            Ok(s) => s,
            Err(_) => {
                archive_errors.push(format!(
                    "Skill '{}' is not valid UTF-8 Markdown text.",
                    raw_name
                ));
                continue;
            }
        };

        let m_entry = manifest_entries.get(slug_key).copied();
        let expected_sha = m_entry.and_then(|e| e.sha256.as_deref());
        let fallback_author = m_entry
            .and_then(|e| e.author.as_deref())
            .or(archive_repo_owner);
        let entry_verdict_ok = match m_entry
            .and_then(|e| e.verdict.as_deref().or(e.final_verdict.as_deref()))
            .map(|v| v.trim().to_ascii_uppercase())
            .as_deref()
        {
            Some("PASS") | Some("WARN") | None => true,
            Some(_) => false,
        };

        let (cand, staged) = evaluate_extracted_skill(
            skills_root,
            &advisories,
            raw_name,
            markdown,
            raw_bytes,
            fallback_author,
            Some(slug_key),
            expected_sha,
            archive_verdict_ok && entry_verdict_ok,
            archive_repository.as_deref(),
            archive_version_id.as_deref(),
            archive_commit_sha.as_deref(),
            "local-archive",
            m_entry.and_then(|e| e.category.as_deref()),
            m_entry.and_then(|e| e.subcategory.as_deref()),
            has_errors,
        );
        if let Some(s) = staged {
            staged_candidates.insert(s.slug.clone(), s);
        }
        candidates.push(cand);
    }

    let archive_verified_ci = has_ci_metadata && archive_verdict_ok && archive_errors.is_empty();

    Ok(LocalSkillPackageInspection {
        source_name,
        package_format: format.to_string(),
        archive_verified_ci,
        archive_version_id,
        archive_repository,
        archive_verdict,
        archive_errors,
        candidates,
        staged_candidates,
    })
}

/// Re-validates and atomically installs selected candidates from a staged local skill package
/// into `skills_root/community/<author>/<slug>/SKILL.md` with provenance metadata.
pub fn install_local_skill_package_candidates(
    skills_root: &Path,
    local_dev: bool,
    candidates: &BTreeMap<String, StagedLocalSkillCandidate>,
    selected_slugs: &[String],
    allow_overwrite: bool,
) -> Result<LocalSkillPackageInstallOutcome, String> {
    let advisories = load_revocations_cache(skills_root, local_dev)
        .map(|c| c.revocations.advisories)
        .unwrap_or_default();

    let mut installed_slugs = Vec::new();
    let mut installed_uris = Vec::new();
    let mut skipped_messages = Vec::new();
    let mut manifest = load_community_sources(skills_root);
    let mut manifest_dirty = false;

    for raw_slug in selected_slugs {
        let key = raw_slug.trim().to_ascii_lowercase();
        let Some(candidate) = candidates.get(&key) else {
            skipped_messages.push(format!("Skipped '{}': not in staged passing set.", raw_slug));
            continue;
        };

        let report = validate_skill_markdown("SKILL.md", &candidate.markdown);
        if !report.allowed {
            skipped_messages.push(format!(
                "Blocked '{}': failed static security re-validation.",
                candidate.slug
            ));
            continue;
        }
        if let Some(adv) = match_skill_revocation(
            &report.sha256_hex,
            Some(&candidate.commit_sha),
            Some(&candidate.repo),
            None,
            &advisories,
        ) {
            skipped_messages.push(format!(
                "Blocked '{}': revoked by advisory {}.",
                candidate.slug, adv.advisory_id
            ));
            continue;
        }
        if let Some(collision) =
            detect_skill_collision(skills_root, &candidate.author, &candidate.slug, &candidate.repo)
        {
            if !allow_overwrite {
                skipped_messages.push(collision);
                continue;
            }
        }

        let dest = skills_root
            .join("community")
            .join(&candidate.author)
            .join(&candidate.slug)
            .join("SKILL.md");
        write_private_file(&dest, candidate.markdown.as_bytes())
            .map_err(|e| format!("Failed writing {}: {}", dest.display(), e))?;

        let prov_key = format!(
            "{}/{}",
            candidate.author.to_ascii_lowercase(),
            candidate.slug.to_ascii_lowercase()
        );
        manifest.skills.insert(
            prov_key,
            CommunitySkillProvenance {
                repo: candidate.repo.clone(),
                owner_id: None,
                branch: candidate
                    .release_tag
                    .clone()
                    .unwrap_or_else(|| "local".to_string()),
                release_tag: candidate.release_tag.clone(),
                commit_sha: candidate.commit_sha.clone(),
                version: candidate.version.clone(),
                sha256: report.sha256_hex.clone(),
                installed_at: Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string(),
                install_mode: candidate.install_mode.clone(),
                category: candidate.category.clone(),
                subcategory: candidate.subcategory.clone(),
            },
        );
        manifest_dirty = true;
        installed_slugs.push(candidate.slug.clone());
        installed_uris.push(candidate.uri.clone());
    }

    if manifest_dirty {
        save_community_sources(skills_root, &manifest)?;
    }

    Ok(LocalSkillPackageInstallOutcome {
        installed_slugs,
        installed_uris,
        skipped_messages,
    })
}
