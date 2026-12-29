pub mod agent_chats;
pub mod agentic;
pub mod archive;
pub mod chapter;
pub mod crypto;
pub mod debug;
pub mod diff;
pub mod fs_secure;
pub mod local_ai_readiness;
pub mod lore;
pub mod lore_graph;
pub mod paths;
pub mod project;
pub mod prompt_guard;
pub mod serializer;
pub mod snapshots;

pub const APP_VERSION: &str = env!("ENSEMBLE_BUILD_VERSION");

/// Check the original authority too. URL parsers normalize numeric aliases like 127.1.
pub fn is_exact_loopback_url(raw: &str, parsed_host: &str) -> bool {
    if !matches!(parsed_host, "localhost" | "127.0.0.1") || raw.contains(['\\', '\r', '\n', '\t']) {
        return false;
    }
    let Some((_, rest)) = raw.split_once("://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = match authority.split_once(':') {
        Some((host, port)) if port.parse::<u16>().is_ok_and(|p| p != 0) => host,
        Some(_) => return false,
        None => authority,
    };
    host.eq_ignore_ascii_case(parsed_host)
}

pub use agent_chats::{
    default_haa2a_participants, default_participants_for_kind, derive_chat_title,
    estimate_text_tokens, generate_chat_id, make_agent_stats_key, normalize_project_key,
    validate_chat_id, AgentActivityStepRecord, AgentChatMessageRecord, AgentChatStore,
    AgentConversation, AgentConversationKind, AgentConversationSummary, AgentConversationWindow,
    AgentParticipantConfig, AgentParticipantStats, AgentTokenUsage,
};
pub use agentic::{AgentModelHistoryEntry, AgenticData};
pub use archive::{ZstdArchive, EFF_MAGIC, EFF_MIME_TYPE};
pub use chapter::Chapter;
pub use crypto::AesCipher;
pub use debug::{
    init_debug_system, log_message, query_hardware_info, set_aggressive_checks_alert_callback,
    HardwareInfo,
};
pub use diff::{DiffUtil, RgbColor};
pub use local_ai_readiness::{
    evaluate_local_ai_readiness, probe_local_ai_readiness, LocalAiHardwareSnapshot,
    LocalAiReadinessReport, LocalAiScoreBreakdown,
};
pub use lore::{
    LoreConflict, LoreEntity, LoreHistoryEvent, LoreManager, LorePlan, LoreReference,
    LoreResolvedConflict,
};
pub use lore_graph::{
    LoreGraph, LoreGraphBox, LoreGraphConnector, LoreGraphFollowup, LoreGraphNode,
    GRPH_MAGIC_BYTES,
};
pub use paths::AppPaths;
pub use project::{Ao3Project, ProjectMemoryStats, DEFAULT_WORK_SKIN_CSS};
pub use serializer::{
    ProjectFormatType, ProjectLoadOptions, ProjectLoadReport, ProjectSaveFormat,
    ProjectSaveOptions, ProjectSerializer, ValidationStage,
};
