use crate::security::write_secure_file;
use crate::server::McpServer;
use crate::skills_bundle::{extract_skills_to_root, BUNDLED_SKILLS};
use crate::tools::get_mcp_all_tool_definitions;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

const UNIFIED_SERVER_KEY: &str = "ensemble-ao3-typewriter";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentInstallResult {
    pub success: bool,
    pub updated_configs: Vec<String>,
    pub installed_manuals: Vec<String>,
    pub skipped_targets: Vec<String>,
    pub errors: Vec<String>,
    pub manual_markdown: String,
}

pub struct McpAgentInstaller;

impl McpAgentInstaller {
    fn home_dir() -> PathBuf {
        if let Ok(h) = std::env::var("HOME") {
            if !h.trim().is_empty() {
                return PathBuf::from(h);
            }
        }
        dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
    }

    fn ensemble_config_dir() -> PathBuf {
        if let Ok(cfg) = std::env::var("ENSEMBLE_MCP_CONFIG_DIR") {
            if !cfg.trim().is_empty() {
                return PathBuf::from(cfg.trim());
            }
        }
        if let Ok(h) = std::env::var("HOME") {
            if !h.trim().is_empty() {
                return PathBuf::from(h).join(".config/Ensemble");
            }
        }
        ensemble_core::paths::AppPaths::app_config_dir()
    }

    pub fn local_skills_root() -> PathBuf {
        Self::ensemble_config_dir().join("skills")
    }

    pub fn antigravity_config_path() -> String {
        Self::home_dir()
            .join(".gemini/antigravity/mcp_config.json")
            .to_string_lossy()
            .to_string()
    }

    pub fn claude_desktop_config_path() -> String {
        let home = Self::home_dir();
        if cfg!(target_os = "macos") {
            home.join("Library/Application Support/Claude/claude_desktop_config.json")
                .to_string_lossy()
                .to_string()
        } else if cfg!(target_os = "windows") {
            if let Ok(appdata) = std::env::var("APPDATA") {
                PathBuf::from(appdata)
                    .join("Claude/claude_desktop_config.json")
                    .to_string_lossy()
                    .to_string()
            } else {
                home.join("AppData/Roaming/Claude/claude_desktop_config.json")
                    .to_string_lossy()
                    .to_string()
            }
        } else {
            home.join(".config/Claude/claude_desktop_config.json")
                .to_string_lossy()
                .to_string()
        }
    }

    pub fn claude_code_config_path() -> String {
        Self::home_dir()
            .join(".claude.json")
            .to_string_lossy()
            .to_string()
    }

    pub fn local_llm_config_path() -> String {
        let base = Self::ensemble_config_dir();
        let _ = fs::create_dir_all(&base);
        base.join("mcp_servers.json").to_string_lossy().to_string()
    }

    pub fn generate_manual_markdown(executable_path: &str, port: u16) -> String {
        let clean_exe = if executable_path.trim().is_empty() {
            "ensemble"
        } else {
            executable_path.trim()
        };
        let ipc_path = McpServer::default_ipc_path();
        let discovery_path = McpServer::discovery_file_path();
        let tools_json = get_mcp_all_tool_definitions();
        let tool_count = tools_json.as_array().map(|a| a.len()).unwrap_or(0);

        let mut tool_summary = String::new();
        if let Some(arr) = tools_json.as_array() {
            for t in arr {
                let name = t.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let desc = t.get("description").and_then(|v| v.as_str()).unwrap_or("");
                if !name.is_empty() {
                    tool_summary.push_str(&format!("- `{}`: {}\n", name, desc));
                }
            }
        }

        let mut skill_summary = String::new();
        for s in BUNDLED_SKILLS {
            skill_summary.push_str(&format!("- `{}` (`{}`): {}\n", s.slug, s.uri, s.description));
        }
        let mut guide_uris = String::from("- `ensemble://guide/co-authoring` (compiled guide for older / fileless harnesses)\n");
        for s in BUNDLED_SKILLS {
            guide_uris.push_str(&format!("- `{}`\n", s.uri));
        }
        let skill_count = BUNDLED_SKILLS.len();

        format!(
            r#"# Ensemble MCP Server & Legacy Co-Authoring Manual

Ensemble (`ao3-typewriter`) embeds an `rmcp` MCP server inside the running desktop studio. By default on first launch MCP access is **disabled** until enabled and acknowledged in Settings, and when enabled it binds **zero TCP ports**: external harnesses connect through the stdio bridge (`{exe} --mcp-bridge`), which forwards JSON-RPC 2.0 traffic over a user-private Local OS IPC channel (`{ipc_path}`).

## Discovery and Status

- Discovery file (`0600` permissions): `{discovery_path}`
- CLI diagnostic check: `{exe} --mcp-status`
- Stdio bridge command: `{exe} --mcp-bridge`
- Opt-in Streamable HTTP (disabled by default; enable in Settings > AI & MCP Server): `http://127.0.0.1:{port}/mcp` with `Authorization: Bearer <token>` from `mcp.json`.

## Client Configuration (`mcpServers`)

```json
{{
  "mcpServers": {{
    "{server_key}": {{
      "command": "{exe}",
      "args": ["--mcp-bridge"]
    }}
  }}
}}
```

## Local llama.cpp prompts

Use `{exe} llama --endpoint http://127.0.0.1:8080/v1 -` to send one prompt on stdin. The connector detects a single model or accepts `--model ID`. Verify the listening program first. Local proxies can forward text to other servers. Only use `--include-project` with the author's permission to share the open project's title, chapter count and word count through MCP. The connector cannot edit a project.

## Bundled Agentic Skills (Offline, Progressive Disclosure)

Install MCP Client Config extracts {skill_count} self-contained skills locally (zero external skill host dependency) under `~/.config/Ensemble/skills/` and detected `~/.agents/skills/`, `~/.gemini/antigravity/skills/`, and `~/.claude/skills/` folders. Older or fileless harnesses can also read `ensemble://guide/co-authoring` or the individual skill URIs below:

{skill_summary}

**Antigravity (AGY) Native Integration:** Use **Settings > AI & MCP Server > Connect Antigravity** or run `{exe} agent install antigravity` to install `~/.gemini/config/plugins/ensemble/`, sync bundled and enabled community skills, and register MCP with `agy`.

## Security Modes & Human Approvals

Ensemble applies explicit user-controlled gates to every MCP call:

- **Master Switch (`allowMcpAccess`)**: disabled by default until acknowledged; immediately enables or disables tool and resource access.
- **Ask Before Write (default)**: read tools and `ensemble://project/*` or `ensemble://guide/*` resources run immediately; mutating tools pause and show the user a review bar/dialog to `Deny`, `Allow once`, `Allow for 10 min` (non-negotiable per action per session), or `Always allow this session`.
- **Always Allow**: runs both read and write tools without prompts for trusted local sessions.
- **Read-Only**: permits read tools and resources and denies every mutation.
- **Conditional Flags (default OFF)**:
  - `mcp_allow_disk_reload`: unlocks `reload_project` with `fromDisk: true`.
  - `mcp_require_chapter_revision`: requires `expectedRevision` on chapter mutations (even when OFF, a supplied `expectedRevision` is still checked).
  - `mcp_http_enabled`: exposes the loopback Bearer-authenticated Streamable HTTP endpoint alongside Local IPC.

## Preview screenshots and project tools

- `load_project` and `save_project` are deprecated from MCP and fail immediately. Open and save `.ao3proj` archives inside Ensemble.
- `get_preview_screenshot` renders a PNG headlessly and shares it with the author. Use `chapterIndex`, `width`, `height` and `theme` (`default` or `reversi`). Remote media stays blocked.

## Project Resources (`ensemble://project/*`)

- `ensemble://project/summary`
- `ensemble://project/workskin.css`
- `ensemble://project/problems`
- `ensemble://project/history`
- `ensemble://project/agentic`
- `ensemble://project/lore_graph`
- `ensemble://project/lore`
- `ensemble://project/metadata.xml`

## Guide Resources (`ensemble://guide/*` & `ensemble://skills/community/*`)

{guide_uris}
- `ensemble://skills/community/{{author}}/{{skillName}}` (installed custom and community skills enabled in Ensemble; also queryable via `list_skills` and `fetch_skill`)

## Available MCP Tools ({tool_count})

{tool_summary}
"#,
            exe = clean_exe,
            ipc_path = ipc_path,
            discovery_path = discovery_path,
            port = port,
            server_key = UNIFIED_SERVER_KEY,
            skill_count = skill_count,
            skill_summary = skill_summary,
            guide_uris = guide_uris.trim_end(),
            tool_count = tool_count,
            tool_summary = tool_summary
        )
    }

    pub fn install_all(executable_path: &str, port: u16) -> AgentInstallResult {
        let mut res = AgentInstallResult::default();
        let clean_exe = if executable_path.trim().is_empty() {
            std::env::current_exe()
                .ok()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| "ensemble".to_string())
        } else {
            executable_path.trim().to_string()
        };

        let manual = Self::generate_manual_markdown(&clean_exe, port);
        res.manual_markdown = manual.clone();

        // 1. Always write Ensemble's local MCP config and manual.
        let local_cfg = Self::local_llm_config_path();
        match Self::sync_server_config(&local_cfg, &clean_exe) {
            Ok(()) => res.updated_configs.push(local_cfg),
            Err(e) => res.errors.push(e),
        }

        let local_manual = Self::ensemble_config_dir()
            .join("mcp_manual.md")
            .to_string_lossy()
            .to_string();
        match write_secure_file(Path::new(&local_manual), manual.as_bytes()) {
            Ok(()) => res.installed_manuals.push(local_manual),
            Err(e) => res.errors.push(e.to_string()),
        }

        // 2. Detect existing external harnesses before creating or modifying their configs.
        let antigravity_cfg = Self::antigravity_config_path();
        if Self::harness_detected(&antigravity_cfg, false) {
            match Self::sync_server_config(&antigravity_cfg, &clean_exe) {
                Ok(()) => res.updated_configs.push(antigravity_cfg),
                Err(e) => res.errors.push(e),
            }
        } else {
            res.skipped_targets
                .push(format!("Antigravity ({} parent not found)", antigravity_cfg));
        }

        let claude_desktop_cfg = Self::claude_desktop_config_path();
        if Self::harness_detected(&claude_desktop_cfg, false) {
            match Self::sync_server_config(&claude_desktop_cfg, &clean_exe) {
                Ok(()) => res.updated_configs.push(claude_desktop_cfg),
                Err(e) => res.errors.push(e),
            }
        } else {
            res.skipped_targets.push(format!(
                "Claude Desktop ({} parent not found)",
                claude_desktop_cfg
            ));
        }

        let claude_code_cfg = Self::claude_code_config_path();
        if Self::harness_detected(&claude_code_cfg, true) {
            match Self::sync_server_config(&claude_code_cfg, &clean_exe) {
                Ok(()) => res.updated_configs.push(claude_code_cfg),
                Err(e) => res.errors.push(e),
            }
        } else {
            res.skipped_targets
                .push(format!("Claude Code ({} not found)", claude_code_cfg));
        }

        let local_skills_root = Self::local_skills_root();
        match extract_skills_to_root(&local_skills_root) {
            Ok(mut paths) => res.installed_manuals.append(&mut paths),
            Err(e) => res.errors.push(e),
        }

        // 3. Extract all bundled skills into existing harness/agent skill roots.
        let home = Self::home_dir();
        let harness_skill_roots = [
            (home.join(".agents"), home.join(".agents/skills")),
            (
                home.join(".gemini/antigravity"),
                home.join(".gemini/antigravity/skills"),
            ),
            (home.join(".claude"), home.join(".claude/skills")),
        ];
        for (harness_dir, skills_dir) in harness_skill_roots {
            if !harness_dir.is_dir() && !skills_dir.is_dir() {
                res.skipped_targets.push(format!(
                    "Skills root ({} not found)",
                    skills_dir.display()
                ));
                continue;
            }
            match extract_skills_to_root(&skills_dir) {
                Ok(mut paths) => res.installed_manuals.append(&mut paths),
                Err(e) => res.errors.push(e),
            }
        }

        res.success = res.errors.is_empty();
        res
    }

    pub fn install_for_all_agents(executable_path: &str, port: u16) -> AgentInstallResult {
        Self::install_all(executable_path, port)
    }

    pub fn generate_local_llm_mcp_config_json(executable_path: &str) -> String {
        let clean_exe = if executable_path.trim().is_empty() {
            "ensemble"
        } else {
            executable_path.trim()
        };
        serde_json::to_string_pretty(&json!({
            "mcpServers": {
                UNIFIED_SERVER_KEY: {
                    "command": clean_exe,
                    "args": ["--mcp-bridge"]
                }
            }
        }))
        .unwrap_or_else(|_| "{}".to_string())
    }

    fn harness_detected(config_path: &str, require_exact_file: bool) -> bool {
        let path = Path::new(config_path);
        if path.exists() {
            return true;
        }
        if require_exact_file {
            return false;
        }
        path.parent().is_some_and(|p| p.is_dir())
    }

    fn sync_server_config(config_path: &str, executable_path: &str) -> Result<(), String> {
        let path = Path::new(config_path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create dir {}: {}", parent.display(), e))?;
        }

        let mut root: Map<String, Value> = if path.exists() {
            let content = fs::read_to_string(path)
                .map_err(|e| format!("Failed to read {}: {}", path.display(), e))?;
            if content.trim().is_empty() {
                Map::new()
            } else {
                serde_json::from_str::<Value>(&content)
                    .ok()
                    .and_then(|v| v.as_object().cloned())
                    .unwrap_or_default()
            }
        } else {
            Map::new()
        };

        let servers_val = root
            .entry("mcpServers".to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        if !servers_val.is_object() {
            *servers_val = Value::Object(Map::new());
        }

        if let Some(servers_map) = servers_val.as_object_mut() {
            // Remove older inconsistent "ensemble" alias if present so a single server entry remains.
            servers_map.remove("ensemble");
            servers_map.insert(
                UNIFIED_SERVER_KEY.to_string(),
                json!({
                    "command": executable_path,
                    "args": ["--mcp-bridge"]
                }),
            );
        }

        let serialized = serde_json::to_string_pretty(&Value::Object(root))
            .map_err(|e| format!("Failed serializing config: {}", e))?;
        write_secure_file(path, serialized.as_bytes())
            .map_err(|e| format!("Failed writing {}: {}", path.display(), e))
    }
}
