use ensemble_core::ProjectMemoryStats;
use ensemble_plugin_engine::manager::PluginMetadata;
use serde::Serialize;
use std::sync::OnceLock;
use std::time::Instant;
use sysinfo::{MemoryRefreshKind, System};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
pub(super) mod windows;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OsProcessTelemetryDto {
    pub pid: u32,
    pub name: String,
    pub start_id: String,
    pub cpu_time_ms: f64,
    pub resident_bytes: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginTelemetryDto {
    id: String,
    name: String,
    enabled: bool,
    quarantined: bool,
    has_error: bool,
    peak_memory_bytes: usize,
    last_exec_ms: u64,
    successful_runs: u64,
}

impl From<&PluginMetadata> for PluginTelemetryDto {
    fn from(meta: &PluginMetadata) -> Self {
        Self {
            id: meta.id.clone(),
            name: meta.name.clone(),
            enabled: meta.enabled,
            quarantined: meta.quarantined,
            has_error: !meta.last_error.is_empty(),
            peak_memory_bytes: meta.peak_memory_bytes,
            last_exec_ms: meta.last_exec_ms,
            successful_runs: meta.successful_runs,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectTelemetryDto {
    loaded_chapters: usize,
    offloaded_chapters: usize,
    dirty_chapters: usize,
    chapter_buffer_bytes: usize,
    offloaded_disk_bytes: usize,
    work_skin_css_bytes: usize,
    metadata_and_snapshots_bytes: usize,
    lore_and_agentic_bytes: usize,
}

impl From<ProjectMemoryStats> for ProjectTelemetryDto {
    fn from(stats: ProjectMemoryStats) -> Self {
        Self {
            loaded_chapters: stats.loaded_chapters,
            offloaded_chapters: stats.offloaded_chapters,
            dirty_chapters: stats.autosaved_dirty_chapters,
            chapter_buffer_bytes: stats.active_chapter_ram_bytes,
            offloaded_disk_bytes: stats.offloaded_disk_bytes,
            work_skin_css_bytes: stats.work_skin_css_bytes,
            metadata_and_snapshots_bytes: stats.metadata_and_snapshots_bytes,
            lore_and_agentic_bytes: stats.lore_and_agentic_bytes,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskManagerTelemetryDto {
    pub sampled_at_ms: f64,
    pub main_pid: u32,
    pub total_memory_bytes: u64,
    pub used_memory_bytes: u64,
    pub processes: Vec<OsProcessTelemetryDto>,
    pub plugins: Option<Vec<PluginTelemetryDto>>,
    pub project: Option<ProjectTelemetryDto>,
    pub mcp_running: bool,
    pub mcp_clients: usize,
    pub ao3_browser_open: bool,
    pub plugin_browsers: usize,
    pub plugin_windows: usize,
}

pub(super) fn sample(#[cfg(windows)] webview_pids: Vec<u32>) -> TaskManagerTelemetryDto {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    let origin = ORIGIN.get_or_init(Instant::now);

    // sysinfo 0.32 enumerates other processes even with a PID filter. Use it for RAM only.
    let mut system = System::new();
    system.refresh_memory_specifics(MemoryRefreshKind::new().with_ram());
    #[cfg(target_os = "linux")]
    let processes = linux::processes();
    #[cfg(target_os = "macos")]
    let processes = macos::processes();
    #[cfg(windows)]
    let processes = windows::processes(webview_pids);
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    let processes = Vec::new();

    TaskManagerTelemetryDto {
        sampled_at_ms: origin.elapsed().as_secs_f64() * 1000.0,
        main_pid: std::process::id(),
        total_memory_bytes: system.total_memory(),
        used_memory_bytes: system.used_memory(),
        processes,
        project: None,
        plugins: None,
        mcp_running: false,
        mcp_clients: 0,
        ao3_browser_open: false,
        plugin_browsers: 0,
        plugin_windows: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_metrics_exclude_paths_errors_and_permissions() {
        let meta = PluginMetadata {
            id: "test".into(),
            name: "Example".into(),
            file_path: "private path".into(),
            last_error: "private error".into(),
            peak_memory_bytes: 901,
            last_exec_ms: 12,
            enabled: true,
            ..Default::default()
        };
        let dto = serde_json::to_value(PluginTelemetryDto::from(&meta)).unwrap();
        assert_eq!(dto["peakMemoryBytes"], 901);
        assert_eq!(dto["lastExecMs"], 12);
        assert_eq!(dto["hasError"], true);
        assert!(!dto.to_string().contains("private"));
        assert!(dto.get("permissions").is_none());
        assert!(dto.get("pid").is_none());
    }
}
