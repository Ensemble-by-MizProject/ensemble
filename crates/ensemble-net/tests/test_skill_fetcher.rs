use ensemble_net::{
    extract_skills_from_zip_bytes, parse_github_repo_url, parse_info_refs_main_xor_origin,
    parse_skill_source_input, validate_loopback_dev_url, MarketplaceEndpointsConfig,
    SkillSourceTarget,
};
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

fn build_pkt_line(payload: &str) -> String {
    format!("{:04x}{}", payload.len() + 4, payload)
}

fn build_zip(entries: &[(&str, &[u8], Option<u32>)]) -> Vec<u8> {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer = ZipWriter::new(&mut cursor);
        for (name, data, mode) in entries {
            let mut opts = SimpleFileOptions::default();
            if let Some(m) = mode {
                opts = opts.unix_permissions(*m);
            }
            writer.start_file(*name, opts).expect("start zip entry");
            writer.write_all(data).expect("write zip entry");
        }
        writer.finish().expect("finish zip");
    }
    cursor.into_inner()
}

#[test]
fn github_repo_url_and_source_spec_validation() {
    let ok = parse_github_repo_url("https://github.com/Alice-Writes/slow-burn-skills.git")
        .expect("valid repo url");
    assert_eq!(ok.owner, "alice-writes");
    assert_eq!(ok.repo, "slow-burn-skills");
    assert_eq!(ok.canonical_url, "https://github.com/alice-writes/slow-burn-skills");

    for bad in [
        "http://github.com/alice/repo",
        "https://evil.github.com/alice/repo",
        "https://user:pass@github.com/alice/repo",
        "https://github.com:8443/alice/repo",
        "https://github.com/alice/repo?tab=readme",
        "https://github.com/alice/repo#frag",
        "https://github.com/alice",
        "https://github.com/alice/repo/extra",
        "https://github.com/official/repo",
        "https://github.com/ensemble/repo",
        "https://github.com/community/repo",
        "https://github.com/local/repo",
    ] {
        assert!(parse_github_repo_url(bad).is_err(), "expected rejection: {}", bad);
    }

    let sha = "0123456789abcdef0123456789abcdef01234567";
    match parse_skill_source_input(&format!("alice-writes/slow-burn-skills@{}#pacing", sha))
        .expect("valid installSpec")
    {
        SkillSourceTarget::SingleSkill {
            repo,
            slug,
            commit_sha,
            ..
        } => {
            assert_eq!(repo.full_repo, "alice-writes/slow-burn-skills");
            assert_eq!(slug, "pacing");
            assert_eq!(commit_sha.as_deref(), Some(sha));
        }
        _ => panic!("expected SingleSkill"),
    }

    match parse_skill_source_input(&format!(
        "ensemble://install-skill?repo=alice-writes/slow-burn-skills&skill=pacing&sha={}&version=1.2.3",
        sha
    ))
    .expect("valid deep link")
    {
        SkillSourceTarget::SingleSkill {
            repo,
            slug,
            commit_sha,
            version_hint,
        } => {
            assert_eq!(repo.owner, "alice-writes");
            assert_eq!(slug, "pacing");
            assert_eq!(commit_sha.as_deref(), Some(sha));
            assert_eq!(version_hint.as_deref(), Some("1.2.3"));
        }
        _ => panic!("expected SingleSkill"),
    }
}

#[test]
fn info_refs_enforces_main_xor_origin() {
    let sha_a = "1111111111111111111111111111111111111111";
    let sha_b = "2222222222222222222222222222222222222222";
    let header = format!("{}0000", build_pkt_line("# service=git-upload-pack\n"));

    let only_main = format!(
        "{}{}0000",
        header,
        build_pkt_line(&format!("{} refs/heads/main\0multi_ack\n", sha_a))
    );
    let r = parse_info_refs_main_xor_origin(&only_main).expect("main should resolve");
    assert_eq!(r.branch, "main");
    assert_eq!(r.commit_sha, sha_a);

    let only_origin = format!(
        "{}{}0000",
        header,
        build_pkt_line(&format!("{} refs/heads/origin\n", sha_b))
    );
    let r = parse_info_refs_main_xor_origin(&only_origin).expect("origin should resolve");
    assert_eq!(r.branch, "origin");
    assert_eq!(r.commit_sha, sha_b);

    let dual = format!(
        "{}{}{}0000",
        header,
        build_pkt_line(&format!("{} refs/heads/main\n", sha_a)),
        build_pkt_line(&format!("{} refs/heads/origin\n", sha_b))
    );
    assert_eq!(
        parse_info_refs_main_xor_origin(&dual)
            .expect_err("dual branch must fail")
            .code,
        "AMBIGUOUS_DUAL_BRANCH"
    );

    let neither = format!(
        "{}{}0000",
        header,
        build_pkt_line(&format!("{} refs/heads/develop\n", sha_a))
    );
    assert_eq!(
        parse_info_refs_main_xor_origin(&neither)
            .expect_err("missing main/origin must fail")
            .code,
        "NO_SUPPORTED_BRANCH"
    );
}

#[test]
fn zip_extractor_allows_clean_skills_and_blocks_traversal_and_symlinks() {
    let clean_zip = build_zip(&[
        ("repo-abc/README.md", b"# ignored root readme", Some(0o100644)),
        (
            "repo-abc/slow-burn/SKILL.md",
            b"---\nname: Slow Burn\nversion: 1.0.0\n---\n\nPacing guide.\n",
            Some(0o100644),
        ),
        ("repo-abc/slow-burn/helper.txt", b"extra", Some(0o100644)),
    ]);
    let extracted = extract_skills_from_zip_bytes(&clean_zip).expect("clean zip should pass");
    assert_eq!(extracted.skills.len(), 1);
    assert_eq!(extracted.skills[0].slug, "slow-burn");
    assert_eq!(extracted.skills[0].extra_non_md_files, vec!["helper.txt".to_string()]);

    let traversal_zip = build_zip(&[("repo-abc/../evil/SKILL.md", b"bad", Some(0o100644))]);
    assert!(extract_skills_from_zip_bytes(&traversal_zip).is_err());

    let backslash_zip = build_zip(&[("repo-abc\\evil\\SKILL.md", b"bad", Some(0o100644))]);
    assert!(extract_skills_from_zip_bytes(&backslash_zip).is_err());

    let mut symlink_cursor = Cursor::new(Vec::new());
    {
        let mut writer = ZipWriter::new(&mut symlink_cursor);
        writer
            .add_symlink(
                "repo-abc/sym/SKILL.md",
                "/etc/passwd",
                SimpleFileOptions::default(),
            )
            .expect("add symlink");
        writer.finish().expect("finish symlink zip");
    }
    let symlink_zip = symlink_cursor.into_inner();
    assert!(extract_skills_from_zip_bytes(&symlink_zip).is_err());
}

#[test]
fn debug_loopback_override_validation_and_remote_scour_pause() {
    assert!(validate_loopback_dev_url("http://127.0.0.1:4100/catalog.json").is_ok());
    assert!(validate_loopback_dev_url("http://localhost:3000").is_ok());
    assert!(validate_loopback_dev_url("https://example.com/catalog.json").is_err());
    assert!(validate_loopback_dev_url("http://192.168.1.10:4100/catalog.json").is_err());
    assert!(validate_loopback_dev_url("http://127.0.0.1/catalog.json").is_err());
    assert!(validate_loopback_dev_url("http://user:pass@127.0.0.1:4100/x").is_err());

    let dev_cfg = MarketplaceEndpointsConfig::from_override_values(
        Some("http://127.0.0.1:4100/marketplace/fixtures/local-test/catalog.json"),
        Some("http://127.0.0.1:4100/vulnerability/fixtures/local-test/revocations.json"),
        Some("http://localhost:3000"),
    );
    assert!(dev_cfg.dev_override_active);
    assert!(dev_cfg.skip_remote_scouring);
    assert!(dev_cfg.catalog_overridden);
    assert!(dev_cfg.revocations_overridden);
    assert!(dev_cfg.web_overridden);

    let prod_cfg = MarketplaceEndpointsConfig::from_override_values(
        Some("https://evil.example/catalog.json"),
        None,
        None,
    );
    assert!(!prod_cfg.dev_override_active);
    assert!(!prod_cfg.skip_remote_scouring);
    assert!(!prod_cfg.catalog_overridden);
}
