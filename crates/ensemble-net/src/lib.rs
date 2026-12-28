pub mod altcha;
pub mod client;
pub mod marketplace_comments;
pub mod parser;
pub mod plugin_fetcher;
pub mod session;
pub mod skill_fetcher;
pub mod types;
pub mod updater;
pub mod wrangling;

pub use altcha::{
    fetch_and_solve_altcha, solve_altcha_challenge, AltchaChallenge, MAX_ALTCHA_NUMBER,
};
pub use client::{Ao3AuthServer, Ao3Client};
pub use marketplace_comments::{
    fetch_marketplace_comments, fetch_marketplace_comments_bundle, is_valid_comment_target_type,
    neutralize_unsafe_markdown_links, normalize_comment_target_id, post_marketplace_comment,
    sanitize_comment_markdown, sanitize_single_line_text, strip_invisible_and_control,
    validate_and_sanitize_comment, MarketplaceCommentDto, MarketplaceCommentsBundle,
    SanitizedCommentInput, COMMENT_AUTHOR_MAX_LENGTH, COMMENT_AUTHOR_MIN_LENGTH,
    COMMENT_MAX_LENGTH, COMMENT_MIN_LENGTH, COMMENT_TAG_MAX_LENGTH,
};
pub use parser::Ao3Parser;
pub use plugin_fetcher::{
    check_github_official_ci, extract_er_files_from_zip,
    fetch_unverified_github_plugins_from_head, fetch_unverified_github_skills_from_head,
    fetch_verified_github_plugin_release, parse_github_repo_shorthand, parse_sha256sums,
    resolve_github_head_commit, workflow_contains_official_ci, CiVerificationStatus,
    FetchedPluginFile, PluginReleaseManifest, VerifiedPluginRelease, OFFICIAL_PLUGIN_CI_NEEDLE,
    OFFICIAL_SKILL_CI_NEEDLE,
};
pub use session::Ao3Session;
pub use skill_fetcher::{
    check_portal_health, compute_pack_content_sha256, compute_sha256_hex,
    extract_skills_from_zip_bytes, fetch_feed_json, fetch_repo_skills_zip_in_memory,
    fetch_sealed_bundle_manifest, fetch_single_skill_markdown, parse_github_repo_url,
    parse_info_refs_sealed_release_tags, parse_info_refs_sealed_tag_for_commit,
    parse_info_refs_specific_sealed_tag, parse_sealed_release_tag, parse_skill_source_input,
    probe_github_sealed_release, probe_github_sealed_tag_for_commit,
    probe_github_specific_sealed_tag, validate_commit_sha, validate_loopback_dev_url,
    validate_sealed_bundle_manifest, verify_pack_against_sealed_manifest,
    verify_single_skill_against_sealed_manifest, ExtractedZipSkills, FeedFetchResult,
    FetchedSingleSkill, GithubRepoTarget, MarketplaceEndpointsConfig, PortalHealthDto,
    ResolvedSealedRelease, SealedBundleManifest, SealedBundleSkillEntry,
    SealedReleaseDiscoveryError, SealedReleaseTag, SkillSourceTarget, DEFAULT_CATALOG_FALLBACK_URL,
    DEFAULT_CATALOG_PRIMARY_URL, DEFAULT_REVOCATIONS_FALLBACK_URL,
    DEFAULT_REVOCATIONS_PRIMARY_URL, DEFAULT_WEB_PORTAL_URL, ENV_CATALOG_URL, ENV_REVOCATIONS_URL,
    ENV_WEB_URL,
};
pub use types::{
    Ao3ChapterContent, Ao3FullWork, Ao3ImageEmbed, Ao3Pseud, Ao3WorkSkin, Ao3WorkSummary,
};
pub use updater::{ReleaseInfo, UpdateChecker};
