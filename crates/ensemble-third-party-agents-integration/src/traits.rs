use crate::error::AgentIntegrationError;
use crate::types::{
    AgentModelInfo, AgentProviderStatus, AgentStreamEvent, AgentTurnRequest, AgentTurnResult,
    AgentUsageReport, IntegrationInstallReport, SideQuestionRequest,
};
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
pub type StreamSink = Arc<dyn Fn(AgentStreamEvent) + Send + Sync + 'static>;

/// Contract implemented by every external cloud agent provider inside this crate.
/// Sibling providers (such as a future `src/astra/` integration) implement this trait
/// and register themselves inside `CloudAgentRegistry::with_defaults()`.
pub trait CloudAgentProvider: Send + Sync {
    fn id(&self) -> &'static str;
    fn display_name(&self) -> &'static str;

    fn is_cloud_agent(&self) -> bool {
        true
    }

    fn detect_status<'a>(
        &'a self,
        chromium_override: Option<&'a str>,
    ) -> BoxFuture<'a, AgentProviderStatus>;

    fn list_models(&self) -> BoxFuture<'_, Result<Vec<AgentModelInfo>, AgentIntegrationError>>;

    fn fetch_usage(&self) -> BoxFuture<'_, AgentUsageReport>;

    fn install_integration<'a>(
        &'a self,
        executable_path: &'a str,
        skills_root: &'a Path,
    ) -> BoxFuture<'a, IntegrationInstallReport>;

    fn reinstall_integration<'a>(
        &'a self,
        executable_path: &'a str,
        skills_root: &'a Path,
    ) -> BoxFuture<'a, IntegrationInstallReport> {
        self.install_integration(executable_path, skills_root)
    }

    fn run_turn(
        &self,
        req: AgentTurnRequest,
        on_event: StreamSink,
    ) -> BoxFuture<'_, Result<AgentTurnResult, AgentIntegrationError>>;

    fn ask_side_question(
        &self,
        req: SideQuestionRequest,
        on_event: StreamSink,
    ) -> BoxFuture<'_, Result<AgentTurnResult, AgentIntegrationError>>;

    fn cancel_turn(&self, turn_id: &str) -> bool;
}
