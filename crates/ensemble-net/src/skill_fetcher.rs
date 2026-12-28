use reqwest::header::{ETAG, IF_NONE_MATCH, USER_AGENT};
use reqwest::{redirect, Client, StatusCode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use std::path::Path;
use std::time::Duration;
use url::Url;
use zip::ZipArchive;

pub const DEFAULT_CATALOG_PRIMARY_URL: &str =
    "https://raw.githubusercontent.com/Ensemble-by-MizProject/ensemble-marketplace-repository/main/catalog.json";
pub const DEFAULT_CATALOG_FALLBACK_URL: &str =
    "https://cdn.jsdelivr.net/gh/Ensemble-by-MizProject/ensemble-marketplace-repository@main/catalog.json";
pub const DEFAULT_PLUGINS_CATALOG_PRIMARY_URL: &str =
    "https://raw.githubusercontent.com/Ensemble-by-MizProject/ensemble-marketplace-repository/main/plugins.json";
pub const DEFAULT_PLUGINS_CATALOG_FALLBACK_URL: &str =
    "https://cdn.jsdelivr.net/gh/Ensemble-by-MizProject/ensemble-marketplace-repository@main/plugins.json";
pub const DEFAULT_REVOCATIONS_PRIMARY_URL: &str =
    "https://raw.githubusercontent.com/Ensemble-by-MizProject/ensemble-vulnerability-reports/main/revocations.json";
pub const DEFAULT_REVOCATIONS_FALLBACK_URL: &str =
    "https://cdn.jsdelivr.net/gh/Ensemble-by-MizProject/ensemble-vulnerability-reports@main/revocations.json";
pub const DEFAULT_WEB_PORTAL_URL: &str = "https://mizproject.bluepearl394.workers.dev";

pub const ENV_CATALOG_URL: &str = "ENSEMBLE_MARKETPLACE_CATALOG_URL";
pub const ENV_PLUGINS_CATALOG_URL: &str = "ENSEMBLE_MARKETPLACE_PLUGINS_URL";
pub const ENV_REVOCATIONS_URL: &str = "ENSEMBLE_MARKETPLACE_REVOCATIONS_URL";
pub const ENV_WEB_URL: &str = "ENSEMBLE_MARKETPLACE_WEB_URL";

pub const MAX_FEED_BYTES: usize = 5 * 1024 * 1024;
pub const MAX_INFO_REFS_BYTES: usize = 1024 * 1024;
pub const MAX_MANIFEST_BYTES: usize = 1024 * 1024;
pub const MAX_COMPRESSED_ZIP_BYTES: usize = 5 * 1024 * 1024;
pub const MAX_UNCOMPRESSED_ZIP_BYTES: usize = 10 * 1024 * 1024;
pub const MAX_SKILL_MARKDOWN_BYTES: usize = 256 * 1024;
pub const MAX_SKILLS_PER_REPO: usize = 100;
const MAX_ZIP_ENTRIES: usize = 4096;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const HEALTH_TIMEOUT: Duration = Duration::from_secs(3);
const USER_AGENT_VALUE: &str = "Ensemble-Desktop/1.3.0";

const RESERVED_REMOTE_AUTHORS: &[&str] = &[
    "community",
    "local",
    "ensemble",
    "bundled",
    "system",
    "official",
];

const GITHUB_ALLOWED_REDIRECT_HOSTS: &[&str] = &[
    "github.com",
    "codeload.github.com",
    "raw.githubusercontent.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

const FEED_ALLOWED_REDIRECT_HOSTS: &[&str] = &["raw.githubusercontent.com", "cdn.jsdelivr.net"];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MarketplaceEndpointsConfig {
    pub catalog_primary_url: String,
    pub catalog_fallback_url: String,
    pub plugins_primary_url: String,
    pub plugins_fallback_url: String,
    pub revocations_primary_url: String,
    pub revocations_fallback_url: String,
    pub web_portal_url: String,
    pub dev_override_active: bool,
    pub skip_remote_scouring: bool,
    pub catalog_overridden: bool,
    pub plugins_overridden: bool,
    pub revocations_overridden: bool,
    pub web_overridden: bool,
}

impl Default for MarketplaceEndpointsConfig {
    fn default() -> Self {
        Self {
            catalog_primary_url: DEFAULT_CATALOG_PRIMARY_URL.to_string(),
            catalog_fallback_url: DEFAULT_CATALOG_FALLBACK_URL.to_string(),
            plugins_primary_url: DEFAULT_PLUGINS_CATALOG_PRIMARY_URL.to_string(),
            plugins_fallback_url: DEFAULT_PLUGINS_CATALOG_FALLBACK_URL.to_string(),
            revocations_primary_url: DEFAULT_REVOCATIONS_PRIMARY_URL.to_string(),
            revocations_fallback_url: DEFAULT_REVOCATIONS_FALLBACK_URL.to_string(),
            web_portal_url: DEFAULT_WEB_PORTAL_URL.to_string(),
            dev_override_active: false,
            skip_remote_scouring: false,
            catalog_overridden: false,
            plugins_overridden: false,
            revocations_overridden: false,
            web_overridden: false,
        }
    }
}

/// Validates a debug-mode loopback override URL (`http://127.0.0.1:<port>/...` or `http://localhost:<port>/...`).
pub fn validate_loopback_dev_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Override URL is empty.".to_string());
    }
    let parsed = Url::parse(trimmed).map_err(|e| format!("Invalid override URL: {}", e))?;
    if parsed.scheme() != "http" {
        return Err("Debug override URL must use http:// on loopback only.".to_string());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("Debug override URL must not contain credentials.".to_string());
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| "Debug override URL is missing a host.".to_string())?
        .to_ascii_lowercase();
    if host != "127.0.0.1" && host != "localhost" {
        return Err(format!(
            "Debug override host '{}' is not loopback (127.0.0.1 or localhost).",
            host
        ));
    }
    if parsed.port().is_none() {
        return Err("Debug override URL must include an explicit loopback port.".to_string());
    }
    Ok(parsed.to_string().trim_end_matches('/').to_string())
}

impl MarketplaceEndpointsConfig {
    /// Builds effective marketplace endpoints from optional debug-only env vars.
    /// Release builds always ignore environment overrides.
    pub fn from_env() -> Self {
        let mut cfg = Self::default();
        if !cfg!(debug_assertions) {
            return cfg;
        }
        Self::apply_env_overrides(
            &mut cfg,
            std::env::var(ENV_CATALOG_URL).ok().as_deref(),
            std::env::var(ENV_REVOCATIONS_URL).ok().as_deref(),
            std::env::var(ENV_WEB_URL).ok().as_deref(),
        );
        if let Some(raw) = std::env::var(ENV_PLUGINS_CATALOG_URL)
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
        {
            match validate_loopback_dev_url(&raw) {
                Ok(url) => {
                    cfg.plugins_primary_url = url.clone();
                    cfg.plugins_fallback_url = url;
                    cfg.plugins_overridden = true;
                    cfg.dev_override_active = true;
                    cfg.skip_remote_scouring = true;
                }
                Err(err) => {
                    log::warn!("Ignoring invalid {}: {}", ENV_PLUGINS_CATALOG_URL, err);
                }
            }
        }
        cfg
    }

    /// Applies validated loopback overrides to `cfg` (exposed for deterministic unit tests).
    pub fn from_override_values(
        catalog_override: Option<&str>,
        revocations_override: Option<&str>,
        web_override: Option<&str>,
    ) -> Self {
        let mut cfg = Self::default();
        Self::apply_env_overrides(&mut cfg, catalog_override, revocations_override, web_override);
        cfg
    }

    fn apply_env_overrides(
        cfg: &mut Self,
        catalog_override: Option<&str>,
        revocations_override: Option<&str>,
        web_override: Option<&str>,
    ) {
        if let Some(raw) = catalog_override.map(str::trim).filter(|s| !s.is_empty()) {
            match validate_loopback_dev_url(raw) {
                Ok(url) => {
                    cfg.catalog_primary_url = url.clone();
                    cfg.catalog_fallback_url = url;
                    cfg.catalog_overridden = true;
                }
                Err(err) => {
                    log::warn!("Ignoring invalid {}: {}", ENV_CATALOG_URL, err);
                }
            }
        }
        if let Some(raw) = revocations_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            match validate_loopback_dev_url(raw) {
                Ok(url) => {
                    cfg.revocations_primary_url = url.clone();
                    cfg.revocations_fallback_url = url;
                    cfg.revocations_overridden = true;
                }
                Err(err) => {
                    log::warn!("Ignoring invalid {}: {}", ENV_REVOCATIONS_URL, err);
                }
            }
        }
        if let Some(raw) = web_override.map(str::trim).filter(|s| !s.is_empty()) {
            match validate_loopback_dev_url(raw) {
                Ok(url) => {
                    cfg.web_portal_url = url;
                    cfg.web_overridden = true;
                }
                Err(err) => {
                    log::warn!("Ignoring invalid {}: {}", ENV_WEB_URL, err);
                }
            }
        }

        cfg.dev_override_active = cfg.catalog_overridden || cfg.revocations_overridden;
        cfg.skip_remote_scouring = cfg.dev_override_active;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubRepoTarget {
    pub owner: String,
    pub repo: String,
    pub full_repo: String,
    pub canonical_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkillSourceTarget {
    Repo(GithubRepoTarget),
    SingleSkill {
        repo: GithubRepoTarget,
        slug: String,
        commit_sha: Option<String>,
        release_tag: Option<String>,
        version_hint: Option<String>,
    },
}

fn validate_slug_chars(raw: &str, label: &str) -> Result<String, String> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.len() < 2 || trimmed.len() > 64 {
        return Err(format!("{} must be between 2 and 64 characters.", label));
    }
    if !trimmed
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric())
    {
        return Err(format!(
            "{} must start with an ASCII letter or digit.",
            label
        ));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
    {
        return Err(format!(
            "{} may only contain lowercase ASCII letters, digits, hyphens, and underscores.",
            label
        ));
    }
    Ok(trimmed)
}

fn validate_repo_name(raw: &str) -> Result<String, String> {
    let clean = raw
        .strip_suffix(".git")
        .or_else(|| raw.strip_suffix(".GIT"))
        .unwrap_or(raw);
    if clean.is_empty() || clean.len() > 100 {
        return Err("Repository name must be between 1 and 100 characters.".to_string());
    }
    if clean == "." || clean.contains("..") || clean.contains('/') || clean.contains('\\') {
        return Err("Repository name contains unsafe path characters.".to_string());
    }
    if !clean
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    {
        return Err("Repository name contains unsupported characters.".to_string());
    }
    Ok(clean.to_string())
}

fn build_github_repo_target(raw_owner: &str, raw_repo: &str) -> Result<GithubRepoTarget, String> {
    let owner = validate_slug_chars(raw_owner, "GitHub owner")?;
    if RESERVED_REMOTE_AUTHORS.contains(&owner.as_str()) {
        return Err(format!(
            "Owner namespace '{}' is reserved and cannot be used for remote repositories.",
            owner
        ));
    }
    let repo = validate_repo_name(raw_repo)?;
    let full_repo = format!("{}/{}", owner, repo);
    Ok(GithubRepoTarget {
        canonical_url: format!("https://github.com/{}", full_repo),
        full_repo,
        owner,
        repo,
    })
}

pub fn validate_commit_sha(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.len() != 40 || !trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("Commit SHA must be a 40-character hexadecimal string.".to_string());
    }
    Ok(trimmed)
}

/// Strictly validates `https://github.com/<owner>/<repo>` URLs before any network call.
pub fn parse_github_repo_url(raw: &str) -> Result<GithubRepoTarget, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Enter a public GitHub repository URL.".to_string());
    }
    let parsed = Url::parse(trimmed)
        .map_err(|_| "URL must follow https://github.com/<owner>/<repo>.".to_string())?;
    if parsed.scheme() != "https" {
        return Err("Repository URL must use HTTPS.".to_string());
    }
    if parsed
        .host_str()
        .map(|h| !h.eq_ignore_ascii_case("github.com"))
        .unwrap_or(true)
    {
        return Err("Only github.com repository URLs are accepted.".to_string());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("Repository URL must not include credentials.".to_string());
    }
    if parsed.port().is_some() {
        return Err("Repository URL must not specify a custom port.".to_string());
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err("Repository URL must not include query strings or fragments.".to_string());
    }

    let path = parsed.path().trim_end_matches('/');
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    if segments.len() != 2 {
        return Err(
            "Repository URL must have exactly two path segments: https://github.com/<owner>/<repo>."
                .to_string(),
        );
    }
    build_github_repo_target(segments[0], segments[1])
}

/// Parses a GitHub repo URL, `owner/repo@<commitSha|sealedTag>#<slug>`, `owner/repo#<slug>`,
/// or `ensemble://install-skill?repo=...&skill=...&sha=...&tag=...&version=...` deep link.
pub fn parse_skill_source_input(raw: &str) -> Result<SkillSourceTarget, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Enter a GitHub repository URL or single-skill install spec.".to_string());
    }

    if trimmed
        .to_ascii_lowercase()
        .starts_with("ensemble://install-skill")
    {
        let parsed = Url::parse(trimmed)
            .map_err(|_| "Invalid ensemble://install-skill deep link.".to_string())?;
        let mut repo_param: Option<String> = None;
        let mut skill_param: Option<String> = None;
        let mut sha_param: Option<String> = None;
        let mut tag_param: Option<String> = None;
        let mut ver_param: Option<String> = None;
        for (k, v) in parsed.query_pairs() {
            match k.as_ref() {
                "repo" => repo_param = Some(v.into_owned()),
                "skill" => skill_param = Some(v.into_owned()),
                "sha" => sha_param = Some(v.into_owned()),
                "tag" => tag_param = Some(v.into_owned()),
                "version" => ver_param = Some(v.into_owned()),
                _ => {}
            }
        }
        let repo_str = repo_param
            .ok_or_else(|| "Deep link is missing the required 'repo' parameter.".to_string())?;
        let (owner, repo) = repo_str
            .split_once('/')
            .ok_or_else(|| "Deep link 'repo' must be <owner>/<repo>.".to_string())?;
        if repo.contains('/') {
            return Err("Deep link 'repo' must have exactly two segments.".to_string());
        }
        let target_repo = build_github_repo_target(owner, repo)?;
        let slug = validate_slug_chars(
            skill_param
                .as_deref()
                .ok_or_else(|| "Deep link is missing the required 'skill' parameter.".to_string())?,
            "Skill slug",
        )?;
        let commit_sha = sha_param
            .filter(|s| !s.trim().is_empty())
            .map(|s| validate_commit_sha(&s))
            .transpose()?;
        let release_tag = tag_param
            .filter(|t| !t.trim().is_empty())
            .map(|t| {
                parse_sealed_release_tag(&t)
                    .map(|parsed_tag| parsed_tag.raw)
                    .ok_or_else(|| {
                        "Deep link 'tag' must be a valid ensemble-ci-checks sealed release tag (vMAJOR.MINOR.PATCH-YYYYMMDD.<12hex>).".to_string()
                    })
            })
            .transpose()?;
        return Ok(SkillSourceTarget::SingleSkill {
            repo: target_repo,
            slug,
            commit_sha,
            release_tag,
            version_hint: ver_param.filter(|v| !v.trim().is_empty()),
        });
    }

    if trimmed.contains("://") {
        return Ok(SkillSourceTarget::Repo(parse_github_repo_url(trimmed)?));
    }

    if let Some((left, slug_raw)) = trimmed.split_once('#') {
        let slug = validate_slug_chars(slug_raw, "Skill slug")?;
        let (repo_part, commit_sha, release_tag) = if let Some((r, ref_raw)) = left.split_once('@')
        {
            let clean_ref = ref_raw.trim();
            if let Some(parsed_tag) = parse_sealed_release_tag(clean_ref) {
                (r, None, Some(parsed_tag.raw))
            } else {
                (r, Some(validate_commit_sha(clean_ref)?), None)
            }
        } else {
            (left, None, None)
        };
        let (owner, repo) = repo_part
            .split_once('/')
            .ok_or_else(|| "Install spec must use <owner>/<repo>@<commitSha|sealedTag>#<slug>.".to_string())?;
        if repo.contains('/') {
            return Err("Install spec repository must be <owner>/<repo>.".to_string());
        }
        return Ok(SkillSourceTarget::SingleSkill {
            repo: build_github_repo_target(owner, repo)?,
            slug,
            commit_sha,
            release_tag,
            version_hint: None,
        });
    }

    Err(
        "Use https://github.com/<owner>/<repo>, <owner>/<repo>@<commitSha|sealedTag>#<slug>, or an ensemble://install-skill link."
            .to_string(),
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealedReleaseTag {
    pub raw: String,
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub date_yyyymmdd: u32,
    pub content_sha_prefix: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedSealedRelease {
    pub tag: String,
    pub commit_sha: String,
    pub parsed: SealedReleaseTag,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealedReleaseDiscoveryError {
    pub code: String,
    pub message: String,
}

impl std::fmt::Display for SealedReleaseDiscoveryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SealedBundleSkillEntry {
    pub slug: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub uri: String,
    #[serde(default)]
    pub path: String,
    pub sha256: String,
    pub verdict: String,
    #[serde(default)]
    pub declared_version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SealedBundleManifest {
    #[serde(default)]
    pub schema_version: String,
    pub version_id: String,
    #[serde(default)]
    pub tag_name: Option<String>,
    #[serde(default)]
    pub commit_sha: Option<String>,
    #[serde(default)]
    pub generated_at: String,
    #[serde(default)]
    pub repository: String,
    pub verdict: String,
    pub content_sha256: String,
    #[serde(default)]
    pub skills: Vec<SealedBundleSkillEntry>,
}

/// Strictly parses an `ensemble-ci-checks` sealed release tag:
/// `v<MAJOR>.<MINOR>.<PATCH>-<YYYYMMDD>.<12-lowercase-hex>`.
pub fn parse_sealed_release_tag(raw: &str) -> Option<SealedReleaseTag> {
    let trimmed = raw.trim();
    let without_v = trimmed.strip_prefix('v')?;
    let (semver_part, suffix) = without_v.split_once('-')?;
    let mut ver_parts = semver_part.split('.');
    let major_s = ver_parts.next()?;
    let minor_s = ver_parts.next()?;
    let patch_s = ver_parts.next()?;
    if ver_parts.next().is_some() {
        return None;
    }
    let valid_num = |s: &str| {
        !s.is_empty()
            && s.chars().all(|c| c.is_ascii_digit())
            && (s == "0" || !s.starts_with('0'))
    };
    if !valid_num(major_s) || !valid_num(minor_s) || !valid_num(patch_s) {
        return None;
    }
    let major = major_s.parse::<u64>().ok()?;
    let minor = minor_s.parse::<u64>().ok()?;
    let patch = patch_s.parse::<u64>().ok()?;

    let (date_s, sha_prefix) = suffix.split_once('.')?;
    if date_s.len() != 8 || !date_s.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let date_yyyymmdd = date_s.parse::<u32>().ok()?;
    if sha_prefix.len() != 12
        || !sha_prefix
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
    {
        return None;
    }

    Some(SealedReleaseTag {
        raw: trimmed.to_string(),
        major,
        minor,
        patch,
        date_yyyymmdd,
        content_sha_prefix: sha_prefix.to_string(),
    })
}

fn collect_info_refs_tag_shas(body: &str) -> BTreeMap<String, String> {
    let mut direct_tags: BTreeMap<String, String> = BTreeMap::new();
    let mut peeled_tags: BTreeMap<String, String> = BTreeMap::new();

    let bytes = body.as_bytes();
    let mut idx = 0usize;
    while idx + 4 <= bytes.len() {
        let len_hex = match std::str::from_utf8(&bytes[idx..idx + 4]) {
            Ok(s) => s,
            Err(_) => break,
        };
        let pkt_len = match usize::from_str_radix(len_hex, 16) {
            Ok(n) => n,
            Err(_) => break,
        };
        if pkt_len == 0 {
            idx += 4;
            continue;
        }
        if pkt_len < 4 || idx + pkt_len > bytes.len() {
            break;
        }
        let payload = &bytes[idx + 4..idx + pkt_len];
        idx += pkt_len;

        let Ok(line) = std::str::from_utf8(payload) else {
            continue;
        };
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let before_nul = line.split('\0').next().unwrap_or(line);
        let Some((sha_raw, ref_name)) = before_nul.split_once(' ') else {
            continue;
        };
        let Ok(sha) = validate_commit_sha(sha_raw) else {
            continue;
        };
        let trimmed_ref = ref_name.trim();
        if let Some(tag_rest) = trimmed_ref.strip_prefix("refs/tags/") {
            if let Some(base_tag) = tag_rest.strip_suffix("^{}") {
                peeled_tags.insert(base_tag.to_string(), sha);
            } else {
                direct_tags.insert(tag_rest.to_string(), sha);
            }
        }
    }

    // Prefer peeled commit SHAs for annotated tags so downloads always target the commit tree.
    for (tag, sha) in peeled_tags {
        direct_tags.insert(tag, sha);
    }
    direct_tags
}

/// Parses Git Smart HTTP `info/refs?service=git-upload-pack` output and selects the latest
/// valid `ensemble-ci-checks` sealed release tag (`refs/tags/vX.Y.Z-YYYYMMDD.<12hex>`).
/// Branches (`refs/heads/*`) are ignored completely.
pub fn parse_info_refs_sealed_release_tags(
    body: &str,
) -> Result<ResolvedSealedRelease, SealedReleaseDiscoveryError> {
    let tags = collect_info_refs_tag_shas(body);
    let mut best: Option<ResolvedSealedRelease> = None;

    for (tag_name, commit_sha) in tags {
        let Some(parsed) = parse_sealed_release_tag(&tag_name) else {
            continue;
        };
        let candidate = ResolvedSealedRelease {
            tag: parsed.raw.clone(),
            commit_sha,
            parsed,
        };
        let replace = match &best {
            None => true,
            Some(curr) => {
                (
                    candidate.parsed.major,
                    candidate.parsed.minor,
                    candidate.parsed.patch,
                    candidate.parsed.date_yyyymmdd,
                    &candidate.parsed.raw,
                ) > (
                    curr.parsed.major,
                    curr.parsed.minor,
                    curr.parsed.patch,
                    curr.parsed.date_yyyymmdd,
                    &curr.parsed.raw,
                )
            }
        };
        if replace {
            best = Some(candidate);
        }
    }

    best.ok_or_else(|| SealedReleaseDiscoveryError {
        code: "NO_SEALED_RELEASE_TAG".to_string(),
        message: "Repository has no sealed ensemble-ci-checks release tag (vMAJOR.MINOR.PATCH-YYYYMMDD.<12hex>).".to_string(),
    })
}

/// Resolves a specific sealed release tag from Git Smart HTTP `info/refs` output.
pub fn parse_info_refs_specific_sealed_tag(
    body: &str,
    wanted_tag: &str,
) -> Result<ResolvedSealedRelease, SealedReleaseDiscoveryError> {
    let Some(parsed) = parse_sealed_release_tag(wanted_tag) else {
        return Err(SealedReleaseDiscoveryError {
            code: "INVALID_SEALED_TAG".to_string(),
            message: format!(
                "Tag '{}' does not match the ensemble-ci-checks format (vMAJOR.MINOR.PATCH-YYYYMMDD.<12hex>).",
                wanted_tag.trim()
            ),
        });
    };
    let tags = collect_info_refs_tag_shas(body);
    let Some(commit_sha) = tags.get(&parsed.raw).cloned() else {
        return Err(SealedReleaseDiscoveryError {
            code: "TAG_NOT_FOUND".to_string(),
            message: format!("Sealed release tag '{}' was not found in repository refs.", parsed.raw),
        });
    };
    Ok(ResolvedSealedRelease {
        tag: parsed.raw.clone(),
        commit_sha,
        parsed,
    })
}

/// Finds the latest sealed release tag in `info/refs` pointing to a specific 40-char commit SHA.
pub fn parse_info_refs_sealed_tag_for_commit(
    body: &str,
    wanted_commit_sha: &str,
) -> Result<ResolvedSealedRelease, SealedReleaseDiscoveryError> {
    let target_sha = validate_commit_sha(wanted_commit_sha).map_err(|msg| SealedReleaseDiscoveryError {
        code: "INVALID_COMMIT_SHA".to_string(),
        message: msg,
    })?;
    let tags = collect_info_refs_tag_shas(body);
    let mut best: Option<ResolvedSealedRelease> = None;

    for (tag_name, commit_sha) in tags {
        if !commit_sha.eq_ignore_ascii_case(&target_sha) {
            continue;
        }
        let Some(parsed) = parse_sealed_release_tag(&tag_name) else {
            continue;
        };
        let candidate = ResolvedSealedRelease {
            tag: parsed.raw.clone(),
            commit_sha,
            parsed,
        };
        let replace = match &best {
            None => true,
            Some(curr) => {
                (
                    candidate.parsed.major,
                    candidate.parsed.minor,
                    candidate.parsed.patch,
                    candidate.parsed.date_yyyymmdd,
                    &candidate.parsed.raw,
                ) > (
                    curr.parsed.major,
                    curr.parsed.minor,
                    curr.parsed.patch,
                    curr.parsed.date_yyyymmdd,
                    &curr.parsed.raw,
                )
            }
        };
        if replace {
            best = Some(candidate);
        }
    }

    best.ok_or_else(|| SealedReleaseDiscoveryError {
        code: "NO_SEALED_RELEASE_TAG".to_string(),
        message: format!(
            "No sealed ensemble-ci-checks release tag points to commit {}.",
            target_sha
        ),
    })
}

/// Computes deterministic SHA-256 over sorted `(slug, sha256)` pairs, matching `ensemble-ci-checks`.
pub fn compute_pack_content_sha256(skills: &[FetchedSingleSkill]) -> String {
    let mut pairs: Vec<(&str, String)> = skills
        .iter()
        .map(|s| (s.slug.as_str(), s.sha256.to_ascii_lowercase()))
        .collect();
    pairs.sort_by(|a, b| a.0.cmp(b.0).then_with(|| a.1.cmp(&b.1)));
    let mut input = String::new();
    for (slug, sha) in pairs {
        input.push_str(slug);
        input.push('\t');
        input.push_str(&sha);
        input.push('\n');
    }
    compute_sha256_hex(input.as_bytes())
}

/// Validates a `bundle-manifest.json` structure against its sealed release tag and expected commit SHA.
pub fn validate_sealed_bundle_manifest(
    manifest: &SealedBundleManifest,
    release_tag: &str,
    expected_commit_sha: Option<&str>,
) -> Result<(), String> {
    let parsed_tag = parse_sealed_release_tag(release_tag).ok_or_else(|| {
        format!(
            "Release tag '{}' is not a valid ensemble-ci-checks sealed tag.",
            release_tag
        )
    })?;
    if !matches!(manifest.verdict.as_str(), "PASS" | "WARN") {
        return Err(format!(
            "Sealed release manifest verdict is '{}' (must be PASS or WARN).",
            manifest.verdict
        ));
    }
    if manifest.version_id != parsed_tag.raw {
        return Err(format!(
            "Manifest versionId '{}' does not match sealed release tag '{}'.",
            manifest.version_id, parsed_tag.raw
        ));
    }
    if let Some(tag_name) = manifest.tag_name.as_deref().filter(|t| !t.trim().is_empty()) {
        if tag_name != parsed_tag.raw {
            return Err(format!(
                "Manifest tagName '{}' does not match sealed release tag '{}'.",
                tag_name, parsed_tag.raw
            ));
        }
    }
    let clean_content_sha = manifest.content_sha256.trim().to_ascii_lowercase();
    if clean_content_sha.len() != 64 || !clean_content_sha.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("Manifest contentSha256 is not a valid 64-character hex digest.".to_string());
    }
    if !clean_content_sha.starts_with(&parsed_tag.content_sha_prefix) {
        return Err(format!(
            "Manifest contentSha256 prefix does not match sealed tag suffix '{}'.",
            parsed_tag.content_sha_prefix
        ));
    }
    if let (Some(manifest_sha), Some(expected_sha)) = (
        manifest.commit_sha.as_deref().filter(|s| !s.trim().is_empty()),
        expected_commit_sha.filter(|s| !s.trim().is_empty()),
    ) {
        if !manifest_sha.eq_ignore_ascii_case(expected_sha) {
            return Err(format!(
                "Manifest commitSha '{}' does not match sealed tag commit '{}'.",
                manifest_sha, expected_sha
            ));
        }
    }
    Ok(())
}

/// Verifies every skill in an extracted pack archive against the sealed `bundle-manifest.json`.
pub fn verify_pack_against_sealed_manifest(
    manifest: &SealedBundleManifest,
    skills: &[FetchedSingleSkill],
) -> Result<(), String> {
    let computed_pack_sha = compute_pack_content_sha256(skills);
    if !computed_pack_sha.eq_ignore_ascii_case(&manifest.content_sha256) {
        return Err(format!(
            "Pack contentSha256 mismatch (expected {}, got {}).",
            manifest.content_sha256, computed_pack_sha
        ));
    }
    for skill in skills {
        verify_single_skill_against_sealed_manifest(manifest, skill)?;
    }
    Ok(())
}

/// Verifies a single downloaded `SKILL.md` against its entry in `bundle-manifest.json`.
pub fn verify_single_skill_against_sealed_manifest(
    manifest: &SealedBundleManifest,
    skill: &FetchedSingleSkill,
) -> Result<(), String> {
    let entry = manifest
        .skills
        .iter()
        .find(|s| s.slug.eq_ignore_ascii_case(&skill.slug))
        .ok_or_else(|| {
            format!(
                "Skill '{}' is missing from sealed bundle-manifest.json ({}).",
                skill.slug, manifest.version_id
            )
        })?;
    if !matches!(entry.verdict.as_str(), "PASS" | "WARN") {
        return Err(format!(
            "Skill '{}' has non-passing verdict '{}' in sealed bundle-manifest.json.",
            skill.slug, entry.verdict
        ));
    }
    if !entry.sha256.eq_ignore_ascii_case(&skill.sha256) {
        return Err(format!(
            "Skill '{}' SHA-256 mismatch against sealed bundle-manifest.json (expected {}, got {}).",
            skill.slug, entry.sha256, skill.sha256
        ));
    }
    Ok(())
}

pub fn compute_sha256_hex(bytes: &[u8]) -> String {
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

fn build_github_client() -> Result<Client, String> {
    let policy = redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 3 {
            return attempt.error("Too many redirects while fetching from GitHub.");
        }
        let url = attempt.url();
        let host_ok = url.scheme() == "https"
            && url
                .host_str()
                .map(|h| {
                    let lower = h.to_ascii_lowercase();
                    GITHUB_ALLOWED_REDIRECT_HOSTS.contains(&lower.as_str())
                })
                .unwrap_or(false);
        if host_ok {
            attempt.follow()
        } else {
            attempt.error("Blocked redirect outside the GitHub HTTPS allowlist.")
        }
    });

    Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .redirect(policy)
        .user_agent(USER_AGENT_VALUE)
        .build()
        .map_err(|e| format!("Failed initializing GitHub HTTP client: {}", e))
}

fn build_feed_client(allow_loopback: bool, timeout: Duration) -> Result<Client, String> {
    let policy = redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= 3 {
            return attempt.error("Too many redirects while fetching marketplace feed.");
        }
        let url = attempt.url();
        let host_lower = url
            .host_str()
            .map(|h| h.to_ascii_lowercase())
            .unwrap_or_default();
        let https_allowed = url.scheme() == "https"
            && FEED_ALLOWED_REDIRECT_HOSTS.contains(&host_lower.as_str());
        let loopback_allowed = allow_loopback
            && url.scheme() == "http"
            && (host_lower == "127.0.0.1" || host_lower == "localhost")
            && url.port().is_some();
        if https_allowed || loopback_allowed {
            attempt.follow()
        } else {
            attempt.error("Blocked redirect outside the allowed marketplace feed hosts.")
        }
    });

    Client::builder()
        .timeout(timeout)
        .redirect(policy)
        .user_agent(USER_AGENT_VALUE)
        .build()
        .map_err(|e| format!("Failed initializing marketplace HTTP client: {}", e))
}

async fn read_bounded_bytes(
    mut response: reqwest::Response,
    max_bytes: usize,
    label: &str,
) -> Result<Vec<u8>, String> {
    if let Some(len) = response.content_length() {
        if len > max_bytes as u64 {
            return Err(format!(
                "{} exceeds maximum allowed size of {} bytes.",
                label, max_bytes
            ));
        }
    }
    let mut out = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| format!("Failed reading {} stream: {}", label, e))?
    {
        if out.len().saturating_add(chunk.len()) > max_bytes {
            return Err(format!(
                "{} exceeded maximum allowed size of {} bytes.",
                label, max_bytes
            ));
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedFetchResult {
    Updated {
        body: Vec<u8>,
        etag: Option<String>,
        source: String,
        primary_status: Option<u16>,
        fallback_status: Option<u16>,
    },
    NotModified {
        etag: Option<String>,
        source: String,
        primary_status: Option<u16>,
        fallback_status: Option<u16>,
    },
    Failed {
        primary_status: Option<u16>,
        fallback_status: Option<u16>,
        error: String,
    },
}

enum SingleFeedAttempt {
    Updated {
        status: u16,
        body: Vec<u8>,
        etag: Option<String>,
    },
    NotModified {
        etag: Option<String>,
    },
    Error {
        status: Option<u16>,
        error: String,
    },
}

async fn try_fetch_feed_once(
    client: &Client,
    url: &str,
    cached_etag: Option<&str>,
) -> SingleFeedAttempt {
    let mut req = client.get(url).header(USER_AGENT, USER_AGENT_VALUE);
    if let Some(etag) = cached_etag.map(str::trim).filter(|s| !s.is_empty()) {
        req = req.header(IF_NONE_MATCH, etag);
    }
    let resp = match req.send().await {
        Ok(r) => r,
        Err(e) => {
            return SingleFeedAttempt::Error {
                status: None,
                error: e.to_string(),
            };
        }
    };
    let status = resp.status();
    if status == StatusCode::NOT_MODIFIED {
        let etag = resp
            .headers()
            .get(ETAG)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
            .or_else(|| cached_etag.map(str::to_string));
        return SingleFeedAttempt::NotModified { etag };
    }
    if !status.is_success() {
        return SingleFeedAttempt::Error {
            status: Some(status.as_u16()),
            error: format!("HTTP {}", status.as_u16()),
        };
    }
    let etag = resp
        .headers()
        .get(ETAG)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    match read_bounded_bytes(resp, MAX_FEED_BYTES, "Marketplace feed").await {
        Ok(body) => SingleFeedAttempt::Updated {
            status: status.as_u16(),
            body,
            etag,
        },
        Err(error) => SingleFeedAttempt::Error {
            status: Some(status.as_u16()),
            error,
        },
    }
}

/// Fetches a JSON feed using `If-None-Match` (`304 Not Modified`) with primary -> jsDelivr fallback.
pub async fn fetch_feed_json(
    primary_url: &str,
    fallback_url: &str,
    cached_etag: Option<&str>,
    allow_loopback: bool,
) -> FeedFetchResult {
    let client = match build_feed_client(allow_loopback, REQUEST_TIMEOUT) {
        Ok(c) => c,
        Err(error) => {
            return FeedFetchResult::Failed {
                primary_status: None,
                fallback_status: None,
                error,
            };
        }
    };

    let primary = try_fetch_feed_once(&client, primary_url, cached_etag).await;
    let (primary_status, primary_err) = match primary {
        SingleFeedAttempt::NotModified { etag } => {
            return FeedFetchResult::NotModified {
                etag,
                source: if allow_loopback && primary_url.starts_with("http://") {
                    "local-304".to_string()
                } else {
                    "primary-304".to_string()
                },
                primary_status: Some(304),
                fallback_status: None,
            };
        }
        SingleFeedAttempt::Updated { status, body, etag } => {
            return FeedFetchResult::Updated {
                body,
                etag,
                source: if allow_loopback && primary_url.starts_with("http://") {
                    "local".to_string()
                } else {
                    "primary".to_string()
                },
                primary_status: Some(status),
                fallback_status: None,
            };
        }
        SingleFeedAttempt::Error { status, error } => (status, error),
    };

    if primary_url == fallback_url {
        return FeedFetchResult::Failed {
            primary_status,
            fallback_status: None,
            error: primary_err,
        };
    }

    let fallback = try_fetch_feed_once(&client, fallback_url, cached_etag).await;
    match fallback {
        SingleFeedAttempt::NotModified { etag } => FeedFetchResult::NotModified {
            etag,
            source: "fallback-304".to_string(),
            primary_status,
            fallback_status: Some(304),
        },
        SingleFeedAttempt::Updated { status, body, etag } => FeedFetchResult::Updated {
            body,
            etag,
            source: "fallback".to_string(),
            primary_status,
            fallback_status: Some(status),
        },
        SingleFeedAttempt::Error { status, error } => FeedFetchResult::Failed {
            primary_status,
            fallback_status: status,
            error: format!(
                "Primary ({}) and fallback ({}) were unavailable.",
                primary_err, error
            ),
        },
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortalHealthDto {
    pub reachable: bool,
    pub status: String,
    pub timestamp: Option<String>,
    pub url: String,
    pub error: Option<String>,
}

/// Optional lightweight reachability handshake against `mizproject-web` `/api/health`.
pub async fn check_portal_health(web_base_url: &str, allow_loopback: bool) -> PortalHealthDto {
    let url = format!("{}/api/health", web_base_url.trim_end_matches('/'));
    let client = match build_feed_client(allow_loopback, HEALTH_TIMEOUT) {
        Ok(c) => c,
        Err(err) => {
            return PortalHealthDto {
                reachable: false,
                status: "unavailable".to_string(),
                timestamp: None,
                url,
                error: Some(err),
            };
        }
    };

    match client.get(&url).send().await {
        Ok(resp) if resp.status().is_success() => match resp.json::<serde_json::Value>().await {
            Ok(json) => {
                let ok = json.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
                let status = json
                    .get("status")
                    .and_then(|v| v.as_str())
                    .unwrap_or(if ok { "operational" } else { "degraded" })
                    .to_string();
                let timestamp = json
                    .get("timestamp")
                    .and_then(|v| v.as_str())
                    .map(str::to_string);
                PortalHealthDto {
                    reachable: ok,
                    status,
                    timestamp,
                    url,
                    error: if ok {
                        None
                    } else {
                        Some("Portal health response reported ok=false.".to_string())
                    },
                }
            }
            Err(e) => PortalHealthDto {
                reachable: false,
                status: "invalid".to_string(),
                timestamp: None,
                url,
                error: Some(format!("Invalid health JSON: {}", e)),
            },
        },
        Ok(resp) => PortalHealthDto {
            reachable: false,
            status: format!("http-{}", resp.status().as_u16()),
            timestamp: None,
            url,
            error: Some(format!("Health endpoint returned HTTP {}.", resp.status().as_u16())),
        },
        Err(e) => PortalHealthDto {
            reachable: false,
            status: "offline".to_string(),
            timestamp: None,
            url,
            error: Some(e.to_string()),
        },
    }
}

async fn fetch_info_refs_text(owner: &str, repo: &str) -> Result<(GithubRepoTarget, String), String> {
    let target = build_github_repo_target(owner, repo)?;
    let url = format!(
        "https://github.com/{}.git/info/refs?service=git-upload-pack",
        target.full_repo
    );
    let client = build_github_client()?;
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Failed contacting GitHub info/refs for {}: {}", target.full_repo, e))?;
    if !resp.status().is_success() {
        return Err(format!(
            "GitHub release tag discovery for {} returned HTTP {}.",
            target.full_repo,
            resp.status().as_u16()
        ));
    }
    let bytes = read_bounded_bytes(resp, MAX_INFO_REFS_BYTES, "Git info/refs response").await?;
    let text = String::from_utf8(bytes)
        .map_err(|_| "GitHub info/refs response was not valid UTF-8.".to_string())?;
    Ok((target, text))
}

/// Zero-quota Git Smart HTTP discovery for the latest `ensemble-ci-checks` sealed release tag.
pub async fn probe_github_sealed_release(
    owner: &str,
    repo: &str,
) -> Result<ResolvedSealedRelease, String> {
    let (_, text) = fetch_info_refs_text(owner, repo).await?;
    parse_info_refs_sealed_release_tags(&text).map_err(|e| e.to_string())
}

/// Resolves a specific `ensemble-ci-checks` sealed release tag to its exact (peeled) commit SHA.
pub async fn probe_github_specific_sealed_tag(
    owner: &str,
    repo: &str,
    tag: &str,
) -> Result<ResolvedSealedRelease, String> {
    let (_, text) = fetch_info_refs_text(owner, repo).await?;
    parse_info_refs_specific_sealed_tag(&text, tag).map_err(|e| e.to_string())
}

/// Resolves the sealed release tag pointing to an exact 40-char commit SHA.
pub async fn probe_github_sealed_tag_for_commit(
    owner: &str,
    repo: &str,
    commit_sha: &str,
) -> Result<ResolvedSealedRelease, String> {
    let (_, text) = fetch_info_refs_text(owner, repo).await?;
    parse_info_refs_sealed_tag_for_commit(&text, commit_sha).map_err(|e| e.to_string())
}

/// Downloads and validates `bundle-manifest.json` from a sealed GitHub Release.
pub async fn fetch_sealed_bundle_manifest(
    owner: &str,
    repo: &str,
    release_tag: &str,
    expected_commit_sha: Option<&str>,
) -> Result<SealedBundleManifest, String> {
    let target = build_github_repo_target(owner, repo)?;
    let parsed_tag = parse_sealed_release_tag(release_tag).ok_or_else(|| {
        format!(
            "Tag '{}' is not a valid ensemble-ci-checks sealed release tag.",
            release_tag
        )
    })?;
    let url = format!(
        "https://github.com/{}/releases/download/{}/bundle-manifest.json",
        target.full_repo, parsed_tag.raw
    );
    let client = build_github_client()?;
    let resp = client.get(&url).send().await.map_err(|e| {
        format!(
            "Failed downloading sealed bundle-manifest.json for {}@{}: {}",
            target.full_repo, parsed_tag.raw, e
        )
    })?;
    if !resp.status().is_success() {
        return Err(format!(
            "Sealed release manifest {}@{} returned HTTP {}. Ensure ensemble-ci-checks attached bundle-manifest.json to the GitHub Release.",
            target.full_repo,
            parsed_tag.raw,
            resp.status().as_u16()
        ));
    }
    let bytes = read_bounded_bytes(resp, MAX_MANIFEST_BYTES, "bundle-manifest.json").await?;
    let manifest: SealedBundleManifest = serde_json::from_slice(&bytes)
        .map_err(|e| format!("Invalid sealed bundle-manifest.json: {}", e))?;
    validate_sealed_bundle_manifest(&manifest, &parsed_tag.raw, expected_commit_sha)?;
    Ok(manifest)
}

#[derive(Debug, Clone)]
pub struct FetchedSingleSkill {
    pub slug: String,
    pub markdown: String,
    pub byte_size: usize,
    pub sha256: String,
    pub extra_non_md_files: Vec<String>,
}

/// Fetches a single pinned `SKILL.md` directly from `raw.githubusercontent.com` in memory.
pub async fn fetch_single_skill_markdown(
    owner: &str,
    repo: &str,
    commit_sha: &str,
    slug: &str,
) -> Result<FetchedSingleSkill, String> {
    let target = build_github_repo_target(owner, repo)?;
    let sha = validate_commit_sha(commit_sha)?;
    let clean_slug = validate_slug_chars(slug, "Skill slug")?;
    let url = format!(
        "https://raw.githubusercontent.com/{}/{}/{}/SKILL.md",
        target.full_repo, sha, clean_slug
    );
    let client = build_github_client()?;
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Failed downloading {}/{}: {}", target.full_repo, clean_slug, e))?;
    if !resp.status().is_success() {
        return Err(format!(
            "GitHub raw download for {}/{} returned HTTP {}.",
            target.full_repo,
            clean_slug,
            resp.status().as_u16()
        ));
    }
    let bytes = read_bounded_bytes(resp, MAX_SKILL_MARKDOWN_BYTES, "SKILL.md").await?;
    let byte_size = bytes.len();
    let sha256 = compute_sha256_hex(&bytes);
    let markdown = String::from_utf8(bytes)
        .map_err(|_| "Downloaded SKILL.md was not valid UTF-8 text.".to_string())?;
    Ok(FetchedSingleSkill {
        slug: clean_slug,
        markdown,
        byte_size,
        sha256,
        extra_non_md_files: Vec::new(),
    })
}

#[derive(Debug, Clone)]
pub struct ExtractedZipSkills {
    pub skills: Vec<FetchedSingleSkill>,
    pub total_uncompressed_bytes: usize,
}

fn is_zip_symlink(unix_mode: Option<u32>) -> bool {
    unix_mode
        .map(|mode| (mode & 0o170000) == 0o120000)
        .unwrap_or(false)
}

/// Extracts strictly `<slug>/SKILL.md` entries from a GitHub codeload ZIP archive in memory.
pub fn extract_skills_from_zip_bytes(zip_bytes: &[u8]) -> Result<ExtractedZipSkills, String> {
    if zip_bytes.len() > MAX_COMPRESSED_ZIP_BYTES {
        return Err(format!(
            "Archive exceeds maximum compressed size of {} bytes.",
            MAX_COMPRESSED_ZIP_BYTES
        ));
    }

    let mut archive = ZipArchive::new(Cursor::new(zip_bytes))
        .map_err(|e| format!("Invalid ZIP archive from GitHub: {}", e))?;
    if archive.len() > MAX_ZIP_ENTRIES {
        return Err(format!(
            "Archive exceeds maximum entry count of {}.",
            MAX_ZIP_ENTRIES
        ));
    }
    archive
        .validate_header_consistency()
        .map_err(|e| format!("ZIP header consistency check failed: {}", e))?;

    let mut total_uncompressed: usize = 0;
    let mut skills_map: BTreeMap<String, FetchedSingleSkill> = BTreeMap::new();
    let mut extra_files_by_slug: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("Failed reading ZIP entry #{}: {}", i, e))?;

        let raw_name = entry
            .name()
            .map_err(|e| format!("Invalid ZIP entry filename #{}: {}", i, e))?
            .into_owned();
        if raw_name.contains('\\') || raw_name.starts_with('/') || raw_name.contains('\0') {
            return Err(format!("Blocked unsafe ZIP entry path '{}'.", raw_name));
        }
        if raw_name.split('/').any(|seg| seg == "..") {
            return Err(format!(
                "Blocked path traversal in ZIP entry '{}'.",
                raw_name
            ));
        }
        if entry.is_symlink() || is_zip_symlink(entry.unix_mode()) {
            return Err(format!("Blocked symlink ZIP entry '{}'.", raw_name));
        }
        if entry.is_dir() {
            continue;
        }

        // Strip single archive root folder (<repo>-<commit_sha>/).
        let parts: Vec<&str> = raw_name.split('/').filter(|s| !s.is_empty()).collect();
        if parts.len() < 3 {
            continue;
        }
        let slug_candidate = parts[1];
        let Ok(slug) = validate_slug_chars(slug_candidate, "Skill folder") else {
            continue;
        };

        // Track non-Markdown files inside candidate skill folders as warnings.
        if parts.len() >= 3 && !(parts.len() == 3 && parts[2].eq_ignore_ascii_case("SKILL.md")) {
            let rel_tail = parts[2..].join("/");
            let ext = Path::new(&rel_tail)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("");
            if !ext.eq_ignore_ascii_case("md") {
                extra_files_by_slug
                    .entry(slug)
                    .or_default()
                    .push(rel_tail);
            }
            continue;
        }

        if skills_map.len() >= MAX_SKILLS_PER_REPO {
            return Err(format!(
                "Repository exceeds maximum of {} skills per archive.",
                MAX_SKILLS_PER_REPO
            ));
        }
        if entry.size() > MAX_SKILL_MARKDOWN_BYTES as u64 {
            return Err(format!(
                "Skill '{}/SKILL.md' exceeds maximum size of {} bytes.",
                slug, MAX_SKILL_MARKDOWN_BYTES
            ));
        }

        let remaining_budget = MAX_UNCOMPRESSED_ZIP_BYTES.saturating_sub(total_uncompressed);
        let read_cap = MAX_SKILL_MARKDOWN_BYTES.min(remaining_budget);
        let mut buf = Vec::new();
        let mut limited = (&mut entry).take((read_cap + 1) as u64);
        limited
            .read_to_end(&mut buf)
            .map_err(|e| format!("Failed decompressing '{}/SKILL.md': {}", slug, e))?;

        if buf.len() > MAX_SKILL_MARKDOWN_BYTES {
            return Err(format!(
                "Skill '{}/SKILL.md' exceeded {} uncompressed bytes.",
                slug, MAX_SKILL_MARKDOWN_BYTES
            ));
        }
        total_uncompressed = total_uncompressed.saturating_add(buf.len());
        if total_uncompressed > MAX_UNCOMPRESSED_ZIP_BYTES {
            return Err(format!(
                "Archive exceeded total uncompressed budget of {} bytes.",
                MAX_UNCOMPRESSED_ZIP_BYTES
            ));
        }

        let byte_size = buf.len();
        let sha256 = compute_sha256_hex(&buf);
        let markdown = String::from_utf8(buf)
            .map_err(|_| format!("Skill '{}/SKILL.md' is not valid UTF-8 text.", slug))?;

        skills_map.insert(
            slug.clone(),
            FetchedSingleSkill {
                slug,
                markdown,
                byte_size,
                sha256,
                extra_non_md_files: Vec::new(),
            },
        );
    }

    let mut skills = Vec::with_capacity(skills_map.len());
    for (slug, mut skill) in skills_map {
        if let Some(extras) = extra_files_by_slug.remove(&slug) {
            skill.extra_non_md_files = extras;
        }
        skills.push(skill);
    }

    Ok(ExtractedZipSkills {
        skills,
        total_uncompressed_bytes: total_uncompressed,
    })
}

/// Downloads a pinned commit ZIP archive from `codeload.github.com` in memory and extracts skills.
pub async fn fetch_repo_skills_zip_in_memory(
    owner: &str,
    repo: &str,
    commit_sha: &str,
) -> Result<ExtractedZipSkills, String> {
    let target = build_github_repo_target(owner, repo)?;
    let sha = validate_commit_sha(commit_sha)?;
    let url = format!(
        "https://codeload.github.com/{}/zip/{}",
        target.full_repo, sha
    );
    let client = build_github_client()?;
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Failed downloading archive for {}: {}", target.full_repo, e))?;
    if !resp.status().is_success() {
        return Err(format!(
            "GitHub archive download for {} returned HTTP {}.",
            target.full_repo,
            resp.status().as_u16()
        ));
    }
    let zip_bytes =
        read_bounded_bytes(resp, MAX_COMPRESSED_ZIP_BYTES, "GitHub ZIP archive").await?;
    extract_skills_from_zip_bytes(&zip_bytes)
}
