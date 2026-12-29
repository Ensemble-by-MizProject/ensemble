use crate::path_guard::ApprovedPathStore;
use crate::tls_inspect::SslCertificateInfoDto;
use chrono::Utc;
use ensemble_core::{AppPaths, Chapter};
use ensemble_mcp::{McpHandler, McpServer};
use ensemble_net::Ao3Session;
use ensemble_plugin_engine::{
    PluginDiagnosticDescriptor, PluginManager, PluginOverlayDescriptor,
};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentProjectEntry {
    pub path: String,
    pub title: String,
    pub chapter_count: usize,
    pub total_words: usize,
    pub last_opened: String,
}

#[derive(Debug, Clone)]
pub struct DeletedChapterEntry {
    pub index: usize,
    pub chapter: Chapter,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginWidgetDescriptor {
    pub id: String,
    pub kind: String, // "label" | "input" | "textarea" | "button" | "file_picker"
    pub text: String,
    pub value: String,
    pub callback: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accept: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_only: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginWindowDescriptor {
    pub plugin_id: String,
    pub title: String,
    pub visible: bool,
    pub widgets: Vec<PluginWidgetDescriptor>,
}

#[derive(Debug, Clone, Default)]
pub struct Ao3WebviewState {
    pub is_open: bool,
    pub current_url: String,
    pub page_title: String,
    pub pending_downloads: HashMap<String, PathBuf>,
    pub last_downloaded_html: Option<String>,
    pub last_downloaded_filename: Option<String>,
}

#[derive(Debug, Clone)]
pub struct BrowserSessionState {
    pub session_id: String,
    pub window_label: String,
    pub chrome_label: String,
    pub content_label: String,
    pub source_kind: String, // "builtin" | "plugin"
    pub source_plugin_id: Option<String>,
    pub source_plugin_name: Option<String>,
    pub is_open: bool,
    pub url: String,
    pub title: String,
    pub allowed_host: Option<String>,
    pub no_redirect: bool,
    pub javascript_enabled: bool,
    pub send_do_not_track: bool,
    pub last_blocked_navigation: Option<String>,
    pub ssl_info: Option<SslCertificateInfoDto>,
    pub chrome_height: f64,
}

#[derive(Debug, Clone)]
pub struct StagedRemoteSkillInspection {
    pub inspection_id: String,
    pub local_dev: bool,
    pub candidates: BTreeMap<String, ensemble_mcp::RemoteSkillInstallCandidate>,
}

#[derive(Debug, Clone)]
pub struct StagedLocalSkillPackage {
    pub inspection_id: String,
    pub local_dev: bool,
    pub candidates: BTreeMap<String, ensemble_mcp::StagedLocalSkillCandidate>,
}

#[derive(Debug, Clone)]
pub struct StagedAo3UploadInspection {
    pub verification_token: String,
    pub report: ensemble_to_ao3::Ao3VerificationReport,
    pub chapter_html: String,
    pub chapter_title: String,
}

pub struct AppState {
    pub handler: Arc<McpHandler>,
    pub mcp_server: Arc<McpServer>,
    pub mcp_port: u16,
    pub plugin_manager: Arc<Mutex<PluginManager>>,
    pub plugin_windows: Arc<Mutex<BTreeMap<String, PluginWindowDescriptor>>>,
    pub plugin_overlays: Arc<Mutex<Vec<PluginOverlayDescriptor>>>,
    pub plugin_diagnostics: Arc<Mutex<Vec<PluginDiagnosticDescriptor>>>,
    pub browser_sessions: Arc<Mutex<BTreeMap<String, BrowserSessionState>>>,
    pub ao3_session: Arc<Mutex<Ao3Session>>,
    pub ao3_webview: Arc<Mutex<Ao3WebviewState>>,
    pub deleted_chapters_undo: Arc<Mutex<Vec<DeletedChapterEntry>>>,
    pub approved_paths: Arc<Mutex<ApprovedPathStore>>,
    pub staged_remote_skills: Arc<Mutex<Option<StagedRemoteSkillInspection>>>,
    pub staged_local_skill_package: Arc<Mutex<Option<StagedLocalSkillPackage>>>,
    pub staged_ao3_upload: Arc<Mutex<Option<StagedAo3UploadInspection>>>,
    pub ao3_vault_status_cache: Arc<Mutex<Option<ensemble_to_ao3::Ao3VaultStatus>>>,
    pub last_ao3_write_at: Arc<Mutex<Option<std::time::Instant>>>,
    pub wrangling_index: Arc<Mutex<ensemble_net::wrangling::LoadedWranglingIndex>>,
    pub agent_registry: Arc<ensemble_third_party_agents_integration::CloudAgentRegistry>,
    pub agent_probe_cache: crate::agent_probe_cache::AgentProbeCache,
    pub agent_runtime: Arc<crate::agent_runtime::AgentSessionRuntime>,
}

impl AppState {
    pub fn new(handler: Arc<McpHandler>, mcp_server: Arc<McpServer>, mcp_port: u16) -> Self {
        let mut plugin_manager = PluginManager::new();
        plugin_manager.initialize_and_load_all();
        let wrangling_index = ensemble_net::wrangling::WranglingCacheStore::open_default().load_index();

        Self {
            handler,
            mcp_server,
            mcp_port,
            plugin_manager: Arc::new(Mutex::new(plugin_manager)),
            plugin_windows: Arc::new(Mutex::new(BTreeMap::new())),
            plugin_overlays: Arc::new(Mutex::new(Vec::new())),
            plugin_diagnostics: Arc::new(Mutex::new(Vec::new())),
            browser_sessions: Arc::new(Mutex::new(BTreeMap::new())),
            ao3_session: Arc::new(Mutex::new(Ao3Session::new())),
            ao3_webview: Arc::new(Mutex::new(Ao3WebviewState::default())),
            deleted_chapters_undo: Arc::new(Mutex::new(Vec::new())),
            approved_paths: Arc::new(Mutex::new(ApprovedPathStore::default())),
            staged_remote_skills: Arc::new(Mutex::new(None)),
            staged_local_skill_package: Arc::new(Mutex::new(None)),
            staged_ao3_upload: Arc::new(Mutex::new(None)),
            ao3_vault_status_cache: Arc::new(Mutex::new(None)),
            last_ao3_write_at: Arc::new(Mutex::new(None)),
            wrangling_index: Arc::new(Mutex::new(wrangling_index)),
            agent_registry: Arc::new(
                ensemble_third_party_agents_integration::CloudAgentRegistry::with_defaults(),
            ),
            agent_probe_cache: crate::agent_probe_cache::AgentProbeCache::new(),
            agent_runtime: Arc::new(crate::agent_runtime::AgentSessionRuntime::new()),
        }
    }

    pub fn recent_projects_path() -> PathBuf {
        AppPaths::app_config_dir().join("recent_projects.json")
    }

    pub fn load_recent_projects() -> Vec<RecentProjectEntry> {
        let path = Self::recent_projects_path();
        if let Ok(bytes) = fs::read(&path) {
            if let Ok(entries) = serde_json::from_slice::<Vec<RecentProjectEntry>>(&bytes) {
                return entries;
            }
        }
        Vec::new()
    }

    pub fn record_recent_project(path: &str, title: &str, chapter_count: usize, total_words: usize) {
        if path.trim().is_empty() {
            return;
        }
        let mut entries = Self::load_recent_projects();
        entries.retain(|e| e.path != path);
        entries.insert(
            0,
            RecentProjectEntry {
                path: path.to_string(),
                title: title.to_string(),
                chapter_count,
                total_words,
                last_opened: Utc::now().to_rfc3339(),
            },
        );
        entries.truncate(10);

        let cfg_path = Self::recent_projects_path();
        if let Ok(json) = serde_json::to_vec_pretty(&entries) {
            let _ = ensemble_core::fs_secure::write_private_file(&cfg_path, &json);
        }
    }
}
