//! Public MizProject Account OAuth 2.0 + PKCE client and downloaded-skills sync crate.
//! Contains zero embedded secrets or private operational endpoints.

pub mod client;
pub mod pkce;
pub mod session;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum AccountError {
    #[error("{0}")]
    Validation(String),

    #[error("{0}")]
    OAuth(String),

    #[error("{0}")]
    Unauthorized(String),

    #[error("{0}")]
    Network(String),

    #[error("{0}")]
    Storage(String),
}

pub use client::{
    count_missing_synced_skills, unconfirmed_revocation, validate_account_portal_url,
    DeviceLoginCheckResult, MeResponse, MeSessionInfo, MizProjectAccountClient,
    DEFAULT_ACCOUNT_SCOPES, ENSEMBLE_CLIENT_ID, UNCONFIRMED_REVOCATION_WARNING,
};
pub use pkce::{
    compute_s256_challenge, generate_pkce_bundle, parse_oauth_callback_request,
    LoopbackOAuthListener, OAuthCallbackResult, PkceBundle,
};
pub use session::{
    account_session_path, clear_account_session, clear_account_session_at_path,
    load_account_session, load_account_session_from_path, save_account_session,
    save_account_session_to_path, ConnectedDeviceSessionDto, MizProjectUserDto, RevocationOutcome,
    SkillSyncMode, StoredAccountSession, SyncedSkillRecordDto, SyncedSkillUploadItem,
    SyncedSkillsStateDto,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_s256_matches_expected_base64url_output() {
        let bundle = generate_pkce_bundle();
        assert!(bundle.code_verifier.len() >= 43);
        assert_eq!(
            compute_s256_challenge(&bundle.code_verifier),
            bundle.code_challenge
        );
        assert_eq!(bundle.state.len(), 32);
    }

    #[test]
    fn callback_parser_accepts_valid_state_and_rejects_mismatch() {
        let ok_req = "GET /auth/callback?code=miz_ac_12345&state=deadbeef HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n";
        let parsed = parse_oauth_callback_request(ok_req, "deadbeef");
        assert_eq!(
            parsed.ok(),
            Some(OAuthCallbackResult {
                code: "miz_ac_12345".to_string(),
                state: "deadbeef".to_string(),
            })
        );

        let bad_state = parse_oauth_callback_request(ok_req, "different");
        assert!(bad_state.is_err());

        let denied_req = "GET /auth/callback?error=access_denied&state=deadbeef HTTP/1.1\r\n\r\n";
        assert!(parse_oauth_callback_request(denied_req, "deadbeef").is_err());
    }

    #[test]
    fn portal_url_validator_enforces_https_unless_loopback_allowed() {
        assert!(validate_account_portal_url("https://mizproject.bluepearl394.workers.dev", false).is_ok());
        assert!(validate_account_portal_url("https://mizproject.org", false).is_ok());
        assert!(validate_account_portal_url("http://mizproject.bluepearl394.workers.dev", true).is_err());
        assert!(validate_account_portal_url("http://mizproject.org", true).is_err());
        assert!(validate_account_portal_url("http://127.0.0.1:3000", false).is_err());
        assert!(validate_account_portal_url("http://127.0.0.1:3000", true).is_ok());
        assert!(validate_account_portal_url("http://localhost:3001", true).is_ok());
    }

    #[test]
    fn session_round_trip_uses_private_file() {
        let dir = std::env::temp_dir().join(format!("ensemble_acct_test_{}", rand::random::<u32>()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("session_dev.json");

        let session = StoredAccountSession {
            access_token: "miz_at_test".to_string(),
            refresh_token: "miz_rt_test".to_string(),
            access_expires_at: 9999999999,
            scope: DEFAULT_ACCOUNT_SCOPES.to_string(),
            portal_url: "http://127.0.0.1:3000".to_string(),
            family_id: Some("fam-test-001".to_string()),
            device_label: Some("Ensemble Desktop Test".to_string()),
            user: MizProjectUserDto {
                user_key: "dev:tester".to_string(),
                uid_code: "MIZ-DEV".to_string(),
                username: "tester".to_string(),
                handle: "@tester".to_string(),
                display_name: "Tester".to_string(),
                ao3_username: String::new(),
                email_verified: true,
                is_dev_simulated: true,
            },
            skill_sync_mode: SkillSyncMode::Auto,
            cached_skills: Vec::new(),
        };

        assert!(save_account_session_to_path(&path, &session).is_ok());
        let loaded = load_account_session_from_path(&path);
        assert_eq!(loaded, Some(session));
        assert!(clear_account_session_at_path(&path).is_ok());
        assert_eq!(load_account_session_from_path(&path), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unconfirmed_revocation_sets_expected_warning_without_em_dashes() {
        let outcome = unconfirmed_revocation(Some(503));
        assert!(!outcome.confirmed);
        assert_eq!(outcome.status_code, Some(503));
        let warning = outcome.warning.as_deref().unwrap_or_default();
        assert!(warning.contains("signed out on this device"));
        assert!(warning.contains("MizProject Auth Service"));
        assert!(!warning.contains('\u{2014}'));
    }

    #[test]
    fn legacy_session_json_without_family_id_still_deserializes() {
        let legacy = r#"{
            "accessToken": "miz_at_legacy",
            "refreshToken": "miz_rt_legacy",
            "accessExpiresAt": 9999999999,
            "scope": "profile:read",
            "portalUrl": "https://mizproject.bluepearl394.workers.dev",
            "user": {
                "userKey": "auth:1",
                "uidCode": "MIZ-1",
                "username": "writer",
                "handle": "@writer",
                "displayName": "Writer"
            }
        }"#;
        let parsed: Result<StoredAccountSession, _> = serde_json::from_str(legacy);
        assert!(parsed.is_ok());
        if let Ok(sess) = parsed {
            assert_eq!(sess.family_id, None);
            assert_eq!(sess.device_label, None);
        }
    }
}
