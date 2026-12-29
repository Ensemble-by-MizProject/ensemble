//! Native Codex app-server client. Authentication stays with the user's CLI.
mod protocol;

use crate::{types::*, AgentIntegrationError as Error, BoxFuture, CloudAgentProvider, StreamSink};
use chrono::Utc;
use parking_lot::Mutex;
use protocol::Server;
use serde_json::{json, Value};
use std::{collections::HashMap, path::Path, process::Stdio, sync::OnceLock, time::Duration};
use tokio::{process::Command, sync::oneshot, time::timeout};

type Result<T> = std::result::Result<T, Error>;

fn failure(message: &str) -> Error {
    Error::ProviderError(message.into())
}

fn command() -> Result<Command> {
    // Avoid loading project-local Codex instructions from the launch directory.
    let cwd = dirs::data_local_dir()
        .ok_or_else(|| failure("Missing app data directory"))?
        .join("Ensemble/codex-workspace");
    std::fs::create_dir_all(&cwd)?;
    let mut cmd = Command::new("codex");
    cmd.current_dir(cwd)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    Ok(cmd)
}

async fn cli(args: &[&str]) -> Result<std::process::Output> {
    Ok(
        timeout(Duration::from_secs(10), command()?.args(args).output())
            .await
            .map_err(|_| failure("Codex CLI timed out"))??,
    )
}

async fn bridge_matches(exe: &str) -> Result<bool> {
    let result = cli(&["mcp", "list", "--json"]).await?;
    if !result.status.success() {
        return Err(failure("Cannot read Codex MCP configuration."));
    }
    let servers: Vec<Value> =
        serde_json::from_slice(&result.stdout).map_err(|e| Error::ParseError(e.to_string()))?;
    let Some(entry) = servers.iter().find(|s| s["name"] == "ensemble") else {
        return Ok(false);
    };
    let transport = &entry["transport"];
    if entry["enabled"] == true
        && transport["command"] == exe
        && transport["args"] == json!(["--mcp-bridge"])
    {
        Ok(true)
    } else {
        Err(failure("An existing Codex MCP entry named ensemble differs or is disabled. Check 'codex mcp get ensemble' before reconnecting."))
    }
}

async fn install_with_force(exe: &str, force: bool) -> Result<bool> {
    if force {
        let _ = cli(&["mcp", "remove", "ensemble"]).await;
    } else if bridge_matches(exe).await? {
        return Ok(false);
    }
    if !cli(&["mcp", "add", "ensemble", "--", exe, "--mcp-bridge"])
        .await?
        .status
        .success()
        || !bridge_matches(exe).await?
    {
        return Err(failure(
            "Codex could not register the Ensemble MCP bridge. Check 'codex mcp list'.",
        ));
    }
    Ok(true)
}

fn windows() -> &'static Mutex<HashMap<String, u64>> {
    static WINDOWS: OnceLock<Mutex<HashMap<String, u64>>> = OnceLock::new();
    WINDOWS.get_or_init(Default::default)
}

fn max_window(model: &str) -> Option<u64> {
    if model.is_empty() {
        return None;
    }
    let home = std::env::var_os("CODEX_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| dirs::home_dir().map(|p| p.join(".codex")))?;
    let bytes = std::fs::read(home.join("models_cache.json")).ok()?;
    let cache: Value = serde_json::from_slice(&bytes).ok()?;
    catalog_window(&cache, model)
}

fn catalog_window(cache: &Value, model: &str) -> Option<u64> {
    let entry = cache["models"]
        .as_array()?
        .iter()
        .find(|m| m["slug"] == model)?;
    entry["max_context_window"]
        .as_u64()
        .or_else(|| entry["context_window"].as_u64())
        .filter(|n| *n > 0)
}

/// Live accounting includes any space reserved by the server.
pub fn context_limit(model: &str) -> Option<u64> {
    windows()
        .lock()
        .get(model)
        .copied()
        .or_else(|| max_window(model))
}

async fn query(method: &str, params: Value) -> Result<Value> {
    timeout(Duration::from_secs(20), async {
        let mut server = Server::start().await?;
        let result = server.call(method, params).await;
        server.close().await;
        result
    })
    .await
    .map_err(|_| failure("Codex app server timed out"))?
}

fn usage(result: Result<Value>) -> AgentUsageReport {
    let mut buckets = vec![];
    if let Ok(response) = &result {
        for key in ["primary", "secondary"] {
            let b = &response["rateLimits"][key];
            let Some(used) = b["usedPercent"].as_f64() else {
                continue;
            };
            let remaining = (100.0 - used).clamp(0., 100.);
            buckets.push(QuotaBucket {
                id: key.into(),
                name: format!("Codex {key}"),
                window: b["windowDurationMins"]
                    .as_u64()
                    .map(|n| format!("{n} min"))
                    .unwrap_or_default(),
                remaining_fraction: remaining / 100.,
                remaining_percent: remaining.floor() as u8,
                reset_time: b["resetsAt"]
                    .as_i64()
                    .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
                    .map(|t| t.to_rfc3339()),
                description: None,
            });
        }
    }
    let available = !buckets.is_empty();
    AgentUsageReport {
        provider_id: "codex".into(),
        display_name: "Codex".into(),
        available,
        fetched_at: Utc::now().to_rfc3339(),
        description: None,
        min_remaining_percent: buckets.iter().map(|b| b.remaining_percent).min(),
        groups: if available {
            vec![QuotaGroup {
                name: "Codex".into(),
                description: None,
                buckets,
            }]
        } else {
            vec![]
        },
        raw_summary: String::new(),
        error: (!available).then(|| "Codex rate limits unavailable for this account.".into()),
    }
}

#[derive(Default)]
pub struct CodexProvider {
    active: Mutex<HashMap<String, oneshot::Sender<()>>>,
}

impl CodexProvider {
    async fn execute(
        &self,
        req: AgentTurnRequest,
        sink: StreamSink,
        ephemeral: bool,
    ) -> Result<AgentTurnResult> {
        let (tx, rx) = oneshot::channel();
        let id = req.turn_id.clone();
        {
            let mut active = self.active.lock();
            if active.contains_key(&id) {
                return Err(failure("Duplicate Codex turn ID"));
            }
            active.insert(id.clone(), tx);
        }
        let result = tokio::select! {
            _ = rx => Err(Error::Cancelled),
            res = timeout(Duration::from_secs(1800), async {
                let mut server = Server::start().await?;
                let result = server.turn(&req,&sink,ephemeral).await;
                server.close().await;
                result
            }) => res.unwrap_or_else(|_|Err(failure("Codex turn timed out"))),
        };
        self.active.lock().remove(&id);
        match &result {
            Ok(r) => sink(AgentStreamEvent::Done {
                turn_id: id,
                result: r.clone(),
            }),
            Err(e) => sink(AgentStreamEvent::Error {
                turn_id: id,
                message: e.to_string(),
            }),
        }
        result
    }
}

impl CloudAgentProvider for CodexProvider {
    fn id(&self) -> &'static str {
        "codex"
    }
    fn display_name(&self) -> &'static str {
        "Codex"
    }
    fn detect_status<'a>(&'a self, _: Option<&'a str>) -> BoxFuture<'a, AgentProviderStatus> {
        Box::pin(async {
            let version = cli(&["--version"])
                .await
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned());
            let installed = version.is_some();
            let signed_in = installed
                && cli(&["login", "status"])
                    .await
                    .is_ok_and(|o| o.status.success());
            let mut notes = vec![];
            let registered = if let (true, Ok(exe)) = (installed, std::env::current_exe()) {
                bridge_matches(&exe.to_string_lossy())
                    .await
                    .unwrap_or_else(|e| {
                        notes.push(e.to_string());
                        false
                    })
            } else {
                false
            };
            AgentProviderStatus {
                provider_id: self.id().into(),
                display_name: self.display_name().into(),
                cloud_only: true,
                cli_installed: installed,
                cli_path: installed.then(|| "codex".into()),
                cli_version: version,
                signed_in,
                sign_in_command: "codex login".into(),
                integration_installed: registered,
                mcp_registered: registered,
                plugin_installed: false,
                synced_skill_count: 0,
                chromium_status: ChromiumBrowserStatus {
                    configured: false,
                    detected_binary: None,
                    configured_source: None,
                    setup_guidance: String::new(),
                },
                notes,
            }
        })
    }
    fn install_integration<'a>(
        &'a self,
        exe: &'a str,
        _: &'a Path,
    ) -> BoxFuture<'a, IntegrationInstallReport> {
        Box::pin(async move {
            let result = install_with_force(exe, false).await;
            IntegrationInstallReport {
                provider_id: self.id().into(),
                success: result.is_ok(),
                plugin_dir: None,
                mcp_config_updated: matches!(result, Ok(true)),
                agy_mcp_registered: false,
                bundled_skills_synced: 0,
                community_skills_synced: 0,
                validation_output: String::new(),
                warnings: vec![],
                errors: result.err().map(|e| e.to_string()).into_iter().collect(),
            }
        })
    }
    fn reinstall_integration<'a>(
        &'a self,
        exe: &'a str,
        _: &'a Path,
    ) -> BoxFuture<'a, IntegrationInstallReport> {
        Box::pin(async move {
            let result = install_with_force(exe, true).await;
            IntegrationInstallReport {
                provider_id: self.id().into(),
                success: result.is_ok(),
                plugin_dir: None,
                mcp_config_updated: matches!(result, Ok(true)),
                agy_mcp_registered: false,
                bundled_skills_synced: 0,
                community_skills_synced: 0,
                validation_output: String::new(),
                warnings: vec![],
                errors: result.err().map(|e| e.to_string()).into_iter().collect(),
            }
        })
    }
    fn list_models(&self) -> BoxFuture<'_, Result<Vec<AgentModelInfo>>> {
        Box::pin(async {
            let response = query("model/list", json!({"limit":100})).await?;
            let entries = response["data"]
                .as_array()
                .ok_or_else(|| failure("Invalid Codex model list"))?;
            Ok(entries
                .iter()
                .filter(|m| m["hidden"] != true)
                .filter_map(|m| {
                    let id = m["model"].as_str().or_else(|| m["id"].as_str())?;
                    Some(AgentModelInfo {
                        id: id.into(),
                        display_name: m["displayName"].as_str().unwrap_or(id).into(),
                        provider_id: self.id().into(),
                        group: Some("Codex".into()),
                        is_orchestrator: false,
                    })
                })
                .collect())
        })
    }
    fn fetch_usage(&self) -> BoxFuture<'_, AgentUsageReport> {
        Box::pin(async { usage(query("account/rateLimits/read", json!({})).await) })
    }
    fn run_turn(
        &self,
        req: AgentTurnRequest,
        sink: StreamSink,
    ) -> BoxFuture<'_, Result<AgentTurnResult>> {
        let ephemeral = req.turn_id.starts_with("compact-");
        Box::pin(self.execute(req, sink, ephemeral))
    }
    fn ask_side_question(
        &self,
        req: SideQuestionRequest,
        sink: StreamSink,
    ) -> BoxFuture<'_, Result<AgentTurnResult>> {
        Box::pin(self.execute(
            AgentTurnRequest {
                turn_id: req.turn_id,
                provider_id: self.id().into(),
                prompt: req.question,
                model: req.model,
                effort: req.effort,
                execution_mode: AgentExecutionMode::SafeMode,
                conversation_id: None,
                chapter_context: req.context_summary,
                working_dir: None,
                chromium_override: None,
                studio_context: None,
            },
            sink,
            true,
        ))
    }
    fn cancel_turn(&self, id: &str) -> bool {
        let mut active = self.active.lock();
        let ids: Vec<_> = active
            .keys()
            .filter(|k| {
                *k == id
                    || k.strip_prefix(id)
                        .is_some_and(|suffix| suffix.starts_with('-'))
            })
            .cloned()
            .collect();
        let mut cancelled = false;
        for key in ids {
            if let Some(tx) = active.remove(&key) {
                cancelled |= tx.send(()).is_ok();
            }
        }
        cancelled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_uses_only_matching_model_metadata() {
        let cache = json!({"models":[
            {"slug":"writer", "context_window":1000,"max_context_window":4000},
            {"slug":"editor", "context_window":1500},
            {"slug":"empty", "context_window":0}
        ]});
        assert_eq!(catalog_window(&cache, "writer"), Some(4000));
        assert_eq!(catalog_window(&cache, "editor"), Some(1500));
        assert_eq!(catalog_window(&cache, "empty"), None);
        assert_eq!(catalog_window(&cache, "unknown"), None);
    }

    #[test]
    fn account_limits_use_the_tightest_window_and_keep_missing_data_unknown() {
        let report = usage(Ok(json!({"rateLimits":{
            "primary":{"usedPercent":17, "windowDurationMins":300},
            "secondary":{"usedPercent":95, "windowDurationMins":10080}
        }})));
        assert_eq!(report.min_remaining_percent, Some(5));
        assert_eq!(report.groups[0].buckets.len(), 2);
        let unknown = usage(Ok(json!({"rateLimits":{}})));
        assert!(!unknown.available);
        assert_eq!(unknown.min_remaining_percent, None);
    }

    #[test]
    fn registry_filter_and_cancellation_are_scoped() {
        let provider = std::sync::Arc::new(CodexProvider::default());
        let mut registry = crate::CloudAgentRegistry::with_defaults();
        assert!(registry.get("codex").is_some());
        registry.register(provider.clone());
        let filtered = registry.filtered(|id| id == "codex");
        assert!(filtered.get("antigravity").is_none());
        let (tx, mut rx) = oneshot::channel();
        provider
            .active
            .lock()
            .insert("abc-worker-1".to_string(), tx);
        assert!(!provider.cancel_turn("ab"));
        assert!(filtered.get("codex").unwrap().cancel_turn("abc"));
        assert!(rx.try_recv().is_ok());
    }
}
