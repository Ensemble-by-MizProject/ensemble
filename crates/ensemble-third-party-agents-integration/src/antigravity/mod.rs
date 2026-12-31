pub mod cli;
pub mod installer;
pub mod parser;

use crate::error::AgentIntegrationError;
use crate::traits::{BoxFuture, CloudAgentProvider, StreamSink};
use crate::types::{
    AgentModelInfo, AgentProviderStatus, AgentTurnRequest, AgentTurnResult, AgentUsageReport,
    IntegrationInstallReport, SideQuestionRequest,
};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use tokio::sync::oneshot;

/// Native Google Antigravity (`agy` CLI) cloud agent provider.
pub struct AntigravityProvider {
    active_cancels: Arc<Mutex<HashMap<String, oneshot::Sender<()>>>>,
}

impl Default for AntigravityProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl AntigravityProvider {
    pub fn new() -> Self {
        Self {
            active_cancels: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}

impl CloudAgentProvider for AntigravityProvider {
    fn id(&self) -> &'static str {
        "antigravity"
    }

    fn display_name(&self) -> &'static str {
        "Antigravity"
    }

    fn detect_status<'a>(
        &'a self,
        chromium_override: Option<&'a str>,
    ) -> BoxFuture<'a, AgentProviderStatus> {
        Box::pin(cli::detect_antigravity_status(chromium_override))
    }

    fn list_models(&self) -> BoxFuture<'_, Result<Vec<AgentModelInfo>, AgentIntegrationError>> {
        Box::pin(cli::fetch_agy_models())
    }

    fn fetch_usage(&self) -> BoxFuture<'_, AgentUsageReport> {
        Box::pin(cli::fetch_agy_usage())
    }

    fn install_integration<'a>(
        &'a self,
        executable_path: &'a str,
        skills_root: &'a Path,
    ) -> BoxFuture<'a, IntegrationInstallReport> {
        Box::pin(async move {
            let Some(home) = cli::resolve_home_dir() else {
                return IntegrationInstallReport {
                    provider_id: "antigravity".to_string(),
                    success: false,
                    plugin_dir: None,
                    mcp_config_updated: false,
                    agy_mcp_registered: false,
                    bundled_skills_synced: 0,
                    community_skills_synced: 0,
                    validation_output: String::new(),
                    warnings: Vec::new(),
                    errors: vec!["Could not determine user home directory.".to_string()],
                };
            };
            let bin = cli::find_agy_binary();
            installer::install_antigravity_integration_with_options(
                &home,
                bin.as_deref(),
                executable_path,
                skills_root,
                false,
            )
            .await
        })
    }

    fn reinstall_integration<'a>(
        &'a self,
        executable_path: &'a str,
        skills_root: &'a Path,
    ) -> BoxFuture<'a, IntegrationInstallReport> {
        Box::pin(async move {
            let Some(home) = cli::resolve_home_dir() else {
                return IntegrationInstallReport {
                    provider_id: "antigravity".to_string(),
                    success: false,
                    plugin_dir: None,
                    mcp_config_updated: false,
                    agy_mcp_registered: false,
                    bundled_skills_synced: 0,
                    community_skills_synced: 0,
                    validation_output: String::new(),
                    warnings: Vec::new(),
                    errors: vec!["Could not determine user home directory.".to_string()],
                };
            };
            let bin = cli::find_agy_binary();
            installer::install_antigravity_integration_with_options(
                &home,
                bin.as_deref(),
                executable_path,
                skills_root,
                true,
            )
            .await
        })
    }

    fn run_turn(
        &self,
        req: AgentTurnRequest,
        on_event: StreamSink,
    ) -> BoxFuture<'_, Result<AgentTurnResult, AgentIntegrationError>> {
        let cancels = Arc::clone(&self.active_cancels);
        Box::pin(cli::execute_agy_stream_turn(cancels, req, on_event))
    }

    fn ask_side_question(
        &self,
        req: SideQuestionRequest,
        on_event: StreamSink,
    ) -> BoxFuture<'_, Result<AgentTurnResult, AgentIntegrationError>> {
        let cancels = Arc::clone(&self.active_cancels);
        Box::pin(cli::execute_agy_side_question(cancels, req, on_event))
    }

    fn cancel_turn(&self, turn_id: &str) -> bool {
        let mut active = self.active_cancels.lock();
        let mut cancelled = false;
        let children = active.keys().filter(|id| *id == turn_id ||
            id.strip_prefix(turn_id).is_some_and(|s| s.starts_with('-'))).cloned().collect::<Vec<_>>();
        for id in children {
            if let Some(tx) = active.remove(&id) {
                cancelled |= tx.send(()).is_ok();
            }
        }
        cancelled
    }
}
