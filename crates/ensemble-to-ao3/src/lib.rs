#![forbid(unsafe_code)]
//! Direct Archive of Our Own (AO3) chapter upload engine (Beta).
//!
//! Security model:
//! - Isolated encrypted cookie vault (`<config>/ao3_direct_upload/cookies.vault`) keyed by a
//!   random per-install `vault.key` stored with owner-only file permissions.
//! - HTTPS-only requests locked strictly to `archiveofourown.org`.
//! - Distinct Cloudflare challenge/block, rate-limit, and maintenance classification.
//! - Strict pre-flight verification requiring exact work title, matching author ownership,
//!   and matching chapter structure before any chapter POST or PATCH executes.

pub mod client;
pub mod cloudflare;
pub mod cookie_store;
pub mod error;
pub mod parser;
pub mod url;
pub mod verify;

pub use client::Ao3DirectClient;
pub use cloudflare::classify_http_response;
pub use cookie_store::{Ao3CookieStore, Ao3StoredCookie, Ao3UploadMode, Ao3VaultStatus};
pub use error::{Ao3ErrorKind, Ao3UploadError, ChapterStructureDiff};
pub use parser::{
    parse_chapter_form, parse_logged_in_user, parse_submission_outcome, parse_work_snapshot,
    Ao3AuthorIdentity, Ao3ChapterFormFields, Ao3RemoteChapter, Ao3RemoteWorkSnapshot,
    Ao3SubmissionOutcome,
};
pub use url::{is_allowed_ao3_cookie_domain, is_ao3_https_url, parse_ao3_work_url, ParsedAo3WorkUrl, AO3_ORIGIN};
pub use verify::{
    verify_upload_safety, Ao3VerificationReport, LocalChapterSnapshot, LocalProjectSnapshot,
    PlannedUploadAction, SafetyCheckItem,
};

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::{HeaderMap, HeaderValue};

    const SAMPLE_WORK_HTML: &str = r#"
    <!DOCTYPE html><html><body>
      <div id="header">
        <nav id="greeting" aria-label="User">
          <ul class="user navigation actions">
            <li><a href="/users/ensemble_mizp" class="dropdown-toggle">Hi, ensemble_mizp!</a></li>
            <li><a rel="nofollow" data-method="delete" href="/users/logout?return_to=%2F">Log Out</a></li>
          </ul>
        </nav>
      </div>
      <ul class="work navigation actions">
        <li class="add"><a href="/works/12345678/chapters/new">Add Chapter</a></li>
        <li class="edit"><a href="/works/12345678/edit">Edit</a></li>
      </ul>
      <dl class="work meta group">
        <dd class="fandom tags"><a class="tag" href="/tags/Original%20Work">Original Work</a></dd>
        <dd class="chapters">2/?</dd>
      </dl>
      <div id="workskin">
        <h2 class="title heading">Sample Test Work</h2>
        <h3 class="byline heading">
          <a rel="author" href="/users/ensemble_mizp/pseuds/ensemble_mizp">ensemble_mizp</a>,
          <a rel="author" href="/users/ensemble_mizp/pseuds/ensemble_pseud">ensemble_pseud (ensemble_mizp)</a>
        </h3>
      </div>
    </body></html>
    "#;

    const SAMPLE_NAV_HTML: &str = r#"
    <!DOCTYPE html><html><body>
      <div id="main">
        <h2 class="heading">Chapter Index for <a href="/works/12345678">Sample Test Work</a> by
          <a rel="author" href="/users/ensemble_mizp/pseuds/ensemble_mizp">ensemble_mizp</a>
        </h2>
        <ol class="chapter index group" role="navigation">
          <li><a href="/works/12345678/chapters/10000001">1. Chapter 1: Prologue</a> <span class="datetime">(2026-04-15)</span></li>
          <li><a href="/works/12345678/chapters/10000002">2. Chapter 2: Arrival</a> <span class="datetime">(2026-04-20)</span></li>
        </ol>
      </div>
    </body></html>
    "#;

    const SAMPLE_NEW_CHAPTER_FORM: &str = r#"
    <!DOCTYPE html><html><body>
      <div id="greeting">
        <a href="/users/ensemble_mizp" class="dropdown-toggle">Hi, ensemble_mizp!</a>
        <a href="/users/logout">Log Out</a>
      </div>
      <form id="new_chapter" class="new_chapter" action="/works/12345678/chapters" method="post">
        <input type="hidden" name="authenticity_token" value="tok_abc123" />
        <input type="text" name="chapter[title]" value="" />
        <input type="text" name="chapter[position]" value="3" />
        <input type="text" name="chapter[wip_length]" value="?" />
        <select name="chapter[published_at(3i)]"><option selected="selected" value="27">27</option></select>
        <select name="chapter[published_at(2i)]"><option selected="selected" value="12">December</option></select>
        <select name="chapter[published_at(1i)]"><option selected="selected" value="2026">2026</option></select>
        <select multiple="multiple" id="chapter_author_attributes_ids" name="chapter[author_attributes][ids][]">
          <option selected="selected" value="10001">ensemble_mizp</option>
          <option value="10002">ensemble_pseud</option>
        </select>
        <textarea name="chapter[summary]"></textarea>
        <textarea name="chapter[notes]"></textarea>
        <textarea name="chapter[endnotes]"></textarea>
        <textarea id="content" name="chapter[content]"></textarea>
        <input type="submit" name="save_button" value="Save Draft" />
        <input type="submit" name="preview_button" value="Preview" />
        <input type="submit" name="post_without_preview_button" value="Post" />
      </form>
    </body></html>
    "#;

    #[test]
    fn url_validator_accepts_existing_works_and_rejects_unsafe_urls() {
        let ok = parse_ao3_work_url("https://archiveofourown.org/works/12345678/chapters/10000001?view_full_work=true").unwrap();
        assert_eq!(ok.work_id, 12345678);
        assert_eq!(ok.canonical_url, "https://archiveofourown.org/works/12345678");

        assert!(parse_ao3_work_url("https://archiveofourown.org/works/new").is_err());
        assert!(parse_ao3_work_url("http://archiveofourown.org/works/12345678").is_err());
        assert!(parse_ao3_work_url("https://example.com/works/12345678").is_err());
        assert!(parse_ao3_work_url("https://user:pass@archiveofourown.org/works/12345678").is_err());
        assert!(parse_ao3_work_url("https://archiveofourown.org:8443/works/12345678").is_err());
        assert!(parse_ao3_work_url("").is_err());
    }

    #[test]
    fn cloudflare_classifier_separates_normal_ao3_from_challenges_blocks_and_rate_limits() {
        let mut normal_headers = HeaderMap::new();
        normal_headers.insert("server", HeaderValue::from_static("cloudflare"));
        normal_headers.insert("cf-ray", HeaderValue::from_static("abc123-SIN"));
        normal_headers.insert("x-aooo-debug1", HeaderValue::from_static("Archive Unicorn"));
        assert!(classify_http_response(200, &normal_headers, "https://archiveofourown.org/works/12345678", SAMPLE_WORK_HTML).is_ok());

        let mut challenge_headers = normal_headers.clone();
        challenge_headers.insert("cf-mitigated", HeaderValue::from_static("challenge"));
        let err = classify_http_response(403, &challenge_headers, "https://archiveofourown.org/", "<html>Just a moment...</html>").unwrap_err();
        assert_eq!(err.kind(), Ao3ErrorKind::CloudflareChallenge);
        assert_eq!(err.cf_ray(), Some("abc123-SIN"));

        let err_block = classify_http_response(403, &normal_headers, "https://archiveofourown.org/", "Error code: 1020 Access denied").unwrap_err();
        assert_eq!(err_block.kind(), Ao3ErrorKind::CloudflareBlocked);

        let mut rl_headers = HeaderMap::new();
        rl_headers.insert("retry-after", HeaderValue::from_static("120"));
        let err_rl = classify_http_response(429, &rl_headers, "https://archiveofourown.org/", "Retry later").unwrap_err();
        assert_eq!(err_rl.kind(), Ao3ErrorKind::RateLimited);
        assert_eq!(err_rl.retry_after_secs(), Some(120));

        let err_sess = classify_http_response(200, &normal_headers, "https://archiveofourown.org/users/login", "<form></form>").unwrap_err();
        assert_eq!(err_sess.kind(), Ao3ErrorKind::SessionExpired);
    }

    #[test]
    fn encrypted_cookie_vault_filters_domains_persists_mode_and_clears_cleanly() {
        let dir = std::env::temp_dir().join(format!("ensemble_ao3_vault_test_{}", rand::random::<u32>()));
        let store = Ao3CookieStore::open_in_dir(dir.clone());
        assert_eq!(store.upload_mode(), Ao3UploadMode::Draft);

        let cookies = vec![
            Ao3StoredCookie {
                name: "_otwarchive_session".into(),
                value: "secret_ao3_val".into(),
                domain: ".archiveofourown.org".into(),
                path: "/".into(),
                secure: true,
                http_only: true,
                expires_at: None,
            },
            Ao3StoredCookie {
                name: "evil".into(),
                value: "leak".into(),
                domain: "evil.example".into(),
                path: "/".into(),
                secure: true,
                http_only: false,
                expires_at: None,
            },
        ];

        let st = store.save_cookies(cookies, "ensemble_mizp".into(), vec!["ensemble_pseud".into()]).unwrap();
        assert!(st.authenticated);
        assert_eq!(st.cookie_count, 1);
        assert!(st.has_session_cookie);
        let hdr = store.cookie_header_for_ao3().unwrap();
        assert_eq!(hdr, "_otwarchive_session=secret_ao3_val");

        let disk_bytes = std::fs::read(dir.join("cookies.vault")).unwrap();
        let disk_text = String::from_utf8_lossy(&disk_bytes);
        assert!(!disk_text.contains("secret_ao3_val"), "Vault file must be encrypted");

        // Auth metadata cache must answer status instantly without storing any cookie values.
        let (cached_st, needs_decrypt) = store.cached_status();
        assert!(!needs_decrypt);
        assert!(cached_st.authenticated);
        assert_eq!(cached_st.username, "ensemble_mizp");
        assert_eq!(cached_st.cookie_count, 1);
        let meta_text = std::fs::read_to_string(dir.join("auth_meta.json")).unwrap();
        assert!(!meta_text.contains("secret_ao3_val"), "auth_meta.json must never cache cookie values");
        assert!(!meta_text.contains("_otwarchive_session"), "auth_meta.json must never cache cookie names");

        store.set_upload_mode(Ao3UploadMode::Ask).unwrap();
        assert_eq!(store.upload_mode(), Ao3UploadMode::Ask);

        let cleared = store.clear_auth().unwrap();
        assert!(!cleared.authenticated);
        assert_eq!(cleared.cookie_count, 0);
        assert_eq!(cleared.upload_mode, Ao3UploadMode::Ask);
        assert!(!dir.join("auth_meta.json").exists());
        assert!(store.cookie_header_for_ao3().is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parser_and_safety_verifier_enforce_exact_author_work_and_chapter_structure() {
        assert_eq!(parse_logged_in_user(SAMPLE_WORK_HTML).as_deref(), Some("ensemble_mizp"));
        let snapshot = parse_work_snapshot(12345678, SAMPLE_WORK_HTML, SAMPLE_NAV_HTML, None);
        assert_eq!(snapshot.title, "Sample Test Work");
        assert_eq!(snapshot.authors.len(), 2);
        assert_eq!(snapshot.chapters.len(), 2);
        assert!(snapshot.can_edit);

        let form = parse_chapter_form(SAMPLE_NEW_CHAPTER_FORM).unwrap();
        assert_eq!(form.action, "/works/12345678/chapters");
        assert_eq!(form.authenticity_token, "tok_abc123");
        assert_eq!(form.author_ids, vec!["10001"]);
        assert!(form.has_save_draft_button);
        assert!(form.has_post_button);

        // 1. Valid append of Chapter 3.
        let local_ok = LocalProjectSnapshot {
            ao3_work_url: "https://archiveofourown.org/works/12345678".into(),
            title: "Sample Test Work".into(),
            author: "ensemble_pseud".into(),
            fandoms: vec!["Original Work".into()],
            chapters: vec![
                LocalChapterSnapshot { index: 0, title: "Chapter 1: Prologue".into(), html: "<p>1</p>".into() },
                LocalChapterSnapshot { index: 1, title: "Chapter 2: Arrival".into(), html: "<p>2</p>".into() },
                LocalChapterSnapshot { index: 2, title: "Chapter 3: Lantern Rite".into(), html: "<p>3</p>".into() },
            ],
            target_chapter_index: 2,
        };
        let report_ok = verify_upload_safety(&local_ok, "ensemble_mizp", &snapshot).unwrap();
        assert!(report_ok.ok);
        assert!(matches!(
            report_ok.planned_action,
            Some(PlannedUploadAction::AppendNewChapter { position: 3, chapter_index: 2, .. })
        ));

        // 2. Different signed-in author rejected.
        let report_bad_author = verify_upload_safety(&local_ok, "imposter_user", &snapshot).unwrap();
        assert!(!report_bad_author.ok);
        assert!(report_bad_author.blocking_error.unwrap_or_default().contains("Author mismatch"));

        // 3. Same author, different work title rejected.
        let mut local_bad_work = local_ok.clone();
        local_bad_work.title = "Totally Different Story".into();
        let report_bad_work = verify_upload_safety(&local_bad_work, "ensemble_mizp", &snapshot).unwrap();
        assert!(!report_bad_work.ok);
        assert!(report_bad_work.blocking_error.unwrap_or_default().contains("Work mismatch"));

        // 4. Extra remote chapter conflict rejected.
        let local_behind = LocalProjectSnapshot {
            chapters: vec![local_ok.chapters[0].clone()],
            target_chapter_index: 0,
            ..local_ok.clone()
        };
        let report_conflict = verify_upload_safety(&local_behind, "ensemble_mizp", &snapshot).unwrap();
        assert!(!report_conflict.ok);
        assert_eq!(report_conflict.conflicts.len(), 1);
        assert!(report_conflict.blocking_error.unwrap_or_default().contains("conflict"));

        // 5. Chapter title mismatch conflict rejected.
        let mut local_renamed = local_ok;
        local_renamed.chapters[1].title = "Chapter 2: Completely Renamed".into();
        let report_renamed = verify_upload_safety(&local_renamed, "ensemble_mizp", &snapshot).unwrap();
        assert!(!report_renamed.ok);
        assert_eq!(report_renamed.conflicts.len(), 1);
    }
}
