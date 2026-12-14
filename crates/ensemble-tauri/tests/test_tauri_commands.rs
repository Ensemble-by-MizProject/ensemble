use ensemble_tauri_lib::commands::html::{generate_image_embed_html, lint_html};
use ensemble_tauri_lib::commands::system::get_help_topics;
use ensemble_tauri_lib::commands::theme::{get_theme_state, set_theme};
use ensemble_theme::ThemeManager;

#[test]
fn html_lint_maps_byte_offsets_to_one_based_line_and_col() {
    let html = "<p>Hello</p>\n<p style=\"color:red\">World</p>\n<script>alert(1)</script>";
    let res = lint_html(html.to_string()).expect("lint_html should succeed");
    assert_eq!(res.error_count, 2); // <script> open + close tags
    assert_eq!(res.warning_count, 1);

    let style_issue = res
        .issues
        .iter()
        .find(|i| i.severity == "warning")
        .expect("expected inline style warning");
    assert_eq!(style_issue.line, 2);
    assert_eq!(style_issue.col, 4);

    let script_issue = res
        .issues
        .iter()
        .find(|i| i.severity == "error")
        .expect("expected script error");
    assert_eq!(script_issue.line, 3);
    assert_eq!(script_issue.col, 1);
}

#[test]
fn image_embed_validates_scheme_and_escapes_alt_text() {
    let err = generate_image_embed_html(
        "javascript:alert(1)".to_string(),
        "bad".to_string(),
        None,
        None,
    );
    assert!(err.is_err());

    let ok = generate_image_embed_html(
        "https://example.org/cover.png".to_string(),
        "\"Harbor\" & Rain".to_string(),
        Some(640),
        None,
    )
    .expect("valid https URL should succeed");

    assert!(ok.contains("src=\"https://example.org/cover.png\""));
    assert!(ok.contains("alt=\"&quot;Harbor&quot; &amp; Rain\""));
    assert!(ok.contains("width=\"640\""));
}

#[test]
fn theme_tokens_map_reversi_and_paper_light_accurately() {
    let original = ThemeManager::instance().current_theme();

    let reversi = set_theme("reversi".to_string()).expect("reversi theme should apply");
    assert_eq!(reversi.tokens.theme_attribute, "reversi");
    assert_eq!(reversi.tokens.surface_base, "#141213");
    assert_eq!(reversi.tokens.accent_text, "#f07a7a");

    let light = set_theme("paper-light".to_string()).expect("paper-light theme should apply");
    assert_eq!(light.tokens.theme_attribute, "paper-light");
    assert_eq!(light.tokens.surface_base, "#faf7f4");
    assert_eq!(light.tokens.accent_text, "#990000");

    let darker = set_theme("darker".to_string()).expect("darker theme should apply");
    assert_eq!(darker.tokens.theme_attribute, "darker");
    assert_eq!(darker.tokens.surface_base, "#000000");

    // Restore prior global theme setting
    let restore = match original {
        ensemble_theme::AppTheme::Light => "paper-light",
        ensemble_theme::AppTheme::Darker => "darker",
        ensemble_theme::AppTheme::Dark => "dark",
        ensemble_theme::AppTheme::Ao3Reversi => "reversi",
    };
    let _ = set_theme(restore.to_string());
    assert!(get_theme_state().is_ok());
}

#[test]
fn help_topics_contain_no_em_dashes_or_unicode_emoji() {
    let topics = get_help_topics().expect("get_help_topics should succeed");
    assert!(!topics.is_empty());
    for topic in topics {
        assert!(!topic.title.contains('\u{2014}'));
        assert!(!topic.summary.contains('\u{2014}'));
        assert!(!topic.content_html.contains('\u{2014}'));
        assert!(topic.icon.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
    }
}

#[test]
fn capabilities_contain_no_remote_or_ao3_browser_grants() {
    let cap_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("capabilities");
    let entries = std::fs::read_dir(&cap_dir).expect("read capabilities dir");
    let mut checked = 0usize;
    for entry in entries {
        let entry = entry.expect("dir entry");
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        checked += 1;
        let raw = std::fs::read_to_string(&path).expect("read capability file");
        let parsed: serde_json::Value = serde_json::from_str(&raw).expect("parse capability json");
        assert!(
            parsed.get("remote").is_none(),
            "Capability {} must never declare remote URLs",
            path.display()
        );
        if let Some(wins) = parsed.get("windows").and_then(|v| v.as_array()) {
            assert!(
                !wins.iter().any(|w| w.as_str() == Some("ao3-browser")),
                "Capability {} must not grant IPC access to ao3-browser",
                path.display()
            );
        }
        if let Some(wvs) = parsed.get("webviews").and_then(|v| v.as_array()) {
            assert!(
                !wvs.iter().any(|w| w.as_str() == Some("ao3-browser")),
                "Capability {} must not grant IPC access to ao3-browser webview",
                path.display()
            );
        }
    }
    assert!(checked >= 1);
}

#[test]
fn help_html_escapes_hostile_strings() {
    let escaped = ensemble_tauri_lib::commands::system::escape_html(
        r#"/tmp/<img src=x onerror="alert('xss')">&test"#,
    );
    assert!(!escaped.contains('<'));
    assert!(!escaped.contains('>'));
    assert!(!escaped.contains('"'));
    assert!(escaped.contains("&lt;img"));
    assert!(escaped.contains("&amp;test"));
}

#[test]
fn ao3_browser_navigation_restricts_to_ao3_https() {
    use ensemble_tauri_lib::commands::net::is_allowed_ao3_navigation;
    use url::Url;

    for ok in [
        "about:blank",
        "https://archiveofourown.org/",
        "https://archiveofourown.org/works/12345?view_full_work=true",
        "https://media.archiveofourown.org/static/banner.png",
    ] {
        let parsed = Url::parse(ok).expect("parse ok url");
        assert!(is_allowed_ao3_navigation(&parsed), "expected {} to be allowed", ok);
    }

    for blocked in [
        "http://archiveofourown.org/",
        "https://evil-archiveofourown.org/",
        "https://example.com/",
        "file:///etc/passwd",
        "javascript:alert(1)",
        "data:text/html,<h1>x</h1>",
    ] {
        let parsed = Url::parse(blocked).expect("parse blocked url");
        assert!(
            !is_allowed_ao3_navigation(&parsed),
            "expected {} to be blocked",
            blocked
        );
    }
}

#[test]
fn path_guard_enforces_approved_scopes_and_extensions() {
    use ensemble_tauri_lib::path_guard::{
        validate_plugin_file_path, validate_project_open_path, validate_project_save_path,
        ApprovedPathStore,
    };

    let tmp = std::env::temp_dir().join(format!("ensemble_pg_test_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp).expect("mkdir");
    let proj_file = tmp.join("story.ao3proj");
    std::fs::write(&proj_file, b"stub").expect("write proj");
    let plugin_file = tmp.join("sample.er");
    std::fs::write(&plugin_file, b"x = 1\n").expect("write er");
    let bad_ext = tmp.join("notes.txt");
    std::fs::write(&bad_ext, b"secret").expect("write txt");

    let empty_store = ApprovedPathStore::default();
    assert!(
        validate_project_open_path(&proj_file.to_string_lossy(), &empty_store, &[], None).is_err(),
        "unapproved project path must fail"
    );
    assert!(
        validate_plugin_file_path(&plugin_file.to_string_lossy(), &empty_store).is_err(),
        "unapproved plugin path must fail"
    );
    assert!(
        validate_project_save_path(&tmp.join("out.txt").to_string_lossy(), &empty_store, None)
            .is_err(),
        "non-.ao3proj save target must fail"
    );

    let mut approved = ApprovedPathStore::default();
    approved.approve_project_open(&proj_file);
    approved.approve_plugin_file(&plugin_file);
    approved.approve_project_save(&tmp.join("saved.ao3proj"));

    assert!(validate_project_open_path(&proj_file.to_string_lossy(), &approved, &[], None).is_ok());
    assert!(validate_plugin_file_path(&plugin_file.to_string_lossy(), &approved).is_ok());
    assert!(
        validate_project_save_path(&tmp.join("saved.ao3proj").to_string_lossy(), &approved, None)
            .is_ok()
    );
    assert!(
        validate_plugin_file_path(&bad_ext.to_string_lossy(), &approved).is_err(),
        "wrong extension must always fail"
    );

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn single_instance_requires_auth_token_and_validates_open_target() {
    use ensemble_tauri_lib::single_instance::SingleInstanceManager;

    let runtime = SingleInstanceManager::runtime_dir();
    assert_ne!(
        std::path::PathBuf::from(&runtime),
        std::env::temp_dir(),
        "runtime_dir must not fall back directly to shared temp_dir"
    );

    assert!(
        SingleInstanceManager::authenticate_and_extract_command("RAISE", "secret123").is_none()
    );
    assert!(
        SingleInstanceManager::authenticate_and_extract_command("AUTH:wrong RAISE", "secret123")
            .is_none()
    );
    assert_eq!(
        SingleInstanceManager::authenticate_and_extract_command(
            "AUTH:secret123 RAISE",
            "secret123"
        ),
        Some("RAISE")
    );

    let tmp = std::env::temp_dir().join(format!("ensemble_si_test_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp).expect("mkdir");
    let valid_proj = tmp.join("work.ao3proj");
    let invalid_file = tmp.join("secret.txt");
    std::fs::write(&valid_proj, b"stub").expect("write proj");
    std::fs::write(&invalid_file, b"secret").expect("write txt");

    assert!(SingleInstanceManager::validate_open_file_argument(&valid_proj.to_string_lossy()).is_some());
    assert!(SingleInstanceManager::validate_open_file_argument(&invalid_file.to_string_lossy()).is_none());
    assert!(SingleInstanceManager::validate_open_file_argument("/nonexistent/story.ao3proj").is_none());

    let _ = std::fs::remove_dir_all(&tmp);
}
