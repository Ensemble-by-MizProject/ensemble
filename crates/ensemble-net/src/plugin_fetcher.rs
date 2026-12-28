use crate::skill_fetcher::{
    compute_sha256_hex, parse_github_repo_url, validate_commit_sha, GithubRepoTarget,
    MAX_COMPRESSED_ZIP_BYTES, MAX_UNCOMPRESSED_ZIP_BYTES,
};
use base64::{engine::general_purpose::STANDARD as BASE64_STD, Engine as _};
use reqwest::header::USER_AGENT;
use reqwest::{redirect, Client};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use std::time::Duration;
use zip::ZipArchive;

pub const OFFICIAL_PLUGIN_CI_NEEDLE: &str = "ensemble-by-mizproject/ensemble-plugin-scan-ci@";
pub const OFFICIAL_SKILL_CI_NEEDLE: &str = "ensemble-by-mizproject/ensemble-skillchecks-ci@";

const MAX_PLUGIN_ASSET_BYTES: usize = 2 * 1024 * 1024;
const MAX_PLUGIN_ZIP_ENTRIES: usize = 2048;
const MAX_JSON_BYTES: usize = 1024 * 1024;
const MAX_WORKFLOW_BYTES: usize = 512 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const USER_AGENT_VALUE: &str = "Ensemble-Desktop/1.3.0";

const API_ALLOWED_REDIRECT_HOSTS: &[&str] = &[
    "api.github.com",
    "github.com",
    "codeload.github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CiVerificationStatus {
    pub has_official_workflow: bool,
    pub matched_workflows: Vec<String>,
    pub has_passing_run: bool,
    pub ci_run_url: Option<String>,
    pub detail: String,
}

impl CiVerificationStatus {
    pub fn is_verified(&self) -> bool {
        self.has_official_workflow && self.has_passing_run
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PluginReleaseManifest {
    pub schema_version: u32,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub entry_file: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FetchedPluginFile {
    pub file_name: String,
    pub source: String,
    pub sha256: String,
    pub byte_size: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VerifiedPluginRelease {
    pub repo: String,
    pub tag: String,
    pub release_url: String,
    pub manifest: PluginReleaseManifest,
    pub audit_verdict: String,
    pub files: Vec<FetchedPluginFile>,
}

fn build_api_client() -> Result<Client, String> {
    let policy = redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 3 {
            return attempt.error("Too many redirects from GitHub API.");
        }
        let url = attempt.url();
        let host_ok = url.scheme() == "https"
            && url
                .host_str()
                .is_some_and(|h| API_ALLOWED_REDIRECT_HOSTS.iter().any(|a| h.eq_ignore_ascii_case(a)));
        if host_ok {
            attempt.follow()
        } else {
            attempt.error("Blocked redirect to untrusted host.")
        }
    });
    Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .redirect(policy)
        .user_agent(USER_AGENT_VALUE)
        .build()
        .map_err(|e| format!("Failed initializing GitHub HTTP client: {}", e))
}

async fn read_bounded(mut resp: reqwest::Response, max_bytes: usize, label: &str) -> Result<Vec<u8>, String> {
    if let Some(len) = resp.content_length() {
        if len > max_bytes as u64 {
            return Err(format!("{} exceeded max allowed size ({} bytes).", label, max_bytes));
        }
    }
    let mut buf = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Failed reading {}: {}", label, e))?
    {
        if buf.len().saturating_add(chunk.len()) > max_bytes {
            return Err(format!("{} exceeded max allowed size ({} bytes).", label, max_bytes));
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}

async fn get_github_json<T: for<'de> Deserialize<'de>>(client: &Client, url: &str) -> Result<T, String> {
    let resp = client
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header(USER_AGENT, USER_AGENT_VALUE)
        .send()
        .await
        .map_err(|e| format!("GitHub API request failed: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("GitHub API returned HTTP {} for {}.", resp.status().as_u16(), url));
    }
    let bytes = read_bounded(resp, MAX_JSON_BYTES, "GitHub API response").await?;
    serde_json::from_slice::<T>(&bytes).map_err(|e| format!("Invalid JSON from GitHub API: {}", e))
}

/// Accepts either `https://github.com/owner/repo` or shorthand `owner/repo`.
pub fn parse_github_repo_shorthand(raw: &str) -> Result<GithubRepoTarget, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Enter a GitHub repository (owner/repo or https://github.com/owner/repo).".to_string());
    }
    if trimmed.contains("://") {
        return parse_github_repo_url(trimmed);
    }
    let clean = trimmed.trim_matches('/').trim_end_matches(".git");
    if clean.split('/').count() != 2 {
        return Err("Expected GitHub repository in 'owner/repo' or 'https://github.com/owner/repo' format.".to_string());
    }
    parse_github_repo_url(&format!("https://github.com/{}", clean))
}

/// Parses a `SHA256SUMS.txt` file into lowercase `<filename> -> <sha256>` entries.
pub fn parse_sha256sums(raw: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(path) = parts.next() else {
            continue;
        };
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let clean_name = path
            .trim_start_matches('*')
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(path)
            .to_ascii_lowercase();
        if !clean_name.is_empty() {
            map.insert(clean_name, hash.to_ascii_lowercase());
        }
    }
    map
}

pub fn workflow_contains_official_ci(workflow_text: &str, expected_needle: &str) -> bool {
    workflow_text
        .to_ascii_lowercase()
        .contains(&expected_needle.to_ascii_lowercase())
}

/// Checks whether a public GitHub repository uses an official Ensemble CI workflow
/// and has at least one completed successful Actions run for it.
pub async fn check_github_official_ci(
    owner: &str,
    repo: &str,
    expected_needle: &str,
) -> Result<CiVerificationStatus, String> {
    let target = parse_github_repo_shorthand(&format!("{}/{}", owner, repo))?;
    let client = build_api_client()?;

    #[derive(Deserialize)]
    struct ContentEntry {
        name: String,
        path: String,
        url: String,
        #[serde(rename = "type")]
        kind: String,
    }
    #[derive(Deserialize)]
    struct ContentFile {
        #[serde(default)]
        content: String,
    }
    #[derive(Deserialize)]
    struct RunsPayload {
        #[serde(default)]
        workflow_runs: Vec<RunItem>,
    }
    #[derive(Deserialize)]
    struct RunItem {
        #[serde(default)]
        path: String,
        #[serde(default)]
        conclusion: Option<String>,
        #[serde(default)]
        html_url: String,
    }

    let wf_url = format!(
        "https://api.github.com/repos/{}/contents/.github/workflows",
        target.full_repo
    );
    let entries: Vec<ContentEntry> = match get_github_json(&client, &wf_url).await {
        Ok(list) => list,
        Err(_) => {
            return Ok(CiVerificationStatus {
                has_official_workflow: false,
                matched_workflows: Vec::new(),
                has_passing_run: false,
                ci_run_url: None,
                detail: format!(
                    "No .github/workflows directory was found in {}.",
                    target.full_repo
                ),
            });
        }
    };

    let mut matched = Vec::new();
    for entry in entries.into_iter().take(20) {
        if entry.kind != "file" {
            continue;
        }
        let lower_name = entry.name.to_ascii_lowercase();
        if !lower_name.ends_with(".yml") && !lower_name.ends_with(".yaml") {
            continue;
        }
        let Ok(file_data) = get_github_json::<ContentFile>(&client, &entry.url).await else {
            continue;
        };
        let compact_b64: String = file_data
            .content
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        if compact_b64.len() > MAX_WORKFLOW_BYTES * 2 {
            continue;
        }
        let Ok(decoded) = BASE64_STD.decode(compact_b64) else {
            continue;
        };
        let text = String::from_utf8_lossy(&decoded);
        if workflow_contains_official_ci(&text, expected_needle) {
            matched.push(entry.path);
        }
    }

    if matched.is_empty() {
        return Ok(CiVerificationStatus {
            has_official_workflow: false,
            matched_workflows: Vec::new(),
            has_passing_run: false,
            ci_run_url: None,
            detail: format!(
                "Repository {} does not configure Ensemble's official CI workflow ({}v1).",
                target.full_repo, expected_needle
            ),
        });
    }

    let runs_url = format!(
        "https://api.github.com/repos/{}/actions/runs?status=completed&per_page=25",
        target.full_repo
    );
    let runs = get_github_json::<RunsPayload>(&client, &runs_url)
        .await
        .unwrap_or(RunsPayload {
            workflow_runs: Vec::new(),
        });
    let passing = runs
        .workflow_runs
        .into_iter()
        .find(|r| matched.iter().any(|m| m == &r.path) && r.conclusion.as_deref() == Some("success"));

    if let Some(run) = passing {
        Ok(CiVerificationStatus {
            has_official_workflow: true,
            matched_workflows: matched,
            has_passing_run: true,
            ci_run_url: (!run.html_url.is_empty()).then_some(run.html_url),
            detail: format!("Official Ensemble CI verified and passing for {}.", target.full_repo),
        })
    } else {
        Ok(CiVerificationStatus {
            has_official_workflow: true,
            matched_workflows: matched,
            has_passing_run: false,
            ci_run_url: None,
            detail: format!(
                "Repository {} defines the official CI workflow, but no completed passing run was found.",
                target.full_repo
            ),
        })
    }
}

/// Fetches a verified `.er` plugin release with `plugin-manifest.json`,
/// `behavioral-audit-report.json` (`PASS`/`WARN`), and `SHA256SUMS.txt` verification.
pub async fn fetch_verified_github_plugin_release(
    owner: &str,
    repo: &str,
    requested_tag: Option<&str>,
) -> Result<VerifiedPluginRelease, String> {
    let target = parse_github_repo_shorthand(&format!("{}/{}", owner, repo))?;
    let client = build_api_client()?;

    #[derive(Deserialize)]
    struct ReleaseAsset {
        name: String,
        browser_download_url: String,
    }
    #[derive(Deserialize)]
    struct ReleasePayload {
        tag_name: String,
        #[serde(default)]
        draft: bool,
        #[serde(default)]
        html_url: String,
        #[serde(default)]
        assets: Vec<ReleaseAsset>,
    }
    #[derive(Deserialize)]
    struct AuditReport {
        #[serde(default)]
        verdict: String,
    }

    let api_url = match requested_tag.map(str::trim).filter(|s| !s.is_empty()) {
        Some(tag) => format!(
            "https://api.github.com/repos/{}/releases/tags/{}",
            target.full_repo,
            urlencoding_simple(tag)
        ),
        None => format!(
            "https://api.github.com/repos/{}/releases/latest",
            target.full_repo
        ),
    };
    let release: ReleasePayload = get_github_json(&client, &api_url).await?;
    if release.draft {
        return Err(format!("Release '{}' in {} is still a draft.", release.tag_name, target.full_repo));
    }

    let mut asset_map = BTreeMap::new();
    for asset in &release.assets {
        asset_map.insert(asset.name.clone(), asset.browser_download_url.clone());
    }
    let manifest_url = asset_map
        .get("plugin-manifest.json")
        .ok_or_else(|| "Release is missing plugin-manifest.json.".to_string())?;
    let audit_url = asset_map
        .get("behavioral-audit-report.json")
        .ok_or_else(|| "Release is missing behavioral-audit-report.json.".to_string())?;
    let sums_url = asset_map
        .get("SHA256SUMS.txt")
        .ok_or_else(|| "Release is missing SHA256SUMS.txt.".to_string())?;

    let manifest_resp = client.get(manifest_url).send().await.map_err(|e| e.to_string())?;
    if !manifest_resp.status().is_success() {
        return Err("Failed downloading plugin-manifest.json.".to_string());
    }
    let manifest_bytes = read_bounded(manifest_resp, MAX_JSON_BYTES, "plugin-manifest.json").await?;
    let manifest: PluginReleaseManifest = serde_json::from_slice(&manifest_bytes)
        .map_err(|e| format!("Invalid plugin-manifest.json: {}", e))?;
    if manifest.schema_version != 1 {
        return Err(format!("Unsupported plugin-manifest.json schemaVersion {}.", manifest.schema_version));
    }

    let audit_resp = client.get(audit_url).send().await.map_err(|e| e.to_string())?;
    if !audit_resp.status().is_success() {
        return Err("Failed downloading behavioral-audit-report.json.".to_string());
    }
    let audit_bytes = read_bounded(audit_resp, MAX_JSON_BYTES, "behavioral-audit-report.json").await?;
    let audit: AuditReport = serde_json::from_slice(&audit_bytes)
        .map_err(|e| format!("Invalid behavioral-audit-report.json: {}", e))?;
    let verdict = audit.verdict.trim().to_ascii_uppercase();
    if verdict != "PASS" && verdict != "WARN" {
        return Err(format!(
            "Plugin behavioral audit verdict is '{}' (must be PASS or WARN).",
            audit.verdict
        ));
    }

    let sums_resp = client.get(sums_url).send().await.map_err(|e| e.to_string())?;
    if !sums_resp.status().is_success() {
        return Err("Failed downloading SHA256SUMS.txt.".to_string());
    }
    let sums_bytes = read_bounded(sums_resp, 256 * 1024, "SHA256SUMS.txt").await?;
    let sums_map = parse_sha256sums(&String::from_utf8_lossy(&sums_bytes));

    let er_assets: Vec<&ReleaseAsset> = release
        .assets
        .iter()
        .filter(|a| a.name.to_ascii_lowercase().ends_with(".er"))
        .collect();
    if er_assets.is_empty() {
        return Err("Release does not contain any .er plugin package asset.".to_string());
    }

    let mut files = Vec::new();
    for asset in er_assets {
        let key = asset.name.to_ascii_lowercase();
        let expected_sha = sums_map.get(&key).ok_or_else(|| {
            format!("Release SHA256SUMS.txt does not list checksum for '{}'.", asset.name)
        })?;
        let resp = client
            .get(&asset.browser_download_url)
            .send()
            .await
            .map_err(|e| format!("Failed downloading '{}': {}", asset.name, e))?;
        if !resp.status().is_success() {
            return Err(format!(
                "Download of '{}' returned HTTP {}.",
                asset.name,
                resp.status().as_u16()
            ));
        }
        let bytes = read_bounded(resp, MAX_PLUGIN_ASSET_BYTES, &asset.name).await?;
        let actual_sha = compute_sha256_hex(&bytes);
        if !actual_sha.eq_ignore_ascii_case(expected_sha) {
            return Err(format!(
                "SHA-256 mismatch for '{}' (expected {}, got {}).",
                asset.name, expected_sha, actual_sha
            ));
        }
        let source = String::from_utf8(bytes)
            .map_err(|_| format!("Plugin '{}' is not valid UTF-8 text.", asset.name))?;
        files.push(FetchedPluginFile {
            file_name: asset.name.clone(),
            byte_size: source.len(),
            source,
            sha256: actual_sha,
        });
    }

    Ok(VerifiedPluginRelease {
        repo: target.full_repo,
        tag: release.tag_name,
        release_url: release.html_url,
        manifest,
        audit_verdict: verdict,
        files,
    })
}

fn urlencoding_simple(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for b in raw.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

/// Resolves the default branch HEAD commit SHA via GitHub REST API or Smart HTTP `info/refs`.
pub async fn resolve_github_head_commit(owner: &str, repo: &str) -> Result<String, String> {
    let target = parse_github_repo_shorthand(&format!("{}/{}", owner, repo))?;
    let client = build_api_client()?;

    #[derive(Deserialize)]
    struct RepoMeta {
        default_branch: String,
    }
    #[derive(Deserialize)]
    struct CommitMeta {
        sha: String,
    }
    let repo_meta: RepoMeta = get_github_json(
        &client,
        &format!("https://api.github.com/repos/{}", target.full_repo),
    )
    .await?;
    let commit_meta: CommitMeta = get_github_json(
        &client,
        &format!(
            "https://api.github.com/repos/{}/commits/{}",
            target.full_repo,
            urlencoding_simple(&repo_meta.default_branch)
        ),
    )
    .await?;
    validate_commit_sha(&commit_meta.sha)
}

/// Downloads `.er` files from a repository's HEAD commit.
/// ONLY invoke this when the user explicitly passed `--allow-unverified-plugins`.
pub async fn fetch_unverified_github_plugins_from_head(
    owner: &str,
    repo: &str,
) -> Result<(String, Vec<FetchedPluginFile>), String> {
    let target = parse_github_repo_shorthand(&format!("{}/{}", owner, repo))?;
    let sha = resolve_github_head_commit(&target.owner, &target.repo).await?;
    let client = build_api_client()?;
    let url = format!("https://codeload.github.com/{}/zip/{}", target.full_repo, sha);
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Failed downloading unverified archive for {}: {}", target.full_repo, e))?;
    if !resp.status().is_success() {
        return Err(format!(
            "GitHub archive download for {} returned HTTP {}.",
            target.full_repo,
            resp.status().as_u16()
        ));
    }
    let zip_bytes = read_bounded(resp, MAX_COMPRESSED_ZIP_BYTES, "GitHub plugin ZIP").await?;
    let files = extract_er_files_from_zip(&zip_bytes)?;
    Ok((sha, files))
}

fn is_zip_symlink(unix_mode: Option<u32>) -> bool {
    unix_mode
        .map(|mode| (mode & 0o170000) == 0o120000)
        .unwrap_or(false)
}

/// Extracts `.er` files from an in-memory ZIP archive with strict bounds and traversal checks.
pub fn extract_er_files_from_zip(zip_bytes: &[u8]) -> Result<Vec<FetchedPluginFile>, String> {
    let mut archive = ZipArchive::new(Cursor::new(zip_bytes))
        .map_err(|e| format!("Invalid ZIP archive: {}", e))?;
    if archive.len() > MAX_PLUGIN_ZIP_ENTRIES {
        return Err(format!(
            "Archive exceeds maximum entry count of {}.",
            MAX_PLUGIN_ZIP_ENTRIES
        ));
    }
    archive
        .validate_header_consistency()
        .map_err(|e| format!("ZIP header consistency check failed: {}", e))?;
    let mut total_bytes = 0usize;
    let mut files = Vec::new();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| format!("Bad ZIP entry: {}", e))?;
        let name = entry
            .name()
            .map_err(|e| format!("Invalid ZIP entry filename #{}: {}", i, e))?
            .into_owned();
        if name.contains('\\') || name.starts_with('/') || name.contains('\0') || name.split('/').any(|s| s == "..") {
            return Err(format!("Blocked unsafe ZIP entry path '{}'.", name));
        }
        if entry.is_symlink() || is_zip_symlink(entry.unix_mode()) {
            return Err(format!("Blocked symlink ZIP entry '{}'.", name));
        }
        if entry.is_dir() {
            continue;
        }
        if !name.to_ascii_lowercase().ends_with(".er") {
            continue;
        }
        let file_name = name.rsplit('/').next().unwrap_or(&name).to_string();
        if entry.size() > MAX_PLUGIN_ASSET_BYTES as u64 {
            return Err(format!("Plugin '{}' exceeds max allowed size.", file_name));
        }
        let mut buf = Vec::new();
        let limit = MAX_PLUGIN_ASSET_BYTES.min(MAX_UNCOMPRESSED_ZIP_BYTES.saturating_sub(total_bytes));
        (&mut entry)
            .take((limit + 1) as u64)
            .read_to_end(&mut buf)
            .map_err(|e| format!("Failed reading '{}': {}", name, e))?;
        if buf.len() > MAX_PLUGIN_ASSET_BYTES {
            return Err(format!("Plugin '{}' exceeds max allowed size.", file_name));
        }
        total_bytes = total_bytes.saturating_add(buf.len());
        if total_bytes > MAX_UNCOMPRESSED_ZIP_BYTES {
            return Err("Archive exceeded total uncompressed budget.".to_string());
        }
        let sha256 = compute_sha256_hex(&buf);
        let source = String::from_utf8(buf)
            .map_err(|_| format!("Plugin '{}' is not valid UTF-8 text.", file_name))?;
        files.push(FetchedPluginFile {
            file_name,
            byte_size: source.len(),
            source,
            sha256,
        });
    }
    Ok(files)
}

/// Downloads root `<slug>/SKILL.md` skills from a repository's HEAD commit.
/// ONLY invoke this when the user explicitly passed `--allow-unverified-skills`.
pub async fn fetch_unverified_github_skills_from_head(
    owner: &str,
    repo: &str,
) -> Result<(String, Vec<crate::skill_fetcher::FetchedSingleSkill>), String> {
    let target = parse_github_repo_shorthand(&format!("{}/{}", owner, repo))?;
    let sha = resolve_github_head_commit(&target.owner, &target.repo).await?;
    let extracted = crate::skill_fetcher::fetch_repo_skills_zip_in_memory(&target.owner, &target.repo, &sha).await?;
    Ok((sha, extracted.skills))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shorthand_and_url_repo_parsing_accepts_both_forms() {
        let a = parse_github_repo_shorthand("Mizumo-prjkt/dictionary-ensemble-plugin").expect("shorthand");
        assert_eq!(a.owner, "mizumo-prjkt");
        assert_eq!(a.repo, "dictionary-ensemble-plugin");

        let b = parse_github_repo_shorthand("https://github.com/Mizumo-prjkt/dictionary-ensemble-plugin")
            .expect("url");
        assert_eq!(a.full_repo, b.full_repo);

        assert!(parse_github_repo_shorthand("not-a-repo").is_err());
        assert!(parse_github_repo_shorthand("https://evil.example/a/b").is_err());
    }

    #[test]
    fn sha256sums_parser_normalizes_paths_and_rejects_bad_digests() {
        let raw = format!(
            "{}  dist/helper.er\nshort  bad.er\n{} *dictionary_thesaurus.er\n",
            "a".repeat(64),
            "B".repeat(64)
        );
        let parsed = parse_sha256sums(&raw);
        assert_eq!(parsed.get("helper.er").map(String::as_str), Some("a".repeat(64).as_str()));
        assert_eq!(
            parsed.get("dictionary_thesaurus.er").map(String::as_str),
            Some("b".repeat(64).as_str())
        );
        assert!(!parsed.contains_key("bad.er"));
    }

    #[test]
    fn workflow_needle_detection_is_case_insensitive() {
        let wf = "uses: Ensemble-by-MizProject/ensemble-plugin-scan-ci@v1\n";
        assert!(workflow_contains_official_ci(wf, OFFICIAL_PLUGIN_CI_NEEDLE));
        assert!(!workflow_contains_official_ci(wf, OFFICIAL_SKILL_CI_NEEDLE));
    }

    #[test]
    fn zip_extractor_allows_clean_plugins_and_blocks_symlinks_and_cloaking() {
        use std::io::Write;
        use zip::write::SimpleFileOptions;
        use zip::ZipWriter;

        let mut clean_cursor = Cursor::new(Vec::new());
        {
            let mut zw = ZipWriter::new(&mut clean_cursor);
            zw.start_file("repo-abc/good_x.er", SimpleFileOptions::default())
                .expect("start clean");
            zw.write_all(b"// clean plugin\n").expect("write clean");
            zw.finish().expect("finish clean");
        }
        let extracted =
            extract_er_files_from_zip(&clean_cursor.into_inner()).expect("clean plugin zip");
        assert_eq!(extracted.len(), 1);
        assert_eq!(extracted[0].file_name, "good_x.er");

        let mut sym_cursor = Cursor::new(Vec::new());
        {
            let mut zw = ZipWriter::new(&mut sym_cursor);
            zw.add_symlink("repo-abc/link.er", "/etc/passwd", SimpleFileOptions::default())
                .expect("add symlink");
            zw.finish().expect("finish symlink");
        }
        let sym_err = extract_er_files_from_zip(&sym_cursor.into_inner())
            .expect_err("expected plugin ZIP symlink to be rejected");
        assert!(sym_err.to_lowercase().contains("symlink"), "unexpected err: {}", sym_err);

        let mut cloak_cursor = Cursor::new(Vec::new());
        {
            let mut zw = ZipWriter::new(&mut cloak_cursor);
            zw.start_file("evil_x.er", SimpleFileOptions::default())
                .expect("start cloak");
            zw.write_all(b"// cloaked\n").expect("write cloak");
            zw.finish().expect("finish cloak");
        }
        let mut cloak_bytes = cloak_cursor.into_inner();
        let cdh = cloak_bytes
            .windows(4)
            .position(|w| w == b"PK\x01\x02")
            .expect("CDFH magic");
        cloak_bytes[cdh + 46..cdh + 46 + 9].copy_from_slice(b"good_x.er");
        let cloak_err = extract_er_files_from_zip(&cloak_bytes)
            .expect_err("expected dual-header cloaked plugin ZIP to be rejected");
        assert!(
            cloak_err.to_lowercase().contains("consistency"),
            "unexpected err: {}",
            cloak_err
        );
    }
}
