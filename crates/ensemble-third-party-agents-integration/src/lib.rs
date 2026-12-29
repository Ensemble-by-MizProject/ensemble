#![forbid(unsafe_code)]

pub mod antigravity;
pub mod browser_check;
pub mod codex;
mod prompt;
pub mod error;
pub mod haa2a;
pub mod orchestrator;
pub mod registry;
pub mod traits;
pub mod types;

pub use antigravity::AntigravityProvider;
pub use browser_check::detect_chromium_browser;
pub use error::AgentIntegrationError;
pub use haa2a::{resolve_target_participants, run_haa2a_discussion, run_haa2a_plan_and_execute};
pub use orchestrator::{parse_review_verdict, run_orchestrated_turn};
pub use registry::{
    peer_quota_board_from_entries, peer_quota_entry, CloudAgentRegistry,
};
pub use traits::{BoxFuture, CloudAgentProvider, StreamSink};
pub use types::{
    clean_activity_detail, normalize_activity_state, record_activity_step, summarize_tool_detail,
    AgentActivityStep, AgentEffortLevel, AgentExecutionMode, AgentModelInfo, AgentProviderStatus,
    AgentStreamEvent, AgentTurnRequest, AgentTurnResult, AgentUsageReport, ChromiumBrowserStatus,
    Haa2aMessageInput, Haa2aPlanExecuteRequest, Haa2aTurnOrder, Haa2aTurnRequest, Haa2aTurnResult,
    IntegrationInstallReport, OrchestratorRequest, OrchestratorStepOutput, PeerQuotaBoard,
    PeerQuotaEntry, QuotaBucket, QuotaGroup, ReviewVerdict, SideQuestionRequest,
    StudioPromptContext, TokenUsageCounts,
};
