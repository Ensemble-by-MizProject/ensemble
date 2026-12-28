use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use ensemble_core::{
    init_debug_system, log_message, set_aggressive_checks_alert_callback, Ao3Project, DiffUtil,
    RgbColor,
};
use ensemble_html::{Ao3HtmlSanitizer, CssLinter, HtmlFormatter, HtmlLinter, SpellChecker};

#[test]
fn test_editor_diagnostics_full_suite() {
    init_debug_system();

    // 1. Test HtmlFormatter auto-formatting & line breaks
    {
        let raw_one_liner = "<p>First paragraph here.</p><p>Second paragraph here.</p><blockquote>A quoted line.</blockquote><p>Final paragraph.</p>";
        let formatted = HtmlFormatter::format_html_source(raw_one_liner);
        assert!(formatted.contains("</p>\n\n<p>"));
        assert!(formatted.contains("</p>\n\n<blockquote>"));
        assert!(formatted.contains("</blockquote>\n\n<p>"));

        let para_ab = HtmlFormatter::format_html_source("<p>Para A</p><p>Para B</p>");
        assert!(para_ab.contains("</p>\n\n<p>"));

        // Test Linter diagnostics for disallowed AO3 tags & inline styles
        let unsafe_html = "<p style=\"color: red;\">Inline style</p><script>alert('bad');</script>";
        let report = HtmlLinter::lint_html(unsafe_html, 1);
        assert!(!report.issues.is_empty());
        assert!(report
            .issues
            .iter()
            .any(|i| i.message.contains("Inline style")));
        assert!(report
            .issues
            .iter()
            .any(|i| i.message.contains("<script>")));
        assert!(report.summary_text.contains("3 HTML issues detected"));
        assert!(report.summary_text.contains("2 errors, 1 warning"));
        assert!(report.details_html.to_lowercase().contains("inline style"));
        assert!(report.details_html.to_lowercase().contains("script"));

        // Test HTML Tag Path / Breadcrumbs calculation ("say the tags")
        let nested_html =
            "<div class=\"card-box\"><p>Hello <span class=\"speaker\">world</span></p></div>";
        let span_pos = nested_html.find("world").unwrap();
        let tag_path = HtmlFormatter::get_tag_path_at(nested_html, span_pos);
        assert_eq!(tag_path, vec!["div.card-box", "p", "span.speaker"]);
        let breadcrumbs = HtmlFormatter::format_tag_breadcrumbs(&tag_path);
        assert!(breadcrumbs.contains("<div.card-box> › <p> › <span.speaker>"));

        // Test Tag Insertion for tags rich text can't work out (span with class)
        let wrapped_span =
            HtmlFormatter::wrap_or_insert_tag("Dialogue snippet", "span", "speech", "");
        assert_eq!(wrapped_span, "<span class=\"speech\">Dialogue snippet</span>");

        // Test Alternative Copy for AO3 with live sanitization
        let dirty = "<p>Story text with <script>alert(1)</script> dangerous tag.</p>";
        let clean = Ao3HtmlSanitizer::sanitize(dirty);
        assert!(!clean.contains("<script>"));
        assert!(clean.contains("Story text with"));
    }

    // 2. Test CssLinter duplicate selector detection & issue card
    {
        let mut project = Ao3Project::new();
        project.chapters[0].html = "<p class=\"missing-hero\">Hello</p>".to_string();

        let sample_css = r#"#workskin .ichika {
    font-weight: bold;
}
#workskin .haruka {
    color: #e11d48;
}
#workskin .ichika {
    color: #3b82f6;
}
"#;
        let report = CssLinter::lint_css(sample_css, None);
        assert!(report.class_names.contains(&"ichika".to_string()));
        assert!(report.class_names.contains(&"haruka".to_string()));
        assert!(!report.issues.is_empty());
        assert!(report
            .issues
            .iter()
            .any(|i| i.message.contains("Duplicate selector") && i.message.contains(".ichika")));
        assert!(report.summary_text.contains("1 CSS issue"));
        assert!(report.details_html.contains("ichika"));

        // Test CSS unclosed brace / syntax error
        let broken_css = "#workskin .broken {\n    color: red;\n";
        let broken_report = CssLinter::lint_css(broken_css, None);
        assert!(!broken_report.issues.is_empty());
        assert!(broken_report
            .issues
            .iter()
            .any(|i| i.message.contains("Unclosed block") && i.is_error));

        // Ensure decimals inside property values (e.g. 0.4 in rgba) never trigger duplicate '.4' warnings
        let decimal_css = r#"#workskin .geo {
    text-shadow: 0 0 5px rgba(227, 179, 66, 0.4);
}
#workskin .electro {
    text-shadow: 0 0 5px rgba(176, 143, 199, 0.4);
}
"#;
        let decimal_report = CssLinter::lint_css(decimal_css, None);
        assert!(
            decimal_report.issues.is_empty(),
            "Expected no issues on decimal values, got: {:?}",
            decimal_report.issues
        );

        // Descendant, element, pseudo-class, grouped, and @media selectors reusing a class
        // must never trigger false-positive duplicate selector warnings.
        let valid_reuse_css = r#"#workskin .letter {
    padding: 1em;
}
#workskin .letter .signoff {
    text-align: right;
}
#workskin .letter p {
    margin-bottom: 0.75em;
}
#workskin .letter:hover {
    border-color: #990000;
}
#workskin .letter::after {
    content: "";
}
#workskin .letter > span {
    font-weight: bold;
}
#workskin .letter, #workskin .note {
    font-family: Georgia, serif;
}
@media (max-width: 600px) {
    #workskin .letter {
        padding: 0.5em;
    }
}
"#;
        let reuse_report = CssLinter::lint_css(valid_reuse_css, None);
        assert!(
            reuse_report.issues.is_empty() && reuse_report.duplicates.is_empty(),
            "Expected zero false-positive duplicate warnings for valid selector reuse, got: {:?}",
            reuse_report.issues
        );
        assert!(reuse_report.class_names.contains(&"letter".to_string()));
        assert!(reuse_report.class_names.contains(&"signoff".to_string()));
        assert!(reuse_report.class_names.contains(&"note".to_string()));

        // Combinator/whitespace-equivalent selectors targeting the exact same rule ARE duplicates.
        let normalized_dup_css = r#"#workskin .a>.b {
    color: red;
}
#workskin .a >   .b {
    color: blue;
}
"#;
        let dup_report = CssLinter::lint_css(normalized_dup_css, None);
        assert_eq!(dup_report.duplicates, vec!["#workskin .a > .b".to_string()]);
        assert_eq!(dup_report.issues.len(), 1);
    }

    // 3. Test DiffUtil safe CSS extraction with hyphenated classes & warning throttling
    {
        let sample_css = r#"#workskin .school-sekai-box {
    background-color: #f8fafc;
    color: #0284c7;
}
.stage-sekai-box, .street-sekai-box {
    color: #e11d48;
}
.miku {
    color: #39c5bb;
}
#workskin .abyss-box:hover {
    color: #6366f1;
}
"#;

        let decl1 = DiffUtil::extract_css_class_declarations(sample_css, "school-sekai-box");
        assert!(decl1.contains("color: #0284c7"));
        assert!(decl1.contains("background-color: #f8fafc"));

        let col1 = DiffUtil::extract_css_color(sample_css, "school-sekai-box");
        assert_eq!(col1, RgbColor::from_css_str("#0284c7"));

        let col2 = DiffUtil::extract_css_color(sample_css, "stage-sekai-box");
        assert_eq!(col2, RgbColor::from_css_str("#e11d48"));

        let col3 = DiffUtil::extract_css_color(sample_css, "street-sekai-box");
        assert_eq!(col3, RgbColor::from_css_str("#e11d48"));

        let col4 = DiffUtil::extract_css_color(sample_css, "miku");
        assert_eq!(col4, RgbColor::from_css_str("#39c5bb"));

        let col5 = DiffUtil::extract_css_color(sample_css, "abyss-box");
        assert_eq!(col5, RgbColor::from_css_str("#6366f1"));

        let col_none = DiffUtil::extract_css_color(sample_css, "nonexistent-box");
        assert!(col_none.is_none());

        let col_cached = DiffUtil::extract_css_color(sample_css, "miku");
        assert_eq!(col_cached, col4);

        // Anti-spam warning throttling and aggressive check alert callback verification
        let alert_call_count = Arc::new(AtomicUsize::new(0));
        let alerted_suppressed_count = Arc::new(AtomicUsize::new(0));
        let acc_clone = Arc::clone(&alert_call_count);
        let asc_clone = Arc::clone(&alerted_suppressed_count);

        set_aggressive_checks_alert_callback(Some(Box::new(move |_msg, count| {
            acc_clone.fetch_add(1, Ordering::SeqCst);
            asc_clone.store(count, Ordering::SeqCst);
        })));

        for _ in 0..15 {
            log_message(
                "WARN",
                "default",
                "Simulated repeated regex warning spam test message",
            );
        }

        assert!(alert_call_count.load(Ordering::SeqCst) > 0);
        assert!(alerted_suppressed_count.load(Ordering::SeqCst) >= 5);
        set_aggressive_checks_alert_callback(None);
    }

    // 4. Test SpellChecker grammar checks
    {
        let grammar_issues =
            SpellChecker::check_grammar("It was the the best of times ,and hello,world.");
        assert!(grammar_issues.len() >= 3);
        assert!(grammar_issues
            .iter()
            .any(|r| r.message.contains("Repeated word")));
        assert!(grammar_issues
            .iter()
            .any(|r| r.message.contains("Unexpected space before punctuation")));
        assert!(grammar_issues
            .iter()
            .any(|r| r.message.contains("Missing space after punctuation")));
    }
}

#[test]
fn test_sanitizer_blocks_dangerous_url_schemes() {
    let malicious_samples = [
        r#"<p><a href="javascript:alert(1)">click</a></p>"#,
        r#"<p><a href="&#106;avascript:alert(1)">decimal</a></p>"#,
        r#"<p><a href="java&#x09;script:alert(1)">tab-hex</a></p>"#,
        r#"<p><a href="JavaScript&colon;alert(1)">named-colon</a></p>"#,
        r#"<p><a href="vbscript:msgbox(1)">vb</a></p>"#,
        r#"<p><a href="data:text/html,&lt;script&gt;alert(1)&lt;/script&gt;">data-link</a></p>"#,
        r#"<p><a href="//evil.example/phish">proto-rel</a></p>"#,
        r#"<p><a href="\\evil.example\share">backslash-rel</a></p>"#,
        r#"<p><img src="http://example.org/insecure.png" alt="http-img" /></p>"#,
        r#"<p><img src="javascript:alert(1)" alt="bad" /></p>"#,
        r#"<p><img src="data:image/svg+xml,&lt;svg onload=alert(1)&gt;" alt="svg-data" /></p>"#,
    ];

    for sample in malicious_samples {
        let res = Ao3HtmlSanitizer::sanitize_detailed(sample);
        let lower = res.clean_html.to_ascii_lowercase();
        assert!(
            !lower.contains("javascript:")
                && !lower.contains("vbscript:")
                && !lower.contains("data:")
                && !lower.contains("href=")
                && !lower.contains("src="),
            "Dangerous URL leaked in '{}': {}",
            sample,
            res.clean_html
        );
        assert!(res.was_modified, "Expected '{}' to be flagged modified", sample);
    }

    let safe_sample = r##"<p><a href="https://archiveofourown.org/works/1">AO3</a> <a href="mailto:author@example.com">Mail</a> <a href="#endnote-1">Note</a> <img src="https://example.org/cover.png" alt="Cover" /></p>"##;
    let safe_res = Ao3HtmlSanitizer::sanitize_detailed(safe_sample);
    assert!(safe_res.clean_html.contains(r#"href="https://archiveofourown.org/works/1""#));
    assert!(safe_res.clean_html.contains(r#"href="mailto:author@example.com""#));
    assert!(safe_res.clean_html.contains(r##"href="#endnote-1""##));
    assert!(safe_res.clean_html.contains(r#"src="https://example.org/cover.png""#));
}

#[test]
fn test_formatter_splits_single_line_ao3_chapter_and_is_idempotent() {
    let raw_single_line = r#"<p>Opening paragraph.</p><div class="letter"><p>Inside container.</p><p>Second line.</p></div><blockquote><p>Quoted block.</p></blockquote><ul><li>Item 1</li><li>Item 2</li></ul><hr /><p>Closing line.</p>"#;
    let formatted = HtmlFormatter::format_html_source(raw_single_line);
    assert!(
        formatted.lines().count() > 5,
        "Expected formatted HTML to span multiple lines, got:\n{}",
        formatted
    );
    assert!(formatted.contains("<div class=\"letter\">\n<p>Inside container.</p>"));
    assert!(formatted.contains("</p>\n</div>"));
    assert!(formatted.contains("<blockquote>\n<p>Quoted block.</p>\n</blockquote>"));
    assert!(formatted.contains("<ul>\n  <li>Item 1</li>\n  <li>Item 2</li>\n</ul>"));

    let formatted_twice = HtmlFormatter::format_html_source(&formatted);
    assert_eq!(formatted_twice, formatted, "HtmlFormatter should be idempotent");
}

#[test]
fn test_html_linter_accepts_html5_void_tags_and_catches_real_mismatches() {
    let shift_enter_html = "<p>Lorem Ipsum</p>\n\n<p>First line<br>Second line<br><br>Third line</p>\n\n<p>With self-closing<br />\nNext line</p>\n\n<hr>\n\n<p><img src=\"https://example.org/scene.png\" alt=\"a > b\"></p>";
    let clean_report = HtmlLinter::lint_html(shift_enter_html, 1);
    assert_eq!(
        clean_report.error_count, 0,
        "HTML5 void tags (<br>, <hr>, <img>) must not trigger syntax errors; got: {:?}",
        clean_report.issues
    );
    assert_eq!(clean_report.warning_count, 0);

    let mismatched = "<p>Hello <b>world</p>";
    let bad_report = HtmlLinter::lint_html(mismatched, 2);
    assert_eq!(bad_report.error_count, 1);
    assert!(bad_report
        .issues
        .iter()
        .any(|i| i.is_error && i.message.contains("Mismatched closing tag </p>: expected </b>")));

    let unclosed = "<p>Hello\n<p>Second</p>";
    let unclosed_report = HtmlLinter::lint_html(unclosed, 3);
    assert_eq!(unclosed_report.error_count, 1);
    assert!(unclosed_report
        .issues
        .iter()
        .any(|i| i.is_error && i.message.contains("Unclosed tag <p>")));

    let stray = "<p>Hello</p></div>";
    let stray_report = HtmlLinter::lint_html(stray, 4);
    assert_eq!(stray_report.error_count, 1);
    assert!(stray_report
        .issues
        .iter()
        .any(|i| i.is_error && i.message.contains("Unexpected closing tag </div>")));
}

#[test]
fn test_formatter_formats_br_line_breaks_idempotently_and_default_skin_has_no_indent() {
    let raw = "<p>Lorem Ipsum</p><p>First<br>Second<br><br>Third</p><p>Last</p>";
    let formatted = HtmlFormatter::format_html_source(raw);
    assert_eq!(
        formatted,
        "<p>Lorem Ipsum</p>\n\n<p>First<br />\nSecond<br />\n<br />\nThird</p>\n\n<p>Last</p>"
    );
    assert_eq!(
        HtmlFormatter::format_html_source(&formatted),
        formatted,
        "Formatting <br /> breaks must be idempotent"
    );

    let project = Ao3Project::new();
    assert!(
        !project.work_skin_css.contains("text-indent: 1.5em"),
        "Default work skin CSS must not indent paragraphs by default"
    );
}
