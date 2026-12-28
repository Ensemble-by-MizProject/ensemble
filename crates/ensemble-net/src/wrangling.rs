use chrono::Utc;
use ensemble_core::fs_secure::write_private_file;
use ensemble_core::AppPaths;
use reqwest::header::{CONTENT_TYPE, USER_AGENT};
use reqwest::{redirect, Client};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;
use url::Url;

pub const DEFAULT_WRANGLING_REPO_OWNER: &str = "Ensemble-by-MizProject";
pub const DEFAULT_WRANGLING_REPO_NAME: &str = "ensemble-public-wrangling-records";
pub const WRANGLING_ISSUE_URL: &str =
    "https://github.com/Ensemble-by-MizProject/ensemble-public-wrangling-records/issues/new/choose";

pub const MAX_WRANGLING_MANIFEST_BYTES: usize = 1024 * 1024;
pub const MAX_WRANGLING_SHARD_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_WRANGLING_INFO_REFS_BYTES: usize = 1024 * 1024;
pub const MAX_WRANGLING_SHARDS: usize = 128;
pub const MAX_ENTRIES_PER_SHARD: usize = 25_000;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

fn wrangling_user_agent() -> String {
    format!("Ensemble-Desktop/{}", ensemble_core::APP_VERSION)
}

const STARTER_BUNDLE_JSON: &str = include_str!("../resources/wrangling_starter.json");

const ALLOWED_REDIRECT_HOSTS: &[&str] = &[
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WranglingTagKind {
    Fandom,
    Character,
    Relationship,
    Freeform,
}

impl WranglingTagKind {
    pub fn category_name(self) -> &'static str {
        match self {
            Self::Fandom => "fandoms",
            Self::Character => "characters",
            Self::Relationship => "relationships",
            Self::Freeform => "freeforms",
        }
    }

    pub fn from_category(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "fandom" | "fandoms" => Some(Self::Fandom),
            "character" | "characters" => Some(Self::Character),
            "relationship" | "relationships" => Some(Self::Relationship),
            "freeform" | "freeforms" | "tag" | "tags" => Some(Self::Freeform),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WranglingEntry {
    pub name: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub fandoms: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WranglingTotals {
    #[serde(default)]
    pub fandoms: usize,
    #[serde(default)]
    pub characters: usize,
    #[serde(default)]
    pub relationships: usize,
    #[serde(default)]
    pub freeforms: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WranglingShardMeta {
    pub category: String,
    pub bucket: usize,
    pub filename: String,
    pub count: usize,
    pub byte_size: usize,
    pub sha256: String,
    #[serde(default)]
    pub min_key: String,
    #[serde(default)]
    pub max_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WranglingManifest {
    pub schema_version: u32,
    pub repository: String,
    pub release_tag: String,
    #[serde(default)]
    pub commit_sha: String,
    #[serde(default)]
    pub generated_at: String,
    #[serde(default)]
    pub totals: WranglingTotals,
    #[serde(default)]
    pub shards: Vec<WranglingShardMeta>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WranglingShardFile {
    schema_version: u32,
    category: String,
    #[serde(default)]
    bucket: usize,
    entries: Vec<WranglingEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WranglingStarterFile {
    schema_version: u32,
    #[serde(default)]
    release_tag: String,
    #[serde(default)]
    fandoms: Vec<WranglingEntry>,
    #[serde(default)]
    characters: Vec<WranglingEntry>,
    #[serde(default)]
    relationships: Vec<WranglingEntry>,
    #[serde(default)]
    freeforms: Vec<WranglingEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WranglingCacheMeta {
    pub installed_tag: Option<String>,
    pub latest_available_tag: Option<String>,
    pub last_checked_at: Option<String>,
    pub last_synced_at: Option<String>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WranglingSuggestion {
    pub name: String,
    pub kind: WranglingTagKind,
    #[serde(default)]
    pub fandoms: Vec<String>,
    pub matched_alias: Option<String>,
    pub fandom_matched: bool,
    #[serde(default)]
    pub synthesized: bool,
    #[serde(default)]
    pub completion_prefix: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredWranglingTag {
    pub tag: String,
    pub commit_sha: String,
}

#[derive(Debug, Clone)]
pub struct LoadedWranglingIndex {
    pub source: String, // "release-cache" | "bundled-starter"
    pub installed_tag: Option<String>,
    pub latest_available_tag: Option<String>,
    pub last_checked_at: Option<String>,
    pub last_synced_at: Option<String>,
    pub cache_bytes: u64,
    pub shard_count: usize,
    pub fandoms: Vec<WranglingEntry>,
    pub characters: Vec<WranglingEntry>,
    pub relationships: Vec<WranglingEntry>,
    pub freeforms: Vec<WranglingEntry>,
}

impl LoadedWranglingIndex {
    pub fn totals(&self) -> WranglingTotals {
        WranglingTotals {
            fandoms: self.fandoms.len(),
            characters: self.characters.len(),
            relationships: self.relationships.len(),
            freeforms: self.freeforms.len(),
        }
    }

    pub fn load_bundled_starter() -> Self {
        let parsed: WranglingStarterFile =
            serde_json::from_str(STARTER_BUNDLE_JSON).unwrap_or(WranglingStarterFile {
                schema_version: 1,
                release_tag: "bundled-starter".to_string(),
                fandoms: Vec::new(),
                characters: Vec::new(),
                relationships: Vec::new(),
                freeforms: Vec::new(),
            });
        Self {
            source: "bundled-starter".to_string(),
            installed_tag: None,
            latest_available_tag: None,
            last_checked_at: None,
            last_synced_at: None,
            cache_bytes: 0,
            shard_count: 0,
            fandoms: parsed.fandoms,
            characters: parsed.characters,
            relationships: parsed.relationships,
            freeforms: parsed.freeforms,
        }
    }

    pub fn entries_for(&self, kind: WranglingTagKind) -> &[WranglingEntry] {
        match kind {
            WranglingTagKind::Fandom => &self.fandoms,
            WranglingTagKind::Character => &self.characters,
            WranglingTagKind::Relationship => &self.relationships,
            WranglingTagKind::Freeform => &self.freeforms,
        }
    }

    pub fn search(
        &self,
        kind: WranglingTagKind,
        query: &str,
        fandom_context: &[String],
        limit: usize,
    ) -> Vec<WranglingSuggestion> {
        self.search_with_context(kind, query, fandom_context, &[], limit)
    }

    pub fn search_with_context(
        &self,
        kind: WranglingTagKind,
        query: &str,
        fandom_context: &[String],
        character_context: &[String],
        limit: usize,
    ) -> Vec<WranglingSuggestion> {
        let max_results = limit.clamp(1, 40);
        let q = query.trim().to_ascii_lowercase();
        let active_fandoms: Vec<String> = fandom_context
            .iter()
            .map(|f| f.trim().to_ascii_lowercase())
            .filter(|f| !f.is_empty())
            .collect();

        let entries = self.entries_for(kind);
        let use_fandom_boost =
            !active_fandoms.is_empty() && matches!(kind, WranglingTagKind::Character | WranglingTagKind::Relationship);

        let mut scored: Vec<(i32, usize, WranglingSuggestion)> = Vec::new();
        for (idx, entry) in entries.iter().enumerate() {
            let fandom_matched = use_fandom_boost
                && entry
                    .fandoms
                    .iter()
                    .any(|f| active_fandoms.contains(&f.trim().to_ascii_lowercase()));

            if q.is_empty() {
                if use_fandom_boost && !fandom_matched {
                    continue;
                }
                let base_score = if fandom_matched { 0 } else { 10 };
                scored.push((
                    base_score,
                    idx,
                    WranglingSuggestion {
                        name: entry.name.clone(),
                        kind,
                        fandoms: entry.fandoms.clone(),
                        matched_alias: None,
                        fandom_matched,
                        synthesized: false,
                        completion_prefix: None,
                    },
                ));
                continue;
            }

            if let Some((ts, matched_alias)) = score_entry_text(entry, &q) {
                let fandom_bonus = if fandom_matched { -100 } else { 0 };
                scored.push((
                    fandom_bonus + ts,
                    idx,
                    WranglingSuggestion {
                        name: entry.name.clone(),
                        kind,
                        fandoms: entry.fandoms.clone(),
                        matched_alias,
                        fandom_matched,
                        synthesized: false,
                        completion_prefix: None,
                    },
                ));
            }
        }

        scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let mut results: Vec<WranglingSuggestion> = scored
            .into_iter()
            .take(max_results)
            .map(|(_, _, s)| s)
            .collect();

        if kind != WranglingTagKind::Relationship {
            return results;
        }
        let has_empty_query_ctx_pairs =
            q.is_empty() && !query.contains(['/', '&']) && character_context.len() >= 2;
        if results.len() >= max_results && !(has_empty_query_ctx_pairs && active_fandoms.is_empty()) {
            return results;
        }

        let mut seen_names: HashSet<String> = results
            .iter()
            .map(|s| s.name.to_ascii_lowercase())
            .collect();

        // Build augmented character pool preserving custom context characters first.
        let mut pool: Vec<(WranglingEntry, bool)> = Vec::new();
        let mut seen_chars: HashSet<String> = HashSet::new();
        for raw in character_context {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            let raw_lower = trimmed.to_ascii_lowercase();
            if seen_chars.contains(&raw_lower) {
                continue;
            }
            if let Some(existing) = self.characters.iter().find(|c| {
                c.name.eq_ignore_ascii_case(trimmed)
                    || c.aliases.iter().any(|a| a.eq_ignore_ascii_case(trimmed))
            }) {
                let canon_lower = existing.name.to_ascii_lowercase();
                if seen_chars.insert(canon_lower) {
                    seen_chars.insert(raw_lower);
                    pool.push((existing.clone(), true));
                }
            } else {
                seen_chars.insert(raw_lower);
                pool.push((
                    WranglingEntry {
                        name: trimmed.to_string(),
                        aliases: Vec::new(),
                        fandoms: Vec::new(),
                    },
                    true,
                ));
            }
        }
        for c in &self.characters {
            let key = c.name.trim().to_ascii_lowercase();
            if seen_chars.insert(key) {
                pool.push((c.clone(), false));
            }
        }

        // Branch A: Explicit pair separator ('/' or '&') at the last occurrence.
        if let Some(sep_idx) = query.rfind(['/', '&']) {
            let sep = query[sep_idx..].chars().next().unwrap_or('/');
            let left_raw = query[..sep_idx].trim();
            let right_raw = query[sep_idx + sep.len_utf8()..].trim();
            if !left_raw.is_empty() {
                let (left_name, left_fandoms): (String, Vec<String>) = pool
                    .iter()
                    .find(|(c, _)| c.name.eq_ignore_ascii_case(left_raw))
                    .or_else(|| {
                        pool.iter().find(|(c, _)| {
                            c.aliases.iter().any(|a| a.eq_ignore_ascii_case(left_raw))
                        })
                    })
                    .map(|(c, _)| (c.name.clone(), c.fandoms.clone()))
                    .unwrap_or_else(|| (left_raw.to_string(), Vec::new()));

                let left_lower = left_name.to_ascii_lowercase();
                let left_fandoms_lower: HashSet<String> = left_fandoms
                    .iter()
                    .map(|f| f.trim().to_ascii_lowercase())
                    .filter(|f| !f.is_empty())
                    .collect();
                let right_lower = right_raw.to_ascii_lowercase();

                let mut candidates: Vec<(i32, usize, WranglingSuggestion)> = Vec::new();
                for (idx, (partner, in_ctx)) in pool.iter().enumerate() {
                    if partner.name.to_ascii_lowercase() == left_lower {
                        continue;
                    }
                    let text_score = if right_lower.is_empty() {
                        0
                    } else {
                        match score_entry_text(partner, &right_lower) {
                            Some((ts, _)) => ts,
                            None => continue,
                        }
                    };
                    let matches_fandom = partner.fandoms.iter().any(|f| {
                        let fl = f.trim().to_ascii_lowercase();
                        active_fandoms.contains(&fl) || left_fandoms_lower.contains(&fl)
                    });
                    let priority = (if *in_ctx { -200 } else { 0 })
                        + (if matches_fandom { -100 } else { 0 })
                        + text_score;

                    let pair_name = if sep == '/' {
                        format!("{}/{}", left_name, partner.name)
                    } else {
                        format!("{} & {}", left_name, partner.name)
                    };
                    if seen_names.contains(&pair_name.to_ascii_lowercase()) {
                        continue;
                    }
                    let merged_fandoms = union_fandoms(&left_fandoms, &partner.fandoms);
                    let fandom_matched = !active_fandoms.is_empty()
                        && merged_fandoms
                            .iter()
                            .any(|f| active_fandoms.contains(&f.to_ascii_lowercase()));

                    candidates.push((
                        priority,
                        idx,
                        WranglingSuggestion {
                            name: pair_name,
                            kind: WranglingTagKind::Relationship,
                            fandoms: merged_fandoms,
                            matched_alias: None,
                            fandom_matched,
                            synthesized: true,
                            completion_prefix: None,
                        },
                    ));
                }

                candidates.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
                for (_, _, cand) in candidates {
                    if results.len() >= max_results {
                        break;
                    }
                    if seen_names.insert(cand.name.to_ascii_lowercase()) {
                        results.push(cand);
                    }
                }
            }
            return results;
        }

        // Branch B: No separator present.
        let ctx_chars: Vec<&WranglingEntry> = pool
            .iter()
            .filter_map(|(entry, in_ctx)| if *in_ctx { Some(entry) } else { None })
            .collect();

        if q.is_empty() {
            if ctx_chars.len() >= 2 {
                let mut ctx_pairs: Vec<WranglingSuggestion> = Vec::new();
                for i in 0..ctx_chars.len() {
                    for j in (i + 1)..ctx_chars.len() {
                        let a = ctx_chars[i];
                        let b = ctx_chars[j];
                        let merged_fandoms = union_fandoms(&a.fandoms, &b.fandoms);
                        let fandom_matched = !active_fandoms.is_empty()
                            && merged_fandoms
                                .iter()
                                .any(|f| active_fandoms.contains(&f.to_ascii_lowercase()));
                        for pair_name in [
                            format!("{}/{}", a.name, b.name),
                            format!("{} & {}", a.name, b.name),
                        ] {
                            if seen_names.insert(pair_name.to_ascii_lowercase()) {
                                ctx_pairs.push(WranglingSuggestion {
                                    name: pair_name,
                                    kind: WranglingTagKind::Relationship,
                                    fandoms: merged_fandoms.clone(),
                                    matched_alias: None,
                                    fandom_matched,
                                    synthesized: true,
                                    completion_prefix: None,
                                });
                            }
                        }
                    }
                }
                if !ctx_pairs.is_empty() {
                    if results.len() >= max_results && active_fandoms.is_empty() {
                        let reserve = ctx_pairs.len().min(4).min(max_results);
                        results.truncate(max_results - reserve);
                    }
                    for pair in ctx_pairs {
                        if results.len() >= max_results {
                            break;
                        }
                        results.push(pair);
                    }
                }
            }
            return results;
        }

        if results.len() >= 6 {
            return results;
        }

        let mut matching_chars: Vec<(i32, usize, &WranglingEntry)> = Vec::new();
        for (idx, (c, in_ctx)) in pool.iter().enumerate() {
            if let Some((ts, _)) = score_entry_text(c, &q) {
                let matches_active = !active_fandoms.is_empty()
                    && c.fandoms
                        .iter()
                        .any(|f| active_fandoms.contains(&f.trim().to_ascii_lowercase()));
                let priority = (if *in_ctx { -200 } else { 0 })
                    + (if matches_active { -100 } else { 0 })
                    + ts;
                matching_chars.push((priority, idx, c));
            }
        }
        matching_chars.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

        if let Some((_, _, top_char)) = matching_chars.first() {
            let top_lower = top_char.name.to_ascii_lowercase();
            let top_fandom_matched = !active_fandoms.is_empty()
                && top_char
                    .fandoms
                    .iter()
                    .any(|f| active_fandoms.contains(&f.trim().to_ascii_lowercase()));

            // 1. Pair top character with other characters already in character_context.
            let mut has_ctx_partner = false;
            for other in &ctx_chars {
                if other.name.to_ascii_lowercase() == top_lower {
                    continue;
                }
                has_ctx_partner = true;
                let merged_fandoms = union_fandoms(&top_char.fandoms, &other.fandoms);
                let fandom_matched = !active_fandoms.is_empty()
                    && merged_fandoms
                        .iter()
                        .any(|f| active_fandoms.contains(&f.to_ascii_lowercase()));
                for pair_name in [
                    format!("{}/{}", top_char.name, other.name),
                    format!("{} & {}", top_char.name, other.name),
                ] {
                    if results.len() >= max_results {
                        return results;
                    }
                    if seen_names.insert(pair_name.to_ascii_lowercase()) {
                        results.push(WranglingSuggestion {
                            name: pair_name,
                            kind: WranglingTagKind::Relationship,
                            fandoms: merged_fandoms.clone(),
                            matched_alias: None,
                            fandom_matched,
                            synthesized: true,
                            completion_prefix: None,
                        });
                    }
                }
            }

            // 2. Emit two interactive pair starters for the top matching character.
            let starters = [
                (
                    format!("{}/...", top_char.name),
                    format!("{}/", top_char.name),
                ),
                (
                    format!("{} & ...", top_char.name),
                    format!("{} & ", top_char.name),
                ),
            ];
            for (label, prefix) in starters {
                if results.len() >= max_results {
                    return results;
                }
                if seen_names.insert(label.to_ascii_lowercase()) {
                    results.push(WranglingSuggestion {
                        name: label,
                        kind: WranglingTagKind::Relationship,
                        fandoms: top_char.fandoms.clone(),
                        matched_alias: None,
                        fandom_matched: top_fandom_matched,
                        synthesized: true,
                        completion_prefix: Some(prefix),
                    });
                }
            }

            // 3. Fallback: up to 2 same-fandom partners if no character_context partners exist.
            if !has_ctx_partner && results.len() < max_results && !top_char.fandoms.is_empty() {
                let top_fandoms_lower: HashSet<String> = top_char
                    .fandoms
                    .iter()
                    .map(|f| f.trim().to_ascii_lowercase())
                    .filter(|f| !f.is_empty())
                    .collect();
                let mut added_co = 0usize;
                for co in &self.characters {
                    if results.len() >= max_results || added_co >= 2 {
                        break;
                    }
                    if co.name.to_ascii_lowercase() == top_lower {
                        continue;
                    }
                    let shares_fandom = co
                        .fandoms
                        .iter()
                        .any(|f| top_fandoms_lower.contains(&f.trim().to_ascii_lowercase()));
                    if !shares_fandom {
                        continue;
                    }
                    let pair_name = format!("{}/{}", top_char.name, co.name);
                    if seen_names.insert(pair_name.to_ascii_lowercase()) {
                        let merged_fandoms = union_fandoms(&top_char.fandoms, &co.fandoms);
                        let fandom_matched = !active_fandoms.is_empty()
                            && merged_fandoms
                                .iter()
                                .any(|f| active_fandoms.contains(&f.to_ascii_lowercase()));
                        results.push(WranglingSuggestion {
                            name: pair_name,
                            kind: WranglingTagKind::Relationship,
                            fandoms: merged_fandoms,
                            matched_alias: None,
                            fandom_matched,
                            synthesized: true,
                            completion_prefix: None,
                        });
                        added_co += 1;
                    }
                }
            }
        }

        results
    }
}

fn score_entry_text(entry: &WranglingEntry, q_lower: &str) -> Option<(i32, Option<String>)> {
    let name_lower = entry.name.to_ascii_lowercase();
    if name_lower == q_lower {
        Some((0, None))
    } else if name_lower.starts_with(q_lower) {
        Some((10, None))
    } else if name_lower
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| word.starts_with(q_lower))
    {
        Some((20, None))
    } else if let Some(alias) = entry
        .aliases
        .iter()
        .find(|a| a.to_ascii_lowercase().starts_with(q_lower))
    {
        Some((30, Some(alias.clone())))
    } else if name_lower.contains(q_lower) {
        Some((40, None))
    } else {
        entry
            .aliases
            .iter()
            .find(|a| a.to_ascii_lowercase().contains(q_lower))
            .map(|alias| (50, Some(alias.clone())))
    }
}

fn union_fandoms(a: &[String], b: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for f in a.iter().chain(b.iter()) {
        let trimmed = f.trim();
        if trimmed.is_empty() {
            continue;
        }
        if seen.insert(trimmed.to_ascii_lowercase()) {
            out.push(trimmed.to_string());
        }
    }
    out
}

pub fn compute_sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        out.push_str(&format!("{:02x}", byte));
    }
    out
}

pub fn parse_strict_semver_tag(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim();
    let rest = trimmed.strip_prefix('v')?;
    let mut parts = rest.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

pub fn validate_json_asset_filename(filename: &str) -> Result<(), String> {
    let trimmed = filename.trim();
    if trimmed.is_empty() || trimmed.len() > 120 {
        return Err("Wrangling asset filename is empty or too long.".to_string());
    }
    if !trimmed.ends_with(".json") {
        return Err(format!(
            "Blocked non-JSON wrangling asset '{}'. Only lowercase .json files are allowed.",
            trimmed
        ));
    }
    if trimmed.contains('/') || trimmed.contains('\\') || trimmed.contains("..") || trimmed.contains('\0') {
        return Err(format!("Blocked unsafe wrangling asset filename '{}'.", trimmed));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-' | '_'))
    {
        return Err(format!(
            "Wrangling asset filename '{}' contains disallowed characters.",
            trimmed
        ));
    }
    Ok(())
}

pub fn validate_json_content_type(content_type: Option<&str>) -> Result<(), String> {
    let Some(raw) = content_type else {
        return Ok(());
    };
    let lower = raw
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if lower.is_empty()
        || lower == "application/json"
        || lower == "text/plain"
        || lower == "application/octet-stream"
        || lower.ends_with("+json")
    {
        return Ok(());
    }
    Err(format!(
        "Blocked unexpected Content-Type '{}'. Expected JSON payload only.",
        lower
    ))
}

pub fn validate_json_only_bytes(bytes: &[u8], max_bytes: usize, label: &str) -> Result<(), String> {
    if bytes.is_empty() {
        return Err(format!("{} is empty.", label));
    }
    if bytes.len() > max_bytes {
        return Err(format!(
            "{} exceeds max allowed size ({} bytes).",
            label, max_bytes
        ));
    }
    if bytes.contains(&0) {
        return Err(format!("{} contains disallowed NUL bytes.", label));
    }
    let slice = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let first_non_ws = slice.iter().copied().find(|b| !b.is_ascii_whitespace());
    if !matches!(first_non_ws, Some(b'{') | Some(b'[')) {
        return Err(format!(
            "Blocked non-JSON content in {}. Expected a JSON object or array.",
            label
        ));
    }
    std::str::from_utf8(slice).map_err(|_| format!("{} is not valid UTF-8 JSON.", label))?;
    Ok(())
}

fn validate_wrangling_manifest(manifest: &WranglingManifest, expected_tag: &str) -> Result<(), String> {
    if manifest.schema_version != 1 {
        return Err(format!(
            "Unsupported wrangling manifest schemaVersion {}. Expected 1.",
            manifest.schema_version
        ));
    }
    if parse_strict_semver_tag(&manifest.release_tag).is_none() {
        return Err(format!(
            "Wrangling manifest releaseTag '{}' is not a strict SemVer tag.",
            manifest.release_tag
        ));
    }
    if manifest.release_tag != expected_tag {
        return Err(format!(
            "Wrangling manifest tag '{}' does not match requested release '{}'.",
            manifest.release_tag, expected_tag
        ));
    }
    if manifest.shards.len() > MAX_WRANGLING_SHARDS {
        return Err(format!(
            "Wrangling manifest declares {} shards (max {}).",
            manifest.shards.len(),
            MAX_WRANGLING_SHARDS
        ));
    }
    for shard in &manifest.shards {
        validate_json_asset_filename(&shard.filename)?;
        if WranglingTagKind::from_category(&shard.category).is_none() {
            return Err(format!("Unknown wrangling shard category '{}'.", shard.category));
        }
        if shard.byte_size == 0 || shard.byte_size > MAX_WRANGLING_SHARD_BYTES {
            return Err(format!(
                "Shard '{}' has invalid byteSize {}.",
                shard.filename, shard.byte_size
            ));
        }
        if shard.count > MAX_ENTRIES_PER_SHARD {
            return Err(format!(
                "Shard '{}' exceeds max entries per shard ({}).",
                shard.filename, MAX_ENTRIES_PER_SHARD
            ));
        }
        if shard.sha256.len() != 64 || !shard.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(format!("Shard '{}' has invalid SHA-256 digest.", shard.filename));
        }
    }
    Ok(())
}

pub fn parse_info_refs_latest_semver_tag_optional(body: &str) -> Option<DiscoveredWranglingTag> {
    // Track lightweight tags and peeled annotated tags (^{}).
    let mut tags: BTreeMap<String, String> = BTreeMap::new();
    for line in body.lines() {
        let trimmed = line.trim();
        let Some(ref_pos) = trimmed.find("refs/tags/") else {
            continue;
        };
        let prefix = &trimmed[..ref_pos];
        let mut sha_part = prefix.trim();
        // Strip Git smart HTTP pkt-line 4-hex length prefix if present.
        if sha_part.len() > 40 {
            sha_part = &sha_part[sha_part.len() - 40..];
        }
        if sha_part.len() != 40 || !sha_part.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        let raw_ref = trimmed[ref_pos..].split('\0').next().unwrap_or("").trim();
        let Some(rest) = raw_ref.strip_prefix("refs/tags/") else {
            continue;
        };
        let (tag_name, is_peeled) = match rest.strip_suffix("^{}") {
            Some(name) => (name, true),
            None => (rest, false),
        };
        if parse_strict_semver_tag(tag_name).is_none() {
            continue;
        }
        if is_peeled || !tags.contains_key(tag_name) {
            tags.insert(tag_name.to_string(), sha_part.to_ascii_lowercase());
        }
    }

    tags.into_iter()
        .filter_map(|(tag, sha)| parse_strict_semver_tag(&tag).map(|ver| (ver, tag, sha)))
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, tag, commit_sha)| DiscoveredWranglingTag { tag, commit_sha })
}

pub fn parse_info_refs_latest_semver_tag(body: &str) -> Result<DiscoveredWranglingTag, String> {
    parse_info_refs_latest_semver_tag_optional(body).ok_or_else(|| {
        "No strict SemVer release tags (vX.Y.Z) found in wrangling repository.".to_string()
    })
}

fn build_github_client() -> Result<Client, String> {
    let policy = redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            return attempt.error("Too many redirects while fetching wrangling release.");
        }
        let url = attempt.url();
        if url.scheme() != "https" {
            return attempt.error("Blocked non-HTTPS redirect while fetching wrangling release.");
        }
        let host = url.host_str().unwrap_or("").to_ascii_lowercase();
        if !ALLOWED_REDIRECT_HOSTS.contains(&host.as_str()) {
            return attempt.error(format!("Blocked redirect to disallowed host '{}'.", host));
        }
        attempt.follow()
    });
    Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .redirect(policy)
        .user_agent(wrangling_user_agent())
        .build()
        .map_err(|e| format!("Failed creating HTTPS client: {}", e))
}

async fn read_bounded_response(
    mut response: reqwest::Response,
    max_bytes: usize,
    label: &str,
) -> Result<Vec<u8>, String> {
    if !response.status().is_success() {
        return Err(format!("{} returned HTTP {}", label, response.status()));
    }
    if let Some(len) = response.content_length() {
        if len > max_bytes as u64 {
            return Err(format!("{} exceeds max allowed size ({} bytes).", label, max_bytes));
        }
    }
    let mut buf = Vec::new();
    while let Some(chunk) = response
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

pub async fn probe_latest_wrangling_release_tag_optional(
    owner: &str,
    repo: &str,
) -> Result<Option<DiscoveredWranglingTag>, String> {
    let url = format!(
        "https://github.com/{}/{}.git/info/refs?service=git-upload-pack",
        owner, repo
    );
    let client = build_github_client()?;
    let resp = client
        .get(&url)
        .header(USER_AGENT, wrangling_user_agent())
        .send()
        .await
        .map_err(|e| format!("Could not check wrangling release tags: {}", e))?;
    let bytes = read_bounded_response(resp, MAX_WRANGLING_INFO_REFS_BYTES, "info/refs").await?;
    let body = String::from_utf8_lossy(&bytes);
    Ok(parse_info_refs_latest_semver_tag_optional(&body))
}

pub async fn probe_latest_wrangling_release_tag(
    owner: &str,
    repo: &str,
) -> Result<DiscoveredWranglingTag, String> {
    probe_latest_wrangling_release_tag_optional(owner, repo)
        .await?
        .ok_or_else(|| {
            "No strict SemVer release tags (vX.Y.Z) found in wrangling repository.".to_string()
        })
}

pub async fn fetch_wrangling_manifest_for_tag(
    owner: &str,
    repo: &str,
    tag: &str,
) -> Result<(WranglingManifest, Vec<u8>), String> {
    if parse_strict_semver_tag(tag).is_none() {
        return Err(format!("Invalid SemVer release tag '{}'.", tag));
    }
    let url_str = format!(
        "https://github.com/{}/{}/releases/download/{}/manifest.json",
        owner, repo, tag
    );
    let parsed_url = Url::parse(&url_str).map_err(|e| format!("Invalid manifest URL: {}", e))?;
    let client = build_github_client()?;
    let resp = client
        .get(parsed_url)
        .header(USER_AGENT, wrangling_user_agent())
        .send()
        .await
        .map_err(|e| format!("Failed downloading wrangling manifest.json: {}", e))?;
    let ct = resp
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok());
    validate_json_content_type(ct)?;
    let bytes = read_bounded_response(resp, MAX_WRANGLING_MANIFEST_BYTES, "manifest.json").await?;
    validate_json_only_bytes(&bytes, MAX_WRANGLING_MANIFEST_BYTES, "manifest.json")?;
    let manifest: WranglingManifest = serde_json::from_slice(&bytes)
        .map_err(|e| format!("Invalid wrangling manifest.json: {}", e))?;
    validate_wrangling_manifest(&manifest, tag)?;
    Ok((manifest, bytes))
}

pub async fn fetch_wrangling_shard_for_tag(
    owner: &str,
    repo: &str,
    tag: &str,
    shard: &WranglingShardMeta,
) -> Result<Vec<u8>, String> {
    validate_json_asset_filename(&shard.filename)?;
    if parse_strict_semver_tag(tag).is_none() {
        return Err(format!("Invalid SemVer release tag '{}'.", tag));
    }
    let url_str = format!(
        "https://github.com/{}/{}/releases/download/{}/{}",
        owner, repo, tag, shard.filename
    );
    let parsed_url = Url::parse(&url_str).map_err(|e| format!("Invalid shard URL: {}", e))?;
    let client = build_github_client()?;
    let resp = client
        .get(parsed_url)
        .header(USER_AGENT, wrangling_user_agent())
        .send()
        .await
        .map_err(|e| format!("Failed downloading shard '{}': {}", shard.filename, e))?;
    let ct = resp
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok());
    validate_json_content_type(ct)?;
    let bytes = read_bounded_response(resp, MAX_WRANGLING_SHARD_BYTES, &shard.filename).await?;
    validate_json_only_bytes(&bytes, MAX_WRANGLING_SHARD_BYTES, &shard.filename)?;
    if bytes.len() != shard.byte_size {
        return Err(format!(
            "Shard '{}' byte size mismatch (expected {}, got {}).",
            shard.filename,
            shard.byte_size,
            bytes.len()
        ));
    }
    let actual_sha = compute_sha256_hex(&bytes);
    if !actual_sha.eq_ignore_ascii_case(&shard.sha256) {
        return Err(format!(
            "Shard '{}' SHA-256 verification failed.",
            shard.filename
        ));
    }
    // Validate JSON schema strictly before returning bytes for cache storage.
    let parsed: WranglingShardFile = serde_json::from_slice(&bytes)
        .map_err(|e| format!("Invalid JSON schema in shard '{}': {}", shard.filename, e))?;
    if parsed.schema_version != 1 || parsed.category != shard.category {
        return Err(format!(
            "Shard '{}' schemaVersion or category mismatch.",
            shard.filename
        ));
    }
    Ok(bytes)
}

#[derive(Debug, Clone)]
pub struct WranglingCacheStore {
    dir: PathBuf,
}

impl WranglingCacheStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    pub fn default_dir() -> PathBuf {
        AppPaths::app_config_dir().join("wrangling_cache")
    }

    pub fn open_default() -> Self {
        Self::new(Self::default_dir())
    }

    pub fn cache_dir(&self) -> &Path {
        &self.dir
    }

    fn meta_path(&self) -> PathBuf {
        self.dir.join("cache_meta.json")
    }

    fn manifest_path(&self) -> PathBuf {
        self.dir.join("manifest.json")
    }

    pub fn load_meta(&self) -> WranglingCacheMeta {
        fs::read(self.meta_path())
            .ok()
            .and_then(|bytes| serde_json::from_slice::<WranglingCacheMeta>(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save_meta(&self, meta: &WranglingCacheMeta) -> Result<(), String> {
        let json = serde_json::to_vec_pretty(meta)
            .map_err(|e| format!("Failed serializing wrangling cache metadata: {}", e))?;
        write_private_file(&self.meta_path(), &json)
            .map_err(|e| format!("Failed saving wrangling cache metadata: {}", e))
    }

    pub fn clear(&self) -> Result<(), String> {
        if self.dir.exists() {
            fs::remove_dir_all(&self.dir)
                .map_err(|e| format!("Failed clearing wrangling cache: {}", e))?;
        }
        Ok(())
    }

    pub fn load_index(&self) -> LoadedWranglingIndex {
        let meta = self.load_meta();
        let manifest_path = self.manifest_path();
        if let Ok(manifest_bytes) = fs::read(&manifest_path) {
            if validate_json_only_bytes(&manifest_bytes, MAX_WRANGLING_MANIFEST_BYTES, "manifest.json").is_ok() {
                if let Ok(manifest) = serde_json::from_slice::<WranglingManifest>(&manifest_bytes) {
                    if validate_wrangling_manifest(&manifest, &manifest.release_tag).is_ok() {
                        if let Ok(loaded) = self.load_verified_shards(&manifest, &meta, manifest_bytes.len() as u64) {
                            return loaded;
                        }
                    }
                }
            }
        }

        let mut starter = LoadedWranglingIndex::load_bundled_starter();
        starter.latest_available_tag = meta.latest_available_tag;
        starter.last_checked_at = meta.last_checked_at;
        starter
    }

    fn load_verified_shards(
        &self,
        manifest: &WranglingManifest,
        meta: &WranglingCacheMeta,
        manifest_bytes: u64,
    ) -> Result<LoadedWranglingIndex, String> {
        let mut fandoms = Vec::new();
        let mut characters = Vec::new();
        let mut relationships = Vec::new();
        let mut freeforms = Vec::new();
        let mut total_bytes = manifest_bytes;

        for shard in &manifest.shards {
            validate_json_asset_filename(&shard.filename)?;
            let path = self.dir.join(&shard.filename);
            let bytes = fs::read(&path)
                .map_err(|e| format!("Missing cached shard '{}': {}", shard.filename, e))?;
            validate_json_only_bytes(&bytes, MAX_WRANGLING_SHARD_BYTES, &shard.filename)?;
            if bytes.len() != shard.byte_size {
                return Err(format!("Cached shard '{}' size mismatch.", shard.filename));
            }
            let digest = compute_sha256_hex(&bytes);
            if !digest.eq_ignore_ascii_case(&shard.sha256) {
                return Err(format!("Cached shard '{}' SHA-256 mismatch.", shard.filename));
            }
            let parsed: WranglingShardFile = serde_json::from_slice(&bytes)
                .map_err(|e| format!("Cached shard '{}' invalid JSON: {}", shard.filename, e))?;
            if parsed.schema_version != 1 {
                return Err(format!("Cached shard '{}' schema mismatch.", shard.filename));
            }
            total_bytes = total_bytes.saturating_add(bytes.len() as u64);
            match WranglingTagKind::from_category(&parsed.category) {
                Some(WranglingTagKind::Fandom) => fandoms.extend(parsed.entries),
                Some(WranglingTagKind::Character) => characters.extend(parsed.entries),
                Some(WranglingTagKind::Relationship) => relationships.extend(parsed.entries),
                Some(WranglingTagKind::Freeform) => freeforms.extend(parsed.entries),
                None => return Err(format!("Unknown category '{}'.", parsed.category)),
            }
        }

        Ok(LoadedWranglingIndex {
            source: "release-cache".to_string(),
            installed_tag: Some(manifest.release_tag.clone()),
            latest_available_tag: meta
                .latest_available_tag
                .clone()
                .or_else(|| Some(manifest.release_tag.clone())),
            last_checked_at: meta.last_checked_at.clone(),
            last_synced_at: meta.last_synced_at.clone(),
            cache_bytes: total_bytes,
            shard_count: manifest.shards.len(),
            fandoms,
            characters,
            relationships,
            freeforms,
        })
    }

    pub async fn sync_from_github_release(
        &self,
        owner: &str,
        repo: &str,
    ) -> Result<LoadedWranglingIndex, String> {
        let now = Utc::now().to_rfc3339();
        let discovered = probe_latest_wrangling_release_tag(owner, repo).await?;
        let (manifest, manifest_bytes) =
            fetch_wrangling_manifest_for_tag(owner, repo, &discovered.tag).await?;

        let mut downloaded_shards: Vec<(String, Vec<u8>)> = Vec::with_capacity(manifest.shards.len());
        for shard in &manifest.shards {
            let bytes = fetch_wrangling_shard_for_tag(owner, repo, &discovered.tag, shard).await?;
            downloaded_shards.push((shard.filename.clone(), bytes));
        }

        // Only replace local cache after every JSON shard passes validation and SHA-256 verification.
        if self.dir.exists() {
            if let Ok(entries) = fs::read_dir(&self.dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                        if name.starts_with("wrangling-") && name.ends_with(".json") {
                            let _ = fs::remove_file(&path);
                        }
                    }
                }
            }
        }
        fs::create_dir_all(&self.dir)
            .map_err(|e| format!("Failed creating wrangling cache directory: {}", e))?;

        for (filename, bytes) in &downloaded_shards {
            write_private_file(&self.dir.join(filename), bytes)
                .map_err(|e| format!("Failed saving shard '{}': {}", filename, e))?;
        }
        write_private_file(&self.manifest_path(), &manifest_bytes)
            .map_err(|e| format!("Failed saving wrangling manifest.json: {}", e))?;

        let meta = WranglingCacheMeta {
            installed_tag: Some(discovered.tag.clone()),
            latest_available_tag: Some(discovered.tag),
            last_checked_at: Some(now.clone()),
            last_synced_at: Some(now),
            last_error: None,
        };
        self.save_meta(&meta)?;
        Ok(self.load_index())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_only_validators_reject_non_json_and_unsafe_payloads() {
        assert!(validate_json_asset_filename("manifest.json").is_ok());
        assert!(validate_json_asset_filename("wrangling-fandoms-01.json").is_ok());
        for bad in [
            "payload.zip",
            "script.js",
            "../manifest.json",
            "sub/wrangling.json",
            "data.JSON",
            "data.json.exe",
            "bad\0.json",
        ] {
            assert!(validate_json_asset_filename(bad).is_err(), "expected reject: {}", bad);
        }

        assert!(validate_json_content_type(Some("application/json; charset=utf-8")).is_ok());
        assert!(validate_json_content_type(Some("application/octet-stream")).is_ok());
        assert!(validate_json_content_type(Some("text/html; charset=utf-8")).is_err());
        assert!(validate_json_content_type(Some("application/zip")).is_err());
        assert!(validate_json_content_type(Some("application/javascript")).is_err());

        assert!(validate_json_only_bytes(br#"{"schemaVersion":1}"#, 1024, "test").is_ok());
        assert!(validate_json_only_bytes(b"<!doctype html><html>", 1024, "test").is_err());
        assert!(validate_json_only_bytes(b"PK\x03\x04zipdata", 1024, "test").is_err());
        assert!(validate_json_only_bytes(br#"{"a": "\x00"}"#, 1024, "test").is_ok());
        assert!(validate_json_only_bytes(b"{\0}", 1024, "test").is_err());
    }

    #[test]
    fn semver_tag_parser_ignores_branches_and_picks_highest_tag() {
        let info_refs = "\
001e# service=git-upload-pack
0000aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa refs/heads/main
bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb refs/tags/v0.9.0
cccccccccccccccccccccccccccccccccccccccc refs/tags/v1.2.0
dddddddddddddddddddddddddddddddddddddddd refs/tags/v1.2.0^{}
eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee refs/tags/v1.10.0
ffffffffffffffffffffffffffffffffffffffff refs/tags/not-semver
";
        let picked = parse_info_refs_latest_semver_tag(info_refs).expect("should find highest semver");
        assert_eq!(picked.tag, "v1.10.0");
        assert_eq!(picked.commit_sha, "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee");
        assert!(parse_strict_semver_tag("v1.0.0").is_some());
        assert!(parse_strict_semver_tag("main").is_none());
        assert!(parse_strict_semver_tag("v1.0").is_none());
    }

    #[test]
    fn starter_index_loads_and_ranks_fandom_scoped_suggestions() {
        let idx = LoadedWranglingIndex::load_bundled_starter();
        assert!(!idx.fandoms.is_empty());
        assert!(!idx.characters.is_empty());

        let genshin = idx.search(WranglingTagKind::Fandom, "genshin", &[], 10);
        assert_eq!(genshin[0].name, "Genshin Impact (Video Game)");

        let pjsk_chars = idx.search(
            WranglingTagKind::Character,
            "miku",
            &["Project SEKAI COLORFUL STAGE!".to_string()],
            5,
        );
        assert_eq!(pjsk_chars[0].name, "Hatsune Miku");
        assert!(pjsk_chars[0].fandom_matched);

        let alias_ship = idx.search(WranglingTagKind::Relationship, "mizuena", &[], 5);
        assert_eq!(alias_ship[0].name, "Akiyama Mizuki/Shinonome Ena");
        assert_eq!(alias_ship[0].matched_alias.as_deref(), Some("Mizuena"));
        assert!(!alias_ship[0].synthesized);
        assert!(alias_ship[0].completion_prefix.is_none());
    }

    #[test]
    fn dynamic_relationship_synthesis_handles_separators_and_character_context() {
        let idx = LoadedWranglingIndex::load_bundled_starter();

        // Predefined ship still ranks #1 with synthesized == false.
        let alias_ship = idx.search_with_context(
            WranglingTagKind::Relationship,
            "mizuena",
            &[],
            &[],
            5,
        );
        assert_eq!(alias_ship[0].name, "Akiyama Mizuki/Shinonome Ena");
        assert!(!alias_ship[0].synthesized);

        // Typing "Caelus/" with Furina in character_context ranks crossover pair first.
        let caelus_slash = idx.search_with_context(
            WranglingTagKind::Relationship,
            "Caelus/",
            &[],
            &["Furina".to_string()],
            12,
        );
        assert_eq!(
            caelus_slash[0].name,
            "Caelus (Honkai: Star Rail)/Furina (Genshin Impact)"
        );
        assert!(caelus_slash[0].synthesized);
        assert!(caelus_slash[0].completion_prefix.is_none());

        // Typing "Caelus/Fur" synthesizes crossover pair even with empty character_context.
        let caelus_fur = idx.search_with_context(
            WranglingTagKind::Relationship,
            "Caelus/Fur",
            &[],
            &[],
            12,
        );
        let found_fur = caelus_fur
            .iter()
            .find(|s| s.name == "Caelus (Honkai: Star Rail)/Furina (Genshin Impact)")
            .expect("expected synthesized crossover pair");
        assert!(found_fur.synthesized);

        // Typing "Caelus & Dan" synthesizes platonic pair with canonical names.
        let caelus_dan = idx.search_with_context(
            WranglingTagKind::Relationship,
            "Caelus & Dan",
            &[],
            &[],
            12,
        );
        let found_dan = caelus_dan
            .iter()
            .find(|s| s.name == "Caelus (Honkai: Star Rail) & Dan Heng (Honkai: Star Rail)")
            .expect("expected synthesized platonic pair");
        assert!(found_dan.synthesized);

        // Searching "Furina" without separator supplements predefined ships with pair builders.
        let furina_no_ctx = idx.search_with_context(
            WranglingTagKind::Relationship,
            "Furina",
            &[],
            &[],
            12,
        );
        assert!(furina_no_ctx
            .iter()
            .any(|s| s.name == "Furina/Neuvillette (Genshin Impact)" && !s.synthesized));
        assert!(furina_no_ctx
            .iter()
            .any(|s| s.completion_prefix.as_deref() == Some("Furina (Genshin Impact)/")
                && s.synthesized));
        assert!(furina_no_ctx
            .iter()
            .any(|s| s.completion_prefix.as_deref() == Some("Furina (Genshin Impact) & ")
                && s.synthesized));

        // Searching "Furina" with character_context includes crossover pairs from context.
        let furina_with_ctx = idx.search_with_context(
            WranglingTagKind::Relationship,
            "Furina",
            &[],
            &["Caelus".to_string()],
            12,
        );
        assert!(furina_with_ctx.iter().any(|s| {
            s.name == "Furina (Genshin Impact)/Caelus (Honkai: Star Rail)" && s.synthesized
        }));
        assert!(furina_with_ctx.iter().any(|s| {
            s.name == "Furina (Genshin Impact) & Caelus (Honkai: Star Rail)" && s.synthesized
        }));

        // Empty query with 2+ custom characters synthesizes romantic and platonic pairs.
        let custom_empty = idx.search_with_context(
            WranglingTagKind::Relationship,
            "",
            &[],
            &["Maren".to_string(), "Rowan".to_string()],
            12,
        );
        assert!(custom_empty
            .iter()
            .any(|s| s.name == "Maren/Rowan" && s.synthesized));
        assert!(custom_empty
            .iter()
            .any(|s| s.name == "Maren & Rowan" && s.synthesized));
    }

    #[test]
    fn cache_store_rejects_tampered_shard_and_falls_back_to_starter() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("ensemble_wrangling_test_{}", stamp));
        let store = WranglingCacheStore::new(dir.clone());
        fs::create_dir_all(&dir).expect("mkdir");

        let shard_bytes = br#"{"schemaVersion":1,"category":"fandoms","bucket":1,"entries":[{"name":"Test Fandom","aliases":[],"fandoms":[]}]}"#;
        let sha = compute_sha256_hex(shard_bytes);
        let manifest = WranglingManifest {
            schema_version: 1,
            repository: "owner/repo".to_string(),
            release_tag: "v1.0.0".to_string(),
            commit_sha: "abc".to_string(),
            generated_at: "2026-12-23T00:00:00Z".to_string(),
            totals: WranglingTotals {
                fandoms: 1,
                ..Default::default()
            },
            shards: vec![WranglingShardMeta {
                category: "fandoms".to_string(),
                bucket: 1,
                filename: "wrangling-fandoms-01.json".to_string(),
                count: 1,
                byte_size: shard_bytes.len(),
                sha256: sha,
                min_key: "Test Fandom".to_string(),
                max_key: "Test Fandom".to_string(),
            }],
        };
        fs::write(dir.join("manifest.json"), serde_json::to_vec(&manifest).unwrap()).unwrap();
        fs::write(dir.join("wrangling-fandoms-01.json"), shard_bytes).unwrap();
        let loaded = store.load_index();
        assert_eq!(loaded.source, "release-cache");
        assert_eq!(loaded.fandoms.len(), 1);

        // Tamper with shard bytes -> SHA-256 fails -> falls back safely to bundled starter.
        let tampered = br#"{"schemaVersion":1,"category":"fandoms","bucket":1,"entries":[{"name":"Evil Fandom","aliases":[],"fandoms":[]}]}"#;
        fs::write(dir.join("wrangling-fandoms-01.json"), tampered).unwrap();
        let fallback = store.load_index();
        assert_eq!(fallback.source, "bundled-starter");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn semver_tag_parser_returns_none_when_repo_has_only_branches() {
        let refs_only_main = "001e# service=git-upload-pack\n\
000001592015e44f16e2725490227d3c16b8ec9a4091b85a HEAD\0symref=HEAD:refs/heads/main\n\
003d2015e44f16e2725490227d3c16b8ec9a4091b85a refs/heads/main\n\
0000";
        assert!(parse_info_refs_latest_semver_tag_optional(refs_only_main).is_none());
        assert!(parse_info_refs_latest_semver_tag(refs_only_main).is_err());
    }
}
