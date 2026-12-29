use crate::antigravity::AntigravityProvider;
use crate::traits::CloudAgentProvider;
use crate::types::{
    AgentProviderStatus, AgentUsageReport, PeerQuotaBoard, PeerQuotaEntry,
};
use chrono::Utc;
use std::collections::BTreeMap;
use std::sync::Arc;

pub fn peer_quota_entry(
    provider_id: &str,
    display_name: &str,
    status: &AgentProviderStatus,
    usage: Option<AgentUsageReport>,
) -> PeerQuotaEntry {
    let (min_remaining_percent, groups, status_summary) = match usage {
        Some(u) if u.available => {
            let summary = u
                .min_remaining_percent
                .map(|pct| format!("{}% min remaining", pct))
                .unwrap_or_else(|| "Available".to_string());
            (u.min_remaining_percent, u.groups, summary)
        }
        Some(u) => (
            None,
            u.groups,
            u.error.unwrap_or_else(|| "Usage unavailable".to_string()),
        ),
        None if !status.cli_installed => (None, Vec::new(), "CLI not installed".to_string()),
        None => (
            None,
            Vec::new(),
            format!("Sign in via '{}'", status.sign_in_command),
        ),
    };
    PeerQuotaEntry {
        provider_id: provider_id.to_string(),
        display_name: display_name.to_string(),
        cli_installed: status.cli_installed,
        signed_in: status.signed_in,
        min_remaining_percent,
        groups,
        status_summary,
    }
}

pub fn peer_quota_board_from_entries(entries: Vec<PeerQuotaEntry>) -> PeerQuotaBoard {
    PeerQuotaBoard {
        generated_at: Utc::now().to_rfc3339(),
        cloud_only_notice: "Multi-agent peer quota and orchestration include cloud agents only. Local llama.cpp stays standalone.".to_string(),
        entries,
    }
}

/// Registry of cloud-only external agent providers.
/// Local models (llama.cpp) stay outside peer cloud orchestration for now.
pub struct CloudAgentRegistry {
    providers: BTreeMap<String, Arc<dyn CloudAgentProvider>>,
}

impl Default for CloudAgentRegistry {
    fn default() -> Self {
        Self::with_defaults()
    }
}

impl CloudAgentRegistry {
    pub fn empty() -> Self {
        Self {
            providers: BTreeMap::new(),
        }
    }

    pub fn with_defaults() -> Self {
        let mut reg = Self::empty();
        reg.register(Arc::new(AntigravityProvider::new()));
        reg.register(Arc::new(crate::codex::CodexProvider::default()));
        reg
    }

    pub fn filtered(&self, enabled: impl Fn(&str) -> bool) -> Self {
        let mut registry = Self::empty();
        for provider in self.providers.values().filter(|p| enabled(p.id())) {
            registry.register(Arc::clone(provider));
        }
        registry
    }

    pub fn register(&mut self, provider: Arc<dyn CloudAgentProvider>) {
        if provider.is_cloud_agent() {
            self.providers.insert(provider.id().to_string(), provider);
        }
    }

    pub fn get(&self, provider_id: &str) -> Option<Arc<dyn CloudAgentProvider>> {
        let key = provider_id.trim().to_ascii_lowercase();
        self.providers.get(&key).cloned()
    }

    pub fn list(&self) -> Vec<Arc<dyn CloudAgentProvider>> {
        self.providers.values().cloned().collect()
    }

    pub async fn detect_all_statuses(&self, chromium_override: Option<&str>) -> Vec<AgentProviderStatus> {
        let mut out = Vec::new();
        for p in self.providers.values() {
            out.push(p.detect_status(chromium_override).await);
        }
        out
    }

    /// Queries every registered cloud agent's live quota so peer agents and the
    /// Orchestrator can inspect available tokens before delegating tasks.
    pub async fn build_peer_quota_board(&self, chromium_override: Option<&str>) -> PeerQuotaBoard {
        let mut entries = Vec::new();
        for p in self.providers.values() {
            let status = p.detect_status(chromium_override).await;
            let usage = if status.cli_installed && status.signed_in {
                Some(p.fetch_usage().await)
            } else {
                None
            };
            entries.push(peer_quota_entry(
                p.id(),
                p.display_name(),
                &status,
                usage,
            ));
        }
        peer_quota_board_from_entries(entries)
    }

    pub fn format_peer_quota_summary(board: &PeerQuotaBoard) -> String {
        let mut lines = vec!["[Peer Cloud Agent Quota Board]".to_string()];
        for e in &board.entries {
            lines.push(format!("- {} ({}): {}", e.display_name, e.provider_id, e.status_summary));
        }
        lines.join("\n")
    }
}
