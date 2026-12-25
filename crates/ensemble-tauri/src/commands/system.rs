use crate::error::{AppError, AppResult};
use crate::state::AppState;
use ensemble_mcp::McpServer;
use ensemble_net::UpdateChecker;
use serde::Serialize;
use std::collections::HashSet;
use std::process::Command;
use sysinfo::{Pid, ProcessesToUpdate, System};
use tauri::State;
use url::Url;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OsProcessTelemetryDto {
    pub pid: u32,
    pub name: String,
    pub status: String,
    pub cpu_percent: f32,
    pub memory_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskManagerTelemetryDto {
    pub app_version: String,
    pub os_name: String,
    pub cpu_count: usize,
    pub total_memory_bytes: u64,
    pub used_memory_bytes: u64,
    pub process_memory_bytes: u64,
    pub loaded_chapters: usize,
    pub offloaded_chapters: usize,
    pub autosaved_dirty_chapters: usize,
    pub active_chapter_ram_bytes: usize,
    pub offloaded_disk_bytes: usize,
    pub work_skin_css_bytes: usize,
    pub metadata_and_snapshots_bytes: usize,
    pub lore_and_agentic_bytes: usize,
    pub processes: Vec<OsProcessTelemetryDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HelpTopicDto {
    pub id: String,
    pub icon: String,
    pub title: String,
    pub summary: String,
    pub content_html: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AboutInfoDto {
    pub name: String,
    pub version: String,
    pub is_prerelease: bool,
    pub license: String,
    pub description: String,
    pub repository: String,
    pub mcp_port: u16,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckDto {
    pub current_version: String,
    pub latest_version: String,
    pub tag_name: String,
    pub release_name: String,
    pub html_url: String,
    pub notes_preview: String,
    pub published_at: Option<String>,
    pub prerelease: bool,
    pub is_update_available: bool,
    pub checked_prereleases: bool,
}

#[tauri::command]
pub fn get_task_manager_telemetry(
    state: State<'_, AppState>,
) -> AppResult<TaskManagerTelemetryDto> {
    let mut sys = System::new();
    sys.refresh_memory();
    sys.refresh_cpu_all();
    sys.refresh_processes(ProcessesToUpdate::All, true);

    let self_pid = Pid::from_u32(std::process::id());
    let mut selected_pids: HashSet<Pid> = HashSet::new();
    selected_pids.insert(self_pid);

    for _ in 0..3 {
        for (pid, proc_info) in sys.processes() {
            if let Some(parent) = proc_info.parent() {
                if selected_pids.contains(&parent) {
                    selected_pids.insert(*pid);
                }
            }
        }
    }

    let mut processes: Vec<OsProcessTelemetryDto> = selected_pids
        .iter()
        .filter_map(|pid| {
            sys.process(*pid).map(|proc_info| OsProcessTelemetryDto {
                pid: pid.as_u32(),
                name: proc_info.name().to_string_lossy().to_string(),
                status: format!("{:?}", proc_info.status()),
                cpu_percent: proc_info.cpu_usage(),
                memory_bytes: proc_info.memory(),
            })
        })
        .collect();

    let self_u32 = self_pid.as_u32();
    processes.sort_by_key(|p| if p.pid == self_u32 { 0 } else { p.pid });

    let process_memory_bytes: u64 = processes.iter().map(|p| p.memory_bytes).sum();

    let mem_stats = state
        .handler
        .with_project(|proj| proj.memory_stats())
        .unwrap_or_default();

    let os_name = System::name().unwrap_or_else(|| std::env::consts::OS.to_string());

    Ok(TaskManagerTelemetryDto {
        app_version: ensemble_core::APP_VERSION.to_string(),
        os_name,
        cpu_count: sys.cpus().len(),
        total_memory_bytes: sys.total_memory(),
        used_memory_bytes: sys.used_memory(),
        process_memory_bytes,
        loaded_chapters: mem_stats.loaded_chapters,
        offloaded_chapters: mem_stats.offloaded_chapters,
        autosaved_dirty_chapters: mem_stats.autosaved_dirty_chapters,
        active_chapter_ram_bytes: mem_stats.active_chapter_ram_bytes,
        offloaded_disk_bytes: mem_stats.offloaded_disk_bytes,
        work_skin_css_bytes: mem_stats.work_skin_css_bytes,
        metadata_and_snapshots_bytes: mem_stats.metadata_and_snapshots_bytes,
        lore_and_agentic_bytes: mem_stats.lore_and_agentic_bytes,
        processes,
    })
}

#[tauri::command]
pub async fn get_local_ai_readiness() -> AppResult<ensemble_core::LocalAiReadinessReport> {
    tokio::task::spawn_blocking(ensemble_core::probe_local_ai_readiness)
        .await
        .map_err(|e| AppError::Network(format!("Hardware readiness check failed: {}", e)))
}

pub fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

#[tauri::command]
pub fn get_help_topics() -> AppResult<Vec<HelpTopicDto>> {
    let discovery_path = escape_html(&McpServer::discovery_file_path());
    let app_exe = escape_html(
        &std::env::current_exe()
            .ok()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "ensemble".to_string()),
    );

    Ok(vec![
        HelpTopicDto {
            id: "getting-started".to_string(),
            icon: "rocket_launch".to_string(),
            title: "1. Getting Started & Exporting to AO3".to_string(),
            summary: "Single-file .ao3proj containers, Beta native ZSTD compression, .eff preview format, and AO3 HTML export.".to_string(),
            content_html: r#"
<h2>Getting Started &amp; Project Archives (.ao3proj / .eff)</h2>
<p>By default, Ensemble saves stories, chapters, Work Skin CSS, snapshots, and Lore Graphs inside a standard PKZIP <code>.ao3proj</code> archive. Note that project archives are compressed rather than encrypted at rest.</p>
<ul>
  <li><strong>Native ZSTD Compression (Beta):</strong> In earlier Qt/C++ versions, ZSTD output proved too complex, unstable, and error-prone and had to be pulled. Ensemble 1.3.x brings genuine native Rust ZSTD compression behind an opt-in Beta flag in <strong>Settings &gt; Flags</strong>. Keep backups of non-compressed <code>.ao3proj</code> files while testing; ZSTD is targeted to become the default in 1.5.x or earlier.</li>
  <li><strong>Legacy JSON v1 &amp; .eff Preview:</strong> Legacy JSON <code>.ao3proj</code> support is disabled by default (planned for phase-out in 1.5.x). The 3-letter <strong>Ensemble Fanfic File (<code>.eff</code>)</strong> container (MIME: <code>application/vnd.ensemble.takoluka+eff</code>) is also available as a Beta Preview in Flags.</li>
  <li><strong>New or Open Project:</strong> Use <kbd>Ctrl+N</kbd> to start a new story or <kbd>Ctrl+O</kbd> to open an existing project file.</li>
  <li><strong>Chapter Memory Offloading:</strong> Inactive chapters are unloaded to disk cache and autosave so large multi-chapter works stay responsive.</li>
  <li><strong>Posting to AO3:</strong> Click <strong>Copy AO3 HTML</strong> in the titlebar (<kbd>Ctrl+Shift+C</kbd>) to copy sanitized AO3 markup into AO3's HTML editor.</li>
</ul>
"#.to_string(),
        },
        HelpTopicDto {
            id: "work-skins".to_string(),
            icon: "brush".to_string(),
            title: "2. Rich Text, Work Skins & Diagnostics".to_string(),
            summary: "WYSIWYG prose editing, Raw HTML source view, #workskin CSS classes, and live linting.".to_string(),
            content_html: r#"
<h2>Rich Text, Raw HTML &amp; AO3 Work Skins</h2>
<p>Compose in <strong>Rich Text</strong> or switch to <strong>Raw HTML</strong> and <strong>Work Skin CSS</strong> tabs without losing cursor position or undo history.</p>
<ul>
  <li><strong>Permitted AO3 Markup:</strong> AO3 strips <code>&lt;script&gt;</code>, <code>&lt;style&gt;</code>, and inline <code>style=</code> attributes. Define reusable classes in <code>workskin.css</code> scoped to <code>#workskin</code> instead.</li>
  <li><strong>Live Preview (<kbd>Ctrl+P</kbd>):</strong> Inspect your chapter beside the editor in either AO3 Reversi Dark or Paper Light mode.</li>
  <li><strong>Diagnostics Strip:</strong> Click any HTML or CSS warning to jump directly to the offending line in the source editor.</li>
</ul>
"#.to_string(),
        },
        HelpTopicDto {
            id: "mcp-agents".to_string(),
            icon: "hub".to_string(),
            title: "3. Embedded MCP Server & AI Agents".to_string(),
            summary: "Private Local OS IPC transport via --mcp-bridge, conditional approvals, and opt-in Streamable HTTP.".to_string(),
            content_html: format!(
                r#"
<h2>Embedded Model Context Protocol (MCP) Server</h2>
<p>Ensemble runs a native <code>rmcp</code> server over a private Local OS IPC socket/pipe (zero listening TCP ports by default) and writes connection metadata to <code>{}</code> (<code>0600</code>).</p>
<pre><code>{{
  "mcpServers": {{
    "ensemble-ao3-typewriter": {{
      "command": "{}",
      "args": ["--mcp-bridge"]
    }}
  }}
}}</code></pre>
<p>In <strong>Settings &gt; AI Agents &amp; MCP</strong> you can switch between <strong>Ask Before Write</strong>, <strong>Always Allow</strong>, and <strong>Read-Only</strong>, toggle conditional security flags, or opt into loopback Bearer-authenticated Streamable HTTP.</p>
"#,
                discovery_path, app_exe
            ),
        },
        HelpTopicDto {
            id: "lore-history".to_string(),
            icon: "history".to_string(),
            title: "4. Lore Graph (.grph) & Story Snapshots".to_string(),
            summary: "Declarative .grph worldbuilding maps, timeline events, and unified diff snapshots.".to_string(),
            content_html: r#"
<h2>Lore Graph (.grph) &amp; Revision Snapshots</h2>
<p>Track characters, locations, factions, timeline events, and story revisions directly inside your <code>.ao3proj</code> file.</p>
<ul>
  <li><strong>Lore Graph DSL:</strong> Stored in <code>lore/graphs/data.grph</code> using declarative <code>node</code>, <code>box</code>, <code>followup</code>, and connector statements.</li>
  <li><strong>Story Snapshots:</strong> Capture named checkpoints in <strong>Snapshots &amp; History</strong> and inspect unified line-by-line diffs against your working draft.</li>
</ul>
"#.to_string(),
        },
        HelpTopicDto {
            id: "plugins-sdk".to_string(),
            icon: "extension".to_string(),
            title: "5. Sandboxed Plugins (.er) & UI SDK".to_string(),
            summary: "Memory-bounded .er scripting engine, isolated storage, and exposed ui.* widgets.".to_string(),
            content_html: r#"
<h2>Sandboxed Plugins (.er) &amp; Exposed UI SDK</h2>
<p>Extend Ensemble with Python-like <code>.er</code> scripts executed inside a strict <code>#![forbid(unsafe_code)]</code> AST sandbox.</p>
<ul>
  <li><strong>Resource Watchdog:</strong> Each invocation is bounded to an 8 MB heap limit and 150,000 instructions / 250 ms timeout.</li>
  <li><strong>Isolated Storage (<code>storage.*</code>):</strong> Per-plugin UIDP storage capped at 5 MB with strict key validation.</li>
  <li><strong>Safe UI Windows (<code>ui.*</code>):</strong> Build dialogs from curated labels, inputs, text areas, and callback buttons without direct DOM or OS access.</li>
  <li><strong>Editor Accessibility:</strong> Decorate functions with <code>@on_toolbar_click("Label")</code> or <code>@on_context_menu("Label")</code>, or call <code>ui.register_context_menu("Label", "callback")</code> to surface tools under the editor right-click <strong>Plugins</strong> menu and sidebar session list.</li>
</ul>
"#.to_string(),
        },
        HelpTopicDto {
            id: "security-shortcuts".to_string(),
            icon: "shield".to_string(),
            title: "6. Security, Privacy & Keyboard Shortcuts".to_string(),
            summary: "HTTPS-only plugin quarantine, AO3 cookie handling, Task Manager, and hotkeys.".to_string(),
            content_html: r#"
<h2>Security &amp; Keyboard Shortcuts</h2>
<p>Plugin network access (<code>http.*</code>) is disabled by default, requires explicit per-domain approval, enforces <code>https://</code> with zero redirects, and automatically quarantines homograph or Punycode spoofing attempts.</p>
<table>
  <thead>
    <tr><th>Shortcut</th><th>Action</th></tr>
  </thead>
  <tbody>
    <tr><td><kbd>Ctrl+N</kbd> / <kbd>Ctrl+O</kbd></td><td>New Project / Open Project</td></tr>
    <tr><td><kbd>Ctrl+S</kbd> / <kbd>Ctrl+Shift+S</kbd></td><td>Save / Save As</td></tr>
    <tr><td><kbd>Ctrl+P</kbd></td><td>Toggle Live AO3 Sideview Preview</td></tr>
    <tr><td><kbd>Ctrl+Shift+C</kbd></td><td>Copy Sanitized AO3 Chapter HTML</td></tr>
    <tr><td><kbd>Ctrl+Shift+M</kbd></td><td>Open Task Manager &amp; Resource Monitor</td></tr>
    <tr><td><kbd>Ctrl+,</kbd> / <kbd>F1</kbd></td><td>Settings / Help Guide</td></tr>
  </tbody>
</table>
"#.to_string(),
        },
    ])
}

#[tauri::command]
pub fn get_about_info(state: State<'_, AppState>) -> AppResult<AboutInfoDto> {
    let version = ensemble_core::APP_VERSION;
    Ok(AboutInfoDto {
        name: "Ensemble".to_string(),
        version: version.to_string(),
        is_prerelease: UpdateChecker::is_prerelease_version(version),
        license: "MIT".to_string(),
        description: "Local-first AO3 fanfiction writing studio with live Work Skin preview, HTML diagnostics, lore mapping, and embedded MCP.".to_string(),
        repository: "https://github.com/Ensemble-by-MizProject/ensemble".to_string(),
        mcp_port: state.mcp_port,
    })
}

fn truncate_notes_preview(body: &str, max_chars: usize) -> String {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let mut chars = trimmed.chars();
    let preview: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{}...", preview.trim_end())
    } else {
        preview
    }
}

#[tauri::command]
pub async fn check_for_updates(include_prereleases: Option<bool>) -> AppResult<UpdateCheckDto> {
    let current_ver = ensemble_core::APP_VERSION;
    let use_prereleases =
        include_prereleases.unwrap_or_else(|| UpdateChecker::is_prerelease_version(current_ver));

    let info = tokio::task::spawn_blocking(move || {
        UpdateChecker::new(current_ver).check_for_updates_with_channel(use_prereleases)
    })
    .await
    .map_err(|e| AppError::Network(format!("Update check task failed: {}", e)))?
    .map_err(AppError::Network)?;

    let notes_preview = truncate_notes_preview(&info.body, 600);
    let release_name = if info.name.is_empty() {
        info.tag_name.clone()
    } else {
        info.name
    };

    Ok(UpdateCheckDto {
        current_version: if info.current_version.is_empty() {
            current_ver.to_string()
        } else {
            info.current_version
        },
        latest_version: info.version,
        tag_name: info.tag_name,
        release_name,
        html_url: info.html_url,
        notes_preview,
        published_at: info.published_at.map(|dt| dt.to_rfc3339()),
        prerelease: info.prerelease,
        is_update_available: info.is_update_available,
        checked_prereleases: use_prereleases,
    })
}

/// Restricts external reference browser launches to an explicit HTTPS allowlist.
pub fn validate_external_reference_url(raw: &str) -> AppResult<Url> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control()) {
        return Err(AppError::Validation("External URL is empty or invalid.".to_string()));
    }
    let parsed = Url::parse(trimmed)
        .map_err(|_| AppError::Validation("Invalid external URL.".to_string()))?;
    if parsed.scheme() != "https"
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.port().is_some()
    {
        return Err(AppError::Validation(
            "Only standard HTTPS external reference URLs without credentials are allowed."
                .to_string(),
        ));
    }

    let host = parsed
        .host_str()
        .map(|h| h.to_ascii_lowercase())
        .unwrap_or_default();
    let allowed = match host.as_str() {
        "canirun.ai" | "www.canirun.ai" => true,
        "github.com" => parsed
            .path()
            .to_ascii_lowercase()
            .starts_with("/ensemble-by-mizproject/"),
        _ => false,
    };

    if !allowed {
        return Err(AppError::Validation(format!(
            "External reference host '{}' is not on the allowlist.",
            host
        )));
    }
    Ok(parsed)
}

#[tauri::command]
pub async fn open_external_reference_url(url: String) -> AppResult<()> {
    let parsed = validate_external_reference_url(&url)?;
    let url_str = parsed.to_string();

    #[cfg(target_os = "linux")]
    let spawn_res = Command::new("xdg-open").arg(&url_str).spawn();

    #[cfg(target_os = "macos")]
    let spawn_res = Command::new("open").arg(&url_str).spawn();

    #[cfg(target_os = "windows")]
    let spawn_res = Command::new("cmd").args(["/C", "start", "", &url_str]).spawn();

    spawn_res.map_err(|e| AppError::Network(format!("Could not open external browser: {}", e)))?;
    Ok(())
}
