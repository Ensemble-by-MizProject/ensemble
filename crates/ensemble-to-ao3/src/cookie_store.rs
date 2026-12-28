use crate::error::Ao3UploadError;
use crate::url::is_allowed_ao3_cookie_domain;
use chrono::Utc;
use ensemble_core::fs_secure::write_private_file;
use ensemble_core::{AesCipher, AppPaths};
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

const VAULT_DIR_NAME: &str = "ao3_direct_upload";
const VAULT_KEY_FILE: &str = "vault.key";
const VAULT_DATA_FILE: &str = "cookies.vault";
const AUTH_META_FILE: &str = "auth_meta.json";
const PREFS_FILE: &str = "prefs.json";
const KEY_BYTES_LEN: usize = 32;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Ao3UploadMode {
    #[default]
    Draft,
    Ask,
    Publish,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Ao3StoredCookie {
    pub name: String,
    pub value: String,
    pub domain: String,
    #[serde(default = "default_root_path")]
    pub path: String,
    #[serde(default = "default_true")]
    pub secure: bool,
    #[serde(default)]
    pub http_only: bool,
    #[serde(default)]
    pub expires_at: Option<i64>,
}

fn default_root_path() -> String {
    "/".to_string()
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Ao3CookieVaultState {
    username: String,
    pseuds: Vec<String>,
    cookies: Vec<Ao3StoredCookie>,
    captured_at: Option<String>,
    last_verified_at: Option<String>,
}

/// Non-secret auth summary cached separately from `cookies.vault` so UI status checks
/// stay instant without decrypting the PBKDF2-protected cookie vault or caching any cookie values.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Ao3AuthMetaCache {
    authenticated: bool,
    username: String,
    pseuds: Vec<String>,
    cookie_count: usize,
    has_session_cookie: bool,
    has_cf_clearance: bool,
    captured_at: Option<String>,
    last_verified_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Ao3UploadPrefs {
    #[serde(default)]
    upload_mode: Ao3UploadMode,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Ao3VaultStatus {
    pub authenticated: bool,
    pub username: String,
    pub pseuds: Vec<String>,
    pub cookie_count: usize,
    pub has_session_cookie: bool,
    pub has_cf_clearance: bool,
    pub captured_at: Option<String>,
    pub last_verified_at: Option<String>,
    pub upload_mode: Ao3UploadMode,
    pub vault_encrypted: bool,
    pub vault_location: String,
}

/// Isolated encrypted cookie vault for direct AO3 uploads.
/// Stores a random 32-byte per-install key in `vault.key` (owner-only permissions) and
/// encrypts `cookies.vault` using `ensemble_core::AesCipher` (AES-256-CBC + HMAC-SHA256,
/// 600,000 PBKDF2-SHA256 iterations). Non-secret status metadata is cached in `auth_meta.json`
/// without storing any cookie values or names.
#[derive(Debug, Clone)]
pub struct Ao3CookieStore {
    dir: PathBuf,
}

impl Ao3CookieStore {
    pub fn open_default() -> Self {
        Self {
            dir: AppPaths::app_config_dir().join(VAULT_DIR_NAME),
        }
    }

    pub fn open_in_dir(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn key_path(&self) -> PathBuf {
        self.dir.join(VAULT_KEY_FILE)
    }

    fn vault_path(&self) -> PathBuf {
        self.dir.join(VAULT_DATA_FILE)
    }

    fn auth_meta_path(&self) -> PathBuf {
        self.dir.join(AUTH_META_FILE)
    }

    fn prefs_path(&self) -> PathBuf {
        self.dir.join(PREFS_FILE)
    }

    fn load_or_create_key(&self) -> Result<Vec<u8>, Ao3UploadError> {
        let kp = self.key_path();
        if kp.exists() {
            let bytes = fs::read(&kp)
                .map_err(|e| Ao3UploadError::Storage(format!("Could not read vault key: {}", e)))?;
            if bytes.len() == KEY_BYTES_LEN {
                return Ok(bytes);
            }
        }
        let mut key = vec![0u8; KEY_BYTES_LEN];
        OsRng.fill_bytes(&mut key);
        write_private_file(&kp, &key)
            .map_err(|e| Ao3UploadError::Storage(format!("Could not create vault key: {}", e)))?;
        Ok(key)
    }

    fn load_prefs(&self) -> Ao3UploadPrefs {
        let path = self.prefs_path();
        if let Ok(bytes) = fs::read(&path) {
            if let Ok(prefs) = serde_json::from_slice::<Ao3UploadPrefs>(&bytes) {
                return prefs;
            }
        }
        Ao3UploadPrefs::default()
    }

    fn save_prefs(&self, prefs: &Ao3UploadPrefs) -> Result<(), Ao3UploadError> {
        let json = serde_json::to_vec_pretty(prefs).map_err(|e| {
            Ao3UploadError::Storage(format!("Failed to serialize upload preferences: {}", e))
        })?;
        write_private_file(&self.prefs_path(), &json).map_err(|e| {
            Ao3UploadError::Storage(format!("Failed to save upload preferences: {}", e))
        })
    }

    fn load_auth_meta(&self) -> Option<Ao3AuthMetaCache> {
        let path = self.auth_meta_path();
        if !path.exists() {
            return None;
        }
        let bytes = fs::read(&path).ok()?;
        serde_json::from_slice::<Ao3AuthMetaCache>(&bytes).ok()
    }

    fn save_auth_meta(&self, meta: &Ao3AuthMetaCache) -> Result<(), Ao3UploadError> {
        let json = serde_json::to_vec_pretty(meta).map_err(|e| {
            Ao3UploadError::Storage(format!("Failed to serialize auth metadata cache: {}", e))
        })?;
        write_private_file(&self.auth_meta_path(), &json).map_err(|e| {
            Ao3UploadError::Storage(format!("Failed to write auth metadata cache: {}", e))
        })
    }

    fn meta_from_vault_state(state: &Ao3CookieVaultState) -> Ao3AuthMetaCache {
        let now = Utc::now().timestamp();
        let active: Vec<&Ao3StoredCookie> = state
            .cookies
            .iter()
            .filter(|c| c.expires_at.map(|exp| exp > now).unwrap_or(true))
            .collect();
        let has_session_cookie = active
            .iter()
            .any(|c| c.name == "_otwarchive_session" || c.name == "remember_user_token");
        let has_cf_clearance = active.iter().any(|c| c.name == "cf_clearance");
        Ao3AuthMetaCache {
            authenticated: !active.is_empty() && has_session_cookie,
            username: state.username.clone(),
            pseuds: state.pseuds.clone(),
            cookie_count: active.len(),
            has_session_cookie,
            has_cf_clearance,
            captured_at: state.captured_at.clone(),
            last_verified_at: state.last_verified_at.clone(),
        }
    }

    fn status_from_meta(&self, meta: Ao3AuthMetaCache, upload_mode: Ao3UploadMode) -> Ao3VaultStatus {
        Ao3VaultStatus {
            authenticated: meta.authenticated,
            username: meta.username,
            pseuds: meta.pseuds,
            cookie_count: meta.cookie_count,
            has_session_cookie: meta.has_session_cookie,
            has_cf_clearance: meta.has_cf_clearance,
            captured_at: meta.captured_at,
            last_verified_at: meta.last_verified_at,
            upload_mode,
            vault_encrypted: true,
            vault_location: self.vault_path().to_string_lossy().to_string(),
        }
    }

    fn load_vault_state(&self) -> Option<Ao3CookieVaultState> {
        let vp = self.vault_path();
        if !vp.exists() {
            return None;
        }
        let envelope = fs::read(&vp).ok()?;
        let key = fs::read(self.key_path()).ok()?;
        if key.len() != KEY_BYTES_LEN {
            return None;
        }
        let plaintext = AesCipher::decrypt_envelope(&envelope, &key).ok()?;
        serde_json::from_slice::<Ao3CookieVaultState>(&plaintext).ok()
    }

    fn save_vault_state(&self, state: &Ao3CookieVaultState) -> Result<Ao3AuthMetaCache, Ao3UploadError> {
        let key = self.load_or_create_key()?;
        let json = serde_json::to_vec(state)
            .map_err(|e| Ao3UploadError::Storage(format!("Failed to encode cookie vault: {}", e)))?;
        let encrypted = AesCipher::encrypt_envelope(&json, &key)
            .map_err(|e| Ao3UploadError::Storage(format!("Failed to encrypt cookie vault: {}", e)))?;
        write_private_file(&self.vault_path(), &encrypted)
            .map_err(|e| Ao3UploadError::Storage(format!("Failed to write cookie vault: {}", e)))?;
        let meta = Self::meta_from_vault_state(state);
        let _ = self.save_auth_meta(&meta);
        Ok(meta)
    }

    pub fn upload_mode(&self) -> Ao3UploadMode {
        self.load_prefs().upload_mode
    }

    /// Updates upload mode in `prefs.json` without decrypting `cookies.vault`.
    pub fn set_upload_mode(&self, mode: Ao3UploadMode) -> Result<Ao3VaultStatus, Ao3UploadError> {
        let mut prefs = self.load_prefs();
        prefs.upload_mode = mode;
        self.save_prefs(&prefs)?;
        Ok(self.cached_status().0)
    }

    /// Fast non-decrypting status check backed by `auth_meta.json` and `prefs.json`.
    /// Returns `(status, needs_decrypt)`. `needs_decrypt` is `true` only when an encrypted
    /// `cookies.vault` exists on disk without a corresponding `auth_meta.json` cache yet.
    pub fn cached_status(&self) -> (Ao3VaultStatus, bool) {
        let upload_mode = self.load_prefs().upload_mode;
        if !self.vault_path().exists() {
            return (
                self.status_from_meta(Ao3AuthMetaCache::default(), upload_mode),
                false,
            );
        }
        if let Some(meta) = self.load_auth_meta() {
            return (self.status_from_meta(meta, upload_mode), false);
        }
        (
            self.status_from_meta(Ao3AuthMetaCache::default(), upload_mode),
            true,
        )
    }

    /// Decrypts `cookies.vault` (CPU-intensive PBKDF2, call from `spawn_blocking`),
    /// refreshes `auth_meta.json` without caching any cookie values, and returns status.
    pub fn unlock_and_sync_status(&self) -> Ao3VaultStatus {
        let upload_mode = self.load_prefs().upload_mode;
        match self.load_vault_state() {
            Some(state) => {
                let meta = Self::meta_from_vault_state(&state);
                let _ = self.save_auth_meta(&meta);
                self.status_from_meta(meta, upload_mode)
            }
            None => self.status_from_meta(Ao3AuthMetaCache::default(), upload_mode),
        }
    }

    /// Saves only cookies belonging to `archiveofourown.org` (or `.archiveofourown.org`).
    /// Drops any unrelated domain cookies and rejects empty cookie sets.
    pub fn save_cookies(
        &self,
        raw_cookies: Vec<Ao3StoredCookie>,
        username: String,
        pseuds: Vec<String>,
    ) -> Result<Ao3VaultStatus, Ao3UploadError> {
        let now = Utc::now().timestamp();
        let filtered: Vec<Ao3StoredCookie> = raw_cookies
            .into_iter()
            .filter(|c| {
                !c.name.trim().is_empty()
                    && !c.value.trim().is_empty()
                    && !c.name.contains(['\r', '\n', ';', '='])
                    && !c.value.contains(['\r', '\n', ';'])
                    && is_allowed_ao3_cookie_domain(&c.domain)
                    && c.expires_at.map(|exp| exp > now).unwrap_or(true)
            })
            .collect();

        if filtered.is_empty() {
            return Err(Ao3UploadError::NotAuthenticated(
                "No valid archiveofourown.org cookies were found. Sign in to AO3 in the built-in browser first.".to_string(),
            ));
        }

        let stamp = Utc::now().to_rfc3339();
        let state = Ao3CookieVaultState {
            username: username.trim().to_string(),
            pseuds: pseuds
                .into_iter()
                .map(|p| p.trim().to_string())
                .filter(|p| !p.is_empty())
                .collect(),
            cookies: filtered,
            captured_at: Some(stamp.clone()),
            last_verified_at: if username.trim().is_empty() {
                None
            } else {
                Some(stamp)
            },
        };
        let meta = self.save_vault_state(&state)?;
        Ok(self.status_from_meta(meta, self.load_prefs().upload_mode))
    }

    /// Updates verified username/pseuds/timestamp in the non-secret `auth_meta.json` cache
    /// without re-running PBKDF2 encryption on `cookies.vault` (cookies remain untouched in vault).
    pub fn update_verified_identity(
        &self,
        username: String,
        pseuds: Vec<String>,
    ) -> Result<Ao3VaultStatus, Ao3UploadError> {
        if !self.vault_path().exists() {
            return Err(Ao3UploadError::NotAuthenticated(
                "No saved AO3 direct-upload session exists.".to_string(),
            ));
        }
        let mut meta = match self.load_auth_meta() {
            Some(m) => m,
            None => match self.load_vault_state() {
                Some(state) => Self::meta_from_vault_state(&state),
                None => {
                    return Err(Ao3UploadError::NotAuthenticated(
                        "No saved AO3 direct-upload session exists.".to_string(),
                    ));
                }
            },
        };
        meta.username = username.trim().to_string();
        if !pseuds.is_empty() {
            meta.pseuds = pseuds
                .into_iter()
                .map(|p| p.trim().to_string())
                .filter(|p| !p.is_empty())
                .collect();
        }
        meta.last_verified_at = Some(Utc::now().to_rfc3339());
        self.save_auth_meta(&meta)?;
        Ok(self.status_from_meta(meta, self.load_prefs().upload_mode))
    }

    pub fn cookie_header_for_ao3(&self) -> Result<String, Ao3UploadError> {
        let state = self.load_vault_state().ok_or_else(|| {
            Ao3UploadError::NotAuthenticated(
                "Not signed in to AO3 Direct Upload. Open Settings > AO3 Direct Upload to sign in via the built-in browser.".to_string(),
            )
        })?;
        // Keep non-secret auth_meta.json synchronized whenever the vault is unlocked.
        let _ = self.save_auth_meta(&Self::meta_from_vault_state(&state));

        let now = Utc::now().timestamp();
        let pairs: Vec<String> = state
            .cookies
            .iter()
            .filter(|c| {
                is_allowed_ao3_cookie_domain(&c.domain)
                    && c.expires_at.map(|exp| exp > now).unwrap_or(true)
            })
            .map(|c| format!("{}={}", c.name, c.value))
            .collect();
        if pairs.is_empty() {
            return Err(Ao3UploadError::SessionExpired(
                "Stored AO3 cookies have expired. Sign in again via the built-in AO3 browser.".to_string(),
            ));
        }
        Ok(pairs.join("; "))
    }

    pub fn status(&self) -> Ao3VaultStatus {
        let (cached, needs_decrypt) = self.cached_status();
        if needs_decrypt {
            self.unlock_and_sync_status()
        } else {
            cached
        }
    }

    /// Removes the encrypted cookie vault, key, and auth metadata cache while preserving upload mode.
    pub fn clear_auth(&self) -> Result<Ao3VaultStatus, Ao3UploadError> {
        for target in [self.vault_path(), self.key_path(), self.auth_meta_path()] {
            if target.exists() {
                if let Ok(meta) = fs::metadata(&target) {
                    let len = meta.len().min(65536) as usize;
                    if len > 0 {
                        let _ = fs::write(&target, vec![0u8; len]);
                    }
                }
                fs::remove_file(&target).map_err(|e| {
                    Ao3UploadError::Storage(format!("Could not remove stored AO3 vault file: {}", e))
                })?;
            }
        }
        Ok(self.cached_status().0)
    }
}
