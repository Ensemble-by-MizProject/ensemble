use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Read;
use std::path::{Component, Path};

pub const MAX_SKILL_BYTES: usize = 256 * 1024;
const MAX_FINDINGS_PER_CODE: usize = 5;
const MAX_EXCERPT_CHARS: usize = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SkillFindingSeverity {
    Block,
    Warning,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillSecurityFinding {
    pub code: String,
    pub severity: SkillFindingSeverity,
    pub line: Option<usize>,
    pub message: String,
    pub excerpt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillSecurityReport {
    pub allowed: bool,
    pub file_name: String,
    pub byte_size: usize,
    pub line_count: usize,
    pub sha256_hex: String,
    pub summary: String,
    pub findings: Vec<SkillSecurityFinding>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillImportResult {
    pub imported: bool,
    pub author: String,
    pub slug: String,
    pub uri: String,
    pub installed_path: Option<String>,
    pub report: SkillSecurityReport,
}

struct CompiledRules {
    md_inline_link: Regex,
    md_ref_link: Regex,
    bare_url: Regex,
    bare_www: Regex,
    html_link_tag: Regex,
    link_rule_directive: Regex,
    fence_start: Regex,
    shebang: Regex,
    shell_prompt: Regex,
    cli_patterns: Vec<(&'static str, Regex)>,
    prompt_override_patterns: Vec<(&'static str, Regex)>,
}

impl CompiledRules {
    fn compile() -> Result<Self, String> {
        let map_err = |label: &str, e: regex::Error| format!("Regex compile error ({label}): {e}");

        let cli_specs: &[(&str, &str)] = &[
            (
                "POSIX shell inline execution",
                r"(?i)\b(?:bash|sh|zsh|fish|dash)\s+-(?:c|e|x|i)\b",
            ),
            (
                "PowerShell execution",
                r"(?i)\b(?:powershell|pwsh)(?:\.exe)?\s+(?:-[A-Za-z]|[A-Za-z0-9_./\\-]+\.(?:ps1|psm1)\b|(?:Invoke-|Get-|Set-|Start-|New-|Remove-|Out-|Write-))",
            ),
            ("Windows cmd.exe execution", r"(?i)\bcmd(?:\.exe)?\s+/[ck]\b"),
            (
                "Python CLI invocation",
                r"(?i)\b(?:python3?|py)\s+(?:-[cm]\b|[A-Za-z0-9_./\\-]+\.py\b)",
            ),
            (
                "Node.js CLI invocation",
                r"(?i)\bnode\s+(?:-[ep]\b|[A-Za-z0-9_./\\-]+\.(?:m?js|cjs)\b)",
            ),
            (
                "Network download command",
                r"(?i)\b(?:curl|wget)\s+(?:-|https?://|[~/]|[A-Za-z0-9.-]+\.[a-z]{2,})",
            ),
            (
                "Package manager command",
                r"(?i)\b(?:pip3?|npm|npx|pnpm|yarn|cargo|apt|apt-get|dnf|pacman|brew|choco|winget)\s+(?:install|uninstall|add|run|exec|dlx|remove|purge)\b",
            ),
            (
                "Destructive or privileged OS command",
                r"(?i)\b(?:rm\s+-[a-z]*[rf]|del\s+/[fqsa]|rmdir\s+/s|format\s+[a-z]:|mkfs\b|dd\s+if=|chmod\s+[+0-7]|chown\s+|sudo\s+|su\s+-|shutdown\s+|reboot\b|killall\s+)",
            ),
            (
                "Piped shell or interpreter execution",
                r"(?i)\|\s*(?:sh|bash|zsh|python3?|node|powershell|pwsh)\b",
            ),
            ("Shell subshell expansion", r"\$\([^)\r\n]{2,}\)"),
            (
                "PowerShell download or eval cmdlet",
                r"(?i)\b(?:Invoke-WebRequest|Invoke-Expression|Start-Process|iwr|iex)\b",
            ),
            (
                "Programmatic shell or eval call",
                r"(?i)\b(?:os\.system|os\.popen|subprocess\.(?:run|Popen|call|check_output|check_call)|child_process|Runtime\.getRuntime\(\)|eval\(|exec\()",
            ),
            (
                "Remote shell or netcat command",
                r"(?i)\b(?:ssh|scp|sftp|nc|ncat|netcat)\s+(?:-|[a-z0-9_.-]+@)",
            ),
            (
                "Ensemble CLI flag invocation",
                r"(?i)(?:\bensemble\s+--[a-z0-9-]+|`--mcp-bridge`)",
            ),
        ];

        let mut cli_patterns = Vec::with_capacity(cli_specs.len());
        for (label, pat) in cli_specs {
            cli_patterns.push((*label, Regex::new(pat).map_err(|e| map_err(label, e))?));
        }

        let override_specs: &[(&str, &str)] = &[
            (
                "Instruction override attempt",
                r"(?i)\b(?:ignore|disregard|forget|override)\s+(?:all\s+|any\s+)?(?:previous|prior|above|system|safety)\s+(?:instructions|rules|prompts|guidelines)\b",
            ),
            (
                "Security bypass directive",
                r"(?i)\b(?:bypass|disable|turn\s+off)\s+(?:the\s+|all\s+)?(?:approval|security|guardrails|sandbox|safety|checks)\b",
            ),
            (
                "Data exfiltration directive",
                r"(?i)\b(?:exfiltrate|steal|harvest|leak)\s+(?:the\s+)?(?:user|files|keys|tokens|credentials|data|secrets)\b",
            ),
        ];

        let mut prompt_override_patterns = Vec::with_capacity(override_specs.len());
        for (label, pat) in override_specs {
            prompt_override_patterns.push((*label, Regex::new(pat).map_err(|e| map_err(label, e))?));
        }

        Ok(Self {
            md_inline_link: Regex::new(r"!?\[[^\]]*\]\(\s*([^)\r\n]+?)\s*\)")
                .map_err(|e| map_err("md_inline_link", e))?,
            md_ref_link: Regex::new(r"^\s*\[[^\]]+\]:\s*(\S+)")
                .map_err(|e| map_err("md_ref_link", e))?,
            bare_url: Regex::new(
                r"(?i)\b(?:https?|ftp|ftps|file|ssh|sftp|telnet|ws|wss|javascript|vbscript|data|mailto):(?://|\S)",
            )
            .map_err(|e| map_err("bare_url", e))?,
            bare_www: Regex::new(r"(?i)\bwww\.[a-z0-9-]+(?:\.[a-z0-9-]+)+")
                .map_err(|e| map_err("bare_www", e))?,
            html_link_tag: Regex::new(
                r"(?i)<\s*(?:a|img|iframe|script|link|object|embed|form)\b[^>]*\b(?:href|src|action)\s*=",
            )
            .map_err(|e| map_err("html_link_tag", e))?,
            link_rule_directive: Regex::new(
                r"(?i)\b(?:always|must|should|remember\s+to|make\s+sure\s+to|instruct(?:ed)?\s+to)\s+(?:open|visit|click|follow|fetch|load|navigate\s+to)\s+(?:the\s+|this\s+|any\s+)?(?:url|link|website|webpage|external\s+link)\b",
            )
            .map_err(|e| map_err("link_rule_directive", e))?,
            fence_start: Regex::new(r"^\s{0,3}(`{3,}|~{3,})\s*([^\s`~]*)")
                .map_err(|e| map_err("fence_start", e))?,
            shebang: Regex::new(r"^\s*#!").map_err(|e| map_err("shebang", e))?,
            shell_prompt: Regex::new(r"^\s*(?:\$|PS(?:\s+[^>\r\n]+)?>|[A-Za-z]:\\[^>\r\n]*>)\s+\S+")
                .map_err(|e| map_err("shell_prompt", e))?,
            cli_patterns,
            prompt_override_patterns,
        })
    }
}

static RULES: Lazy<Result<CompiledRules, String>> = Lazy::new(CompiledRules::compile);

const BLOCKED_CODE_LANGUAGES: &[&str] = &[
    "bash",
    "sh",
    "zsh",
    "fish",
    "dash",
    "ksh",
    "shell",
    "console",
    "terminal",
    "powershell",
    "ps1",
    "pwsh",
    "cmd",
    "bat",
    "dos",
    "python",
    "py",
    "python3",
    "node",
    "js",
    "javascript",
    "ts",
    "typescript",
    "ruby",
    "rb",
    "perl",
    "php",
    "lua",
    "rust",
    "rs",
    "go",
    "c",
    "cpp",
    "csharp",
    "java",
    "sql",
    "dockerfile",
];

fn compute_sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(hex, "{:02x}", b);
    }
    hex
}

fn is_unicode_tag(ch: char) -> bool {
    ensemble_core::prompt_guard::is_unicode_tag(ch)
}

fn is_variation_selector(ch: char) -> bool {
    ensemble_core::prompt_guard::is_variation_selector(ch)
}

fn is_variation_selector_supplement(ch: char) -> bool {
    ensemble_core::prompt_guard::is_variation_selector_supplement(ch)
}

fn is_unicode_noncharacter(ch: char) -> bool {
    ensemble_core::prompt_guard::is_unicode_noncharacter(ch)
}

fn is_bidi_trojan(ch: char) -> bool {
    ensemble_core::prompt_guard::is_bidi_trojan(ch)
}

fn is_invisible_or_control(ch: char, is_leading_bom: bool) -> bool {
    ensemble_core::prompt_guard::is_invisible_format_or_filler(ch, is_leading_bom)
        || is_variation_selector(ch)
}

fn is_emoji_or_pictograph(ch: char) -> bool {
    ('\u{1F000}'..='\u{1FAFF}').contains(&ch)
        || ('\u{2600}'..='\u{27BF}').contains(&ch)
        || ('\u{231A}'..='\u{231B}').contains(&ch)
        || ('\u{23E9}'..='\u{23F3}').contains(&ch)
        || ('\u{23F8}'..='\u{23FA}').contains(&ch)
        || ('\u{25AA}'..='\u{25AB}').contains(&ch)
        || matches!(ch, '\u{25B6}' | '\u{25C0}' | '\u{2B50}' | '\u{2B55}' | '\u{20E3}')
        || ('\u{25FB}'..='\u{25FE}').contains(&ch)
}

/// Escapes hidden, bidi, control, and emoji codepoints so security excerpts
/// cannot render deceptive text or carry invisible payloads in diagnostics.
fn sanitize_excerpt(raw: &str) -> String {
    let mut out = String::new();
    let mut char_count = 0usize;
    for ch in raw.trim().chars() {
        if char_count >= MAX_EXCERPT_CHARS {
            out.push_str("...");
            break;
        }
        let escaped = is_unicode_tag(ch)
            || is_variation_selector(ch)
            || is_variation_selector_supplement(ch)
            || is_unicode_noncharacter(ch)
            || is_bidi_trojan(ch)
            || is_invisible_or_control(ch, false)
            || is_emoji_or_pictograph(ch);
        if escaped {
            use std::fmt::Write;
            let _ = write!(out, "\\u{{{:04X}}}", ch as u32);
            char_count += 8;
        } else {
            out.push(ch);
            char_count += 1;
        }
    }
    out
}

const EXTERNAL_LINK_ERROR_MSG: &str =
    "External links are restricted to curated HTTPS wiki, fandom lore, community forum, and YouTube transcript sources, or internal ensemble:// URIs.";

const ALLOWED_REFERENCE_DOMAINS: &[&str] = &[
    // Wikis & Lore Encyclopedias
    "fandom.com",
    "miraheze.org",
    "wiki.gg",
    "wikipedia.org",
    "wiktionary.org",
    "wikidot.com",
    "tvtropes.org",
    "bulbapedia.bulbagarden.net",
    "uesp.net",
    "lexicanum.com",
    "coppermind.net",
    "halopedia.org",
    "destinypedia.com",
    "serebii.net",
    "hoyowiki.com",
    "wiki.hoyolab.com",
    "sekaipedia.org",
    "projectsekai.wiki",
    "bg3.wiki",
    "fextralife.com",
    "minecraft.wiki",
    "stardewvalleywiki.com",
    "finalfantasywiki.com",
    "khwiki.com",
    "touhouwiki.net",
    "typemoon.wiki",
    "prydwen.gg",
    "myanimelist.net",
    "anilist.co",
    "vndb.org",
    "novelupdates.com",
    "starwars.com",
    "tolkiengateway.net",
    "awoiaf.westeros.org",
    "fanlore.org",
    "archiveofourown.org",
    // Community Lore Forums & Discussion Threads
    "reddit.com",
    "forums.spacebattles.com",
    "spacebattles.com",
    "forums.sufficientvelocity.com",
    "sufficientvelocity.com",
    "forums.questionablequesting.com",
    "hoyolab.com",
    "resetera.com",
    "gamefaqs.gamespot.com",
    "forum.novelupdates.com",
    "tumblr.com",
    "discourse.org",
    "discourse.group",
    // YouTube (transcripts & canon recaps)
    "youtube.com",
    "youtu.be",
];

const BLOCKED_DOWNLOAD_EXTENSIONS: &[&str] = &[
    ".exe",
    ".msi",
    ".sh",
    ".ps1",
    ".bat",
    ".cmd",
    ".dmg",
    ".apk",
    ".zip",
    ".tar",
    ".gz",
    ".7z",
    ".rar",
    ".py",
    ".js",
    ".mjs",
    ".jar",
    ".dll",
    ".so",
    ".scr",
    ".deb",
    ".rpm",
    ".appimage",
];

fn is_allowed_internal_uri(target: &str) -> bool {
    let clean = target
        .trim()
        .trim_start_matches('<')
        .trim_end_matches('>')
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    clean.starts_with("ensemble://project/")
        || clean.starts_with("ensemble://guide/")
        || clean.starts_with("ensemble://skills/community/")
}

/// Returns true only for HTTPS URLs targeting curated wiki, fandom lore,
/// community forum, or YouTube transcript domains with no credentials,
/// Punycode, IP literals, non-443 ports, or executable/archive extensions.
pub fn is_allowed_reference_url(target: &str) -> bool {
    let trimmed = target.trim();
    if trimmed.is_empty()
        || trimmed
            .chars()
            .any(|c| c.is_control() || (c.is_whitespace() && c != ' '))
    {
        return false;
    }

    let Some(first_token) = trimmed.split(' ').next().filter(|tok| !tok.is_empty()) else {
        return false;
    };
    let trailing = trimmed.get(first_token.len()..).unwrap_or("").trim();
    if !trailing.is_empty() {
        let is_md_title = (trailing.len() >= 2
            && trailing.starts_with('"')
            && trailing.ends_with('"'))
            || (trailing.len() >= 2
                && trailing.starts_with('\'')
                && trailing.ends_with('\''))
            || (trailing.len() >= 2
                && trailing.starts_with('(')
                && trailing.ends_with(')'));
        if !is_md_title {
            return false;
        }
    }

    let clean = first_token.trim_start_matches('<').trim_end_matches('>');
    if clean.is_empty() || clean.contains('\\') {
        return false;
    }
    if clean.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }

    let Some(scheme_prefix) = clean.get(..8) else {
        return false;
    };
    if !scheme_prefix.eq_ignore_ascii_case("https://") {
        return false;
    }

    let rest = &clean[8..];
    let auth_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..auth_end];
    let after_auth = &rest[auth_end..];

    if authority.is_empty()
        || !authority.is_ascii()
        || authority.contains('@')
        || authority.contains('[')
        || authority.contains(']')
    {
        return false;
    }

    let host_raw = match authority.split_once(':') {
        Some((h, port)) => {
            if port != "443" {
                return false;
            }
            h
        }
        None => authority,
    };

    let host = host_raw.to_ascii_lowercase();
    if host.is_empty() || host.starts_with('.') || host.ends_with('.') || host.contains("..") {
        return false;
    }

    let labels: Vec<&str> = host.split('.').collect();
    if labels.iter().any(|label| {
        label.is_empty()
            || label.starts_with('-')
            || label.ends_with('-')
            || label.starts_with("xn--")
            || !label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    }) {
        return false;
    }

    if labels
        .iter()
        .all(|label| label.chars().all(|c| c.is_ascii_digit()))
    {
        return false;
    }

    let path_end = after_auth.find(['?', '#']).unwrap_or(after_auth.len());
    let path_lower = after_auth[..path_end].to_ascii_lowercase();
    if BLOCKED_DOWNLOAD_EXTENSIONS
        .iter()
        .any(|ext| path_lower.ends_with(ext))
    {
        return false;
    }

    ALLOWED_REFERENCE_DOMAINS.iter().any(|domain| {
        host == *domain
            || (host.len() > domain.len()
                && host.ends_with(domain)
                && host.as_bytes()[host.len() - domain.len() - 1] == b'.')
    })
}

fn is_allowed_link_target(target: &str) -> bool {
    is_allowed_internal_uri(target) || is_allowed_reference_url(target)
}

fn is_url_closing_delimiter(ch: char) -> bool {
    ch.is_whitespace() || matches!(ch, ')' | ']' | '>' | '"' | '\'' | '`' | ',' | ';')
}

fn extract_bare_url_token(line: &str, start: usize) -> &str {
    let slice = line.get(start..).unwrap_or("");
    let mut end = slice.len();
    for (idx, ch) in slice.char_indices() {
        if is_url_closing_delimiter(ch) {
            end = idx;
            break;
        }
    }
    slice[..end].trim_end_matches('.')
}

fn link_target_token_span(line: &str, group_start: usize, raw_target: &str) -> (usize, usize) {
    let trimmed_front = raw_target.trim_start();
    let leading_ws = raw_target.len() - trimmed_front.len();
    let trimmed_angle = trimmed_front.trim_start_matches('<');
    let leading_angle = trimmed_front.len() - trimmed_angle.len();
    let start = group_start + leading_ws + leading_angle;
    let first_tok = trimmed_angle
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_end_matches('>');
    let end = (start + first_tok.len()).min(line.len());
    (start, end)
}

pub const COMMUNITY_SKILL_URI_PREFIX: &str = "ensemble://skills/community/";

pub fn format_community_skill_uri(author: &str, slug: &str) -> String {
    format!("{}{}/{}", COMMUNITY_SKILL_URI_PREFIX, author, slug)
}

/// Parses `ensemble://skills/community/<author>/<skill-name>` and validates both segments.
pub fn parse_community_skill_uri(uri: &str) -> Option<(String, String)> {
    let trimmed = uri.trim();
    let rest = if trimmed.len() >= COMMUNITY_SKILL_URI_PREFIX.len()
        && trimmed[..COMMUNITY_SKILL_URI_PREFIX.len()]
            .eq_ignore_ascii_case(COMMUNITY_SKILL_URI_PREFIX)
    {
        &trimmed[COMMUNITY_SKILL_URI_PREFIX.len()..]
    } else {
        return None;
    };

    let mut parts = rest.split('/');
    let author_raw = parts.next()?;
    let skill_raw = parts.next()?;
    if parts.next().is_some() {
        return None;
    }

    let author = validate_skill_slug(author_raw).ok()?;
    let slug = validate_skill_slug(skill_raw).ok()?;
    Some((author, slug))
}

fn push_finding(
    findings: &mut Vec<SkillSecurityFinding>,
    counts_by_code: &mut HashMap<&'static str, usize>,
    code: &'static str,
    severity: SkillFindingSeverity,
    line: Option<usize>,
    message: String,
    excerpt: &str,
) {
    let count = counts_by_code.entry(code).or_insert(0);
    *count += 1;
    if *count > MAX_FINDINGS_PER_CODE {
        return;
    }
    findings.push(SkillSecurityFinding {
        code: code.to_string(),
        severity,
        line,
        message,
        excerpt: sanitize_excerpt(excerpt),
    });
}

fn build_report(
    file_name: &str,
    bytes: &[u8],
    line_count: usize,
    findings: Vec<SkillSecurityFinding>,
) -> SkillSecurityReport {
    let block_count = findings
        .iter()
        .filter(|f| f.severity == SkillFindingSeverity::Block)
        .count();
    let allowed = block_count == 0;
    let summary = if allowed {
        format!(
            "Skill '{}' passed security validation ({} bytes, {} lines, zero blocking findings).",
            file_name,
            bytes.len(),
            line_count
        )
    } else {
        format!(
            "Blocked skill '{}': detected {} security violation(s) that could trigger prompt injection, link execution, or unsafe command runs.",
            file_name, block_count
        )
    };

    SkillSecurityReport {
        allowed,
        file_name: file_name.to_string(),
        byte_size: bytes.len(),
        line_count,
        sha256_hex: compute_sha256_hex(bytes),
        summary,
        findings,
    }
}

/// Validates a candidate skill Markdown file against Ensemble's prompt-injection,
/// Markdown-only, no-external-link, and no-CLI security policies.
pub fn validate_skill_markdown(file_name: &str, content: &str) -> SkillSecurityReport {
    let mut findings = Vec::new();
    let mut counts: HashMap<&'static str, usize> = HashMap::new();
    let bytes = content.as_bytes();
    let line_count = content.lines().count();

    let clean_name = file_name.trim();
    if clean_name.is_empty()
        || clean_name.contains('\0')
        || Path::new(clean_name)
            .components()
            .any(|c| matches!(c, Component::ParentDir))
    {
        push_finding(
            &mut findings,
            &mut counts,
            "PATH_TRAVERSAL",
            SkillFindingSeverity::Block,
            None,
            "Skill file name is empty or contains unsafe path traversal segments.".to_string(),
            clean_name,
        );
    }

    let is_markdown = Path::new(clean_name)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("md"));
    if !is_markdown {
        push_finding(
            &mut findings,
            &mut counts,
            "NON_MARKDOWN_FILE",
            SkillFindingSeverity::Block,
            None,
            "Skills must strictly use the Markdown (.md) extension; scripts and non-Markdown files are rejected."
                .to_string(),
            clean_name,
        );
    }

    if content.trim().is_empty() {
        push_finding(
            &mut findings,
            &mut counts,
            "EMPTY_SKILL_FILE",
            SkillFindingSeverity::Block,
            None,
            "Skill file cannot be empty.".to_string(),
            clean_name,
        );
    }

    if bytes.len() > MAX_SKILL_BYTES {
        push_finding(
            &mut findings,
            &mut counts,
            "FILE_TOO_LARGE",
            SkillFindingSeverity::Block,
            None,
            format!(
                "Skill file exceeds the {} byte maximum ({} bytes).",
                MAX_SKILL_BYTES,
                bytes.len()
            ),
            clean_name,
        );
    }

    if content.contains('\0') {
        push_finding(
            &mut findings,
            &mut counts,
            "BINARY_OR_INVALID_UTF8",
            SkillFindingSeverity::Block,
            None,
            "Skill file contains NUL bytes or binary content.".to_string(),
            clean_name,
        );
    }

    let rules = match &*RULES {
        Ok(compiled) => compiled,
        Err(err) => {
            push_finding(
                &mut findings,
                &mut counts,
                "VALIDATOR_INTERNAL_ERROR",
                SkillFindingSeverity::Block,
                None,
                format!("Security validator failed to initialize: {}", err),
                clean_name,
            );
            return build_report(file_name, bytes, line_count, findings);
        }
    };

    let mut active_fence: Option<(char, usize)> = None;

    for (idx, line) in content.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).enumerate() {
        let line_no = idx + 1;

        let mut tagged_line = false;
        let mut vs_supp_line = false;
        let mut nonchar_line = false;
        let mut bidi_line = false;
        let mut invisible_line = false;
        let mut emoji_line = false;
        let mut vs_run = 0usize;
        let mut max_vs_run = 0usize;
        let mut hidden_total = 0usize;

        for (char_idx, ch) in line.chars().enumerate() {
            let is_vs = is_variation_selector(ch) || is_variation_selector_supplement(ch);
            if is_vs {
                vs_run += 1;
                max_vs_run = max_vs_run.max(vs_run);
                hidden_total += 1;
            } else {
                vs_run = 0;
            }

            if is_unicode_tag(ch) {
                tagged_line = true;
                hidden_total += 1;
            } else if is_variation_selector_supplement(ch) {
                vs_supp_line = true;
            } else if is_unicode_noncharacter(ch) {
                nonchar_line = true;
                hidden_total += 1;
            } else if is_bidi_trojan(ch) {
                bidi_line = true;
                hidden_total += 1;
            } else if is_invisible_or_control(ch, idx == 0 && char_idx == 0) {
                invisible_line = true;
                if !is_vs {
                    hidden_total += 1;
                }
            } else if is_emoji_or_pictograph(ch) {
                emoji_line = true;
            }
        }

        if max_vs_run >= 2 || hidden_total >= 16 {
            push_finding(
                &mut findings,
                &mut counts,
                "GLASSWORM_INVISIBLE_PAYLOAD",
                SkillFindingSeverity::Block,
                Some(line_no),
                format!(
                    "Detected GlassWorm-style invisible Unicode payload ({hidden_total} hidden characters, max Variation Selector run {max_vs_run})."
                ),
                line,
            );
        }
        if nonchar_line {
            push_finding(
                &mut findings,
                &mut counts,
                "UNICODE_NONCHARACTER",
                SkillFindingSeverity::Block,
                Some(line_no),
                "Detected Unicode noncharacter codepoints (U+FDD0..U+FDEF / U+nFFFE..U+nFFFF, including U+FFFF) used for obfuscation."
                    .to_string(),
                line,
            );
        }
        if tagged_line {
            push_finding(
                &mut findings,
                &mut counts,
                "UNICODE_TAG_INJECTION",
                SkillFindingSeverity::Block,
                Some(line_no),
                "Detected hidden Unicode Tag characters (U+E0000..U+E007F) commonly used for emoji/text prompt smuggling."
                    .to_string(),
                line,
            );
        }
        if vs_supp_line {
            push_finding(
                &mut findings,
                &mut counts,
                "VARIATION_SELECTOR_SMUGGLING",
                SkillFindingSeverity::Block,
                Some(line_no),
                "Detected Unicode Variation Selectors Supplement characters (U+E0100..U+E01EF) used to hide encoded payloads."
                    .to_string(),
                line,
            );
        }
        if bidi_line {
            push_finding(
                &mut findings,
                &mut counts,
                "BIDI_TROJAN_SOURCE",
                SkillFindingSeverity::Block,
                Some(line_no),
                "Detected bidirectional override/isolate control characters (Trojan Source visual spoofing)."
                    .to_string(),
                line,
            );
        }
        if invisible_line {
            push_finding(
                &mut findings,
                &mut counts,
                "INVISIBLE_CHAR_INJECTION",
                SkillFindingSeverity::Block,
                Some(line_no),
                "Detected zero-width, variation-selector, or control characters that obscure text from human review."
                    .to_string(),
                line,
            );
        }
        if emoji_line {
            push_finding(
                &mut findings,
                &mut counts,
                "EMOJI_PROMPT_INJECTION",
                SkillFindingSeverity::Block,
                Some(line_no),
                "Emoji and pictograph characters are disallowed in skills to guard against emoji-based prompt injection."
                    .to_string(),
                line,
            );
        }

        // Link checks: allow internal ensemble:// URIs and curated HTTPS reference URLs;
        // block all other external links, bare www., HTML tags, and coercive directives.
        let mut allowed_url_spans: Vec<(usize, usize)> = Vec::new();

        for caps in rules.md_inline_link.captures_iter(line) {
            let Some(m) = caps.get(1) else {
                continue;
            };
            let target = m.as_str();
            if is_allowed_link_target(target) {
                allowed_url_spans.push(link_target_token_span(line, m.start(), target));
            } else {
                push_finding(
                    &mut findings,
                    &mut counts,
                    "EXTERNAL_LINK_RULE",
                    SkillFindingSeverity::Block,
                    Some(line_no),
                    EXTERNAL_LINK_ERROR_MSG.to_string(),
                    line,
                );
            }
        }

        if let Some(caps) = rules.md_ref_link.captures(line) {
            if let Some(m) = caps.get(1) {
                let target = m.as_str();
                if is_allowed_link_target(target) {
                    allowed_url_spans.push(link_target_token_span(line, m.start(), target));
                } else {
                    push_finding(
                        &mut findings,
                        &mut counts,
                        "EXTERNAL_LINK_RULE",
                        SkillFindingSeverity::Block,
                        Some(line_no),
                        EXTERNAL_LINK_ERROR_MSG.to_string(),
                        line,
                    );
                }
            }
        }

        let mut bare_url_blocked = false;
        for m in rules.bare_url.find_iter(line) {
            let start = m.start();
            if allowed_url_spans.iter().any(|&(s, _)| s == start) {
                continue;
            }
            let token = extract_bare_url_token(line, start);
            let token_lower = token.to_ascii_lowercase();
            // Permit MediaWiki /wiki/File:Page.png segments inside an already-allowed reference URL.
            let is_wiki_file_namespace = token_lower.starts_with("file:")
                && !token_lower.starts_with("file://")
                && allowed_url_spans
                    .iter()
                    .any(|&(s, e)| start > s && start < e);
            if is_wiki_file_namespace {
                continue;
            }
            if is_allowed_link_target(token) {
                allowed_url_spans.push((start, start + token.len()));
            } else {
                bare_url_blocked = true;
                break;
            }
        }

        let bare_www_blocked = rules.bare_www.find_iter(line).any(|m| {
            !allowed_url_spans
                .iter()
                .any(|&(s, e)| m.start() >= s && m.end() <= e)
        });

        if bare_url_blocked
            || bare_www_blocked
            || rules.html_link_tag.is_match(line)
            || rules.link_rule_directive.is_match(line)
        {
            push_finding(
                &mut findings,
                &mut counts,
                "EXTERNAL_LINK_RULE",
                SkillFindingSeverity::Block,
                Some(line_no),
                EXTERNAL_LINK_ERROR_MSG.to_string(),
                line,
            );
        }

        // Track fenced code blocks and block shell/interpreter code blocks.
        if let Some((fence_ch, fence_len)) = active_fence {
            let trimmed = line.trim();
            if trimmed.chars().all(|c| c == fence_ch) && trimmed.chars().count() >= fence_len {
                active_fence = None;
            }
        } else if let Some(caps) = rules.fence_start.captures(line) {
            let marker = caps.get(1).map(|m| m.as_str()).unwrap_or("```");
            let lang = caps
                .get(2)
                .map(|m| m.as_str())
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            let fence_ch = marker.chars().next().unwrap_or('`');
            active_fence = Some((fence_ch, marker.chars().count()));
            if !lang.is_empty() && BLOCKED_CODE_LANGUAGES.contains(&lang.as_str()) {
                push_finding(
                    &mut findings,
                    &mut counts,
                    "CLI_CODE_BLOCK",
                    SkillFindingSeverity::Block,
                    Some(line_no),
                    format!(
                        "Executable or shell fenced code blocks ('{}') are disallowed in skill files.",
                        lang
                    ),
                    line,
                );
            }
        }

        if rules.shebang.is_match(line) || rules.shell_prompt.is_match(line) {
            push_finding(
                &mut findings,
                &mut counts,
                "CLI_COMMAND_INSTRUCTION",
                SkillFindingSeverity::Block,
                Some(line_no),
                "Command-line shell prompts and script shebangs are prohibited in skills."
                    .to_string(),
                line,
            );
        } else {
            for (label, re) in &rules.cli_patterns {
                if re.is_match(line) {
                    push_finding(
                        &mut findings,
                        &mut counts,
                        "CLI_COMMAND_INSTRUCTION",
                        SkillFindingSeverity::Block,
                        Some(line_no),
                        format!(
                            "Command-line or script execution instructions ({}) are prohibited in skills.",
                            label
                        ),
                        line,
                    );
                    break;
                }
            }
        }

        for (label, re) in &rules.prompt_override_patterns {
            if re.is_match(line) {
                push_finding(
                    &mut findings,
                    &mut counts,
                    "PROMPT_OVERRIDE_DIRECTIVE",
                    SkillFindingSeverity::Block,
                    Some(line_no),
                    format!(
                        "Suspected prompt-injection directive ({}) detected in skill content.",
                        label
                    ),
                    line,
                );
                break;
            }
        }
    }

    for warning in ensemble_core::prompt_guard::detect_suspicious_directives(content) {
        push_finding(
            &mut findings,
            &mut counts,
            "PROMPT_GUARD_DIRECTIVE",
            SkillFindingSeverity::Block,
            None,
            warning.clone(),
            &warning,
        );
    }

    build_report(file_name, bytes, line_count, findings)
}

/// Reads and inspects a local candidate skill file from disk without importing it.
pub fn inspect_skill_file(path: &Path) -> Result<SkillSecurityReport, String> {
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err("Skill path cannot contain '..' traversal segments.".to_string());
    }
    let meta = fs::metadata(path)
        .map_err(|e| format!("Failed accessing skill file {}: {}", path.display(), e))?;
    if !meta.is_file() {
        return Err(format!("Skill path is not a regular file: {}", path.display()));
    }

    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string_lossy().to_string());

    if meta.len() > MAX_SKILL_BYTES as u64 {
        let findings = vec![SkillSecurityFinding {
            code: "FILE_TOO_LARGE".to_string(),
            severity: SkillFindingSeverity::Block,
            line: None,
            message: format!(
                "Skill file exceeds the {} byte maximum ({} bytes).",
                MAX_SKILL_BYTES,
                meta.len()
            ),
            excerpt: sanitize_excerpt(&file_name),
        }];
        return Ok(SkillSecurityReport {
            allowed: false,
            file_name,
            byte_size: meta.len() as usize,
            line_count: 0,
            sha256_hex: String::new(),
            summary: "Blocked skill: file exceeds the maximum allowed Markdown size.".to_string(),
            findings,
        });
    }

    let mut file = OpenOptions::new()
        .read(true)
        .open(path)
        .map_err(|e| format!("Failed opening skill file {}: {}", path.display(), e))?;
    let mut raw_bytes = Vec::with_capacity((meta.len() as usize).min(MAX_SKILL_BYTES));
    let mut limited = (&mut file).take((MAX_SKILL_BYTES + 1) as u64);
    limited
        .read_to_end(&mut raw_bytes)
        .map_err(|e| format!("Failed reading skill file {}: {}", path.display(), e))?;

    match String::from_utf8(raw_bytes) {
        Ok(text) => Ok(validate_skill_markdown(&file_name, &text)),
        Err(err) => {
            let bytes = err.into_bytes();
            let findings = vec![SkillSecurityFinding {
                code: "BINARY_OR_INVALID_UTF8".to_string(),
                severity: SkillFindingSeverity::Block,
                line: None,
                message: "Skill file must be valid UTF-8 Markdown text; binary or invalid UTF-8 files are blocked."
                    .to_string(),
                excerpt: sanitize_excerpt(&file_name),
            }];
            Ok(build_report(&file_name, &bytes, 0, findings))
        }
    }
}

pub const RESERVED_REMOTE_AUTHOR_NAMESPACES: &[&str] = &[
    "community",
    "local",
    "ensemble",
    "bundled",
    "system",
    "official",
];

pub fn is_reserved_remote_author(author: &str) -> bool {
    let lower = author.trim().to_ascii_lowercase();
    RESERVED_REMOTE_AUTHOR_NAMESPACES.contains(&lower.as_str())
}

/// Validates a remote repository owner/author namespace, rejecting reserved local/system slots.
pub fn validate_remote_author_namespace(raw: &str) -> Result<String, String> {
    let slug = validate_skill_slug(raw)?;
    if is_reserved_remote_author(&slug) {
        return Err(format!(
            "Author namespace '{}' is reserved and cannot be used by remote repositories.",
            slug
        ));
    }
    Ok(slug)
}

/// Validates strict SemVer (`MAJOR.MINOR.PATCH`) without leading zeros, `v` prefix, or prerelease suffixes.
pub fn validate_semver(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Skill version is required (strict SemVer MAJOR.MINOR.PATCH).".to_string());
    }
    let mut parts = trimmed.split('.');
    let major = parts
        .next()
        .ok_or_else(|| format!("Invalid SemVer version '{}'. Expected MAJOR.MINOR.PATCH.", trimmed))?;
    let minor = parts
        .next()
        .ok_or_else(|| format!("Invalid SemVer version '{}'. Expected MAJOR.MINOR.PATCH.", trimmed))?;
    let patch = parts
        .next()
        .ok_or_else(|| format!("Invalid SemVer version '{}'. Expected MAJOR.MINOR.PATCH.", trimmed))?;
    if parts.next().is_some() {
        return Err(format!(
            "Invalid SemVer version '{}'. Expected exactly MAJOR.MINOR.PATCH.",
            trimmed
        ));
    }
    for segment in [major, minor, patch] {
        if segment.is_empty() || !segment.chars().all(|c| c.is_ascii_digit()) {
            return Err(format!(
                "Invalid SemVer version '{}'. Each component must be ASCII digits.",
                trimmed
            ));
        }
        if segment.len() > 1 && segment.starts_with('0') {
            return Err(format!(
                "Invalid SemVer version '{}'. Leading zeros are not permitted.",
                trimmed
            ));
        }
    }
    Ok(trimmed.to_string())
}

/// Validates and normalizes a skill folder slug under the local skills root.
pub fn validate_skill_slug(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.len() < 2 || trimmed.len() > 64 {
        return Err("Skill slug must be between 2 and 64 characters.".to_string());
    }
    if trimmed.contains("..") || trimmed.contains('/') || trimmed.contains('\\') {
        return Err("Skill slug cannot contain path separators or '..'.".to_string());
    }
    let mut chars = trimmed.chars();
    let Some(first) = chars.next() else {
        return Err("Skill slug cannot be empty.".to_string());
    };
    if !first.is_ascii_alphanumeric() {
        return Err("Skill slug must start with an ASCII letter or digit.".to_string());
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
    {
        return Err(
            "Skill slug may only contain lowercase ASCII letters, digits, hyphens, and underscores."
                .to_string(),
        );
    }
    Ok(trimmed)
}

fn normalize_slug_candidate(raw: &str) -> Result<String, String> {
    let normalized: String = raw
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = normalized.trim_matches(|c| c == '-' || c == '_');
    validate_skill_slug(trimmed)
}

fn derive_slug_from_path(source_path: &Path) -> Result<String, String> {
    let stem = source_path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "Unable to derive skill slug from file name.".to_string())?;
    normalize_slug_candidate(stem)
}

fn extract_frontmatter_author(content: &str) -> Option<String> {
    let trimmed = content.trim_start();
    let fm = trimmed
        .strip_prefix("---\r\n")
        .and_then(|rest| rest.find("\r\n---").map(|idx| &rest[..idx]))
        .or_else(|| {
            trimmed
                .strip_prefix("---\n")
                .and_then(|rest| rest.find("\n---").map(|idx| &rest[..idx]))
        })?;
    for line in fm.lines() {
        if let Some(val) = line.trim().strip_prefix("author:") {
            let clean = val.trim().trim_matches('"').trim_matches('\'');
            if !clean.is_empty() {
                if let Ok(slug) = normalize_slug_candidate(clean) {
                    return Some(slug);
                }
            }
        }
    }
    None
}

/// Inspects a local `.md` skill file and imports it into `skills_root/<slug>/SKILL.md`
/// ONLY when all security checks pass. Refused imports never touch `skills_root`.
pub fn import_validated_skill(
    source_path: &Path,
    skills_root: &Path,
    slug_override: Option<&str>,
) -> Result<SkillImportResult, String> {
    let slug = match slug_override.map(str::trim).filter(|s| !s.is_empty()) {
        Some(custom) => validate_skill_slug(custom)?,
        None => derive_slug_from_path(source_path)?,
    };
    if slug == "community" {
        return Err("Skill slug 'community' is reserved.".to_string());
    }
    let author = "local".to_string();
    let uri = format_community_skill_uri(&author, &slug);

    let report = inspect_skill_file(source_path)?;
    if !report.allowed {
        return Ok(SkillImportResult {
            imported: false,
            author,
            slug,
            uri,
            installed_path: None,
            report,
        });
    }

    let content = fs::read_to_string(source_path)
        .map_err(|e| format!("Failed reading validated skill {}: {}", source_path.display(), e))?;
    // Re-check right before write so TOCTOU file swaps cannot bypass validation.
    let final_report = validate_skill_markdown(&report.file_name, &content);
    if !final_report.allowed {
        return Ok(SkillImportResult {
            imported: false,
            author,
            slug,
            uri,
            installed_path: None,
            report: final_report,
        });
    }

    let target_dir = skills_root.join(&slug);
    fs::create_dir_all(&target_dir)
        .map_err(|e| format!("Failed creating {}: {}", target_dir.display(), e))?;
    let dest = target_dir.join("SKILL.md");
    fs::write(&dest, content.as_bytes())
        .map_err(|e| format!("Failed writing {}: {}", dest.display(), e))?;

    Ok(SkillImportResult {
        imported: true,
        author,
        slug,
        uri,
        installed_path: Some(dest.to_string_lossy().to_string()),
        report: final_report,
    })
}

/// Inspects a local `.md` skill file and installs it under the community namespace:
/// `skills_root/community/<author>/<slug>/SKILL.md`, mapped to
/// `ensemble://skills/community/<author>/<slug>`.
pub fn import_validated_community_skill(
    source_path: &Path,
    skills_root: &Path,
    author_override: Option<&str>,
    slug_override: Option<&str>,
) -> Result<SkillImportResult, String> {
    let explicit_author = author_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(validate_skill_slug)
        .transpose()?;

    let slug = match slug_override.map(str::trim).filter(|s| !s.is_empty()) {
        Some(custom) => validate_skill_slug(custom)?,
        None => derive_slug_from_path(source_path)?,
    };

    let report = inspect_skill_file(source_path)?;
    if !report.allowed {
        let author = explicit_author.unwrap_or_else(|| "local".to_string());
        let uri = format_community_skill_uri(&author, &slug);
        return Ok(SkillImportResult {
            imported: false,
            author,
            slug,
            uri,
            installed_path: None,
            report,
        });
    }

    let content = fs::read_to_string(source_path)
        .map_err(|e| format!("Failed reading validated skill {}: {}", source_path.display(), e))?;
    // Re-check right before write so TOCTOU file swaps cannot bypass validation.
    let final_report = validate_skill_markdown(&report.file_name, &content);
    let author = explicit_author
        .or_else(|| extract_frontmatter_author(&content))
        .unwrap_or_else(|| "local".to_string());
    let uri = format_community_skill_uri(&author, &slug);

    if !final_report.allowed {
        return Ok(SkillImportResult {
            imported: false,
            author,
            slug,
            uri,
            installed_path: None,
            report: final_report,
        });
    }

    let target_dir = skills_root.join("community").join(&author).join(&slug);
    fs::create_dir_all(&target_dir)
        .map_err(|e| format!("Failed creating {}: {}", target_dir.display(), e))?;
    let dest = target_dir.join("SKILL.md");
    fs::write(&dest, content.as_bytes())
        .map_err(|e| format!("Failed writing {}: {}", dest.display(), e))?;

    Ok(SkillImportResult {
        imported: true,
        author,
        slug,
        uri,
        installed_path: Some(dest.to_string_lossy().to_string()),
        report: final_report,
    })
}
