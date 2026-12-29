use crate::types::IntegrationInstallReport;
use ensemble_core::fs_secure::write_private_file;
use ensemble_mcp::{extract_skills_to_root, list_available_skills};
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use tokio::process::Command;

pub(crate) const PLUGIN_NAME: &str = "ensemble";
pub(crate) const SERVER_KEY: &str = "ensemble-ao3-typewriter";

const BUNDLED_AGENTS_RULE: &str =
    include_str!("../../../../resources/agent-kit/agy-plugin/rules/AGENTS.md");

pub fn default_agy_plugin_dir(home: &Path) -> PathBuf {
    home.join(".gemini/config/plugins").join(PLUGIN_NAME)
}

pub fn default_agy_mcp_config_path(home: &Path) -> PathBuf {
    home.join(".gemini/antigravity/mcp_config.json")
}

pub fn check_plugin_and_mcp_installed(home: &Path) -> (bool, bool, usize) {
    let plugin_dir = default_agy_plugin_dir(home);
    let plugin_installed = plugin_dir.join("plugin.json").is_file();
    let skills_count = fs::read_dir(plugin_dir.join("skills"))
        .map(|rd| rd.flatten().filter(|e| e.path().join("SKILL.md").is_file()).count())
        .unwrap_or(0);

    let plugin_mcp_path = plugin_dir.join("mcp_config.json");
    let mut mcp_registered = fs::read_to_string(&plugin_mcp_path)
        .map(|raw| raw.contains(SERVER_KEY))
        .unwrap_or(false);
    if !mcp_registered {
        let mcp_path = default_agy_mcp_config_path(home);
        mcp_registered = fs::read_to_string(&mcp_path)
            .map(|raw| raw.contains(SERVER_KEY) || raw.contains("\"ensemble\""))
            .unwrap_or(false);
    }
    if !mcp_registered {
        let global_mcp = home.join(".gemini/config/mcp_config.json");
        mcp_registered = fs::read_to_string(&global_mcp)
            .map(|raw| raw.contains(SERVER_KEY) || raw.contains("\"ensemble\""))
            .unwrap_or(false);
    }
    (plugin_installed, mcp_registered, skills_count)
}

/// Installs the native Antigravity plugin folder (`~/.gemini/config/plugins/ensemble`),
/// syncs all bundled and enabled community skills, updates `mcp_config.json`,
/// and registers via `agy mcp add` + `agy plugin validate` when `agy` is available.
pub async fn install_antigravity_integration(
    home: &Path,
    agy_binary: Option<&Path>,
    executable_path: &str,
    skills_root: &Path,
) -> IntegrationInstallReport {
    install_antigravity_integration_with_options(home, agy_binary, executable_path, skills_root, false)
        .await
}

pub async fn install_antigravity_integration_with_options(
    home: &Path,
    agy_binary: Option<&Path>,
    executable_path: &str,
    skills_root: &Path,
    force: bool,
) -> IntegrationInstallReport {
    let mut report = IntegrationInstallReport {
        provider_id: "antigravity".to_string(),
        success: false,
        plugin_dir: None,
        mcp_config_updated: false,
        agy_mcp_registered: false,
        bundled_skills_synced: 0,
        community_skills_synced: 0,
        validation_output: String::new(),
        warnings: Vec::new(),
        errors: Vec::new(),
    };

    let clean_exe = if executable_path.trim().is_empty() {
        "ensemble"
    } else {
        executable_path.trim()
    };

    let plugin_dir = default_agy_plugin_dir(home);
    if force {
        if let Some(agy) = agy_binary {
            let _ = Command::new(agy)
                .args(["plugin", "disable", PLUGIN_NAME])
                .output()
                .await;
        }
        let expected_parent = home.join(".gemini/config/plugins");
        if plugin_dir.parent() == Some(expected_parent.as_path()) {
            if let Ok(meta) = fs::symlink_metadata(&plugin_dir) {
                if meta.file_type().is_symlink() {
                    report.errors.push(
                        "Refused to force-reinstall over symlinked Antigravity plugin directory."
                            .to_string(),
                    );
                    return report;
                }
                if let Err(e) = fs::remove_dir_all(&plugin_dir) {
                    report.warnings.push(format!(
                        "Could not remove previous Antigravity plugin directory: {}",
                        e
                    ));
                }
            }
        }
    }
    let rules_dir = plugin_dir.join("rules");
    let plugin_skills_dir = plugin_dir.join("skills");

    if let Err(e) = fs::create_dir_all(&rules_dir).and_then(|_| fs::create_dir_all(&plugin_skills_dir)) {
        report.errors.push(format!("Failed creating Antigravity plugin dir: {}", e));
        return report;
    }

    let plugin_json = json!({
        "name": PLUGIN_NAME,
        "displayName": "Ensemble",
        "version": ensemble_core::APP_VERSION,
        "description": "Connect Google Antigravity directly to your local Ensemble creative writing studio with canon research, craft skills, lore graphs, and AO3 HTML/CSS tools.",
        "author": {
            "name": "MizProject / Ensemble Contributors"
        },
        "keywords": [
            "ensemble",
            "ao3",
            "fanfiction",
            "writing",
            "lore",
            "workskin",
            "mcp"
        ],
        "suggestedPrompts": [
            "Summarize my open Ensemble project, active chapter, and any HTML/CSS lint problems.",
            "Verify canon facts for a crossover character and log [Verified Canon] vs [AU / Twist Divergence] notes in Lore.",
            "Review Chapter 1 pacing and voice before drafting the next scene in #workskin-compliant AO3 HTML."
        ]
    });
    let plugin_json_path = plugin_dir.join("plugin.json");
    match serde_json::to_vec_pretty(&plugin_json)
        .map_err(|e| e.to_string())
        .and_then(|bytes| write_private_file(&plugin_json_path, &bytes).map_err(|e| e.to_string()))
    {
        Ok(()) => report.plugin_dir = Some(plugin_dir.to_string_lossy().to_string()),
        Err(e) => report.errors.push(format!("Failed writing plugin.json: {}", e)),
    }

    let plugin_mcp = json!({
        "mcpServers": {
            SERVER_KEY: {
                "command": clean_exe,
                "args": ["--mcp-bridge"]
            }
        }
    });
    match serde_json::to_vec_pretty(&plugin_mcp)
        .map_err(|e| e.to_string())
        .and_then(|bytes| write_private_file(&plugin_dir.join("mcp_config.json"), &bytes).map_err(|e| e.to_string()))
    {
        Ok(()) => {
            report.mcp_config_updated = true;
            report.agy_mcp_registered = true;
        }
        Err(e) => report.warnings.push(format!("Could not write plugin mcp_config.json: {}", e)),
    }

    if let Err(e) = write_private_file(&rules_dir.join("AGENTS.md"), BUNDLED_AGENTS_RULE.as_bytes()) {
        report.warnings.push(format!("Could not write plugin rules/AGENTS.md: {}", e));
    }

    match extract_skills_to_root(&plugin_skills_dir) {
        Ok(paths) => report.bundled_skills_synced = paths.len(),
        Err(e) => report.errors.push(format!("Failed extracting bundled skills: {}", e)),
    }

    // Sync enabled community skills from Ensemble's skills root, skipping symlinks and disabled items.
    for skill in list_available_skills(skills_root) {
        if skill.source == "bundled" || !skill.enabled || skill.revoked {
            continue;
        }
        let Some(ref src_raw) = skill.installed_path else {
            continue;
        };
        let src_path = Path::new(src_raw);
        let Ok(meta) = fs::symlink_metadata(src_path) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_file() {
            continue;
        }
        let safe_dir_name = format!("{}--{}", skill.author, skill.slug)
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            .collect::<String>();
        if safe_dir_name.is_empty() {
            continue;
        }
        let dest_dir = plugin_skills_dir.join(safe_dir_name);
        if fs::create_dir_all(&dest_dir).is_ok() {
            if let Ok(bytes) = fs::read(src_path) {
                if write_private_file(&dest_dir.join("SKILL.md"), &bytes).is_ok() {
                    report.community_skills_synced += 1;
                }
            }
        }
    }

    // Remove duplicate global Ensemble MCP entries so only the plugin-scoped mcp_config.json is mounted.
    if let Err(e) = prune_duplicate_global_mcp_entries(home) {
        report.warnings.push(e);
    }

    if let Some(agy) = agy_binary {
        // Validate and enable plugin (the plugin ships its own mcp_config.json; skip `agy mcp add` to avoid duplicates).
        if let Ok(val_out) = Command::new(agy)
            .args(["plugin", "validate", &plugin_dir.to_string_lossy(), "--json"])
            .output()
            .await
        {
            let combined = format!(
                "{}{}",
                String::from_utf8_lossy(&val_out.stdout),
                String::from_utf8_lossy(&val_out.stderr)
            )
            .trim()
            .to_string();
            report.validation_output = combined;
            if !val_out.status.success() {
                report.warnings.push("agy plugin validate returned warnings or errors.".to_string());
            }
        }

        let _ = Command::new(agy)
            .args(["plugin", "enable", PLUGIN_NAME])
            .output()
            .await;
    } else {
        report
            .warnings
            .push("Antigravity CLI ('agy') not found; wrote local plugin files only.".to_string());
    }

    report.success = report.errors.is_empty();
    report
}

fn prune_duplicate_global_mcp_entries(home: &Path) -> Result<(), String> {
    let global_paths = [
        default_agy_mcp_config_path(home),
        home.join(".gemini/config/mcp_config.json"),
    ];
    for config_path in global_paths {
        if !config_path.is_file() {
            continue;
        }
        let raw = fs::read_to_string(&config_path)
            .map_err(|e| format!("Failed reading {}: {}", config_path.display(), e))?;
        let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&raw) else {
            continue;
        };
        let mut changed = false;
        if let Some(servers) = value.get_mut("mcpServers").and_then(|v| v.as_object_mut()) {
            if servers.remove("ensemble").is_some() {
                changed = true;
            }
            if servers.remove(SERVER_KEY).is_some() {
                changed = true;
            }
        }
        if changed {
            let bytes = serde_json::to_vec_pretty(&value)
                .map_err(|e| format!("Failed serializing {}: {}", config_path.display(), e))?;
            write_private_file(&config_path, &bytes)
                .map_err(|e| format!("Failed writing {}: {}", config_path.display(), e))?;
        }
    }
    Ok(())
}
