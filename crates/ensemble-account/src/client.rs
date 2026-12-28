use chrono::Utc;
use ensemble_net::{
    fetch_and_solve_altcha, is_valid_comment_target_type, normalize_comment_target_id,
    sanitize_comment_markdown, sanitize_single_line_text, validate_and_sanitize_comment,
    MarketplaceCommentDto, COMMENT_AUTHOR_MAX_LENGTH, COMMENT_MAX_LENGTH, COMMENT_TAG_MAX_LENGTH,
};
use reqwest::{redirect, Client, StatusCode};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use url::Url;

use crate::session::{
    save_account_session, ConnectedDeviceSessionDto, MizProjectUserDto, RevocationOutcome,
    SkillSyncMode, StoredAccountSession, SyncedSkillRecordDto, SyncedSkillUploadItem,
    SyncedSkillsStateDto,
};
use crate::AccountError;

pub const ENSEMBLE_CLIENT_ID: &str = "ensemble-desktop";
pub const DEFAULT_ACCOUNT_SCOPES: &str = "profile:read comments:write skills:sync";
pub const UNCONFIRMED_REVOCATION_WARNING: &str = "You are signed out on this device, but we could not confirm that your session ended on the server because MizProject Auth Service did not respond.";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(12);
const MAX_RESPONSE_BYTES: usize = 512 * 1024;
const USER_AGENT_VALUE: &str = "Ensemble-Desktop/1.3.0";

#[derive(Debug, Deserialize)]
struct WireErrorEnvelope {
    #[serde(default)]
    error: Option<WireErrorValue>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum WireErrorValue {
    Text(String),
    Obj { message: Option<String> },
}

#[derive(Debug, Deserialize)]
struct WireTokenResponse {
    access_token: String,
    refresh_token: String,
    expires_in: i64,
    scope: String,
    #[serde(default)]
    family_id: Option<String>,
    #[serde(default)]
    device_label: Option<String>,
    user: MizProjectUserDto,
    #[serde(default)]
    skill_sync_mode: SkillSyncMode,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MeSessionInfo {
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub family_id: Option<String>,
    #[serde(default)]
    pub device_label: Option<String>,
    #[serde(default)]
    pub checked_at: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct MeResponse {
    pub user: MizProjectUserDto,
    #[serde(default)]
    pub granted_scopes: Vec<String>,
    #[serde(default)]
    pub skill_sync_mode: SkillSyncMode,
    #[serde(default)]
    pub synced_skills_count: usize,
    #[serde(default)]
    pub session: Option<MeSessionInfo>,
}

#[derive(Debug, Deserialize)]
struct WireSessionsEnvelope {
    #[serde(default)]
    sessions: Vec<ConnectedDeviceSessionDto>,
}

pub enum DeviceLoginCheckResult {
    Active {
        me: Box<MeResponse>,
        session: Box<StoredAccountSession>,
    },
    RevokedRemotely(String),
    Unreachable(String),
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
struct WireCommentsEnvelope {
    #[serde(default)]
    comments: Vec<WireComment>,
}

#[derive(Debug, Serialize)]
struct WireTokenRequest<'a> {
    grant_type: &'a str,
    client_id: &'a str,
    code: &'a str,
    redirect_uri: &'a str,
    code_verifier: &'a str,
    device_label: &'a str,
}

#[derive(Debug, Serialize)]
struct WireRefreshRequest<'a> {
    grant_type: &'a str,
    refresh_token: &'a str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WireSyncModeBody<'a> {
    sync_mode: &'a str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WireUploadSkillsBody<'a> {
    skills: &'a [SyncedSkillUploadItem],
    device_label: &'a str,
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

#[derive(Debug, Serialize)]
struct WireEditCommentBody<'a> {
    id: &'a str,
    target_type: &'a str,
    target_id: &'a str,
    markdown: &'a str,
    altcha_payload: &'a str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WireReportBody<'a> {
    target_type: &'a str,
    target_handle: &'a str,
    target_ref_id: &'a str,
    reason: &'a str,
    details: &'a str,
    #[serde(rename = "altcha_payload")]
    altcha_payload: &'a str,
}

pub fn validate_account_portal_url(raw: &str, allow_loopback: bool) -> Result<Url, AccountError> {
    let trimmed = raw.trim().trim_end_matches('/');
    let parsed = Url::parse(trimmed)
        .map_err(|e| AccountError::Validation(format!("Invalid portal URL: {}", e)))?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(AccountError::Validation(
            "Portal URL must not include credentials.".to_string(),
        ));
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| AccountError::Validation("Portal URL is missing a hostname.".to_string()))?
        .to_ascii_lowercase();

    match parsed.scheme() {
        "https" => Ok(parsed),
        "http" if allow_loopback && (host == "127.0.0.1" || host == "localhost") && parsed.port().is_some() => {
            Ok(parsed)
        }
        "http" => Err(AccountError::Validation(
            "MizProject Account requires HTTPS unless a debug loopback override is active."
                .to_string(),
        )),
        _ => Err(AccountError::Validation(
            "MizProject Account portal URL must use https://.".to_string(),
        )),
    }
}

fn extract_error_message(bytes: &[u8], status: StatusCode) -> String {
    if let Ok(env) = serde_json::from_slice::<WireErrorEnvelope>(bytes) {
        match env.error {
            Some(WireErrorValue::Text(s)) if !s.trim().is_empty() => return s,
            Some(WireErrorValue::Obj { message: Some(m) }) if !m.trim().is_empty() => return m,
            _ => {}
        }
    }
    format!("MizProject Account endpoint returned HTTP {}.", status.as_u16())
}

async fn read_bounded(mut resp: reqwest::Response) -> Result<Vec<u8>, AccountError> {
    if let Some(len) = resp.content_length() {
        if len > MAX_RESPONSE_BYTES as u64 {
            return Err(AccountError::Network(
                "Account response exceeded maximum allowed size.".to_string(),
            ));
        }
    }
    let mut out = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| AccountError::Network(format!("Failed reading account response: {}", e)))?
    {
        if out.len().saturating_add(chunk.len()) > MAX_RESPONSE_BYTES {
            return Err(AccountError::Network(
                "Account response exceeded maximum allowed size.".to_string(),
            ));
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

fn sanitize_comment(raw: WireComment) -> MarketplaceCommentDto {
    let author = sanitize_single_line_text(&raw.author, COMMENT_AUTHOR_MAX_LENGTH);
    let tag = sanitize_single_line_text(&raw.tag, COMMENT_TAG_MAX_LENGTH);
    let md: String = sanitize_comment_markdown(&raw.markdown)
        .chars()
        .take(COMMENT_MAX_LENGTH)
        .collect();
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
        markdown: md,
        created_at: sanitize_single_line_text(&raw.created_at, 64),
        updated_at,
        is_edited: raw.is_edited,
        can_edit: raw.can_edit,
        can_delete: raw.can_delete,
    }
}

pub struct MizProjectAccountClient {
    base_url: Url,
    http: Client,
}

impl MizProjectAccountClient {
    pub fn new(portal_url: &str, allow_loopback: bool) -> Result<Self, AccountError> {
        let base_url = validate_account_portal_url(portal_url, allow_loopback)?;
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
                return attempt.error("Too many redirects contacting MizProject Account.");
            }
            let target = attempt.url();
            let target_host = target
                .host_str()
                .map(|h| h.to_ascii_lowercase())
                .unwrap_or_default();
            let ok = target.scheme() == allowed_scheme
                && (target_host == allowed_host
                    || (allowed_scheme == "https" && target_host == www_host));
            if ok {
                attempt.follow()
            } else {
                attempt.error("Blocked redirect outside MizProject Account host.")
            }
        });

        let http = Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .redirect(policy)
            .user_agent(USER_AGENT_VALUE)
            .build()
            .map_err(|e| AccountError::Network(format!("Failed creating HTTP client: {}", e)))?;

        Ok(Self { base_url, http })
    }

    pub fn portal_url(&self) -> String {
        self.base_url.to_string().trim_end_matches('/').to_string()
    }

    fn endpoint(&self, path: &str) -> Result<Url, AccountError> {
        self.base_url
            .join(path)
            .map_err(|e| AccountError::Validation(format!("Invalid endpoint path: {}", e)))
    }

    pub fn build_authorize_url(
        &self,
        redirect_uri: &str,
        code_challenge: &str,
        state: &str,
    ) -> Result<String, AccountError> {
        let mut url = self.endpoint("/oauth/authorize")?;
        url.query_pairs_mut()
            .append_pair("client_id", ENSEMBLE_CLIENT_ID)
            .append_pair("redirect_uri", redirect_uri)
            .append_pair("code_challenge", code_challenge)
            .append_pair("code_challenge_method", "S256")
            .append_pair("state", state)
            .append_pair("scope", DEFAULT_ACCOUNT_SCOPES)
            .append_pair("response_type", "code");
        Ok(url.to_string())
    }

    pub async fn exchange_code(
        &self,
        code: &str,
        redirect_uri: &str,
        code_verifier: &str,
        device_label: &str,
    ) -> Result<StoredAccountSession, AccountError> {
        let url = self.endpoint("/api/v1/ensemble/auth/token")?;
        let resp = self
            .http
            .post(url)
            .json(&WireTokenRequest {
                grant_type: "authorization_code",
                client_id: ENSEMBLE_CLIENT_ID,
                code,
                redirect_uri,
                code_verifier,
                device_label,
            })
            .send()
            .await
            .map_err(|e| AccountError::Network(format!("Failed exchanging auth code: {}", e)))?;

        let status = resp.status();
        let bytes = read_bounded(resp).await?;
        if !status.is_success() {
            return Err(AccountError::OAuth(extract_error_message(&bytes, status)));
        }

        let parsed: WireTokenResponse = serde_json::from_slice(&bytes)
            .map_err(|e| AccountError::OAuth(format!("Invalid token response JSON: {}", e)))?;

        Ok(StoredAccountSession {
            access_token: parsed.access_token,
            refresh_token: parsed.refresh_token,
            access_expires_at: Utc::now().timestamp() + parsed.expires_in.max(60),
            scope: parsed.scope,
            portal_url: self.portal_url(),
            family_id: parsed.family_id,
            device_label: parsed
                .device_label
                .or_else(|| Some(device_label.to_string())),
            user: parsed.user,
            skill_sync_mode: parsed.skill_sync_mode,
            cached_skills: Vec::new(),
        })
    }

    pub async fn refresh_session(
        &self,
        current: &StoredAccountSession,
    ) -> Result<StoredAccountSession, AccountError> {
        let url = self.endpoint("/api/v1/ensemble/auth/refresh")?;
        let resp = self
            .http
            .post(url)
            .json(&WireRefreshRequest {
                grant_type: "refresh_token",
                refresh_token: &current.refresh_token,
            })
            .send()
            .await
            .map_err(|e| AccountError::Network(format!("Failed refreshing session: {}", e)))?;

        let status = resp.status();
        let bytes = read_bounded(resp).await?;
        if !status.is_success() {
            return Err(AccountError::Unauthorized(extract_error_message(
                &bytes, status,
            )));
        }

        let parsed: WireTokenResponse = serde_json::from_slice(&bytes)
            .map_err(|e| AccountError::OAuth(format!("Invalid refresh response JSON: {}", e)))?;

        Ok(StoredAccountSession {
            access_token: parsed.access_token,
            refresh_token: parsed.refresh_token,
            access_expires_at: Utc::now().timestamp() + parsed.expires_in.max(60),
            scope: parsed.scope,
            portal_url: self.portal_url(),
            family_id: parsed.family_id.or_else(|| current.family_id.clone()),
            device_label: parsed
                .device_label
                .or_else(|| current.device_label.clone()),
            user: parsed.user,
            skill_sync_mode: parsed.skill_sync_mode,
            cached_skills: current.cached_skills.clone(),
        })
    }

    pub async fn ensure_valid_session(
        &self,
        current: &StoredAccountSession,
        dev_override: bool,
    ) -> Result<StoredAccountSession, AccountError> {
        let now_ts = Utc::now().timestamp();
        if current.access_expires_at > now_ts + 60 {
            return Ok(current.clone());
        }
        let refreshed = self.refresh_session(current).await?;
        save_account_session(dev_override, &refreshed)?;
        Ok(refreshed)
    }

    /// RFC 7009 compliant token revocation using application/x-www-form-urlencoded.
    /// Returns explicit confirmation status so callers warn when the server did not confirm.
    pub async fn revoke_session(&self, session: &StoredAccountSession) -> RevocationOutcome {
        let Ok(url) = self.endpoint("/api/v1/ensemble/auth/revoke") else {
            return unconfirmed_revocation(None);
        };
        let resp = self
            .http
            .post(url)
            .form(&[
                ("token", session.refresh_token.as_str()),
                ("token_type_hint", "refresh_token"),
            ])
            .send()
            .await;

        match resp {
            Ok(r) if r.status() == StatusCode::OK => RevocationOutcome {
                confirmed: true,
                status_code: Some(r.status().as_u16()),
                warning: None,
            },
            Ok(r) => unconfirmed_revocation(Some(r.status().as_u16())),
            Err(_) => unconfirmed_revocation(None),
        }
    }

    pub async fn revoke_all_devices(&self, access_token: &str) -> RevocationOutcome {
        let Ok(url) = self.endpoint("/api/v1/ensemble/auth/revoke-all") else {
            return unconfirmed_revocation(None);
        };
        let resp = self
            .http
            .post(url)
            .bearer_auth(access_token)
            .send()
            .await;

        match resp {
            Ok(r) if r.status() == StatusCode::OK => RevocationOutcome {
                confirmed: true,
                status_code: Some(r.status().as_u16()),
                warning: None,
            },
            Ok(r) => unconfirmed_revocation(Some(r.status().as_u16())),
            Err(_) => unconfirmed_revocation(None),
        }
    }

    pub async fn list_device_sessions(
        &self,
        access_token: &str,
    ) -> Result<Vec<ConnectedDeviceSessionDto>, AccountError> {
        let url = self.endpoint("/api/v1/ensemble/sessions")?;
        let resp = self
            .http
            .get(url)
            .bearer_auth(access_token)
            .send()
            .await
            .map_err(|e| AccountError::Network(format!("Failed listing device sessions: {}", e)))?;
        let status = resp.status();
        let bytes = read_bounded(resp).await?;
        if status == StatusCode::UNAUTHORIZED {
            return Err(AccountError::Unauthorized(extract_error_message(
                &bytes, status,
            )));
        }
        if !status.is_success() {
            return Err(AccountError::Network(extract_error_message(&bytes, status)));
        }
        let env: WireSessionsEnvelope = serde_json::from_slice(&bytes)
            .map_err(|e| AccountError::Network(format!("Invalid device sessions JSON: {}", e)))?;
        Ok(env.sessions)
    }

    pub async fn revoke_device_session(
        &self,
        access_token: &str,
        family_id: &str,
    ) -> Result<Vec<ConnectedDeviceSessionDto>, AccountError> {
        let clean_family = family_id.trim();
        if clean_family.is_empty() {
            return Err(AccountError::Validation("Device session ID is required.".to_string()));
        }
        let mut url = self.endpoint("/api/v1/ensemble/sessions")?;
        url.query_pairs_mut().append_pair("family_id", clean_family);
        let resp = self
            .http
            .delete(url)
            .bearer_auth(access_token)
            .send()
            .await
            .map_err(|e| AccountError::Network(format!("Failed revoking device session: {}", e)))?;
        let status = resp.status();
        let bytes = read_bounded(resp).await?;
        if status == StatusCode::UNAUTHORIZED {
            return Err(AccountError::Unauthorized(extract_error_message(
                &bytes, status,
            )));
        }
        if !status.is_success() {
            return Err(AccountError::Network(extract_error_message(&bytes, status)));
        }
        let env: WireSessionsEnvelope = serde_json::from_slice(&bytes)
            .map_err(|e| AccountError::Network(format!("Invalid device sessions JSON: {}", e)))?;
        Ok(env.sessions)
    }

    pub async fn check_device_session(
        &self,
        current: &StoredAccountSession,
        dev_override: bool,
    ) -> DeviceLoginCheckResult {
        let mut valid = match self.ensure_valid_session(current, dev_override).await {
            Ok(s) => s,
            Err(AccountError::Unauthorized(msg)) => {
                return DeviceLoginCheckResult::RevokedRemotely(msg);
            }
            Err(err) => {
                return DeviceLoginCheckResult::Unreachable(err.to_string());
            }
        };

        let me = match self.fetch_me(&valid.access_token).await {
            Ok(m) => m,
            Err(AccountError::Unauthorized(_)) => {
                valid = match self.refresh_session(&valid).await {
                    Ok(refreshed) => {
                        let _ = save_account_session(dev_override, &refreshed);
                        refreshed
                    }
                    Err(AccountError::Unauthorized(msg)) => {
                        return DeviceLoginCheckResult::RevokedRemotely(msg);
                    }
                    Err(err) => {
                        return DeviceLoginCheckResult::Unreachable(err.to_string());
                    }
                };
                match self.fetch_me(&valid.access_token).await {
                    Ok(m) => m,
                    Err(AccountError::Unauthorized(msg)) => {
                        return DeviceLoginCheckResult::RevokedRemotely(msg);
                    }
                    Err(err) => {
                        return DeviceLoginCheckResult::Unreachable(err.to_string());
                    }
                }
            }
            Err(err) => {
                return DeviceLoginCheckResult::Unreachable(err.to_string());
            }
        };

        valid.user = me.user.clone();
        valid.skill_sync_mode = me.skill_sync_mode;
        if let Some(info) = &me.session {
            if info.family_id.is_some() {
                valid.family_id = info.family_id.clone();
            }
            if info.device_label.is_some() {
                valid.device_label = info.device_label.clone();
            }
        }
        let _ = save_account_session(dev_override, &valid);

        DeviceLoginCheckResult::Active {
            me: Box::new(me),
            session: Box::new(valid),
        }
    }

    pub async fn fetch_me(&self, access_token: &str) -> Result<MeResponse, AccountError> {
        let url = self.endpoint("/api/v1/ensemble/me")?;
        let resp = self
            .http
            .get(url)
            .bearer_auth(access_token)
            .send()
            .await
            .map_err(|e| AccountError::Network(format!("Failed fetching account profile: {}", e)))?;
        let status = resp.status();
        let bytes = read_bounded(resp).await?;
        if status == StatusCode::UNAUTHORIZED {
            return Err(AccountError::Unauthorized(extract_error_message(
                &bytes, status,
            )));
        }
        if !status.is_success() {
            return Err(AccountError::Network(extract_error_message(&bytes, status)));
        }
        serde_json::from_slice(&bytes)
            .map_err(|e| AccountError::Network(format!("Invalid profile JSON: {}", e)))
    }

    pub async fn fetch_synced_skills(
        &self,
        access_token: &str,
    ) -> Result<SyncedSkillsStateDto, AccountError> {
        let url = self.endpoint("/api/v1/ensemble/skills-sync")?;
        let resp = self
            .http
            .get(url)
            .bearer_auth(access_token)
            .send()
            .await
            .map_err(|e| AccountError::Network(format!("Failed fetching synced skills: {}", e)))?;
        let status = resp.status();
        let bytes = read_bounded(resp).await?;
        if status == StatusCode::UNAUTHORIZED {
            return Err(AccountError::Unauthorized(extract_error_message(
                &bytes, status,
            )));
        }
        if !status.is_success() {
            return Err(AccountError::Network(extract_error_message(&bytes, status)));
        }
        serde_json::from_slice(&bytes)
            .map_err(|e| AccountError::Network(format!("Invalid synced skills JSON: {}", e)))
    }

    pub async fn update_skill_sync_mode(
        &self,
        access_token: &str,
        mode: SkillSyncMode,
    ) -> Result<SyncedSkillsStateDto, AccountError> {
        let url = self.endpoint("/api/v1/ensemble/skills-sync")?;
        let resp = self
            .http
            .put(url)
            .bearer_auth(access_token)
            .json(&WireSyncModeBody {
                sync_mode: mode.as_str(),
            })
            .send()
            .await
            .map_err(|e| AccountError::Network(format!("Failed updating sync mode: {}", e)))?;
        let status = resp.status();
        let bytes = read_bounded(resp).await?;
        if !status.is_success() {
            return Err(AccountError::Network(extract_error_message(&bytes, status)));
        }
        serde_json::from_slice(&bytes)
            .map_err(|e| AccountError::Network(format!("Invalid sync mode JSON: {}", e)))
    }

    pub async fn record_downloaded_skills(
        &self,
        access_token: &str,
        skills: &[SyncedSkillUploadItem],
        device_label: &str,
    ) -> Result<SyncedSkillsStateDto, AccountError> {
        let url = self.endpoint("/api/v1/ensemble/skills-sync")?;
        let resp = self
            .http
            .post(url)
            .bearer_auth(access_token)
            .json(&WireUploadSkillsBody {
                skills,
                device_label,
            })
            .send()
            .await
            .map_err(|e| AccountError::Network(format!("Failed recording synced skills: {}", e)))?;
        let status = resp.status();
        let bytes = read_bounded(resp).await?;
        if !status.is_success() {
            return Err(AccountError::Network(extract_error_message(&bytes, status)));
        }
        serde_json::from_slice(&bytes)
            .map_err(|e| AccountError::Network(format!("Invalid synced skills JSON: {}", e)))
    }

    pub async fn remove_synced_skill(
        &self,
        access_token: &str,
        skill_key: Option<&str>,
        clear_all: bool,
    ) -> Result<SyncedSkillsStateDto, AccountError> {
        let mut url = self.endpoint("/api/v1/ensemble/skills-sync")?;
        if clear_all {
            url.query_pairs_mut().append_pair("clear_all", "true");
        } else if let Some(key) = skill_key {
            url.query_pairs_mut().append_pair("skill_key", key);
        } else {
            return Err(AccountError::Validation(
                "Provide a skill key or clear_all=true.".to_string(),
            ));
        }

        let resp = self
            .http
            .delete(url)
            .bearer_auth(access_token)
            .send()
            .await
            .map_err(|e| AccountError::Network(format!("Failed removing synced skill: {}", e)))?;
        let status = resp.status();
        let bytes = read_bounded(resp).await?;
        if !status.is_success() {
            return Err(AccountError::Network(extract_error_message(&bytes, status)));
        }
        serde_json::from_slice(&bytes)
            .map_err(|e| AccountError::Network(format!("Invalid synced skills JSON: {}", e)))
    }

    pub async fn solve_altcha(&self, mode: &str) -> Result<String, AccountError> {
        fetch_and_solve_altcha(&self.http, &self.base_url, mode)
            .await
            .map_err(AccountError::Network)
    }

    pub async fn post_authenticated_comment(
        &self,
        access_token: &str,
        target_type: &str,
        target_id: &str,
        author: &str,
        tag: &str,
        markdown: &str,
    ) -> Result<Vec<MarketplaceCommentDto>, AccountError> {
        let clean_type = target_type.trim().to_ascii_lowercase();
        if !is_valid_comment_target_type(&clean_type) {
            return Err(AccountError::Validation("Invalid comment target type.".to_string()));
        }
        let clean_id = normalize_comment_target_id(target_id)
            .ok_or_else(|| AccountError::Validation("Invalid comment target ID.".to_string()))?;
        let checked = validate_and_sanitize_comment(author, tag, markdown)
            .map_err(AccountError::Validation)?;
        let altcha_payload = self.solve_altcha("silent").await?;

        let url = self.endpoint("/api/comments")?;
        let resp = self
            .http
            .post(url)
            .bearer_auth(access_token)
            .json(&WirePostCommentBody {
                target_type: &clean_type,
                target_id: &clean_id,
                author: &checked.author,
                tag: &checked.tag,
                markdown: &checked.markdown,
                altcha_payload: &altcha_payload,
            })
            .send()
            .await
            .map_err(|e| AccountError::Network(format!("Failed posting comment: {}", e)))?;

        let status = resp.status();
        let bytes = read_bounded(resp).await?;
        if !status.is_success() && status != StatusCode::CREATED {
            return Err(AccountError::Network(extract_error_message(&bytes, status)));
        }
        let env: WireCommentsEnvelope = serde_json::from_slice(&bytes)
            .map_err(|e| AccountError::Network(format!("Invalid comments JSON: {}", e)))?;
        Ok(env.comments.into_iter().map(sanitize_comment).collect())
    }

    pub async fn edit_authenticated_comment(
        &self,
        access_token: &str,
        id: &str,
        target_type: &str,
        target_id: &str,
        markdown: &str,
    ) -> Result<Vec<MarketplaceCommentDto>, AccountError> {
        let clean_comment_id = id.trim();
        if clean_comment_id.is_empty() {
            return Err(AccountError::Validation("Comment ID is required.".to_string()));
        }
        let clean_type = target_type.trim().to_ascii_lowercase();
        if !is_valid_comment_target_type(&clean_type) {
            return Err(AccountError::Validation("Invalid comment target type.".to_string()));
        }
        let clean_target_id = normalize_comment_target_id(target_id)
            .ok_or_else(|| AccountError::Validation("Invalid comment target ID.".to_string()))?;
        let checked = validate_and_sanitize_comment("member", "", markdown)
            .map_err(AccountError::Validation)?;
        let altcha_payload = self.solve_altcha("silent").await?;

        let url = self.endpoint("/api/comments")?;
        let resp = self
            .http
            .patch(url)
            .bearer_auth(access_token)
            .json(&WireEditCommentBody {
                id: clean_comment_id,
                target_type: &clean_type,
                target_id: &clean_target_id,
                markdown: &checked.markdown,
                altcha_payload: &altcha_payload,
            })
            .send()
            .await
            .map_err(|e| AccountError::Network(format!("Failed editing comment: {}", e)))?;

        let status = resp.status();
        let bytes = read_bounded(resp).await?;
        if !status.is_success() {
            return Err(AccountError::Network(extract_error_message(&bytes, status)));
        }
        let env: WireCommentsEnvelope = serde_json::from_slice(&bytes)
            .map_err(|e| AccountError::Network(format!("Invalid comments JSON: {}", e)))?;
        Ok(env.comments.into_iter().map(sanitize_comment).collect())
    }

    pub async fn delete_authenticated_comment(
        &self,
        access_token: &str,
        id: &str,
    ) -> Result<Vec<MarketplaceCommentDto>, AccountError> {
        let clean_comment_id = id.trim();
        if clean_comment_id.is_empty() {
            return Err(AccountError::Validation("Comment ID is required.".to_string()));
        }
        let mut url = self.endpoint("/api/comments")?;
        url.query_pairs_mut().append_pair("id", clean_comment_id);

        let resp = self
            .http
            .delete(url)
            .bearer_auth(access_token)
            .send()
            .await
            .map_err(|e| AccountError::Network(format!("Failed deleting comment: {}", e)))?;

        let status = resp.status();
        let bytes = read_bounded(resp).await?;
        if !status.is_success() {
            return Err(AccountError::Network(extract_error_message(&bytes, status)));
        }
        let env: WireCommentsEnvelope = serde_json::from_slice(&bytes)
            .map_err(|e| AccountError::Network(format!("Invalid comments JSON: {}", e)))?;
        Ok(env.comments.into_iter().map(sanitize_comment).collect())
    }

    pub async fn submit_authenticated_report(
        &self,
        access_token: &str,
        target_type: &str,
        target_handle: &str,
        target_ref_id: &str,
        reason: &str,
        details: &str,
    ) -> Result<(), AccountError> {
        let clean_type = target_type.trim().to_ascii_lowercase();
        if !matches!(clean_type.as_str(), "user" | "comment" | "plugin" | "skill") {
            return Err(AccountError::Validation("Invalid report target type.".to_string()));
        }
        let clean_handle = target_handle.trim().trim_start_matches('@');
        if clean_handle.is_empty() {
            return Err(AccountError::Validation(
                "A target handle or account is required.".to_string(),
            ));
        }
        let clean_reason = reason.trim().to_ascii_lowercase();
        if !matches!(
            clean_reason.as_str(),
            "spam" | "harassment" | "profanity" | "malicious_code" | "impersonation" | "other"
        ) {
            return Err(AccountError::Validation("Select a valid report reason.".to_string()));
        }
        let clean_details = details.trim();
        let detail_len = clean_details.chars().count();
        if !(10..=1000).contains(&detail_len) {
            return Err(AccountError::Validation(
                "Please include 10 to 1,000 characters explaining the issue.".to_string(),
            ));
        }
        let altcha_payload = self.solve_altcha("silent").await?;

        let url = self.endpoint("/api/reports")?;
        let resp = self
            .http
            .post(url)
            .bearer_auth(access_token)
            .json(&WireReportBody {
                target_type: &clean_type,
                target_handle: clean_handle,
                target_ref_id: target_ref_id.trim(),
                reason: &clean_reason,
                details: clean_details,
                altcha_payload: &altcha_payload,
            })
            .send()
            .await
            .map_err(|e| AccountError::Network(format!("Failed submitting report: {}", e)))?;

        let status = resp.status();
        let bytes = read_bounded(resp).await?;
        if !status.is_success() && status != StatusCode::CREATED {
            return Err(AccountError::Network(extract_error_message(&bytes, status)));
        }
        Ok(())
    }
}

pub fn unconfirmed_revocation(status_code: Option<u16>) -> RevocationOutcome {
    RevocationOutcome {
        confirmed: false,
        status_code,
        warning: Some(UNCONFIRMED_REVOCATION_WARNING.to_string()),
    }
}

pub fn count_missing_synced_skills(
    synced: &[SyncedSkillRecordDto],
    local_keys: &std::collections::BTreeSet<String>,
) -> usize {
    synced
        .iter()
        .filter(|s| {
            let key = format!(
                "{}/{}",
                s.author.trim().to_ascii_lowercase(),
                s.slug.trim().to_ascii_lowercase()
            );
            !local_keys.contains(&key)
        })
        .count()
}
