use crate::error::Ao3UploadError;
use serde::{Deserialize, Serialize};
use url::Url;

pub const AO3_ORIGIN: &str = "https://archiveofourown.org";
pub const AO3_HOST: &str = "archiveofourown.org";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ParsedAo3WorkUrl {
    pub work_id: u64,
    pub canonical_url: String,
}

/// Validates and canonicalizes an existing AO3 work URL.
/// Accepts only HTTPS URLs on `archiveofourown.org` pointing to `/works/<numeric_id>`
/// (with optional `/chapters/<id>`, `/navigate`, query, or fragment stripped).
/// Rejects `http://`, foreign hosts, `/works/new`, userinfo, and custom ports.
pub fn parse_ao3_work_url(raw: &str) -> Result<ParsedAo3WorkUrl, Ao3UploadError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(Ao3UploadError::InvalidWorkUrl(
            "No AO3 work URL is set for this project. Add an existing https://archiveofourown.org/works/<id> URL in Project Description first.".to_string(),
        ));
    }

    if trimmed.contains(['\\', '\r', '\n', '\t']) {
        return Err(Ao3UploadError::InvalidWorkUrl(
            "AO3 work URL contains invalid control or backslash characters.".to_string(),
        ));
    }

    let parsed = Url::parse(trimmed).map_err(|_| {
        Ao3UploadError::InvalidWorkUrl(
            "Invalid AO3 work URL. Expected https://archiveofourown.org/works/<id>.".to_string(),
        )
    })?;

    if parsed.scheme() != "https" {
        return Err(Ao3UploadError::InvalidWorkUrl(
            "AO3 work URL must use HTTPS (https://archiveofourown.org/works/<id>).".to_string(),
        ));
    }

    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(Ao3UploadError::InvalidWorkUrl(
            "AO3 work URL must not contain userinfo credentials.".to_string(),
        ));
    }

    if parsed.port().is_some() {
        return Err(Ao3UploadError::InvalidWorkUrl(
            "AO3 work URL must not specify a custom port.".to_string(),
        ));
    }

    let host = parsed.host_str().unwrap_or_default();
    if !host.eq_ignore_ascii_case(AO3_HOST) {
        return Err(Ao3UploadError::InvalidWorkUrl(format!(
            "Host '{}' is not allowed. Only archiveofourown.org work URLs are supported.",
            host
        )));
    }

    let segments: Vec<&str> = parsed
        .path_segments()
        .map(|it| it.filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();

    if segments.len() < 2 || !segments[0].eq_ignore_ascii_case("works") {
        return Err(Ao3UploadError::InvalidWorkUrl(
            "URL must point to an existing AO3 work (/works/<id>). Creating new works from scratch is not supported.".to_string(),
        ));
    }

    let id_seg = segments[1];
    if id_seg.eq_ignore_ascii_case("new") {
        return Err(Ao3UploadError::InvalidWorkUrl(
            "Creating new fanworks from scratch (/works/new) is not supported. Link an existing AO3 work URL instead.".to_string(),
        ));
    }

    if !id_seg.chars().all(|c| c.is_ascii_digit()) {
        return Err(Ao3UploadError::InvalidWorkUrl(format!(
            "Invalid AO3 work ID '{}'. Expected a numeric work ID.",
            id_seg
        )));
    }

    let work_id = id_seg.parse::<u64>().map_err(|_| {
        Ao3UploadError::InvalidWorkUrl(format!("AO3 work ID '{}' is out of range.", id_seg))
    })?;
    if work_id == 0 {
        return Err(Ao3UploadError::InvalidWorkUrl(
            "AO3 work ID must be greater than zero.".to_string(),
        ));
    }

    // Allow bare /works/<id>, /works/<id>/navigate, /works/<id>/edit, or /works/<id>/chapters/<cid>.
    let valid_tail = match segments.get(2).copied() {
        None => true,
        Some("navigate") | Some("edit") | Some("chapters") => true,
        Some(_) => false,
    };
    if !valid_tail {
        return Err(Ao3UploadError::InvalidWorkUrl(
            "Unsupported AO3 work sub-path. Use https://archiveofourown.org/works/<id>.".to_string(),
        ));
    }

    Ok(ParsedAo3WorkUrl {
        work_id,
        canonical_url: format!("{}/works/{}", AO3_ORIGIN, work_id),
    })
}

pub fn is_allowed_ao3_cookie_domain(domain: &str) -> bool {
    let normalized = domain.trim().trim_start_matches('.').to_ascii_lowercase();
    normalized == AO3_HOST
}

pub fn is_ao3_https_url(url: &Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url
            .host_str()
            .is_some_and(|h| h.eq_ignore_ascii_case(AO3_HOST))
}
