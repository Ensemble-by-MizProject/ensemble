use chrono::{DateTime, Utc};
use reqwest::redirect;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::io::Read;
use std::time::Duration;
use url::Url;

const OFFICIAL_RELEASE_PREFIX: &str = "https://github.com/ensemble-by-mizproject/ensemble/releases/";
const OFFICIAL_RELEASE_LATEST: &str =
    "https://github.com/Ensemble-by-MizProject/ensemble/releases/latest";
const OFFICIAL_RELEASES_API: &str =
    "https://api.github.com/repos/Ensemble-by-MizProject/ensemble/releases?per_page=50";
const MAX_RELEASE_RESPONSE_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ReleaseInfo {
    pub tag_name: String,
    pub version: String,
    #[serde(default)]
    pub current_version: String,
    pub name: String,
    pub html_url: String,
    pub body: String,
    pub published_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub prerelease: bool,
    pub is_update_available: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SuffixToken {
    Numeric(u64),
    Alpha(String),
}

impl Ord for SuffixToken {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (SuffixToken::Numeric(a), SuffixToken::Numeric(b)) => a.cmp(b),
            (SuffixToken::Numeric(_), SuffixToken::Alpha(_)) => Ordering::Less,
            (SuffixToken::Alpha(_), SuffixToken::Numeric(_)) => Ordering::Greater,
            (SuffixToken::Alpha(a), SuffixToken::Alpha(b)) => a.cmp(b),
        }
    }
}

impl PartialOrd for SuffixToken {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ReleaseSuffix {
    Rc(u64),
    Base,
    Named(Vec<SuffixToken>),
}

impl ReleaseSuffix {
    fn tier(&self) -> u8 {
        match self {
            ReleaseSuffix::Rc(_) => 0,
            ReleaseSuffix::Base => 1,
            ReleaseSuffix::Named(_) => 2,
        }
    }
}

impl Ord for ReleaseSuffix {
    fn cmp(&self, other: &Self) -> Ordering {
        match self.tier().cmp(&other.tier()) {
            Ordering::Equal => match (self, other) {
                (ReleaseSuffix::Rc(a), ReleaseSuffix::Rc(b)) => a.cmp(b),
                (ReleaseSuffix::Base, ReleaseSuffix::Base) => Ordering::Equal,
                (ReleaseSuffix::Named(a), ReleaseSuffix::Named(b)) => {
                    for (ta, tb) in a.iter().zip(b.iter()) {
                        match ta.cmp(tb) {
                            Ordering::Equal => continue,
                            non_eq => return non_eq,
                        }
                    }
                    a.len().cmp(&b.len())
                }
                _ => Ordering::Equal,
            },
            non_eq => non_eq,
        }
    }
}

impl PartialOrd for ReleaseSuffix {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedVersion {
    major: u64,
    minor: u64,
    patch: u64,
    suffix: ReleaseSuffix,
}

fn parse_rc_number(suffix: &str) -> Option<u64> {
    let trimmed = suffix.trim().to_ascii_lowercase();
    let rest = trimmed.strip_prefix("rc")?;
    let digits = rest.strip_prefix('.').unwrap_or(rest);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse::<u64>().ok()
}

fn parse_suffix_tokens(raw: &str) -> Vec<SuffixToken> {
    let mut tokens = Vec::new();
    for segment in raw.split(['.', '-']) {
        if segment.is_empty() {
            continue;
        }
        let mut current = String::new();
        let mut current_is_digit: Option<bool> = None;

        for ch in segment.chars() {
            if !ch.is_ascii_alphanumeric() {
                continue;
            }
            let is_digit = ch.is_ascii_digit();
            if let Some(prev_is_digit) = current_is_digit {
                if prev_is_digit != is_digit && !current.is_empty() {
                    push_suffix_token(&mut tokens, &current, prev_is_digit);
                    current.clear();
                }
            }
            current.push(ch.to_ascii_lowercase());
            current_is_digit = Some(is_digit);
        }
        if let Some(is_digit) = current_is_digit {
            if !current.is_empty() {
                push_suffix_token(&mut tokens, &current, is_digit);
            }
        }
    }
    tokens
}

impl ParsedVersion {
    fn parse(raw: &str) -> Self {
        let trimmed = raw.trim();
        let without_v =
            if let Some(rest) = trimmed.strip_prefix('v').or_else(|| trimmed.strip_prefix('V')) {
                if rest.starts_with(|c: char| c.is_ascii_digit()) {
                    rest
                } else {
                    trimmed
                }
            } else {
                trimmed
            };

        // Ignore SemVer build metadata (+...) for precedence and RC checks.
        let without_build = without_v.split('+').next().unwrap_or(without_v);
        let (core, suffix_raw) = match without_build.split_once('-') {
            Some((c, s)) => (c, Some(s)),
            None => (without_build, None),
        };

        let mut core_nums = core.split('.').map(|seg| {
            let digits: String = seg.chars().take_while(|c| c.is_ascii_digit()).collect();
            digits.parse::<u64>().unwrap_or(0)
        });
        let major = core_nums.next().unwrap_or(0);
        let minor = core_nums.next().unwrap_or(0);
        let patch = core_nums.next().unwrap_or(0);

        let suffix = match suffix_raw {
            None => ReleaseSuffix::Base,
            Some(raw_suffix) => {
                if let Some(rc_num) = parse_rc_number(raw_suffix) {
                    ReleaseSuffix::Rc(rc_num)
                } else {
                    let tokens = parse_suffix_tokens(raw_suffix);
                    if tokens.is_empty() {
                        ReleaseSuffix::Base
                    } else {
                        ReleaseSuffix::Named(tokens)
                    }
                }
            }
        };

        Self {
            major,
            minor,
            patch,
            suffix,
        }
    }
}

fn push_suffix_token(out: &mut Vec<SuffixToken>, token: &str, is_digit: bool) {
    if is_digit {
        if let Ok(num) = token.parse::<u64>() {
            out.push(SuffixToken::Numeric(num));
            return;
        }
    }
    out.push(SuffixToken::Alpha(token.to_string()));
}

impl Ord for ParsedVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| self.suffix.cmp(&other.suffix))
    }
}

impl PartialOrd for ParsedVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

pub struct UpdateChecker {
    current_version: String,
    api_url: String,
}

impl Default for UpdateChecker {
    fn default() -> Self {
        Self::new(ensemble_core::APP_VERSION)
    }
}

fn is_safe_official_release_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control()) {
        return false;
    }
    let Ok(parsed) = Url::parse(trimmed) else {
        return false;
    };
    if parsed.scheme() != "https" || !parsed.username().is_empty() || parsed.password().is_some() {
        return false;
    }
    let lower = parsed.as_str().to_ascii_lowercase();
    lower.starts_with(OFFICIAL_RELEASE_PREFIX)
}

fn sanitize_release_tag(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
        .take(64)
        .collect()
}

fn strip_leading_v(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix('v').or_else(|| trimmed.strip_prefix('V')) {
        if rest.starts_with(|c: char| c.is_ascii_digit()) {
            return rest;
        }
    }
    trimmed
}

impl UpdateChecker {
    pub fn new(current_version: impl Into<String>) -> Self {
        Self {
            current_version: current_version.into(),
            api_url: OFFICIAL_RELEASES_API.to_string(),
        }
    }

    pub fn is_prerelease_version(ver_str: &str) -> bool {
        matches!(ParsedVersion::parse(ver_str).suffix, ReleaseSuffix::Rc(_))
    }

    pub fn check_for_updates(&self) -> Result<ReleaseInfo, String> {
        self.check_for_updates_with_channel(Self::is_prerelease_version(&self.current_version))
    }

    pub fn check_for_updates_with_channel(
        &self,
        include_prereleases: bool,
    ) -> Result<ReleaseInfo, String> {
        let policy = redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 3 {
                return attempt.error("Too many redirects contacting GitHub Releases API.");
            }
            let target = attempt.url();
            let host = target
                .host_str()
                .map(|h| h.to_ascii_lowercase())
                .unwrap_or_default();
            if target.scheme() == "https" && host == "api.github.com" {
                attempt.follow()
            } else {
                attempt.error("Blocked redirect outside api.github.com.")
            }
        });

        let user_agent = format!("Ensemble-Updater/{} (Desktop)", self.current_version);
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(12))
            .redirect(policy)
            .user_agent(user_agent)
            .build()
            .map_err(|e| format!("Failed to initialize updater client: {}", e))?;

        let resp = client
            .get(&self.api_url)
            .header(reqwest::header::ACCEPT, "application/vnd.github.v3+json")
            .send()
            .map_err(|e| format!("Network error checking for updates: {}", e))?;

        let status = resp.status().as_u16();
        if status == 404 {
            return Err("No GitHub releases found for Ensemble-by-MizProject/ensemble.".to_string());
        }
        if status == 403 {
            return Err(
                "GitHub API rate limit exceeded or access denied. Please try again later."
                    .to_string(),
            );
        }
        if !resp.status().is_success() {
            return Err(format!("GitHub API returned HTTP {}", status));
        }

        if let Some(len) = resp.content_length() {
            if len > MAX_RELEASE_RESPONSE_BYTES {
                return Err("GitHub release metadata exceeded maximum allowed size.".to_string());
            }
        }

        let mut limited = resp.take(MAX_RELEASE_RESPONSE_BYTES + 1);
        let mut bytes = Vec::new();
        limited
            .read_to_end(&mut bytes)
            .map_err(|e| format!("Failed reading GitHub release response: {}", e))?;
        if bytes.len() as u64 > MAX_RELEASE_RESPONSE_BYTES {
            return Err("GitHub release metadata exceeded maximum allowed size.".to_string());
        }

        if let Some(info) =
            Self::parse_releases_json(&bytes, &self.current_version, include_prereleases)
        {
            return Ok(info);
        }

        if !include_prereleases {
            if let Ok(serde_json::Value::Array(items)) =
                serde_json::from_slice::<serde_json::Value>(&bytes)
            {
                let has_prerelease = items.iter().any(|item| {
                    let is_draft = item.get("draft").and_then(|v| v.as_bool()).unwrap_or(false);
                    let tag = item
                        .get("tag_name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim();
                    let is_pre = item
                        .get("prerelease")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false)
                        || Self::is_prerelease_version(tag);
                    !is_draft && !tag.is_empty() && is_pre
                });
                if has_prerelease {
                    return Err(
                        "No stable GitHub release has been published yet. Enable 'Include pre-releases' to check rolling candidates."
                            .to_string(),
                    );
                }
            }
        }

        Err("No matching GitHub releases found for Ensemble-by-MizProject/ensemble.".to_string())
    }

    pub fn parse_version_parts(ver_str: &str) -> [i32; 3] {
        let parsed = ParsedVersion::parse(ver_str);
        [
            parsed.major.min(i32::MAX as u64) as i32,
            parsed.minor.min(i32::MAX as u64) as i32,
            parsed.patch.min(i32::MAX as u64) as i32,
        ]
    }

    pub fn is_version_newer(remote_ver: &str, current_ver: &str) -> bool {
        ParsedVersion::parse(remote_ver) > ParsedVersion::parse(current_ver)
    }

    fn parse_single_release_value(obj: &serde_json::Value, current_ver: &str) -> Option<ReleaseInfo> {
        if obj.get("draft").and_then(|v| v.as_bool()).unwrap_or(false) {
            return None;
        }
        let tag_name = obj
            .get("tag_name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if tag_name.is_empty() {
            return None;
        }

        let name = obj
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let raw_html_url = obj
            .get("html_url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        let body = obj
            .get("body")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let published_at = obj
            .get("published_at")
            .and_then(|v| v.as_str())
            .and_then(|pub_str| DateTime::parse_from_rfc3339(pub_str).ok())
            .map(|dt| dt.with_timezone(&Utc));

        let html_url = if is_safe_official_release_url(raw_html_url) {
            raw_html_url.to_string()
        } else {
            let clean_tag = sanitize_release_tag(&tag_name);
            if !clean_tag.is_empty() {
                format!(
                    "https://github.com/Ensemble-by-MizProject/ensemble/releases/tag/{}",
                    clean_tag
                )
            } else {
                OFFICIAL_RELEASE_LATEST.to_string()
            }
        };

        let version = strip_leading_v(&tag_name).to_string();
        let prerelease = obj
            .get("prerelease")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
            || Self::is_prerelease_version(&version);
        let is_update_available = Self::is_version_newer(&version, current_ver);

        Some(ReleaseInfo {
            tag_name,
            version,
            current_version: strip_leading_v(current_ver).to_string(),
            name,
            html_url,
            body,
            published_at,
            prerelease,
            is_update_available,
        })
    }

    pub fn parse_release_json(json_data: &[u8], current_ver: &str) -> ReleaseInfo {
        let Ok(obj) = serde_json::from_slice::<serde_json::Value>(json_data) else {
            return ReleaseInfo::default();
        };
        Self::parse_single_release_value(&obj, current_ver).unwrap_or_default()
    }

    pub fn parse_releases_json(
        json_data: &[u8],
        current_ver: &str,
        include_prereleases: bool,
    ) -> Option<ReleaseInfo> {
        let parsed = serde_json::from_slice::<serde_json::Value>(json_data).ok()?;
        match parsed {
            serde_json::Value::Array(items) => items
                .iter()
                .filter_map(|item| Self::parse_single_release_value(item, current_ver))
                .filter(|info| include_prereleases || !info.prerelease)
                .max_by(|a, b| {
                    ParsedVersion::parse(&a.version)
                        .cmp(&ParsedVersion::parse(&b.version))
                        .then_with(|| a.published_at.cmp(&b.published_at))
                }),
            serde_json::Value::Object(_) => {
                let info = Self::parse_single_release_value(&parsed, current_ver)?;
                if !include_prereleases && info.prerelease {
                    return None;
                }
                Some(info)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_official_release_url_and_rejects_malicious_urls() {
        let valid_json = br#"{
            "tag_name": "v1.4.0",
            "html_url": "https://github.com/Ensemble-by-MizProject/ensemble/releases/tag/v1.4.0"
        }"#;
        let ok = UpdateChecker::parse_release_json(valid_json, "1.3.0");
        assert_eq!(
            ok.html_url,
            "https://github.com/Ensemble-by-MizProject/ensemble/releases/tag/v1.4.0"
        );
        assert!(ok.is_update_available);

        for bad_url in [
            "https://evil.example/mops.exe",
            "https://github.com/attacker/repo/releases/tag/v1.4.0",
            "javascript:alert(1)",
            "https://user:pass@github.com/Ensemble-by-MizProject/ensemble/releases/tag/v1.4.0",
            "http://github.com/Ensemble-by-MizProject/ensemble/releases/tag/v1.4.0",
        ] {
            let payload = format!(r#"{{"tag_name":"v1.4.0","html_url":"{}"}}"#, bad_url);
            let parsed = UpdateChecker::parse_release_json(payload.as_bytes(), "1.3.0");
            assert_eq!(
                parsed.html_url,
                "https://github.com/Ensemble-by-MizProject/ensemble/releases/tag/v1.4.0",
                "Expected bad URL '{}' to fall back to canonical release URL",
                bad_url
            );
        }
    }

    #[test]
    fn semver_prerelease_comparison_orders_rc_and_stable_accurately() {
        assert!(UpdateChecker::is_version_newer("1.3.0-rc5", "1.3.0-rc4"));
        assert!(UpdateChecker::is_version_newer("1.3.0-rc10", "1.3.0-rc5"));
        assert!(UpdateChecker::is_version_newer("1.3.0-rc10", "1.3.0-rc9"));
        assert!(!UpdateChecker::is_version_newer("1.3.0-rc9", "1.3.0-rc10"));
        assert!(UpdateChecker::is_version_newer("1.3.0-rc12", "1.3.0-rc9"));
        assert!(!UpdateChecker::is_version_newer("1.3.0-rc9", "1.3.0-rc12"));
        assert!(UpdateChecker::is_version_newer("1.3.0-rc11", "1.3.0-rc10"));
        assert!(UpdateChecker::is_version_newer("1.3.0", "1.3.0-rc4"));
        assert!(UpdateChecker::is_version_newer("1.3.0", "1.3.0-rc10"));
        assert!(UpdateChecker::is_version_newer("1.3.0", "1.3.0-rc12"));
        assert!(UpdateChecker::is_version_newer("1.3.0-1", "1.3.0"));
        assert!(UpdateChecker::is_version_newer("1.3.0-1", "1.3.0-rc9"));
        assert!(!UpdateChecker::is_version_newer("1.3.0-rc9", "1.3.0-1"));
        assert!(UpdateChecker::is_version_newer("1.3.0-x1", "1.3.0-1"));
        assert!(UpdateChecker::is_version_newer("1.3.1-txko08", "1.3.0-x1"));
        assert!(UpdateChecker::is_version_newer("1.3.2-10bcf", "1.3.1-txko08"));
        assert!(UpdateChecker::is_version_newer("1.2.4-h10", "1.2.4-h9"));
        assert!(!UpdateChecker::is_version_newer("1.3.0-rc9", "1.3.2-10bcf"));
        assert!(!UpdateChecker::is_version_newer("1.3.0", "1.3.0"));
        assert!(!UpdateChecker::is_version_newer("1.3.0-rc5", "1.3.0"));
        assert!(!UpdateChecker::is_version_newer("v1.3.0-rc.4", "1.3.0-rc4"));
        assert!(!UpdateChecker::is_version_newer("1.3.0-rc4", "v1.3.0-rc.4"));

        for rc in [
            "1.3.0-rc1",
            "1.3.0-rc9",
            "1.3.0-rc10",
            "v1.3.0-rc.4",
            "1.3.0-RC12",
            "1.3.0-rc10+meta",
        ] {
            assert!(
                UpdateChecker::is_prerelease_version(rc),
                "Expected '{rc}' to be strictly pre-release"
            );
        }
        for rel in [
            "1.3.0",
            "1.3.0-1",
            "1.3.0-x1",
            "1.3.1-txko08",
            "1.3.2-10bcf",
            "1.2.4-h2",
            "1.3.0-rcade",
        ] {
            assert!(
                !UpdateChecker::is_prerelease_version(rel),
                "Expected '{rel}' not to be treated as pre-release"
            );
        }
        assert_eq!(UpdateChecker::parse_version_parts("v1.3.0-rc4"), [1, 3, 0]);
    }

    #[test]
    fn parse_releases_json_filters_drafts_and_prereleases_by_channel() {
        let payload = br#"[
            {
                "tag_name": "v1.4.0-rc1",
                "name": "Draft RC",
                "draft": true,
                "prerelease": true,
                "html_url": "https://github.com/Ensemble-by-MizProject/ensemble/releases/tag/v1.4.0-rc1",
                "published_at": "2026-12-24T01:00:00Z"
            },
            {
                "tag_name": "v1.3.0-rc5",
                "name": "Ensemble 1.3.0 RC5",
                "draft": false,
                "prerelease": true,
                "html_url": "https://github.com/Ensemble-by-MizProject/ensemble/releases/tag/v1.3.0-rc5",
                "published_at": "2026-12-23T10:00:00Z",
                "body": "RC5 notes"
            },
            {
                "tag_name": "v1.3.0-rc4",
                "name": "Ensemble 1.3.0 RC4",
                "draft": false,
                "prerelease": true,
                "html_url": "https://github.com/Ensemble-by-MizProject/ensemble/releases/tag/v1.3.0-rc4",
                "published_at": "2026-12-22T10:00:00Z"
            },
            {
                "tag_name": "v1.2.9",
                "name": "Ensemble 1.2.9",
                "draft": false,
                "prerelease": false,
                "html_url": "https://github.com/Ensemble-by-MizProject/ensemble/releases/tag/v1.2.9",
                "published_at": "2026-11-01T10:00:00Z"
            }
        ]"#;

        let stable_only = UpdateChecker::parse_releases_json(payload, "1.2.8", false)
            .expect("expected stable release");
        assert_eq!(stable_only.tag_name, "v1.2.9");
        assert!(!stable_only.prerelease);
        assert!(stable_only.is_update_available);
        assert_eq!(stable_only.current_version, "1.2.8");

        let with_pre = UpdateChecker::parse_releases_json(payload, "1.3.0-rc4", true)
            .expect("expected rc5 release");
        assert_eq!(with_pre.tag_name, "v1.3.0-rc5");
        assert!(with_pre.prerelease);
        assert!(with_pre.is_update_available);
        assert_eq!(with_pre.current_version, "1.3.0-rc4");

        // Stable 1.3.0 beats older prerelease 1.3.0-rc5.
        let stable_beats_rc = br#"[
            {
                "tag_name": "v1.3.0-rc5",
                "draft": false,
                "prerelease": true,
                "published_at": "2026-12-24T10:00:00Z"
            },
            {
                "tag_name": "v1.3.0",
                "draft": false,
                "prerelease": false,
                "published_at": "2026-12-24T09:00:00Z"
            }
        ]"#;
        let picked = UpdateChecker::parse_releases_json(stable_beats_rc, "1.3.0-rc4", true)
            .expect("expected stable 1.3.0");
        assert_eq!(picked.tag_name, "v1.3.0");
        assert!(!picked.prerelease);
        assert!(picked.is_update_available);

        // Named releases can be stable when GitHub flag is false, while -rc is always prerelease.
        let named_and_rc = br#"[
            {
                "tag_name": "v1.3.0-rc10",
                "draft": false,
                "prerelease": false,
                "published_at": "2026-12-26T10:00:00Z"
            },
            {
                "tag_name": "v1.3.0-rc9",
                "draft": false,
                "prerelease": true,
                "published_at": "2026-12-29T10:00:00Z"
            },
            {
                "tag_name": "v1.3.0-rc12",
                "draft": false,
                "prerelease": true,
                "published_at": "2026-12-27T10:00:00Z"
            },
            {
                "tag_name": "v1.3.1-txko08",
                "draft": false,
                "prerelease": false,
                "published_at": "2026-12-28T10:00:00Z"
            },
            {
                "tag_name": "v1.3.2-10bcf",
                "draft": false,
                "prerelease": false,
                "published_at": "2026-12-30T10:00:00Z"
            }
        ]"#;

        let latest_named = UpdateChecker::parse_releases_json(named_and_rc, "1.3.1-txko08", false)
            .expect("expected named stable release");
        assert_eq!(latest_named.tag_name, "v1.3.2-10bcf");
        assert!(!latest_named.prerelease);
        assert!(latest_named.is_update_available);

        let rc_only = br#"[
            {
                "tag_name": "v1.3.0-rc10",
                "draft": false,
                "prerelease": false,
                "published_at": "2026-12-26T10:00:00Z"
            },
            {
                "tag_name": "v1.3.0-rc9",
                "draft": false,
                "prerelease": true,
                "published_at": "2026-12-29T10:00:00Z"
            },
            {
                "tag_name": "v1.3.0-rc12",
                "draft": false,
                "prerelease": true,
                "published_at": "2026-12-27T10:00:00Z"
            }
        ]"#;
        assert!(UpdateChecker::parse_releases_json(rc_only, "1.3.0-rc9", false).is_none());
        let rc_from_10 = UpdateChecker::parse_releases_json(rc_only, "1.3.0-rc10", true)
            .expect("expected v1.3.0-rc12");
        assert_eq!(rc_from_10.tag_name, "v1.3.0-rc12");
        assert!(rc_from_10.prerelease);
        assert!(rc_from_10.is_update_available);

        let rc_from_12 = UpdateChecker::parse_releases_json(rc_only, "1.3.0-rc12", true)
            .expect("expected v1.3.0-rc12");
        assert_eq!(rc_from_12.tag_name, "v1.3.0-rc12");
        assert!(!rc_from_12.is_update_available);
    }
}
