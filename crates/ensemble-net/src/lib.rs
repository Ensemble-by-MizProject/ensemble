pub mod client;
pub mod marketplace_comments;
pub mod parser;
pub mod session;
pub mod skill_fetcher;
pub mod types;
pub mod updater;

pub use client::{Ao3AuthServer, Ao3Client};
pub use marketplace_comments::{
    fetch_marketplace_comments, is_valid_comment_target_type, neutralize_unsafe_markdown_links,
    normalize_comment_target_id, post_marketplace_comment, sanitize_comment_markdown,
    sanitize_single_line_text, strip_invisible_and_control, validate_and_sanitize_comment,
    MarketplaceCommentDto, SanitizedCommentInput, COMMENT_AUTHOR_MAX_LENGTH,
    COMMENT_AUTHOR_MIN_LENGTH, COMMENT_MAX_LENGTH, COMMENT_MIN_LENGTH, COMMENT_TAG_MAX_LENGTH,
};
pub use parser::Ao3Parser;
pub use session::Ao3Session;
pub use skill_fetcher::{
    check_portal_health, compute_sha256_hex, extract_skills_from_zip_bytes, fetch_feed_json,
    fetch_repo_skills_zip_in_memory, fetch_single_skill_markdown, parse_github_repo_url,
    parse_info_refs_main_xor_origin, parse_skill_source_input, probe_github_branch,
    validate_commit_sha, validate_loopback_dev_url, BranchDiscoveryError, ExtractedZipSkills,
    FeedFetchResult, FetchedSingleSkill, GithubRepoTarget, MarketplaceEndpointsConfig,
    PortalHealthDto, ResolvedGitBranch, SkillSourceTarget, DEFAULT_CATALOG_FALLBACK_URL,
    DEFAULT_CATALOG_PRIMARY_URL, DEFAULT_REVOCATIONS_FALLBACK_URL,
    DEFAULT_REVOCATIONS_PRIMARY_URL, DEFAULT_WEB_PORTAL_URL, ENV_CATALOG_URL, ENV_REVOCATIONS_URL,
    ENV_WEB_URL,
};
pub use types::{
    Ao3ChapterContent, Ao3FullWork, Ao3ImageEmbed, Ao3Pseud, Ao3WorkSkin, Ao3WorkSummary,
};
pub use updater::{ReleaseInfo, UpdateChecker};
