use crate::skill_security::{
    format_community_skill_uri, validate_remote_author_namespace, validate_semver,
    validate_skill_markdown, validate_skill_slug, SkillSecurityReport,
};
use chrono::Utc;
use ensemble_core::fs_secure::write_private_file;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

pub const REGISTRY_SCHEMA_VERSION: u32 = 1;
const COMMUNITY_SOURCES_FILE_NAME: &str = "community_sources.json";
const REVOCATIONS_CACHE_FILE_NAME: &str = "revocations_cache.json";
const REVOCATIONS_CACHE_LOCAL_FILE_NAME: &str = "revocations_cache.local.json";
const CATALOG_CACHE_FILE_NAME: &str = "catalog_cache.json";
const CATALOG_CACHE_LOCAL_FILE_NAME: &str = "catalog_cache.local.json";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CatalogPackDto {
    pub repo: String,
    pub owner: String,
    pub owner_id: u64,
    #[serde(default)]
    pub branch: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ci_verdict: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subcategory: Option<String>,
    pub commit_sha: String,
    pub skill_count: usize,
    pub skill_ids: Vec<String>,
    pub fetched_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CatalogSkillDto {
    pub id: String,
    pub slug: String,
    pub author: String,
    pub owner_id: u64,
    pub repo: String,
    #[serde(default)]
    pub branch: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ci_verdict: Option<String>,
    pub commit_sha: String,
    pub title: String,
    pub description: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subcategory: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fandom: Option<String>,
    pub byte_size: usize,
    pub sha256: String,
    pub raw_url: String,
    pub install_spec: String,
    pub deep_link: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CatalogDto {
    pub schema_version: u32,
    pub generated_at: String,
    #[serde(default)]
    pub packs: Vec<CatalogPackDto>,
    #[serde(default)]
    pub skills: Vec<CatalogSkillDto>,
}

impl CatalogDto {
    pub fn validate_schema(&self) -> Result<(), String> {
        if self.schema_version != REGISTRY_SCHEMA_VERSION {
            return Err(format!(
                "Unsupported catalog schemaVersion {} (expected {}).",
                self.schema_version, REGISTRY_SCHEMA_VERSION
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RevocationAffectedDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit_sha: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slug: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RevocationAdvisoryDto {
    pub advisory_id: String,
    pub severity: String,
    pub scope: String,
    pub reason: String,
    pub reported_at: String,
    #[serde(default)]
    pub affected: RevocationAffectedDto,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RevocationsDto {
    pub schema_version: u32,
    pub updated_at: String,
    #[serde(default)]
    pub advisories: Vec<RevocationAdvisoryDto>,
}

impl RevocationsDto {
    pub fn empty() -> Self {
        Self {
            schema_version: REGISTRY_SCHEMA_VERSION,
            updated_at: String::new(),
            advisories: Vec::new(),
        }
    }

    pub fn validate_schema(&self) -> Result<(), String> {
        if self.schema_version != REGISTRY_SCHEMA_VERSION {
            return Err(format!(
                "Unsupported revocations schemaVersion {} (expected {}).",
                self.schema_version, REGISTRY_SCHEMA_VERSION
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CommunitySkillProvenance {
    pub repo: String,
    #[serde(default)]
    pub owner_id: Option<u64>,
    #[serde(default)]
    pub branch: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_tag: Option<String>,
    pub commit_sha: String,
    pub version: String,
    pub sha256: String,
    pub installed_at: String,
    pub install_mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subcategory: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CommunitySourcesManifest {
    pub schema_version: u32,
    #[serde(default)]
    pub skills: BTreeMap<String, CommunitySkillProvenance>,
}

impl Default for CommunitySourcesManifest {
    fn default() -> Self {
        Self {
            schema_version: REGISTRY_SCHEMA_VERSION,
            skills: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RevocationsCacheFile {
    pub schema_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub etag: Option<String>,
    pub fetched_at: String,
    pub revocations: RevocationsDto,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CatalogCacheFile {
    pub schema_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub etag: Option<String>,
    pub fetched_at: String,
    pub catalog: CatalogDto,
}

#[derive(Debug, Clone)]
pub struct RemoteSkillInstallCandidate {
    pub author: String,
    pub slug: String,
    pub repo: String,
    pub owner_id: Option<u64>,
    pub branch: String,
    pub release_tag: Option<String>,
    pub commit_sha: String,
    pub version: String,
    pub install_mode: String,
    pub markdown: String,
    pub category: Option<String>,
    pub subcategory: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteSkillSingleInstallOutcome {
    pub installed: bool,
    pub author: String,
    pub slug: String,
    pub uri: String,
    pub installed_path: Option<String>,
    pub collision_message: Option<String>,
    pub revoked_advisory_id: Option<String>,
    pub report: SkillSecurityReport,
}

/// Checks whether a skill matches any global revocation advisory.
/// Mirrors `mizproject-web/libs/marketplace/skills/validation.ts#matchSkillRevocation`.
pub fn match_skill_revocation<'a>(
    sha256: &str,
    commit_sha: Option<&str>,
    repo: Option<&str>,
    owner_id: Option<u64>,
    advisories: &'a [RevocationAdvisoryDto],
) -> Option<&'a RevocationAdvisoryDto> {
    let skill_sha = sha256.trim().to_ascii_lowercase();
    let skill_commit = commit_sha.unwrap_or("").trim().to_ascii_lowercase();
    let skill_repo = repo.unwrap_or("").trim().to_ascii_lowercase();

    for adv in advisories {
        let aff = &adv.affected;
        let adv_sha = aff.sha256.as_deref().unwrap_or("").trim().to_ascii_lowercase();
        let adv_commit = aff
            .commit_sha
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let adv_repo = aff.repo.as_deref().unwrap_or("").trim().to_ascii_lowercase();

        match adv.scope.as_str() {
            "sha256" => {
                if !adv_sha.is_empty() && !skill_sha.is_empty() && skill_sha == adv_sha {
                    return Some(adv);
                }
            }
            "commit" => {
                if !adv_repo.is_empty()
                    && !adv_commit.is_empty()
                    && skill_repo == adv_repo
                    && skill_commit == adv_commit
                {
                    return Some(adv);
                }
            }
            "repo" => {
                if !adv_repo.is_empty() && skill_repo == adv_repo {
                    return Some(adv);
                }
            }
            "owner_id" => {
                if let (Some(target_id), Some(skill_owner_id)) = (aff.owner_id, owner_id) {
                    if skill_owner_id == target_id {
                        return Some(adv);
                    }
                }
            }
            _ => {}
        }
    }

    None
}

/// Checks whether a repository pack matches any pack-level revocation advisory.
/// Ignores `sha256` scope so mixed packs remain visible with individual blocked skills.
pub fn match_pack_revocation<'a>(
    commit_sha: &str,
    repo: &str,
    owner_id: u64,
    advisories: &'a [RevocationAdvisoryDto],
) -> Option<&'a RevocationAdvisoryDto> {
    let pack_commit = commit_sha.trim().to_ascii_lowercase();
    let pack_repo = repo.trim().to_ascii_lowercase();

    for adv in advisories {
        let aff = &adv.affected;
        let adv_commit = aff
            .commit_sha
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let adv_repo = aff.repo.as_deref().unwrap_or("").trim().to_ascii_lowercase();

        match adv.scope.as_str() {
            "owner_id" if aff.owner_id == Some(owner_id) => return Some(adv),
            "repo" if !adv_repo.is_empty() && pack_repo == adv_repo => return Some(adv),
            "commit"
                if !adv_repo.is_empty()
                    && !adv_commit.is_empty()
                    && pack_repo == adv_repo
                    && pack_commit == adv_commit =>
            {
                return Some(adv);
            }
            _ => {}
        }
    }

    None
}

fn revocations_cache_path(skills_root: &Path, local_dev: bool) -> std::path::PathBuf {
    skills_root.join(if local_dev {
        REVOCATIONS_CACHE_LOCAL_FILE_NAME
    } else {
        REVOCATIONS_CACHE_FILE_NAME
    })
}

fn catalog_cache_path(skills_root: &Path, local_dev: bool) -> std::path::PathBuf {
    skills_root.join(if local_dev {
        CATALOG_CACHE_LOCAL_FILE_NAME
    } else {
        CATALOG_CACHE_FILE_NAME
    })
}

pub fn load_community_sources(skills_root: &Path) -> CommunitySourcesManifest {
    let path = skills_root.join(COMMUNITY_SOURCES_FILE_NAME);
    let Ok(bytes) = fs::read(path) else {
        return CommunitySourcesManifest::default();
    };
    serde_json::from_slice::<CommunitySourcesManifest>(&bytes)
        .ok()
        .filter(|m| m.schema_version == REGISTRY_SCHEMA_VERSION)
        .unwrap_or_default()
}

pub fn save_community_sources(
    skills_root: &Path,
    manifest: &CommunitySourcesManifest,
) -> Result<(), String> {
    let path = skills_root.join(COMMUNITY_SOURCES_FILE_NAME);
    let json = serde_json::to_vec_pretty(manifest)
        .map_err(|e| format!("Failed serializing {}: {}", COMMUNITY_SOURCES_FILE_NAME, e))?;
    write_private_file(&path, &json)
        .map_err(|e| format!("Failed writing {}: {}", path.display(), e))
}

pub fn remove_community_source_entry(skills_root: &Path, author: &str, slug: &str) {
    let key = format!("{}/{}", author.to_ascii_lowercase(), slug.to_ascii_lowercase());
    let mut manifest = load_community_sources(skills_root);
    if manifest.skills.remove(&key).is_some() {
        let _ = save_community_sources(skills_root, &manifest);
    }
}

pub fn load_revocations_cache(skills_root: &Path, local_dev: bool) -> Option<RevocationsCacheFile> {
    let path = revocations_cache_path(skills_root, local_dev);
    let bytes = fs::read(path).ok()?;
    let cache = serde_json::from_slice::<RevocationsCacheFile>(&bytes).ok()?;
    if cache.schema_version != REGISTRY_SCHEMA_VERSION || cache.revocations.validate_schema().is_err() {
        return None;
    }
    Some(cache)
}

pub fn save_revocations_cache(
    skills_root: &Path,
    local_dev: bool,
    cache: &RevocationsCacheFile,
) -> Result<(), String> {
    cache.revocations.validate_schema()?;
    let path = revocations_cache_path(skills_root, local_dev);
    let json = serde_json::to_vec_pretty(cache)
        .map_err(|e| format!("Failed serializing revocations cache: {}", e))?;
    write_private_file(&path, &json)
        .map_err(|e| format!("Failed writing {}: {}", path.display(), e))
}

pub fn load_catalog_cache(skills_root: &Path, local_dev: bool) -> Option<CatalogCacheFile> {
    let path = catalog_cache_path(skills_root, local_dev);
    let bytes = fs::read(path).ok()?;
    let cache = serde_json::from_slice::<CatalogCacheFile>(&bytes).ok()?;
    if cache.schema_version != REGISTRY_SCHEMA_VERSION || cache.catalog.validate_schema().is_err() {
        return None;
    }
    Some(cache)
}

pub fn save_catalog_cache(
    skills_root: &Path,
    local_dev: bool,
    cache: &CatalogCacheFile,
) -> Result<(), String> {
    cache.catalog.validate_schema()?;
    let path = catalog_cache_path(skills_root, local_dev);
    let json = serde_json::to_vec_pretty(cache)
        .map_err(|e| format!("Failed serializing catalog cache: {}", e))?;
    write_private_file(&path, &json)
        .map_err(|e| format!("Failed writing {}: {}", path.display(), e))
}

/// Detects whether installing `<author>/<slug>` from `incoming_repo` would collide with
/// a local `.md` import or a different GitHub repository under the same owner.
pub fn detect_skill_collision(
    skills_root: &Path,
    author: &str,
    slug: &str,
    incoming_repo: &str,
) -> Option<String> {
    let key = format!("{}/{}", author.to_ascii_lowercase(), slug.to_ascii_lowercase());
    let dest = skills_root
        .join("community")
        .join(author.to_ascii_lowercase())
        .join(slug.to_ascii_lowercase())
        .join("SKILL.md");
    if !dest.exists() {
        return None;
    }

    let manifest = load_community_sources(skills_root);
    match manifest.skills.get(&key) {
        Some(existing) if existing.repo.eq_ignore_ascii_case(incoming_repo) => None,
        Some(existing) => Some(format!(
            "Skill '{}' is already installed from repository '{}' (v{}). Explicit overwrite is required.",
            key, existing.repo, existing.version
        )),
        None => Some(format!(
            "Skill '{}' already exists from a local .md import or untracked source. Explicit overwrite is required.",
            key
        )),
    }
}

/// Atomically installs a single verified remote skill from memory into
/// `skills_root/community/<author>/<slug>/SKILL.md` and records provenance in `community_sources.json`.
pub fn install_remote_skill_bytes(
    skills_root: &Path,
    local_dev: bool,
    candidate: &RemoteSkillInstallCandidate,
    allow_overwrite: bool,
) -> Result<RemoteSkillSingleInstallOutcome, String> {
    let author = validate_remote_author_namespace(&candidate.author)?;
    let slug = validate_skill_slug(&candidate.slug)?;
    let version = validate_semver(&candidate.version)?;
    let uri = format_community_skill_uri(&author, &slug);

    let report = validate_skill_markdown("SKILL.md", &candidate.markdown);
    if !report.allowed {
        return Ok(RemoteSkillSingleInstallOutcome {
            installed: false,
            author,
            slug,
            uri,
            installed_path: None,
            collision_message: None,
            revoked_advisory_id: None,
            report,
        });
    }

    let advisories = load_revocations_cache(skills_root, local_dev)
        .map(|c| c.revocations.advisories)
        .unwrap_or_default();
    if let Some(adv) = match_skill_revocation(
        &report.sha256_hex,
        Some(&candidate.commit_sha),
        Some(&candidate.repo),
        candidate.owner_id,
        &advisories,
    ) {
        return Ok(RemoteSkillSingleInstallOutcome {
            installed: false,
            author,
            slug,
            uri,
            installed_path: None,
            collision_message: None,
            revoked_advisory_id: Some(adv.advisory_id.clone()),
            report,
        });
    }

    if let Some(collision) = detect_skill_collision(skills_root, &author, &slug, &candidate.repo) {
        if !allow_overwrite {
            return Ok(RemoteSkillSingleInstallOutcome {
                installed: false,
                author,
                slug,
                uri,
                installed_path: None,
                collision_message: Some(collision),
                revoked_advisory_id: None,
                report,
            });
        }
    }

    let dest = skills_root
        .join("community")
        .join(&author)
        .join(&slug)
        .join("SKILL.md");
    write_private_file(&dest, candidate.markdown.as_bytes())
        .map_err(|e| format!("Failed writing {}: {}", dest.display(), e))?;

    let mut manifest = load_community_sources(skills_root);
    let key = format!("{}/{}", author, slug);
    manifest.skills.insert(
        key,
        CommunitySkillProvenance {
            repo: candidate.repo.to_ascii_lowercase(),
            owner_id: candidate.owner_id,
            branch: candidate.branch.clone(),
            release_tag: candidate.release_tag.clone(),
            commit_sha: candidate.commit_sha.to_ascii_lowercase(),
            version,
            sha256: report.sha256_hex.clone(),
            installed_at: Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string(),
            install_mode: candidate.install_mode.clone(),
            category: candidate.category.clone(),
            subcategory: candidate.subcategory.clone(),
        },
    );
    save_community_sources(skills_root, &manifest)?;

    Ok(RemoteSkillSingleInstallOutcome {
        installed: true,
        author,
        slug,
        uri,
        installed_path: Some(dest.to_string_lossy().to_string()),
        collision_message: None,
        revoked_advisory_id: None,
        report,
    })
}
