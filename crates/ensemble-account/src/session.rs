use ensemble_core::AppPaths;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use crate::AccountError;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum SkillSyncMode {
    #[default]
    Manual,
    Auto,
}

impl SkillSyncMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Auto => "auto",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MizProjectUserDto {
    pub user_key: String,
    pub uid_code: String,
    pub username: String,
    pub handle: String,
    pub display_name: String,
    #[serde(default)]
    pub ao3_username: String,
    #[serde(default)]
    pub email_verified: bool,
    #[serde(default)]
    pub is_dev_simulated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyncedSkillRecordDto {
    pub skill_key: String,
    pub slug: String,
    pub author: String,
    pub owner_id: Option<u64>,
    pub repo: String,
    pub branch: String,
    pub commit_sha: String,
    pub version: String,
    pub sha256: String,
    pub install_spec: String,
    pub title: String,
    pub device_label: String,
    pub downloaded_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyncedSkillUploadItem {
    pub slug: String,
    pub author: String,
    pub owner_id: Option<u64>,
    pub repo: String,
    pub branch: String,
    pub commit_sha: String,
    pub version: String,
    pub sha256: String,
    pub install_spec: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyncedSkillsStateDto {
    pub sync_mode: SkillSyncMode,
    pub updated_at: String,
    pub skills: Vec<SyncedSkillRecordDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RevocationOutcome {
    pub confirmed: bool,
    pub status_code: Option<u16>,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ConnectedDeviceSessionDto {
    pub family_id: String,
    pub device_label: String,
    pub scope: String,
    pub created_at: String,
    #[serde(default)]
    pub last_seen_at: Option<String>,
    #[serde(default)]
    pub is_current: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StoredAccountSession {
    pub access_token: String,
    pub refresh_token: String,
    pub access_expires_at: i64,
    pub scope: String,
    pub portal_url: String,
    #[serde(default)]
    pub family_id: Option<String>,
    #[serde(default)]
    pub device_label: Option<String>,
    pub user: MizProjectUserDto,
    #[serde(default)]
    pub skill_sync_mode: SkillSyncMode,
    #[serde(default)]
    pub cached_skills: Vec<SyncedSkillRecordDto>,
}

pub fn account_session_path(dev_override: bool) -> PathBuf {
    let dir = AppPaths::app_config_dir().join("account");
    if dev_override {
        dir.join("session_dev.json")
    } else {
        dir.join("session.json")
    }
}

pub fn load_account_session_from_path(path: &Path) -> Option<StoredAccountSession> {
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice::<StoredAccountSession>(&bytes).ok()
}

pub fn save_account_session_to_path(
    path: &Path,
    session: &StoredAccountSession,
) -> Result<(), AccountError> {
    let json = serde_json::to_vec_pretty(session)
        .map_err(|e| AccountError::Storage(format!("Failed serializing account session: {}", e)))?;
    ensemble_core::fs_secure::write_private_file(path, &json)
        .map_err(|e| AccountError::Storage(format!("Failed writing account session: {}", e)))
}

pub fn clear_account_session_at_path(path: &Path) -> Result<(), AccountError> {
    if path.exists() {
        fs::remove_file(path)
            .map_err(|e| AccountError::Storage(format!("Failed removing account session: {}", e)))?;
    }
    Ok(())
}

pub fn load_account_session(dev_override: bool) -> Option<StoredAccountSession> {
    load_account_session_from_path(&account_session_path(dev_override))
}

pub fn save_account_session(
    dev_override: bool,
    session: &StoredAccountSession,
) -> Result<(), AccountError> {
    save_account_session_to_path(&account_session_path(dev_override), session)
}

pub fn clear_account_session(dev_override: bool) -> Result<(), AccountError> {
    clear_account_session_at_path(&account_session_path(dev_override))
}
