pub mod activity;
pub mod bridge;
pub mod installer;
pub mod resources;
pub mod security;
pub mod server;
pub mod skill_security;
pub mod skills_bundle;
pub mod tools;
pub mod transport;
pub mod workspace;

pub use activity::{
    push_bounded_activity, AgentActivityEvent, AgentActivityType, MAX_ACTIVITY_EVENTS,
};
pub use bridge::McpBridge;
pub use installer::{AgentInstallResult, McpAgentInstaller};
pub use security::{
    ActiveGrantInfo, ApprovalBroker, ApprovalDecision, ApprovalPromptSpec, ApprovalRiskLevel,
    McpAccessMode, McpSecurityConfig, McpSecurityManager, PendingApprovalRequest,
    TEN_MINUTE_GRANT_DURATION,
};
pub use server::{
    EnsembleMcpService, McpAgentSession, McpHandler, McpServer, McpTestResult, DEFAULT_MCP_PORT,
};
pub use skill_security::{
    format_community_skill_uri, import_validated_community_skill, import_validated_skill,
    inspect_skill_file, parse_community_skill_uri, validate_skill_markdown, validate_skill_slug,
    SkillFindingSeverity, SkillImportResult, SkillSecurityFinding, SkillSecurityReport,
    COMMUNITY_SKILL_URI_PREFIX, MAX_SKILL_BYTES,
};
pub use skills_bundle::{
    compiled_legacy_guide_markdown, compiled_legacy_guide_markdown_for_root,
    extract_skills_to_root, list_available_skills, load_disabled_skill_uris,
    resolve_skill_for_mcp, set_skill_enabled, uninstall_local_skill, BundledSkill,
    InstalledSkillInfo, ResolvedSkillContent, BUNDLED_SKILLS,
};
pub use tools::{all_tool_definitions, get_mcp_all_tool_definitions};
pub use transport::ipc::default_ipc_path;
pub use workspace::McpWorkspaceState;
