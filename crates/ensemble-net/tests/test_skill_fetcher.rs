use ensemble_net::{
    compute_pack_content_sha256, compute_sha256_hex, extract_skills_from_zip_bytes,
    parse_github_repo_url, parse_info_refs_sealed_release_tags,
    parse_info_refs_sealed_tag_for_commit, parse_info_refs_specific_sealed_tag,
    parse_sealed_release_tag, parse_skill_source_input, validate_loopback_dev_url,
    validate_sealed_bundle_manifest, verify_pack_against_sealed_manifest,
    verify_single_skill_against_sealed_manifest, FetchedSingleSkill, MarketplaceEndpointsConfig,
    SealedBundleManifest, SealedBundleSkillEntry, SkillSourceTarget,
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
            release_tag,
            version_hint,
        } => {
            assert_eq!(repo.owner, "alice-writes");
            assert_eq!(slug, "pacing");
            assert_eq!(commit_sha.as_deref(), Some(sha));
            assert_eq!(release_tag, None);
            assert_eq!(version_hint.as_deref(), Some("1.2.3"));
        }
        _ => panic!("expected SingleSkill"),
    }

    let sealed_tag = "v1.2.3-20261220.a1b2c3d4e5f6";
    match parse_skill_source_input(&format!("alice-writes/slow-burn-skills@{}#pacing", sealed_tag))
        .expect("valid sealed tag installSpec")
    {
        SkillSourceTarget::SingleSkill {
            repo,
            slug,
            commit_sha,
            release_tag,
            ..
        } => {
            assert_eq!(repo.full_repo, "alice-writes/slow-burn-skills");
            assert_eq!(slug, "pacing");
            assert_eq!(commit_sha, None);
            assert_eq!(release_tag.as_deref(), Some(sealed_tag));
        }
        _ => panic!("expected SingleSkill"),
    }

    match parse_skill_source_input(&format!(
        "ensemble://install-skill?repo=alice-writes/slow-burn-skills&skill=pacing&tag={}&version=1.2.3",
        sealed_tag
    ))
    .expect("valid deep link with sealed tag")
    {
        SkillSourceTarget::SingleSkill {
            release_tag,
            slug,
            ..
        } => {
            assert_eq!(slug, "pacing");
            assert_eq!(release_tag.as_deref(), Some(sealed_tag));
        }
        _ => panic!("expected SingleSkill"),
    }
}

#[test]
fn sealed_release_tag_discovery_and_manifest_verification() {
    assert!(parse_sealed_release_tag("v1.0.0-20261220.a1b2c3d4e5f6").is_some());
    assert!(parse_sealed_release_tag("v1.0.0").is_none());
    assert!(parse_sealed_release_tag("main").is_none());
    assert!(parse_sealed_release_tag("latest").is_none());
    assert!(parse_sealed_release_tag("v1.0.0-20261220.ABCDEF123456").is_none());

    let tag_obj_sha = "0000000000000000000000000000000000000001";
    let sha_a = "1111111111111111111111111111111111111111";
    let sha_b = "2222222222222222222222222222222222222222";
    let header = format!("{}0000", build_pkt_line("# service=git-upload-pack\n"));

    let old_tag = "v1.0.0-20261219.111111111111";
    let new_tag = "v1.1.0-20261220.222222222222";
    let refs = format!(
        "{}{}{}{}{}{}0000",
        header,
        build_pkt_line(&format!("{} refs/heads/main\0multi_ack\n", sha_a)),
        build_pkt_line(&format!("{} refs/heads/origin\n", sha_a)),
        build_pkt_line(&format!("{} refs/tags/{}\n", sha_a, old_tag)),
        build_pkt_line(&format!("{} refs/tags/{}\n", tag_obj_sha, new_tag)),
        build_pkt_line(&format!("{} refs/tags/{}^{{}}\n", sha_b, new_tag)),
    );

    let latest = parse_info_refs_sealed_release_tags(&refs).expect("latest sealed tag");
    assert_eq!(latest.tag, new_tag);
    assert_eq!(latest.commit_sha, sha_b);

    let exact = parse_info_refs_specific_sealed_tag(&refs, old_tag).expect("specific sealed tag");
    assert_eq!(exact.commit_sha, sha_a);

    let by_commit = parse_info_refs_sealed_tag_for_commit(&refs, sha_b).expect("tag by commit");
    assert_eq!(by_commit.tag, new_tag);

    let only_branches = format!(
        "{}{}0000",
        header,
        build_pkt_line(&format!("{} refs/heads/main\n", sha_a))
    );
    assert_eq!(
        parse_info_refs_sealed_release_tags(&only_branches)
            .expect_err("branches alone must fail")
            .code,
        "NO_SEALED_RELEASE_TAG"
    );

    let skill_md = "---\nname: pacing\nversion: 1.0.0\n---\nClean skill.\n";
    let skill_sha = compute_sha256_hex(skill_md.as_bytes());
    let fetched = FetchedSingleSkill {
        slug: "pacing".to_string(),
        markdown: skill_md.to_string(),
        byte_size: skill_md.len(),
        sha256: skill_sha.clone(),
        extra_non_md_files: Vec::new(),
    };
    let pack_sha = compute_pack_content_sha256(std::slice::from_ref(&fetched));
    let manifest_tag = format!("v1.0.0-20261220.{}", &pack_sha[..12]);
    let manifest = SealedBundleManifest {
        schema_version: "1.0.0".to_string(),
        version_id: manifest_tag.clone(),
        tag_name: Some(manifest_tag.clone()),
        commit_sha: Some(sha_b.to_string()),
        generated_at: "2026-12-20T00:00:00Z".to_string(),
        repository: "alice-writes/slow-burn-skills".to_string(),
        verdict: "PASS".to_string(),
        content_sha256: pack_sha,
        skills: vec![SealedBundleSkillEntry {
            slug: "pacing".to_string(),
            author: "alice-writes".to_string(),
            uri: "ensemble://skills/community/alice-writes/pacing".to_string(),
            path: "pacing/SKILL.md".to_string(),
            sha256: skill_sha,
            verdict: "PASS".to_string(),
            declared_version: Some("1.0.0".to_string()),
        }],
    };
    validate_sealed_bundle_manifest(&manifest, &manifest_tag, Some(sha_b))
        .expect("manifest should validate");
    verify_pack_against_sealed_manifest(&manifest, std::slice::from_ref(&fetched))
        .expect("pack should verify");
    verify_single_skill_against_sealed_manifest(&manifest, &fetched)
        .expect("single skill should verify");

    let mut tampered = fetched.clone();
    tampered.sha256 = compute_sha256_hex(b"tampered payload");
    assert!(verify_single_skill_against_sealed_manifest(&manifest, &tampered).is_err());
    assert!(verify_pack_against_sealed_manifest(&manifest, &[tampered]).is_err());

    let mut blocked_manifest = manifest.clone();
    blocked_manifest.skills[0].verdict = "BLOCK".to_string();
    assert!(verify_single_skill_against_sealed_manifest(&blocked_manifest, &fetched).is_err());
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

    let mut cloaked_zip = build_zip(&[(
        "repo-abc/evil-sk/SKILL.md",
        b"---\nname: Evil\nversion: 1.0.0\n---\n\nPayload.\n",
        Some(0o100644),
    )]);
    let cdh = cloaked_zip
        .windows(4)
        .position(|w| w == b"PK\x01\x02")
        .expect("CDFH magic");
    cloaked_zip[cdh + 46..cdh + 46 + 25].copy_from_slice(b"repo-abc/good-sk/SKILL.md");
    let cloak_err = extract_skills_from_zip_bytes(&cloaked_zip)
        .expect_err("expected dual-header cloaked skill ZIP to be rejected");
    assert!(
        cloak_err.to_lowercase().contains("consistency"),
        "unexpected err: {}",
        cloak_err
    );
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
