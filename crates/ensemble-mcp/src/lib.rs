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
    import_validated_skill, inspect_skill_file, validate_skill_markdown, validate_skill_slug,
    SkillFindingSeverity, SkillImportResult, SkillSecurityFinding, SkillSecurityReport,
    MAX_SKILL_BYTES,
};
pub use skills_bundle::{
    compiled_legacy_guide_markdown, extract_skills_to_root, list_available_skills,
    uninstall_local_skill, BundledSkill, InstalledSkillInfo, BUNDLED_SKILLS,
};
pub use tools::{all_tool_definitions, get_mcp_all_tool_definitions};
pub use transport::ipc::default_ipc_path;
pub use workspace::McpWorkspaceState;
