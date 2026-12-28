use once_cell::sync::Lazy;
use regex::Regex;
use reqwest::{redirect, Client, StatusCode};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use url::Url;

pub const COMMENT_MIN_LENGTH: usize = 3;
pub const COMMENT_MAX_LENGTH: usize = 300;
pub const COMMENT_AUTHOR_MIN_LENGTH: usize = 2;
pub const COMMENT_AUTHOR_MAX_LENGTH: usize = 40;
pub const COMMENT_TAG_MAX_LENGTH: usize = 60;
pub const MAX_COMMENTS_RESPONSE_BYTES: usize = 512 * 1024;
const PORTAL_REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const USER_AGENT_VALUE: &str = "Ensemble-Desktop/1.3.0";

static DANGEROUS_HTML_BLOCKS_RE: Lazy<Option<Regex>> = Lazy::new(|| {
    Regex::new(
        r"(?is)<!--[\s\S]*?-->|<script\b[^>]*>[\s\S]*?</script>|<style\b[^>]*>[\s\S]*?</style>|<iframe\b[^>]*>[\s\S]*?</iframe>|<object\b[^>]*>[\s\S]*?</object>|<embed\b[^>]*>",
    )
    .ok()
});

static HTML_TAG_SINGLE_LINE_RE: Lazy<Option<Regex>> =
    Lazy::new(|| Regex::new(r"</?[a-zA-Z!/?][^>]*>").ok());

static HTML_TAG_RE: Lazy<Option<Regex>> =
    Lazy::new(|| Regex::new(r"</?[a-zA-Z][a-zA-Z0-9:-]*(?:\s+[^<>]*)?/?>").ok());

static UNSAFE_SCHEME_PREFIX_RE: Lazy<Option<Regex>> =
    Lazy::new(|| Regex::new(r"(?i)^\s*(?:javascript|vbscript|data|file):").ok());

static MULTI_WHITESPACE_RE: Lazy<Option<Regex>> = Lazy::new(|| Regex::new(r"\s+").ok());

static MULTI_NEWLINE_RE: Lazy<Option<Regex>> = Lazy::new(|| Regex::new(r"\n{3,}").ok());

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MarketplaceCommentDto {
    pub id: String,
    pub author: String,
    pub tag: String,
    pub markdown: String,
    pub created_at: String,
    #[serde(default)]
    pub updated_at: Option<String>,
    #[serde(default)]
    pub is_edited: bool,
    #[serde(default)]
    pub can_edit: bool,
    #[serde(default)]
    pub can_delete: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MarketplaceCommentsBundle {
    pub comments: Vec<MarketplaceCommentDto>,
    pub locked: bool,
    pub lock_reason: Option<String>,
    pub target_exists: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SanitizedCommentInput {
    pub author: String,
    pub tag: String,
    pub markdown: String,
}

#[derive(Debug, Deserialize)]
struct WireComment {
    #[serde(default)]
    id: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    tag: String,
    #[serde(default)]
    markdown: String,
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    updated_at: Option<String>,
    #[serde(default)]
    is_edited: bool,
    #[serde(default)]
    can_edit: bool,
    #[serde(default)]
    can_delete: bool,
}

#[derive(Debug, Deserialize)]
struct WireCommentsResponse {
    #[serde(default)]
    comments: Vec<WireComment>,
    #[serde(default)]
    locked: bool,
    #[serde(default, rename = "lockReason")]
    lock_reason: Option<String>,
    #[serde(default = "default_target_exists", rename = "targetExists")]
    target_exists: bool,
    #[serde(default)]
    error: Option<String>,
}

fn default_target_exists() -> bool {
    true
}

#[derive(Debug, Serialize)]
struct WirePostCommentBody<'a> {
    target_type: &'a str,
    target_id: &'a str,
    author: &'a str,
    tag: &'a str,
    markdown: &'a str,
    altcha_payload: &'a str,
}

pub fn is_valid_comment_target_type(raw: &str) -> bool {
    matches!(raw, "skill" | "pack" | "plugin" | "kernel")
}

pub fn normalize_comment_target_id(raw: &str) -> Option<String> {
    let clean = raw.trim().to_ascii_lowercase();
    if clean.is_empty() || clean.len() > 200 || clean.contains("..") {
        return None;
    }
    let valid_chars = clean
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._/@#-".contains(c));
    if valid_chars {
        Some(clean)
    } else {
        None
    }
}

fn is_smuggled_or_control(c: char, preserve_newlines: bool) -> bool {
    let code = c as u32;
    if preserve_newlines && c == '\n' {
        return false;
    }
    matches!(
        code,
        0x0000..=0x001F
            | 0x007F..=0x009F
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2066..=0x2069
            | 0x061C
            | 0xFEFF
            | 0xE0000..=0xE007F
    )
}

pub fn strip_invisible_and_control(raw: &str, preserve_newlines: bool) -> String {
    raw.chars()
        .filter(|c| !is_smuggled_or_control(*c, preserve_newlines))
        .collect()
}

fn truncate_chars(raw: &str, max_len: usize) -> String {
    raw.chars().take(max_len).collect()
}

fn strip_regex(re_opt: &Option<Regex>, input: &str, replacement: &str) -> String {
    match re_opt {
        Some(re) => re.replace_all(input, replacement).into_owned(),
        None => input.to_string(),
    }
}

/// Walks balanced parentheses so payloads like `[click](javascript:alert(1))`
/// are neutralized cleanly without leaving a dangling closing parenthesis.
pub fn neutralize_unsafe_markdown_links(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut cursor = 0;

    while cursor < raw.len() {
        let Some(rel_open) = raw[cursor..].find('[') else {
            out.push_str(&raw[cursor..]);
            break;
        };
        let open_bracket = cursor + rel_open;
        let label_start = open_bracket + 1;

        let Some(rel_close) = raw[label_start..].find("](") else {
            out.push_str(&raw[cursor..]);
            break;
        };
        let close_bracket = label_start + rel_close;
        let label = &raw[label_start..close_bracket];

        if label.contains('\n') || label.contains(']') {
            out.push_str(&raw[cursor..label_start]);
            cursor = label_start;
            continue;
        }

        let href_start = close_bracket + 2;
        let mut depth = 1usize;
        let mut scan_end = href_start;
        let mut href_end = None;

        for (offset, ch) in raw[href_start..].char_indices() {
            let next_pos = href_start + offset + ch.len_utf8();
            if ch == '(' {
                depth += 1;
            } else if ch == ')' {
                depth -= 1;
                if depth == 0 {
                    href_end = Some(href_start + offset);
                    scan_end = next_pos;
                    break;
                }
            }
            scan_end = next_pos;
        }

        if let Some(end_idx) = href_end {
            let href = &raw[href_start..end_idx];
            let is_unsafe = UNSAFE_SCHEME_PREFIX_RE
                .as_ref()
                .is_some_and(|re| re.is_match(href));
            if is_unsafe {
                out.push_str(&raw[cursor..open_bracket]);
                out.push_str(label);
                cursor = scan_end;
                continue;
            }
        }

        out.push_str(&raw[cursor..href_start]);
        cursor = href_start;
    }

    out
}

pub fn sanitize_single_line_text(raw: &str, max_len: usize) -> String {
    let no_blocks = strip_regex(&DANGEROUS_HTML_BLOCKS_RE, raw, " ");
    let no_tags = strip_regex(&HTML_TAG_SINGLE_LINE_RE, &no_blocks, " ");
    let no_angles: String = no_tags.chars().filter(|c| *c != '<' && *c != '>').collect();
    let single_line = no_angles.replace(['\r', '\n', '\t'], " ");
    let no_ctrl = strip_invisible_and_control(&single_line, false);
    let collapsed = strip_regex(&MULTI_WHITESPACE_RE, &no_ctrl, " ");
    truncate_chars(collapsed.trim(), max_len)
}

pub fn sanitize_comment_markdown(raw: &str) -> String {
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n").replace('\t', "  ");
    let no_ctrl = strip_invisible_and_control(&normalized, true);
    let no_blocks = strip_regex(&DANGEROUS_HTML_BLOCKS_RE, &no_ctrl, "");
    let no_tags = strip_regex(&HTML_TAG_RE, &no_blocks, "");
    let safe_links = neutralize_unsafe_markdown_links(&no_tags);
    let collapsed = strip_regex(&MULTI_NEWLINE_RE, &safe_links, "\n\n");
    collapsed.trim().to_string()
}

pub fn validate_and_sanitize_comment(
    author: &str,
    tag: &str,
    markdown: &str,
) -> Result<SanitizedCommentInput, String> {
    let raw_normalized = markdown.replace("\r\n", "\n").replace('\r', "\n");
    let raw_trimmed = raw_normalized.trim();

    if raw_trimmed.chars().count() > COMMENT_MAX_LENGTH
        || raw_trimmed.encode_utf16().count() > COMMENT_MAX_LENGTH
    {
        return Err(format!(
            "Comment body must be {} characters or fewer.",
            COMMENT_MAX_LENGTH
        ));
    }

    let clean_author = sanitize_single_line_text(author, COMMENT_AUTHOR_MAX_LENGTH);
    let clean_tag = sanitize_single_line_text(tag, COMMENT_TAG_MAX_LENGTH);
    let clean_markdown = sanitize_comment_markdown(raw_trimmed);

    let author_len = clean_author.chars().count();
    if !(COMMENT_AUTHOR_MIN_LENGTH..=COMMENT_AUTHOR_MAX_LENGTH).contains(&author_len) {
        return Err(format!(
            "Display name or handle must be between {} and {} characters.",
            COMMENT_AUTHOR_MIN_LENGTH, COMMENT_AUTHOR_MAX_LENGTH
        ));
    }

    let md_len = clean_markdown.chars().count();
    if !(COMMENT_MIN_LENGTH..=COMMENT_MAX_LENGTH).contains(&md_len) {
        return Err(format!(
            "Comment body must contain between {} and {} characters of valid text after sanitization.",
            COMMENT_MIN_LENGTH, COMMENT_MAX_LENGTH
        ));
    }

    Ok(SanitizedCommentInput {
        author: clean_author,
        tag: clean_tag,
        markdown: clean_markdown,
    })
}

fn sanitize_wire_comment(raw: WireComment) -> MarketplaceCommentDto {
    let author = sanitize_single_line_text(&raw.author, COMMENT_AUTHOR_MAX_LENGTH);
    let tag = sanitize_single_line_text(&raw.tag, COMMENT_TAG_MAX_LENGTH);
    let markdown = truncate_chars(&sanitize_comment_markdown(&raw.markdown), COMMENT_MAX_LENGTH);
    let updated_at = raw
        .updated_at
        .map(|u| sanitize_single_line_text(&u, 64))
        .filter(|u| !u.is_empty());
    MarketplaceCommentDto {
        id: sanitize_single_line_text(&raw.id, 100),
        author: if author.is_empty() {
            "Reader".to_string()
        } else {
            author
        },
        tag,
        markdown,
        created_at: sanitize_single_line_text(&raw.created_at, 64),
        updated_at,
        is_edited: raw.is_edited,
        can_edit: raw.can_edit,
        can_delete: raw.can_delete,
    }
}

fn validate_portal_base_url(web_base_url: &str, allow_loopback: bool) -> Result<Url, String> {
    let trimmed = web_base_url.trim().trim_end_matches('/');
    let parsed = Url::parse(trimmed).map_err(|e| format!("Invalid portal URL: {}", e))?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("Portal URL must not contain credentials.".to_string());
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| "Portal URL is missing a hostname.".to_string())?
        .to_ascii_lowercase();

    match parsed.scheme() {
        "https" => Ok(parsed),
        "http" if allow_loopback && (host == "127.0.0.1" || host == "localhost") && parsed.port().is_some() => {
            Ok(parsed)
        }
        "http" => Err("Portal URL must use HTTPS unless a debug loopback override is active.".to_string()),
        _ => Err("Portal URL must use https://.".to_string()),
    }
}

fn build_portal_client(base_url: &Url) -> Result<Client, String> {
    let allowed_scheme = base_url.scheme().to_string();
    let allowed_host = base_url
        .host_str()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let www_host = if allowed_host.starts_with("www.") {
        allowed_host.clone()
    } else {
        format!("www.{}", allowed_host)
    };

    let policy = redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= 3 {
            return attempt.error("Too many redirects contacting the web portal.");
        }
        let target = attempt.url();
        let target_host = target
            .host_str()
            .map(|h| h.to_ascii_lowercase())
            .unwrap_or_default();
        let scheme_ok = target.scheme() == allowed_scheme;
        let host_ok = target_host == allowed_host
            || (allowed_scheme == "https" && target_host == www_host);
        if scheme_ok && host_ok {
            attempt.follow()
        } else {
            attempt.error("Blocked redirect outside the configured web portal host.")
        }
    });

    Client::builder()
        .timeout(PORTAL_REQUEST_TIMEOUT)
        .redirect(policy)
        .user_agent(USER_AGENT_VALUE)
        .build()
        .map_err(|e| format!("Failed initializing portal HTTP client: {}", e))
}

async fn read_bounded_comment_bytes(mut resp: reqwest::Response) -> Result<Vec<u8>, String> {
    if let Some(len) = resp.content_length() {
        if len > MAX_COMMENTS_RESPONSE_BYTES as u64 {
            return Err("Portal comments response exceeded maximum size.".to_string());
        }
    }
    let mut out = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Failed reading portal response: {}", e))?
    {
        if out.len().saturating_add(chunk.len()) > MAX_COMMENTS_RESPONSE_BYTES {
            return Err("Portal comments response exceeded maximum size.".to_string());
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

pub async fn fetch_marketplace_comments_bundle(
    web_base_url: &str,
    target_type: &str,
    target_id: &str,
    allow_loopback: bool,
    bearer_token: Option<&str>,
) -> Result<MarketplaceCommentsBundle, String> {
    let clean_type = target_type.trim().to_ascii_lowercase();
    if !is_valid_comment_target_type(&clean_type) {
        return Err("Invalid comment target type.".to_string());
    }
    let clean_id = normalize_comment_target_id(target_id)
        .ok_or_else(|| "Invalid comment target ID.".to_string())?;

    let base_url = validate_portal_base_url(web_base_url, allow_loopback)?;
    let mut endpoint = base_url
        .join("/api/comments")
        .map_err(|e| format!("Invalid comments endpoint URL: {}", e))?;
    endpoint
        .query_pairs_mut()
        .append_pair("target_type", &clean_type)
        .append_pair("target_id", &clean_id);

    let client = build_portal_client(&base_url)?;
    let mut req = client.get(endpoint);
    if let Some(token) = bearer_token.filter(|t| !t.trim().is_empty()) {
        req = req.bearer_auth(token);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| format!("Could not reach portal comments API: {}", e))?;

    let status = resp.status();
    let bytes = read_bounded_comment_bytes(resp).await?;

    if !status.is_success() {
        let server_msg = serde_json::from_slice::<WireCommentsResponse>(&bytes)
            .ok()
            .and_then(|p| p.error)
            .filter(|m| !m.trim().is_empty());
        return Err(server_msg.unwrap_or_else(|| {
            format!("Portal comments API returned HTTP {}.", status.as_u16())
        }));
    }

    let parsed = serde_json::from_slice::<WireCommentsResponse>(&bytes)
        .map_err(|e| format!("Invalid comments JSON from portal: {}", e))?;

    let lock_reason = parsed
        .lock_reason
        .map(|r| sanitize_single_line_text(&r, 200))
        .filter(|r| !r.is_empty());

    Ok(MarketplaceCommentsBundle {
        comments: parsed
            .comments
            .into_iter()
            .map(sanitize_wire_comment)
            .collect(),
        locked: parsed.locked,
        lock_reason,
        target_exists: parsed.target_exists,
    })
}

pub async fn fetch_marketplace_comments(
    web_base_url: &str,
    target_type: &str,
    target_id: &str,
    allow_loopback: bool,
) -> Result<Vec<MarketplaceCommentDto>, String> {
    let bundle = fetch_marketplace_comments_bundle(
        web_base_url,
        target_type,
        target_id,
        allow_loopback,
        None,
    )
    .await?;
    Ok(bundle.comments)
}

pub async fn post_marketplace_comment(
    web_base_url: &str,
    target_type: &str,
    target_id: &str,
    author: &str,
    tag: &str,
    markdown: &str,
    allow_loopback: bool,
) -> Result<Vec<MarketplaceCommentDto>, String> {
    let clean_type = target_type.trim().to_ascii_lowercase();
    if !is_valid_comment_target_type(&clean_type) {
        return Err("Invalid comment target type.".to_string());
    }
    let clean_id = normalize_comment_target_id(target_id)
        .ok_or_else(|| "Invalid comment target ID.".to_string())?;
    let clean_input = validate_and_sanitize_comment(author, tag, markdown)?;

    let base_url = validate_portal_base_url(web_base_url, allow_loopback)?;
    let endpoint = base_url
        .join("/api/comments")
        .map_err(|e| format!("Invalid comments endpoint URL: {}", e))?;

    let client = build_portal_client(&base_url)?;
    let altcha_payload = crate::altcha::fetch_and_solve_altcha(&client, &base_url, "silent").await?;
    let payload = WirePostCommentBody {
        target_type: &clean_type,
        target_id: &clean_id,
        author: &clean_input.author,
        tag: &clean_input.tag,
        markdown: &clean_input.markdown,
        altcha_payload: &altcha_payload,
    };

    let resp = client
        .post(endpoint)
        .json(&payload)
        .send()
        .await
        .map_err(|e| format!("Could not submit comment to portal: {}", e))?;

    let status = resp.status();
    let bytes = read_bounded_comment_bytes(resp).await?;

    if !status.is_success() && status != StatusCode::CREATED {
        let server_msg = serde_json::from_slice::<WireCommentsResponse>(&bytes)
            .ok()
            .and_then(|p| p.error)
            .filter(|m| !m.trim().is_empty());
        return Err(server_msg.unwrap_or_else(|| {
            format!("Portal rejected comment (HTTP {}).", status.as_u16())
        }));
    }

    let parsed = serde_json::from_slice::<WireCommentsResponse>(&bytes)
        .map_err(|e| format!("Invalid comments JSON from portal: {}", e))?;

    Ok(parsed
        .comments
        .into_iter()
        .map(sanitize_wire_comment)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_300_character_limit() {
        let ok = validate_and_sanitize_comment("alice", "v1.0.0", &"a".repeat(300));
        assert!(ok.is_ok());

        let err = validate_and_sanitize_comment("alice", "v1.0.0", &"a".repeat(301));
        assert!(err.is_err());
        assert!(err.unwrap_err().contains("300"));
    }

    #[test]
    fn rejects_script_only_comment() {
        let err = validate_and_sanitize_comment("alice", "", "<script>alert(1)</script>");
        assert!(err.is_err());
    }

    #[test]
    fn strips_html_bidi_and_unicode_tags() {
        let res = validate_and_sanitize_comment(
            "<b>alice</b>\u{202E}",
            "<img src=x onerror=alert(1)> v1.0.0",
            "<script>alert(1)</script><img src=x onerror=alert(1)>Hello\u{202E}\u{200B}\u{E0041} world",
        )
        .unwrap();
        assert_eq!(res.author, "alice");
        assert_eq!(res.tag, "v1.0.0");
        assert_eq!(res.markdown, "Hello world");
    }

    #[test]
    fn neutralizes_unsafe_markdown_links_with_nested_parens() {
        let out = sanitize_comment_markdown(
            "Check [click](javascript:alert(1)) and [ok](data:text/html,hi)",
        );
        assert_eq!(out, "Check click and ok");
    }

    #[test]
    fn normalizes_and_rejects_traversal_target_ids() {
        assert_eq!(
            normalize_comment_target_id("Alice-Writes/Slow-Burn-Skills#Slow-Burn-Pacing"),
            Some("alice-writes/slow-burn-skills#slow-burn-pacing".to_string())
        );
        assert_eq!(normalize_comment_target_id("../etc/passwd"), None);
    }
}
