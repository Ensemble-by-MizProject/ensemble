use crate::error::{AppError, AppResult};
use crate::state::{AppState, StagedRemoteSkillInspection};
use chrono::Utc;
use ensemble_mcp::{
    detect_skill_collision, install_remote_skill_bytes, list_available_skills_with_revocations,
    load_catalog_cache, load_community_sources, load_revocations_cache, match_pack_revocation,
    match_skill_revocation, parse_skill_metadata, save_catalog_cache, save_revocations_cache,
    validate_semver, validate_skill_markdown, CatalogCacheFile, CatalogDto, InstalledSkillInfo,
    McpAgentInstaller, RemoteSkillInstallCandidate, RevocationAdvisoryDto, RevocationsCacheFile,
    RevocationsDto, SkillSecurityReport,
};
use ensemble_net::{
    check_portal_health, fetch_feed_json,
    fetch_marketplace_comments_bundle as fetch_portal_comments_bundle,
    fetch_repo_skills_zip_in_memory, fetch_sealed_bundle_manifest, fetch_single_skill_markdown,
    is_valid_comment_target_type, normalize_comment_target_id, parse_skill_source_input,
    probe_github_sealed_release, probe_github_sealed_tag_for_commit,
    probe_github_specific_sealed_tag, validate_and_sanitize_comment,
    verify_pack_against_sealed_manifest, verify_single_skill_against_sealed_manifest,
    FeedFetchResult, MarketplaceCommentDto, MarketplaceEndpointsConfig, PortalHealthDto,
    SkillSourceTarget,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;
use tauri::State;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketplaceRuntimeInfoDto {
    pub catalog_primary_url: String,
    pub revocations_primary_url: String,
    pub web_portal_url: String,
    pub dev_override_active: bool,
    pub skip_remote_scouring: bool,
    pub catalog_overridden: bool,
    pub revocations_overridden: bool,
    pub web_overridden: bool,
}

impl From<&MarketplaceEndpointsConfig> for MarketplaceRuntimeInfoDto {
    fn from(cfg: &MarketplaceEndpointsConfig) -> Self {
        Self {
            catalog_primary_url: cfg.catalog_primary_url.clone(),
            revocations_primary_url: cfg.revocations_primary_url.clone(),
            web_portal_url: cfg.web_portal_url.clone(),
            dev_override_active: cfg.dev_override_active,
            skip_remote_scouring: cfg.skip_remote_scouring,
            catalog_overridden: cfg.catalog_overridden,
            revocations_overridden: cfg.revocations_overridden,
            web_overridden: cfg.web_overridden,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnrichedCatalogPackDto {
    pub repo: String,
    pub owner: String,
    pub owner_id: u64,
    pub branch: String,
    pub release_tag: Option<String>,
    pub content_sha256: Option<String>,
    pub ci_verdict: Option<String>,
    pub commit_sha: String,
    pub skill_count: usize,
    pub skill_ids: Vec<String>,
    pub fetched_at: String,
    pub revoked: bool,
    pub revocation_advisory_id: Option<String>,
    pub revocation_reason: Option<String>,
    pub blocked_skill_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnrichedCatalogSkillDto {
    pub id: String,
    pub slug: String,
    pub author: String,
    pub owner_id: u64,
    pub repo: String,
    pub branch: String,
    pub release_tag: Option<String>,
    pub content_sha256: Option<String>,
    pub ci_verdict: Option<String>,
    pub commit_sha: String,
    pub title: String,
    pub description: String,
    pub version: String,
    pub category: Option<String>,
    pub subcategory: Option<String>,
    pub tags: Vec<String>,
    pub fandom: Option<String>,
    pub byte_size: usize,
    pub sha256: String,
    pub raw_url: String,
    pub install_spec: String,
    pub deep_link: String,
    pub revoked: bool,
    pub revocation_advisory_id: Option<String>,
    pub revocation_reason: Option<String>,
    pub revocation_severity: Option<String>,
    pub installed: bool,
    pub installed_version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillsMarketplaceCatalogDto {
    pub generated_at: String,
    pub packs: Vec<EnrichedCatalogPackDto>,
    pub skills: Vec<EnrichedCatalogSkillDto>,
    pub advisories: Vec<RevocationAdvisoryDto>,
    pub catalog_source: String,
    pub revocations_source: String,
    pub catalog_error: Option<String>,
    pub revocations_error: Option<String>,
    pub dev_override_active: bool,
    pub skip_remote_scouring: bool,
    pub web_portal_url: String,
    pub portal_health: Option<PortalHealthDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RevocationsSyncDto {
    pub source: String,
    pub advisory_count: usize,
    pub updated_at: String,
    pub error: Option<String>,
    pub dev_override_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteSkillCandidateDto {
    pub slug: String,
    pub author: String,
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
    pub revoked: bool,
    pub revocation_advisory_id: Option<String>,
    pub revocation_reason: Option<String>,
    pub version_error: Option<String>,
    pub sha_mismatch: bool,
    pub collision_message: Option<String>,
    pub extra_non_md_files: Vec<String>,
    pub content_changed_without_version_bump: bool,
    pub previous_version: Option<String>,
    pub report: SkillSecurityReport,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteSkillInspectionDto {
    pub inspection_id: String,
    pub repo: String,
    pub owner: String,
    pub branch: String,
    pub release_tag: Option<String>,
    pub ci_verdict: Option<String>,
    pub commit_sha: String,
    pub install_mode: String,
    pub skills: Vec<RemoteSkillCandidateDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteSkillInstallResultDto {
    pub installed_slugs: Vec<String>,
    pub skipped_messages: Vec<String>,
    pub skills: Vec<InstalledSkillInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommunitySkillUpdateItemDto {
    pub key: String,
    pub repo: String,
    pub slug: String,
    pub installed_version: String,
    pub latest_version: Option<String>,
    pub installed_commit_sha: String,
    pub latest_commit_sha: String,
    pub update_available: bool,
    pub content_changed_without_version_bump: bool,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommunitySkillUpdateCheckDto {
    pub items: Vec<CommunitySkillUpdateItemDto>,
    pub staged_inspection: Option<RemoteSkillInspectionDto>,
    pub revocations_source: String,
    pub errors: Vec<String>,
}

fn utc_now_rfc3339() -> String {
    Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

pub(crate) async fn sync_revocations_internal(
    skills_root: &Path,
    cfg: &MarketplaceEndpointsConfig,
) -> (RevocationsDto, String, Option<String>) {
    let cached = load_revocations_cache(skills_root, cfg.dev_override_active);
    let cached_etag = cached.as_ref().and_then(|c| c.etag.as_deref());

    match fetch_feed_json(
        &cfg.revocations_primary_url,
        &cfg.revocations_fallback_url,
        cached_etag,
        cfg.dev_override_active,
    )
    .await
    {
        FeedFetchResult::Updated {
            body,
            etag,
            source,
            ..
        } => match serde_json::from_slice::<RevocationsDto>(&body) {
            Ok(dto) if dto.validate_schema().is_ok() => {
                let cache = RevocationsCacheFile {
                    schema_version: 1,
                    etag,
                    fetched_at: utc_now_rfc3339(),
                    revocations: dto.clone(),
                };
                let _ = save_revocations_cache(skills_root, cfg.dev_override_active, &cache);
                (dto, source, None)
            }
            Ok(_) | Err(_) => {
                let err = "Revocations feed did not match schemaVersion: 1.".to_string();
                if let Some(prev) = cached {
                    (prev.revocations, "cache".to_string(), Some(err))
                } else {
                    (RevocationsDto::empty(), "none".to_string(), Some(err))
                }
            }
        },
        FeedFetchResult::NotModified { source, .. } => {
            if let Some(prev) = cached {
                (prev.revocations, source, None)
            } else {
                (
                    RevocationsDto::empty(),
                    "none".to_string(),
                    Some("Received 304 without a local revocations cache.".to_string()),
                )
            }
        }
        FeedFetchResult::Failed { error, .. } => {
            if let Some(prev) = cached {
                (prev.revocations, "cache".to_string(), Some(error))
            } else {
                (RevocationsDto::empty(), "none".to_string(), Some(error))
            }
        }
    }
}

async fn sync_catalog_internal(
    skills_root: &Path,
    cfg: &MarketplaceEndpointsConfig,
) -> (Option<CatalogDto>, String, Option<String>) {
    let cached = load_catalog_cache(skills_root, cfg.dev_override_active);
    let cached_etag = cached.as_ref().and_then(|c| c.etag.as_deref());

    match fetch_feed_json(
        &cfg.catalog_primary_url,
        &cfg.catalog_fallback_url,
        cached_etag,
        cfg.dev_override_active,
    )
    .await
    {
        FeedFetchResult::Updated {
            body,
            etag,
            source,
            ..
        } => match serde_json::from_slice::<CatalogDto>(&body) {
            Ok(dto) if dto.validate_schema().is_ok() => {
                let cache = CatalogCacheFile {
                    schema_version: 1,
                    etag,
                    fetched_at: utc_now_rfc3339(),
                    catalog: dto.clone(),
                };
                let _ = save_catalog_cache(skills_root, cfg.dev_override_active, &cache);
                (Some(dto), source, None)
            }
            Ok(_) | Err(_) => {
                let err = "Catalog feed did not match schemaVersion: 1.".to_string();
                if let Some(prev) = cached {
                    (Some(prev.catalog), "cache".to_string(), Some(err))
                } else {
                    (None, "none".to_string(), Some(err))
                }
            }
        },
        FeedFetchResult::NotModified { source, .. } => {
            if let Some(prev) = cached {
                (Some(prev.catalog), source, None)
            } else {
                (
                    None,
                    "none".to_string(),
                    Some("Received 304 without a local catalog cache.".to_string()),
                )
            }
        }
        FeedFetchResult::Failed { error, .. } => {
            if let Some(prev) = cached {
                (Some(prev.catalog), "cache".to_string(), Some(error))
            } else {
                (None, "none".to_string(), Some(error))
            }
        }
    }
}

fn ensure_remote_scouring_allowed(cfg: &MarketplaceEndpointsConfig) -> AppResult<()> {
    if cfg.skip_remote_scouring {
        return Err(AppError::Validation(
            "Remote GitHub skill scouring is paused while local fixture environment overrides (ENSEMBLE_MARKETPLACE_*_URL) are active. Unset those environment variables to inspect or install real GitHub repositories."
                .to_string(),
        ));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn evaluate_skill_candidate(
    skills_root: &Path,
    advisories: &[RevocationAdvisoryDto],
    owner: &str,
    owner_id: Option<u64>,
    full_repo: &str,
    branch: &str,
    release_tag: Option<&str>,
    commit_sha: &str,
    install_mode: &str,
    slug: &str,
    markdown: &str,
    byte_size: usize,
    sha256_hex: &str,
    extra_non_md_files: Vec<String>,
    expected_sha256: Option<&str>,
    version_hint: Option<&str>,
    previous_version: Option<&str>,
    previous_sha256: Option<&str>,
) -> (RemoteSkillCandidateDto, Option<RemoteSkillInstallCandidate>) {
    let report = validate_skill_markdown("SKILL.md", markdown);
    let parsed = parse_skill_metadata(markdown, slug);
    let raw_version = parsed
        .version
        .or_else(|| version_hint.map(str::to_string))
        .unwrap_or_default();
    let (validated_version, version_error) = match validate_semver(&raw_version) {
        Ok(v) => (Some(v), None),
        Err(e) => (None, Some(e)),
    };

    let sha_mismatch = expected_sha256
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .is_some_and(|exp| !exp.eq_ignore_ascii_case(sha256_hex));

    let revocation = match_skill_revocation(
        sha256_hex,
        Some(commit_sha),
        Some(full_repo),
        owner_id,
        advisories,
    );

    let collision_message = detect_skill_collision(skills_root, owner, slug, full_repo);
    let content_changed_without_version_bump = match (
        previous_version,
        validated_version.as_deref(),
        previous_sha256,
    ) {
        (Some(prev_v), Some(new_v), Some(prev_sha)) => {
            prev_v == new_v && !prev_sha.eq_ignore_ascii_case(sha256_hex)
        }
        _ => false,
    };

    let selectable = report.allowed
        && revocation.is_none()
        && version_error.is_none()
        && !sha_mismatch;

    let staged = if selectable {
        validated_version.clone().map(|version| RemoteSkillInstallCandidate {
            author: owner.to_string(),
            slug: slug.to_string(),
            repo: full_repo.to_string(),
            owner_id,
            branch: branch.to_string(),
            release_tag: release_tag.map(str::to_string),
            commit_sha: commit_sha.to_string(),
            version,
            install_mode: install_mode.to_string(),
            markdown: markdown.to_string(),
            category: parsed.category.clone(),
            subcategory: parsed.subcategory.clone(),
        })
    } else {
        None
    };

    let dto = RemoteSkillCandidateDto {
        slug: slug.to_string(),
        author: owner.to_string(),
        title: parsed.title,
        description: parsed.description,
        version: validated_version.or(if raw_version.is_empty() {
            None
        } else {
            Some(raw_version)
        }),
        category: parsed.category,
        subcategory: parsed.subcategory,
        tags: parsed.tags,
        fandom: parsed.fandom,
        byte_size,
        sha256_hex: sha256_hex.to_string(),
        selectable,
        passed_security: report.allowed,
        revoked: revocation.is_some(),
        revocation_advisory_id: revocation.map(|a| a.advisory_id.clone()),
        revocation_reason: revocation.map(|a| a.reason.clone()),
        version_error,
        sha_mismatch,
        collision_message,
        extra_non_md_files,
        content_changed_without_version_bump,
        previous_version: previous_version.map(str::to_string),
        report,
    };

    (dto, staged)
}

#[tauri::command]
pub fn get_marketplace_runtime_info() -> AppResult<MarketplaceRuntimeInfoDto> {
    let cfg = MarketplaceEndpointsConfig::from_env();
    Ok(MarketplaceRuntimeInfoDto::from(&cfg))
}

#[tauri::command]
pub async fn sync_skill_revocations() -> AppResult<RevocationsSyncDto> {
    let cfg = MarketplaceEndpointsConfig::from_env();
    let skills_root = McpAgentInstaller::local_skills_root();
    let (dto, source, error) = sync_revocations_internal(&skills_root, &cfg).await;
    Ok(RevocationsSyncDto {
        source,
        advisory_count: dto.advisories.len(),
        updated_at: dto.updated_at,
        error,
        dev_override_active: cfg.dev_override_active,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketplacePluginEntryDto {
    #[serde(default)]
    pub repo: String,
    #[serde(default)]
    pub repo_url: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub repo_owner_id: Option<u64>,
    #[serde(default)]
    pub submitter_login: String,
    #[serde(default)]
    pub submitter_github_id: Option<u64>,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub release_tag: String,
    #[serde(default)]
    pub release_url: String,
    #[serde(default)]
    pub ci_workflow: String,
    #[serde(default)]
    pub ci_run_url: String,
    #[serde(default)]
    pub audit_verdict: String,
    #[serde(default)]
    pub assets: Vec<String>,
    #[serde(default)]
    pub submitted_at: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub revoked: bool,
    #[serde(default)]
    pub revocation_advisory_id: Option<String>,
    #[serde(default)]
    pub revocation_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginsMarketplaceCatalogDto {
    pub generated_at: String,
    pub plugins: Vec<MarketplacePluginEntryDto>,
    pub source: String,
    pub error: Option<String>,
    pub web_portal_url: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPluginsIndexFile {
    schema_version: u32,
    #[serde(default)]
    generated_at: String,
    #[serde(default)]
    plugins: Vec<MarketplacePluginEntryDto>,
}

#[tauri::command]
pub async fn fetch_plugins_marketplace_catalog() -> AppResult<PluginsMarketplaceCatalogDto> {
    let cfg = MarketplaceEndpointsConfig::from_env();
    let skills_root = McpAgentInstaller::local_skills_root();
    let (revocations, _, _) = sync_revocations_internal(&skills_root, &cfg).await;
    let advisories = revocations.advisories;

    let (generated_at, mut plugins, source, error) = match fetch_feed_json(
        &cfg.plugins_primary_url,
        &cfg.plugins_fallback_url,
        None,
        cfg.dev_override_active,
    )
    .await
    {
        FeedFetchResult::Updated { body, source, .. } => {
            match serde_json::from_slice::<RawPluginsIndexFile>(&body) {
                Ok(parsed) if parsed.schema_version == 1 => {
                    (parsed.generated_at, parsed.plugins, source, None)
                }
                Ok(_) | Err(_) => (
                    String::new(),
                    Vec::new(),
                    "none".to_string(),
                    Some("Plugins index feed did not match schemaVersion: 1.".to_string()),
                ),
            }
        }
        FeedFetchResult::NotModified { source, .. } => (String::new(), Vec::new(), source, None),
        FeedFetchResult::Failed { error, .. } => {
            (String::new(), Vec::new(), "none".to_string(), Some(error))
        }
    };

    for entry in &mut plugins {
        let adv = match_pack_revocation(
            "",
            &entry.repo,
            entry.repo_owner_id.or(entry.submitter_github_id).unwrap_or(0),
            &advisories,
        );
        if let Some(a) = adv {
            entry.revoked = true;
            entry.revocation_advisory_id = Some(a.advisory_id.clone());
            entry.revocation_reason = Some(a.reason.clone());
        }
    }

    Ok(PluginsMarketplaceCatalogDto {
        generated_at,
        plugins,
        source,
        error,
        web_portal_url: cfg.web_portal_url,
    })
}

#[tauri::command]
pub async fn fetch_skills_marketplace_catalog(
    include_portal_health: Option<bool>,
) -> AppResult<SkillsMarketplaceCatalogDto> {
    let cfg = MarketplaceEndpointsConfig::from_env();
    let skills_root = McpAgentInstaller::local_skills_root();

    let (revocations, revocations_source, revocations_error) =
        sync_revocations_internal(&skills_root, &cfg).await;
    let (catalog_opt, catalog_source, catalog_error) =
        sync_catalog_internal(&skills_root, &cfg).await;

    let portal_health = if include_portal_health.unwrap_or(false) {
        Some(check_portal_health(&cfg.web_portal_url, cfg.dev_override_active || cfg.web_overridden).await)
    } else {
        None
    };

    let installed_sources = load_community_sources(&skills_root);
    let advisories = revocations.advisories;

    let (generated_at, enriched_skills, enriched_packs) = match catalog_opt {
        Some(cat) => {
            let mut revoked_skill_ids = BTreeSet::new();
            let mut skills_out = Vec::with_capacity(cat.skills.len());
            for s in cat.skills {
                let adv = match_skill_revocation(
                    &s.sha256,
                    Some(&s.commit_sha),
                    Some(&s.repo),
                    Some(s.owner_id),
                    &advisories,
                );
                if adv.is_some() {
                    revoked_skill_ids.insert(s.id.clone());
                }
                let prov_key = format!(
                    "{}/{}",
                    s.author.to_ascii_lowercase(),
                    s.slug.to_ascii_lowercase()
                );
                let installed_prov = installed_sources.skills.get(&prov_key);
                skills_out.push(EnrichedCatalogSkillDto {
                    id: s.id,
                    slug: s.slug,
                    author: s.author,
                    owner_id: s.owner_id,
                    repo: s.repo,
                    branch: s.branch,
                    release_tag: s.release_tag,
                    content_sha256: s.content_sha256,
                    ci_verdict: s.ci_verdict,
                    commit_sha: s.commit_sha,
                    title: s.title,
                    description: s.description,
                    version: s.version,
                    category: s.category,
                    subcategory: s.subcategory,
                    tags: s.tags,
                    fandom: s.fandom,
                    byte_size: s.byte_size,
                    sha256: s.sha256,
                    raw_url: s.raw_url,
                    install_spec: s.install_spec,
                    deep_link: s.deep_link,
                    revoked: adv.is_some(),
                    revocation_advisory_id: adv.map(|a| a.advisory_id.clone()),
                    revocation_reason: adv.map(|a| a.reason.clone()),
                    revocation_severity: adv.map(|a| a.severity.clone()),
                    installed: installed_prov.is_some(),
                    installed_version: installed_prov.map(|p| p.version.clone()),
                });
            }

            let mut packs_out = Vec::with_capacity(cat.packs.len());
            for p in cat.packs {
                let adv = match_pack_revocation(&p.commit_sha, &p.repo, p.owner_id, &advisories);
                let blocked_skill_count = p
                    .skill_ids
                    .iter()
                    .filter(|id| revoked_skill_ids.contains(*id))
                    .count();
                packs_out.push(EnrichedCatalogPackDto {
                    repo: p.repo,
                    owner: p.owner,
                    owner_id: p.owner_id,
                    branch: p.branch,
                    release_tag: p.release_tag,
                    content_sha256: p.content_sha256,
                    ci_verdict: p.ci_verdict,
                    commit_sha: p.commit_sha,
                    skill_count: p.skill_count,
                    skill_ids: p.skill_ids,
                    fetched_at: p.fetched_at,
                    revoked: adv.is_some(),
                    revocation_advisory_id: adv.map(|a| a.advisory_id.clone()),
                    revocation_reason: adv.map(|a| a.reason.clone()),
                    blocked_skill_count,
                });
            }

            (cat.generated_at, skills_out, packs_out)
        }
        None => (String::new(), Vec::new(), Vec::new()),
    };

    Ok(SkillsMarketplaceCatalogDto {
        generated_at,
        packs: enriched_packs,
        skills: enriched_skills,
        advisories,
        catalog_source,
        revocations_source,
        catalog_error,
        revocations_error,
        dev_override_active: cfg.dev_override_active,
        skip_remote_scouring: cfg.skip_remote_scouring,
        web_portal_url: cfg.web_portal_url,
        portal_health,
    })
}

#[tauri::command]
pub async fn inspect_community_skill_source(
    input: String,
    expected_sha256: Option<String>,
    owner_id: Option<u64>,
    state: State<'_, AppState>,
) -> AppResult<RemoteSkillInspectionDto> {
    let cfg = MarketplaceEndpointsConfig::from_env();
    ensure_remote_scouring_allowed(&cfg)?;

    let target = parse_skill_source_input(&input).map_err(AppError::Validation)?;
    let skills_root = McpAgentInstaller::local_skills_root();
    let (revocations, _, _) = sync_revocations_internal(&skills_root, &cfg).await;
    let advisories = revocations.advisories;

    let inspection_id = Uuid::new_v4().to_string();
    let mut staged_candidates = BTreeMap::new();
    let mut skill_dtos = Vec::new();

    let (repo_target, branch_name, release_tag, ci_verdict, commit_sha, install_mode) = match target {
        SkillSourceTarget::SingleSkill {
            repo,
            slug,
            commit_sha,
            release_tag,
            version_hint,
        } => {
            let resolved = match (release_tag, commit_sha) {
                (Some(tag), _) => probe_github_specific_sealed_tag(&repo.owner, &repo.repo, &tag)
                    .await
                    .map_err(AppError::Network)?,
                (None, Some(sha)) => {
                    probe_github_sealed_tag_for_commit(&repo.owner, &repo.repo, &sha)
                        .await
                        .map_err(AppError::Network)?
                }
                (None, None) => probe_github_sealed_release(&repo.owner, &repo.repo)
                    .await
                    .map_err(AppError::Network)?,
            };
            let manifest = fetch_sealed_bundle_manifest(
                &repo.owner,
                &repo.repo,
                &resolved.tag,
                Some(&resolved.commit_sha),
            )
            .await
            .map_err(AppError::Validation)?;
            let fetched =
                fetch_single_skill_markdown(&repo.owner, &repo.repo, &resolved.commit_sha, &slug)
                    .await
                    .map_err(AppError::Network)?;
            verify_single_skill_against_sealed_manifest(&manifest, &fetched)
                .map_err(AppError::Validation)?;

            let (dto, staged) = evaluate_skill_candidate(
                &skills_root,
                &advisories,
                &repo.owner,
                owner_id,
                &repo.full_repo,
                &resolved.tag,
                Some(&resolved.tag),
                &resolved.commit_sha,
                "single",
                &fetched.slug,
                &fetched.markdown,
                fetched.byte_size,
                &fetched.sha256,
                fetched.extra_non_md_files,
                expected_sha256.as_deref(),
                version_hint.as_deref(),
                None,
                None,
            );
            if let Some(c) = staged {
                staged_candidates.insert(fetched.slug.clone(), c);
            }
            skill_dtos.push(dto);
            (
                repo,
                resolved.tag.clone(),
                Some(resolved.tag),
                Some(manifest.verdict),
                resolved.commit_sha,
                "single".to_string(),
            )
        }
        SkillSourceTarget::Repo(repo) => {
            let resolved = probe_github_sealed_release(&repo.owner, &repo.repo)
                .await
                .map_err(AppError::Network)?;
            let manifest = fetch_sealed_bundle_manifest(
                &repo.owner,
                &repo.repo,
                &resolved.tag,
                Some(&resolved.commit_sha),
            )
            .await
            .map_err(AppError::Validation)?;
            let extracted =
                fetch_repo_skills_zip_in_memory(&repo.owner, &repo.repo, &resolved.commit_sha)
                    .await
                    .map_err(AppError::Network)?;
            if extracted.skills.is_empty() {
                return Err(AppError::Validation(format!(
                    "No root '<slug>/SKILL.md' entries were found in {}.",
                    repo.full_repo
                )));
            }
            verify_pack_against_sealed_manifest(&manifest, &extracted.skills)
                .map_err(AppError::Validation)?;
            for fetched in extracted.skills {
                let (dto, staged) = evaluate_skill_candidate(
                    &skills_root,
                    &advisories,
                    &repo.owner,
                    owner_id,
                    &repo.full_repo,
                    &resolved.tag,
                    Some(&resolved.tag),
                    &resolved.commit_sha,
                    "pack-selected",
                    &fetched.slug,
                    &fetched.markdown,
                    fetched.byte_size,
                    &fetched.sha256,
                    fetched.extra_non_md_files,
                    None,
                    None,
                    None,
                    None,
                );
                if let Some(c) = staged {
                    staged_candidates.insert(fetched.slug.clone(), c);
                }
                skill_dtos.push(dto);
            }
            (
                repo,
                resolved.tag.clone(),
                Some(resolved.tag),
                Some(manifest.verdict),
                resolved.commit_sha,
                "pack-selected".to_string(),
            )
        }
    };

    *state.staged_remote_skills.lock() = Some(StagedRemoteSkillInspection {
        inspection_id: inspection_id.clone(),
        local_dev: cfg.dev_override_active,
        candidates: staged_candidates,
    });

    Ok(RemoteSkillInspectionDto {
        inspection_id,
        repo: repo_target.full_repo,
        owner: repo_target.owner,
        branch: branch_name,
        release_tag,
        ci_verdict,
        commit_sha,
        install_mode,
        skills: skill_dtos,
    })
}

#[tauri::command]
pub fn install_staged_community_skills(
    inspection_id: String,
    selected_slugs: Vec<String>,
    allow_overwrite: bool,
    state: State<'_, AppState>,
) -> AppResult<RemoteSkillInstallResultDto> {
    let skills_root = McpAgentInstaller::local_skills_root();
    let cfg = MarketplaceEndpointsConfig::from_env();
    let staged = {
        let guard = state.staged_remote_skills.lock();
        match guard.as_ref() {
            Some(s) if s.inspection_id == inspection_id => s.clone(),
            _ => {
                return Err(AppError::Validation(
                    "Staged skill inspection expired or does not match. Run inspection again."
                        .to_string(),
                ));
            }
        }
    };

    let mut installed_slugs = Vec::new();
    let mut skipped_messages = Vec::new();
    let mut uploaded_items: Vec<ensemble_account::SyncedSkillUploadItem> = Vec::new();

    for raw_slug in selected_slugs {
        let key = raw_slug.trim().to_ascii_lowercase();
        let Some(candidate) = staged.candidates.get(&key) else {
            skipped_messages.push(format!("Skipped '{}': not present in staged passing set.", raw_slug));
            continue;
        };
        match install_remote_skill_bytes(&skills_root, staged.local_dev, candidate, allow_overwrite)
        {
            Ok(outcome) if outcome.installed => {
                let meta = parse_skill_metadata(&candidate.markdown, &candidate.slug);
                uploaded_items.push(ensemble_account::SyncedSkillUploadItem {
                    slug: candidate.slug.clone(),
                    author: candidate.author.clone(),
                    owner_id: candidate.owner_id,
                    repo: candidate.repo.clone(),
                    branch: candidate.branch.clone(),
                    commit_sha: candidate.commit_sha.clone(),
                    version: candidate.version.clone(),
                    sha256: outcome.report.sha256_hex.clone(),
                    install_spec: format!(
                        "{}@{}#{}",
                        candidate.repo, candidate.commit_sha, candidate.slug
                    ),
                    title: meta.title,
                });
                installed_slugs.push(outcome.slug);
            }
            Ok(outcome) => {
                if let Some(msg) = outcome.collision_message {
                    skipped_messages.push(msg);
                } else if let Some(adv) = outcome.revoked_advisory_id {
                    skipped_messages.push(format!(
                        "Blocked '{}': revoked by advisory {}.",
                        outcome.slug, adv
                    ));
                } else {
                    skipped_messages.push(format!(
                        "Blocked '{}': {}",
                        outcome.slug, outcome.report.summary
                    ));
                }
            }
            Err(err) => skipped_messages.push(format!("Failed '{}': {}", key, err)),
        }
    }

    if !installed_slugs.is_empty() {
        *state.staged_remote_skills.lock() = None;
        let dev_flag = cfg.dev_override_active || cfg.web_overridden;
        if let Some(session) = ensemble_account::load_account_session(dev_flag) {
            let portal_url = cfg.web_portal_url.clone();
            let device = format!("Ensemble Desktop 1.3.0 ({})", std::env::consts::OS);
            tauri::async_runtime::spawn(async move {
                if let Ok(client) =
                    ensemble_account::MizProjectAccountClient::new(&portal_url, dev_flag)
                {
                    if let Ok(mut active) = client.ensure_valid_session(&session, dev_flag).await {
                        if let Ok(sync) = client
                            .record_downloaded_skills(&active.access_token, &uploaded_items, &device)
                            .await
                        {
                            active.skill_sync_mode = sync.sync_mode;
                            active.cached_skills = sync.skills;
                            let _ = ensemble_account::save_account_session(dev_flag, &active);
                        }
                    }
                }
            });
        }
    }

    let skills = list_available_skills_with_revocations(&skills_root, cfg.dev_override_active);
    Ok(RemoteSkillInstallResultDto {
        installed_slugs,
        skipped_messages,
        skills,
    })
}

#[tauri::command]
pub async fn check_community_skill_updates(
    state: State<'_, AppState>,
) -> AppResult<CommunitySkillUpdateCheckDto> {
    let cfg = MarketplaceEndpointsConfig::from_env();
    ensure_remote_scouring_allowed(&cfg)?;

    let skills_root = McpAgentInstaller::local_skills_root();
    let (revocations, revocations_source, _) =
        sync_revocations_internal(&skills_root, &cfg).await;
    let advisories = revocations.advisories;
    let manifest = load_community_sources(&skills_root);

    let mut by_repo: BTreeMap<String, Vec<(String, ensemble_mcp::CommunitySkillProvenance)>> =
        BTreeMap::new();
    for (key, prov) in manifest.skills {
        by_repo
            .entry(prov.repo.clone())
            .or_default()
            .push((key, prov));
    }

    let mut items = Vec::new();
    let mut errors = Vec::new();
    let mut staged_candidates = BTreeMap::new();
    let mut staged_dtos = Vec::new();
    let mut staged_header: Option<(String, String, String, Option<String>, String)> = None;

    for (repo, entries) in by_repo {
        let Some((owner, repo_name)) = repo.split_once('/') else {
            continue;
        };
        let resolved = match probe_github_sealed_release(owner, repo_name).await {
            Ok(b) => b,
            Err(err) => {
                errors.push(format!("{}: {}", repo, err));
                continue;
            }
        };

        let mut repo_manifest: Option<ensemble_net::SealedBundleManifest> = None;

        for (key, prov) in entries {
            let slug = key.split('/').nth(1).unwrap_or(&key).to_string();
            let same_commit = resolved.commit_sha.eq_ignore_ascii_case(&prov.commit_sha);
            let same_tag = prov
                .release_tag
                .as_deref()
                .is_some_and(|t| t == resolved.tag);
            if same_commit && same_tag {
                items.push(CommunitySkillUpdateItemDto {
                    key,
                    repo: repo.clone(),
                    slug,
                    installed_version: prov.version.clone(),
                    latest_version: Some(prov.version),
                    installed_commit_sha: prov.commit_sha,
                    latest_commit_sha: resolved.commit_sha.clone(),
                    update_available: false,
                    content_changed_without_version_bump: false,
                    status: "up-to-date".to_string(),
                });
                continue;
            }

            if repo_manifest.is_none() {
                match fetch_sealed_bundle_manifest(
                    owner,
                    repo_name,
                    &resolved.tag,
                    Some(&resolved.commit_sha),
                )
                .await
                {
                    Ok(m) => repo_manifest = Some(m),
                    Err(err) => {
                        errors.push(format!("{}: {}", repo, err));
                        break;
                    }
                }
            }
            let Some(manifest) = repo_manifest.as_ref() else {
                continue;
            };

            let fetched =
                match fetch_single_skill_markdown(owner, repo_name, &resolved.commit_sha, &slug)
                    .await
                {
                    Ok(f) => f,
                    Err(err) => {
                        errors.push(format!("{}/{}: {}", repo, slug, err));
                        continue;
                    }
                };
            if let Err(err) = verify_single_skill_against_sealed_manifest(manifest, &fetched) {
                errors.push(format!("{}/{}: {}", repo, slug, err));
                continue;
            }

            let (dto, staged) = evaluate_skill_candidate(
                &skills_root,
                &advisories,
                owner,
                prov.owner_id,
                &repo,
                &resolved.tag,
                Some(&resolved.tag),
                &resolved.commit_sha,
                &prov.install_mode,
                &slug,
                &fetched.markdown,
                fetched.byte_size,
                &fetched.sha256,
                fetched.extra_non_md_files,
                None,
                None,
                Some(&prov.version),
                Some(&prov.sha256),
            );

            let status = if dto.revoked {
                "revoked"
            } else if !dto.passed_security {
                "blocked"
            } else if dto.content_changed_without_version_bump {
                "tamper-warning"
            } else {
                "update-available"
            };

            items.push(CommunitySkillUpdateItemDto {
                key,
                repo: repo.clone(),
                slug: slug.clone(),
                installed_version: prov.version.clone(),
                latest_version: dto.version.clone(),
                installed_commit_sha: prov.commit_sha,
                latest_commit_sha: resolved.commit_sha.clone(),
                update_available: true,
                content_changed_without_version_bump: dto.content_changed_without_version_bump,
                status: status.to_string(),
            });

            if let Some(c) = staged {
                staged_candidates.insert(slug, c);
            }
            if staged_header.is_none() {
                staged_header = Some((
                    repo.clone(),
                    owner.to_string(),
                    resolved.tag.clone(),
                    Some(manifest.verdict.clone()),
                    resolved.commit_sha.clone(),
                ));
            }
            staged_dtos.push(dto);
        }
    }

    let staged_inspection = staged_header.map(|(repo, owner, release_tag, ci_verdict, commit_sha)| {
        let inspection_id = Uuid::new_v4().to_string();
        *state.staged_remote_skills.lock() = Some(StagedRemoteSkillInspection {
            inspection_id: inspection_id.clone(),
            local_dev: cfg.dev_override_active,
            candidates: staged_candidates,
        });
        RemoteSkillInspectionDto {
            inspection_id,
            repo,
            owner,
            branch: release_tag.clone(),
            release_tag: Some(release_tag),
            ci_verdict,
            commit_sha,
            install_mode: "single".to_string(),
            skills: staged_dtos,
        }
    });

    Ok(CommunitySkillUpdateCheckDto {
        items,
        staged_inspection,
        revocations_source,
        errors,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketplaceCommentsResponseDto {
    pub comments: Vec<MarketplaceCommentDto>,
    pub portal_url: String,
    pub target_type: String,
    pub target_id: String,
    pub locked: bool,
    pub lock_reason: Option<String>,
    pub target_exists: bool,
}

#[tauri::command]
pub async fn fetch_marketplace_comments(
    target_type: String,
    target_id: String,
) -> AppResult<MarketplaceCommentsResponseDto> {
    let clean_type = target_type.trim().to_ascii_lowercase();
    if !is_valid_comment_target_type(&clean_type) {
        return Err(AppError::Validation("Invalid comment target type.".to_string()));
    }
    let clean_id = normalize_comment_target_id(&target_id)
        .ok_or_else(|| AppError::Validation("Invalid comment target ID.".to_string()))?;

    let cfg = MarketplaceEndpointsConfig::from_env();
    let allow_loopback = cfg.dev_override_active || cfg.web_overridden;
    let bearer_token = if let Some(stored) = ensemble_account::load_account_session(allow_loopback) {
        if let Ok(client) =
            ensemble_account::MizProjectAccountClient::new(&cfg.web_portal_url, allow_loopback)
        {
            client
                .ensure_valid_session(&stored, allow_loopback)
                .await
                .ok()
                .map(|s| s.access_token)
        } else {
            None
        }
    } else {
        None
    };

    let bundle = fetch_portal_comments_bundle(
        &cfg.web_portal_url,
        &clean_type,
        &clean_id,
        allow_loopback,
        bearer_token.as_deref(),
    )
    .await
    .map_err(AppError::Network)?;

    Ok(MarketplaceCommentsResponseDto {
        comments: bundle.comments,
        portal_url: cfg.web_portal_url,
        target_type: clean_type,
        target_id: clean_id,
        locked: bundle.locked,
        lock_reason: bundle.lock_reason,
        target_exists: bundle.target_exists,
    })
}

#[tauri::command]
pub async fn post_marketplace_comment(
    target_type: String,
    target_id: String,
    _author: String,
    _tag: String,
    markdown: String,
) -> AppResult<MarketplaceCommentsResponseDto> {
    let clean_type = target_type.trim().to_ascii_lowercase();
    if !is_valid_comment_target_type(&clean_type) {
        return Err(AppError::Validation("Invalid comment target type.".to_string()));
    }
    let clean_id = normalize_comment_target_id(&target_id)
        .ok_or_else(|| AppError::Validation("Invalid comment target ID.".to_string()))?;

    let cfg = MarketplaceEndpointsConfig::from_env();
    let allow_loopback = cfg.dev_override_active || cfg.web_overridden;

    let Some(stored) = ensemble_account::load_account_session(allow_loopback) else {
        return Err(AppError::Auth(
            "Sign in with your MizProject Account to post comments.".to_string(),
        ));
    };

    let client =
        ensemble_account::MizProjectAccountClient::new(&cfg.web_portal_url, allow_loopback)
            .map_err(|e| AppError::Auth(e.to_string()))?;
    let active = client
        .ensure_valid_session(&stored, allow_loopback)
        .await
        .map_err(|_| {
            AppError::Auth(
                "Your MizProject Account session expired. Please sign in again.".to_string(),
            )
        })?;
    let locked_author = if active.user.display_name.trim().is_empty() {
        active.user.username.as_str()
    } else {
        active.user.display_name.as_str()
    };
    let clean = validate_and_sanitize_comment(locked_author, "", &markdown)
        .map_err(AppError::Validation)?;
    let comments = client
        .post_authenticated_comment(
            &active.access_token,
            &clean_type,
            &clean_id,
            &clean.author,
            "",
            &clean.markdown,
        )
        .await
        .map_err(|e| AppError::Network(e.to_string()))?;

    Ok(MarketplaceCommentsResponseDto {
        comments,
        portal_url: cfg.web_portal_url,
        target_type: clean_type,
        target_id: clean_id,
        locked: false,
        lock_reason: None,
        target_exists: true,
    })
}

#[tauri::command]
pub async fn edit_marketplace_comment(
    comment_id: String,
    target_type: String,
    target_id: String,
    markdown: String,
) -> AppResult<MarketplaceCommentsResponseDto> {
    let clean_type = target_type.trim().to_ascii_lowercase();
    if !is_valid_comment_target_type(&clean_type) {
        return Err(AppError::Validation("Invalid comment target type.".to_string()));
    }
    let clean_id = normalize_comment_target_id(&target_id)
        .ok_or_else(|| AppError::Validation("Invalid comment target ID.".to_string()))?;

    let cfg = MarketplaceEndpointsConfig::from_env();
    let allow_loopback = cfg.dev_override_active || cfg.web_overridden;

    let Some(stored) = ensemble_account::load_account_session(allow_loopback) else {
        return Err(AppError::Auth(
            "Sign in with your MizProject Account to edit comments.".to_string(),
        ));
    };

    let client =
        ensemble_account::MizProjectAccountClient::new(&cfg.web_portal_url, allow_loopback)
            .map_err(|e| AppError::Auth(e.to_string()))?;
    let active = client
        .ensure_valid_session(&stored, allow_loopback)
        .await
        .map_err(|_| {
            AppError::Auth(
                "Your MizProject Account session expired. Please sign in again.".to_string(),
            )
        })?;
    let comments = client
        .edit_authenticated_comment(&active.access_token, &comment_id, &clean_type, &clean_id, &markdown)
        .await
        .map_err(|e| AppError::Network(e.to_string()))?;

    Ok(MarketplaceCommentsResponseDto {
        comments,
        portal_url: cfg.web_portal_url,
        target_type: clean_type,
        target_id: clean_id,
        locked: false,
        lock_reason: None,
        target_exists: true,
    })
}

#[tauri::command]
pub async fn delete_marketplace_comment(
    comment_id: String,
    target_type: String,
    target_id: String,
) -> AppResult<MarketplaceCommentsResponseDto> {
    let clean_type = target_type.trim().to_ascii_lowercase();
    if !is_valid_comment_target_type(&clean_type) {
        return Err(AppError::Validation("Invalid comment target type.".to_string()));
    }
    let clean_id = normalize_comment_target_id(&target_id)
        .ok_or_else(|| AppError::Validation("Invalid comment target ID.".to_string()))?;

    let cfg = MarketplaceEndpointsConfig::from_env();
    let allow_loopback = cfg.dev_override_active || cfg.web_overridden;

    let Some(stored) = ensemble_account::load_account_session(allow_loopback) else {
        return Err(AppError::Auth(
            "Sign in with your MizProject Account to delete comments.".to_string(),
        ));
    };

    let client =
        ensemble_account::MizProjectAccountClient::new(&cfg.web_portal_url, allow_loopback)
            .map_err(|e| AppError::Auth(e.to_string()))?;
    let active = client
        .ensure_valid_session(&stored, allow_loopback)
        .await
        .map_err(|_| {
            AppError::Auth(
                "Your MizProject Account session expired. Please sign in again.".to_string(),
            )
        })?;
    let comments = client
        .delete_authenticated_comment(&active.access_token, &comment_id)
        .await
        .map_err(|e| AppError::Network(e.to_string()))?;

    Ok(MarketplaceCommentsResponseDto {
        comments,
        portal_url: cfg.web_portal_url,
        target_type: clean_type,
        target_id: clean_id,
        locked: false,
        lock_reason: None,
        target_exists: true,
    })
}

#[tauri::command]
pub async fn report_marketplace_comment(
    target_type: String,
    target_handle: String,
    target_ref_id: String,
    reason: String,
    details: String,
) -> AppResult<()> {
    let cfg = MarketplaceEndpointsConfig::from_env();
    let allow_loopback = cfg.dev_override_active || cfg.web_overridden;

    let Some(stored) = ensemble_account::load_account_session(allow_loopback) else {
        return Err(AppError::Auth(
            "Sign in with your MizProject Account to report a comment or user.".to_string(),
        ));
    };

    let client =
        ensemble_account::MizProjectAccountClient::new(&cfg.web_portal_url, allow_loopback)
            .map_err(|e| AppError::Auth(e.to_string()))?;
    let active = client
        .ensure_valid_session(&stored, allow_loopback)
        .await
        .map_err(|_| {
            AppError::Auth(
                "Your MizProject Account session expired. Please sign in again.".to_string(),
            )
        })?;
    client
        .submit_authenticated_report(
            &active.access_token,
            &target_type,
            &target_handle,
            &target_ref_id,
            &reason,
            &details,
        )
        .await
        .map_err(|e| AppError::Network(e.to_string()))
}

#[tauri::command]
pub async fn solve_portal_altcha(mode: String) -> AppResult<String> {
    let cfg = MarketplaceEndpointsConfig::from_env();
    let allow_loopback = cfg.dev_override_active || cfg.web_overridden;
    let client =
        ensemble_account::MizProjectAccountClient::new(&cfg.web_portal_url, allow_loopback)
            .map_err(|e| AppError::Network(e.to_string()))?;
    client
        .solve_altcha(&mode)
        .await
        .map_err(|e| AppError::Network(e.to_string()))
}

#[tauri::command]
pub async fn open_marketplace_portal_url(path: String) -> AppResult<()> {
    let trimmed = path.trim();
    if !trimmed.starts_with('/')
        || trimmed.contains("..")
        || trimmed.contains('\\')
        || trimmed.chars().any(|c| c.is_control())
    {
        return Err(AppError::Validation(
            "Portal path must start with '/' and must not contain traversal characters."
                .to_string(),
        ));
    }
    let cfg = MarketplaceEndpointsConfig::from_env();
    let url_str = format!("{}{}", cfg.web_portal_url.trim_end_matches('/'), trimmed);

    #[cfg(target_os = "linux")]
    let spawn_res = Command::new("xdg-open").arg(&url_str).spawn();

    #[cfg(target_os = "macos")]
    let spawn_res = Command::new("open").arg(&url_str).spawn();

    #[cfg(target_os = "windows")]
    let spawn_res = Command::new("cmd").args(["/C", "start", "", &url_str]).spawn();

    spawn_res.map_err(|e| AppError::Network(format!("Could not open external browser: {}", e)))?;
    Ok(())
}
