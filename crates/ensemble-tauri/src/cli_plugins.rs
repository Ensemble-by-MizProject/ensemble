use crate::commands::marketplace::{
    evaluate_skill_candidate, sync_revocations_internal, MarketplacePluginEntryDto,
};
use clap::{Args, Subcommand};
use ensemble_mcp::{
    import_validated_community_skill, inspect_local_skill_package, inspect_skill_file,
    install_local_skill_package_candidates, install_remote_skill_bytes,
    is_supported_skill_package_path, list_available_skills, match_pack_revocation,
    match_skill_revocation, remove_community_source_entry, validate_skill_slug, CatalogDto,
    McpAgentInstaller, RemoteSkillInstallCandidate, SkillSecurityReport,
};
use ensemble_net::skill_fetcher::{
    fetch_feed_json, fetch_repo_skills_zip_in_memory, fetch_sealed_bundle_manifest,
    fetch_single_skill_markdown, parse_skill_source_input, probe_github_sealed_release,
    probe_github_sealed_tag_for_commit, probe_github_specific_sealed_tag,
    verify_pack_against_sealed_manifest, verify_single_skill_against_sealed_manifest,
    FeedFetchResult, MarketplaceEndpointsConfig, SkillSourceTarget,
};
use ensemble_net::{
    check_github_official_ci, fetch_unverified_github_plugins_from_head,
    fetch_unverified_github_skills_from_head, fetch_verified_github_plugin_release,
    parse_github_repo_shorthand, FetchedPluginFile, OFFICIAL_PLUGIN_CI_NEEDLE,
    OFFICIAL_SKILL_CI_NEEDLE,
};
use ensemble_plugin_engine::{PluginManager, PluginPermissions, PluginScanner};
use ensemble_theme::AppSettings;
use ensemble_third_party_agents_integration::{
    run_orchestrated_turn, AgentEffortLevel, AgentExecutionMode, AgentStreamEvent,
    AgentTurnRequest, CloudAgentRegistry, OrchestratorRequest, SideQuestionRequest, StreamSink,
};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Subcommand, Debug, Clone, PartialEq, Eq)]
pub enum CliCommand {
    /// Send a prompt to a local llama.cpp server and print the reply
    Llama {
        #[arg(long, default_value = ensemble_mcp::llama::DEFAULT_ENDPOINT)]
        endpoint: String,
        /// Model ID (auto-detected for single-model servers)
        #[arg(long, default_value = "")]
        model: String,
        /// Share only the open project's title and chapter and word counts via MCP
        #[arg(long)]
        include_project: bool,
        /// Prompt text, or - to read from stdin
        prompt: String,
    },
    /// Manage Ensemble .er plugins (Marketplace default, -gh for direct GitHub)
    Plugin {
        #[command(subcommand)]
        action: PluginCliAction,
    },
    /// Manage Ensemble community skills (Marketplace default, -gh for direct GitHub)
    Skill {
        #[command(subcommand)]
        action: SkillCliAction,
    },
    /// Manage and run third-party cloud agent integrations (Antigravity and Orchestrator)
    Agent {
        #[command(subcommand)]
        action: AgentCliAction,
    },
}

#[derive(Subcommand, Debug, Clone, PartialEq, Eq)]
pub enum PluginCliAction {
    /// Install a .er plugin from the Ensemble Marketplace, GitHub (-gh), or a local path
    Install(InstallPluginArgs),
    /// Uninstall installed .er plugins
    Uninstall(UninstallArgs),
    /// List installed .er plugins
    List,
}

#[derive(Subcommand, Debug, Clone, PartialEq, Eq)]
pub enum SkillCliAction {
    /// Install community skills from the Ensemble Marketplace, GitHub (-gh), or a local path
    Install(InstallSkillArgs),
    /// Uninstall installed community skills
    Uninstall(UninstallArgs),
    /// List installed community skills (pass --all to include bundled skills)
    List {
        /// Include bundled Ensemble core skills
        #[arg(long = "all")]
        all: bool,
    },
}

#[derive(Subcommand, Debug, Clone, PartialEq, Eq)]
pub enum AgentCliAction {
    /// Show detected cloud agent CLIs, sign-in status, plugin/MCP setup, and Chromium status
    Status,
    /// Show live quota and remaining limits across registered cloud agents
    Usage,
    /// List available models from a cloud agent provider
    Models {
        /// Provider ID (default: antigravity)
        #[arg(default_value = "antigravity")]
        provider: String,
    },
    /// Install Ensemble's native plugin, MCP server entry, and skills into a cloud agent
    Install {
        /// Provider ID (default: antigravity)
        #[arg(default_value = "antigravity")]
        provider: String,
        /// Remove existing plugin/bridge files and perform a clean reinstall
        #[arg(long)]
        force: bool,
    },
    /// Send a prompt to a cloud agent and stream its reply
    Ask {
        /// Provider ID (default: antigravity)
        #[arg(long, default_value = "antigravity")]
        provider: String,
        /// Optional model ID
        #[arg(long, default_value = "")]
        model: String,
        /// Reasoning effort level (low|medium|high|xhigh)
        #[arg(long, default_value = "medium")]
        effort: String,
        /// Existing conversation ID to continue
        #[arg(long, default_value = "")]
        conversation: String,
        /// Use Full Power mode instead of Safe Mode --sandbox
        #[arg(long = "full-power")]
        full_power: bool,
        /// Run as an ephemeral /yeah-side-question without continuing a thread
        #[arg(long = "side-question")]
        side_question: bool,
        /// Prompt text, or - to read from stdin
        prompt: String,
    },
    /// Run a verified 3-stage Agent A (plan) -> Agent B (execute) -> Agent A (check) turn
    Orchestrate {
        /// Planner/verifier provider ID
        #[arg(long, default_value = "antigravity")]
        planner_provider: String,
        /// Planner/verifier model ID
        #[arg(long, default_value = "")]
        planner_model: String,
        /// Executor provider ID
        #[arg(long, default_value = "antigravity")]
        worker_provider: String,
        /// Executor model ID
        #[arg(long, default_value = "")]
        worker_model: String,
        /// Reasoning effort level (low|medium|high|xhigh)
        #[arg(long, default_value = "medium")]
        effort: String,
        /// Max revision rounds before escalating for human review (1 to 3)
        #[arg(long, default_value_t = 2)]
        max_review_rounds: u8,
        /// Skip Agent A's post-execution verification check
        #[arg(long = "no-review")]
        no_review: bool,
        /// Use Full Power mode for executor execution
        #[arg(long = "full-power")]
        full_power: bool,
        /// Prompt text, or - to read from stdin
        prompt: String,
    },
    /// Run a HAA2A (Human and Agent to Agent) group chat round or plan & execute with a cheaper model
    Haa2a {
        /// Provider for every participant in this room
        #[arg(long, default_value = "antigravity")]
        provider: String,
        /// Turn order: in-order or all-at-once
        #[arg(long, default_value = "in-order")]
        order: String,
        /// Optional comma-separated participants as alias:model (default: Lead, Critic, Drafter)
        #[arg(long, default_value = "")]
        agents: String,
        /// Optional cheaper executor model to plan & execute the room discussion
        #[arg(long, default_value = "")]
        execute_with: String,
        /// Use Full Power mode
        #[arg(long = "full-power")]
        full_power: bool,
        /// Prompt text, or - to read from stdin
        prompt: String,
    },
    /// List saved Agent Chat, Orchestrate, and HAA2A conversation IDs and agent stats
    Chats {
        /// Project key (file path or title; defaults to 'default')
        #[arg(long, default_value = "default")]
        project: String,
    },
}

#[derive(Args, Debug, Clone, PartialEq, Eq)]
pub struct InstallPluginArgs {
    /// Install from a local .er file or directory path (supports Windows and Linux paths)
    #[arg(long = "local", value_name = "PATH", conflicts_with_all = ["source", "github"])]
    pub local: Option<PathBuf>,

    /// Index and fetch directly from GitHub instead of the Ensemble Marketplace (also accepts -gh)
    #[arg(long = "gh", alias = "github")]
    pub github: bool,

    /// DANGER: Bypass the Ensemble official CI verification gate when installing a plugin with -gh. Using this flag can endanger your computer by allowing untrusted or unaudited scripts.
    #[arg(long = "allow-unverified-plugins")]
    pub allow_unverified_plugins: bool,

    /// Marketplace plugin ID/name/repo, or GitHub owner/repo or URL when -gh is set
    #[arg(value_name = "SOURCE")]
    pub source: Option<String>,

    /// Optional comma-separated plugin ID filter
    #[arg(long = "only", value_name = "IDS")]
    pub only: Option<String>,

    /// Skip confirmation prompts after security audit passes (never bypasses revocations)
    #[arg(short = 'y', long = "yes")]
    pub yes: bool,

    /// Allow overwriting an existing plugin with the same ID
    #[arg(long = "overwrite")]
    pub overwrite: bool,
}

#[derive(Args, Debug, Clone, PartialEq, Eq)]
pub struct InstallSkillArgs {
    /// Install from a local .md, .tar.gz, .tgz, .zip, or directory path (supports Windows and Linux paths)
    #[arg(long = "local", value_name = "PATH", conflicts_with_all = ["source", "github"])]
    pub local: Option<PathBuf>,

    /// Index and fetch directly from GitHub instead of the Ensemble Marketplace (also accepts -gh)
    #[arg(long = "gh", alias = "github")]
    pub github: bool,

    /// DANGER: Bypass the Ensemble official CI verification gate when installing skills with -gh. Using this flag can endanger your computer by allowing untrusted or unaudited scripts and prompt instructions.
    #[arg(long = "allow-unverified-skills")]
    pub allow_unverified_skills: bool,

    /// Marketplace skill slug/author-slug/repo, or GitHub URL/owner-repo/install-spec when -gh is set
    #[arg(value_name = "SOURCE")]
    pub source: Option<String>,

    /// Optional comma-separated skill slugs to install (for example: neutral-lover,slow-burn)
    #[arg(value_name = "SLUGS")]
    pub slugs: Option<String>,

    /// Optional comma-separated skill slug filter
    #[arg(long = "only", alias = "skills", value_name = "SLUGS")]
    pub only: Option<String>,

    /// Skip confirmation prompts after security audit passes (never bypasses revocations)
    #[arg(short = 'y', long = "yes")]
    pub yes: bool,

    /// Allow overwriting an existing skill with the same slot
    #[arg(long = "overwrite")]
    pub overwrite: bool,
}

#[derive(Args, Debug, Clone, PartialEq, Eq)]
pub struct UninstallArgs {
    /// Target ID, slug, author/slug, or comma-separated list
    #[arg(value_name = "TARGET")]
    pub target: Option<String>,

    /// Skip confirmation prompt
    #[arg(short = 'y', long = "yes")]
    pub yes: bool,
}

#[derive(Debug, Clone)]
pub enum LocalCandidateKind {
    Skill {
        slug: String,
        source_path: PathBuf,
        report: SkillSecurityReport,
    },
    Plugin {
        plugin_id: String,
        display_name: String,
        version: String,
        author: String,
        source_path: PathBuf,
        syntax_valid: bool,
        syntax_error: Option<String>,
        detected_domains: Vec<String>,
        uses_overlays: bool,
        uses_diagnostics: bool,
        uses_browser: bool,
        uses_clipboard_read: bool,
        sha256_hex: String,
    },
}

impl LocalCandidateKind {
    fn key(&self) -> String {
        match self {
            Self::Skill { slug, .. } => slug.clone(),
            Self::Plugin { plugin_id, .. } => plugin_id.clone(),
        }
    }

    fn passed(&self) -> bool {
        match self {
            Self::Skill { report, .. } => report.allowed,
            Self::Plugin { syntax_valid, .. } => *syntax_valid,
        }
    }

    fn label(&self) -> String {
        match self {
            Self::Skill { slug, .. } => format!("[skill] {}", slug),
            Self::Plugin {
                plugin_id,
                display_name,
                version,
                ..
            } => format!("[plugin] {} ({} v{})", plugin_id, display_name, version),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPluginsIndex {
    schema_version: u32,
    #[serde(default)]
    plugins: Vec<MarketplacePluginEntryDto>,
}

pub fn run_cli_command(cmd: CliCommand) -> i32 {
    match cmd {
        CliCommand::Llama {
            endpoint,
            model,
            include_project,
            prompt,
        } => match run_llama(&endpoint, &model, include_project, prompt) {
            Ok(reply) => {
                println!("{}", reply.text);
                0
            }
            Err(err) => {
                eprintln!("{err}");
                1
            }
        },
        CliCommand::Plugin { action } => match action {
            PluginCliAction::List => run_list_plugins(),
            PluginCliAction::Install(args) => {
                if !ensure_cli_flag_enabled() {
                    return 2;
                }
                run_install_plugin_command(args)
            }
            PluginCliAction::Uninstall(args) => {
                if !ensure_cli_flag_enabled() {
                    return 2;
                }
                run_uninstall_plugins(args)
            }
        },
        CliCommand::Skill { action } => match action {
            SkillCliAction::List { all } => run_list_skills(all),
            SkillCliAction::Install(args) => {
                if !ensure_cli_flag_enabled() {
                    return 2;
                }
                run_install_skill_command(args)
            }
            SkillCliAction::Uninstall(args) => {
                if !ensure_cli_flag_enabled() {
                    return 2;
                }
                run_uninstall_skills(args)
            }
        },
        CliCommand::Agent { action } => run_agent_cli(action),
    }
}

fn read_prompt_arg(mut prompt: String) -> Result<String, String> {
    if prompt == "-" {
        prompt.clear();
        io::stdin()
            .take(32_001)
            .read_to_string(&mut prompt)
            .map_err(|e| format!("Failed reading prompt from stdin: {}", e))?;
    }
    Ok(prompt)
}

fn run_llama(
    endpoint: &str,
    model: &str,
    include_project: bool,
    prompt: String,
) -> Result<ensemble_mcp::llama::LlamaReply, Box<dyn std::error::Error>> {
    let text = read_prompt_arg(prompt)?;
    let ipc = include_project.then(ensemble_mcp::McpBridge::resolve_ipc_path);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    Ok(runtime.block_on(ensemble_mcp::llama::ask(
        endpoint,
        model,
        &text,
        ipc.as_deref(),
    ))?)
}

fn ensure_cli_flag_enabled() -> bool {
    let settings = AppSettings::load();
    if settings.flag_cli_plugin_installer {
        return true;
    }
    eprintln!(
        "CLI plugin and skill installation is disabled. Open Ensemble -> Settings -> Flags, acknowledge the experimental warning, and enable 'CLI Plugin & Skill Installer' to use this command."
    );
    false
}

pub fn parse_csv_targets(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in raw.split(',') {
        let trimmed = part.trim().to_ascii_lowercase();
        if !trimmed.is_empty() && !out.contains(&trimmed) {
            out.push(trimmed);
        }
    }
    out
}

pub fn parse_selection_input(raw: &str, keys: &[String]) -> Result<Vec<usize>, String> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() || trimmed == "q" || trimmed == "quit" || trimmed == "cancel" {
        return Ok(Vec::new());
    }
    if trimmed == "all" || trimmed == "*" {
        return Ok((0..keys.len()).collect());
    }
    let mut indices = Vec::new();
    for part in trimmed.split(',') {
        let token = part.trim();
        if token.is_empty() {
            continue;
        }
        if let Ok(num) = token.parse::<usize>() {
            if num == 0 || num > keys.len() {
                return Err(format!(
                    "Selection number '{}' is out of range (1..={}).",
                    num,
                    keys.len()
                ));
            }
            let idx = num - 1;
            if !indices.contains(&idx) {
                indices.push(idx);
            }
        } else if let Some(idx) = keys.iter().position(|k| k.eq_ignore_ascii_case(token)) {
            if !indices.contains(&idx) {
                indices.push(idx);
            }
        } else {
            return Err(format!("Unknown selection '{}'.", token));
        }
    }
    Ok(indices)
}

fn prompt_line(prompt: &str) -> io::Result<String> {
    print!("{}", prompt);
    io::stdout().flush()?;
    let mut buf = String::new();
    io::stdin().read_line(&mut buf)?;
    Ok(buf.trim().to_string())
}

fn prompt_confirm(prompt: &str) -> bool {
    match prompt_line(prompt) {
        Ok(ans) => matches!(ans.to_ascii_lowercase().as_str(), "y" | "yes"),
        Err(_) => false,
    }
}

pub fn normalize_local_path(raw: &Path) -> PathBuf {
    let raw_str = raw.to_string_lossy();
    let trimmed = raw_str.trim().trim_matches('"').trim_matches('\'');
    #[cfg(unix)]
    {
        if let Some(rest) = trimmed.strip_prefix("~/") {
            if let Ok(home) = std::env::var("HOME") {
                return PathBuf::from(home).join(rest);
            }
        } else if trimmed == "~" {
            if let Ok(home) = std::env::var("HOME") {
                return PathBuf::from(home);
            }
        }
    }
    PathBuf::from(trimmed)
}

fn extract_er_meta(source: &str, key: &str) -> Option<String> {
    let needle = format!("# @{}:", key);
    for line in source.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix(&needle) {
            let val = rest.trim();
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

fn sanitize_plugin_id(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch.to_ascii_lowercase());
        } else if ch.is_whitespace() || ch == '.' {
            out.push('_');
        }
    }
    if out.is_empty() {
        "plugin".to_string()
    } else {
        out
    }
}

fn run_list_plugins() -> i32 {
    let mut pm = PluginManager::new();
    pm.initialize_and_load_all();
    let plugins = pm.plugins();
    println!("Installed .er Plugins ({}):", plugins.len());
    if plugins.is_empty() {
        println!("  (none)");
    } else {
        for p in &plugins {
            let status = if p.quarantined {
                "quarantined"
            } else if p.enabled {
                "enabled"
            } else {
                "disabled"
            };
            println!("  - {} ({} v{}) [{}]", p.id, p.name, p.version, status);
        }
    }
    0
}

fn run_list_skills(include_bundled: bool) -> i32 {
    let skills_root = McpAgentInstaller::local_skills_root();
    let skills: Vec<_> = list_available_skills(&skills_root)
        .into_iter()
        .filter(|s| include_bundled || s.source != "bundled")
        .collect();
    println!(
        "{} ({}):",
        if include_bundled {
            "Installed Skills (Including Bundled)"
        } else {
            "Installed Community Skills"
        },
        skills.len()
    );
    if skills.is_empty() {
        println!("  (none)");
    } else {
        for s in &skills {
            let ver = s.version.as_deref().unwrap_or("unversioned");
            let origin = if s.source == "bundled" {
                "bundled"
            } else {
                s.repo.as_deref().unwrap_or("local")
            };
            println!(
                "  - {}/{} ({} v{}) [{}]",
                s.author, s.slug, s.title, ver, origin
            );
        }
    }
    0
}

fn install_fetched_plugin_files(
    files: &[FetchedPluginFile],
    filter_ids: &[String],
    auto_yes: bool,
    allow_overwrite: bool,
    source_label: &str,
    unverified_warning: bool,
) -> i32 {
    if files.is_empty() {
        eprintln!("No .er plugin files were found in {}.", source_label);
        return 1;
    }

    if unverified_warning {
        eprintln!("\nDANGER: Installing unverified plugin code from {}.", source_label);
        eprintln!(
            "Using --allow-unverified-plugins bypasses Ensemble's official CI check and can endanger your computer by allowing untrusted or unaudited scripts.\n"
        );
    }

    let mut passing = Vec::new();
    for (idx, file) in files.iter().enumerate() {
        let audit = PluginScanner::audit_script(&file.source);
        let stem = Path::new(&file.file_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("plugin");
        let plugin_id = sanitize_plugin_id(stem);
        let name = extract_er_meta(&file.source, "name").unwrap_or_else(|| stem.to_string());
        let ver = extract_er_meta(&file.source, "version").unwrap_or_else(|| "1.0.0".to_string());
        if !filter_ids.is_empty()
            && !filter_ids.iter().any(|f| {
                f.eq_ignore_ascii_case(&plugin_id)
                    || f.eq_ignore_ascii_case(stem)
                    || f.eq_ignore_ascii_case(&file.file_name)
            })
        {
            continue;
        }
        let status = if audit.syntax_valid { "PASS" } else { "BLOCKED" };
        let short_sha: String = file.sha256.chars().take(12).collect();
        println!(
            "  {}. [{}] {} ({} v{}, sha256: {})",
            idx + 1,
            status,
            plugin_id,
            name,
            ver,
            short_sha
        );
        if let Some(ref err) = audit.syntax_error {
            println!("      syntax error: {}", err);
        } else {
            passing.push((plugin_id, name, file.clone()));
        }
    }

    if passing.is_empty() {
        eprintln!("No passing .er plugins matched the selection.");
        return 1;
    }

    if !auto_yes
        && !prompt_confirm(&format!(
            "\nInstall {} plugin(s) from {}? [y/N]: ",
            passing.len(),
            source_label
        ))
    {
        println!("Cancelled. No plugins installed.");
        return 0;
    }

    let plugins_dir = PluginManager::plugins_dir();
    let _ = fs::create_dir_all(&plugins_dir);
    let mut installed = 0usize;
    let mut failed = 0usize;
    for (plugin_id, name, file) in passing {
        let dest = plugins_dir.join(format!("{}.er", plugin_id));
        if dest.exists() && !allow_overwrite {
            let proceed = if auto_yes {
                false
            } else {
                prompt_confirm(&format!(
                    "Plugin '{}' already exists at '{}'. Overwrite it? [y/N]: ",
                    plugin_id,
                    dest.display()
                ))
            };
            if !proceed {
                eprintln!("Skipped existing plugin '{}'.", plugin_id);
                failed += 1;
                continue;
            }
        }
        if let Err(err) = fs::write(&dest, file.source.as_bytes()) {
            failed += 1;
            eprintln!("Failed writing '{}': {}", dest.display(), err);
            continue;
        }
        let mut pm = PluginManager::new();
        pm.initialize_and_load_all();
        let perms = PluginPermissions {
            allow_network: false,
            allow_browser: false,
            ..PluginPermissions::default()
        };
        match pm.load_plugin_from_file_with_permissions(&dest, Some(perms)) {
            Ok(()) => {
                installed += 1;
                println!(
                    "Installed plugin {} ({}) with network and browser permissions off by default.",
                    plugin_id, name
                );
            }
            Err(err) => {
                failed += 1;
                let _ = fs::remove_file(&dest);
                eprintln!("Plugin '{}' failed validation: {}", plugin_id, err);
            }
        }
    }

    if installed == 0 && failed > 0 { 1 } else { 0 }
}

fn run_install_plugin_command(args: InstallPluginArgs) -> i32 {
    let filter_ids = args
        .only
        .as_deref()
        .map(parse_csv_targets)
        .unwrap_or_default();

    if let Some(ref local_path) = args.local {
        return run_local_plugin_install(local_path, &filter_ids, args.yes, args.overwrite);
    }

    let Some(ref source) = args.source else {
        eprintln!(
            "Missing source. Pass a Marketplace plugin name/repo (default), '-gh <owner/repo>' for direct GitHub, or '--local <path>'."
        );
        return 1;
    };

    let rt = match tokio::runtime::Runtime::new() {
        Ok(r) => r,
        Err(err) => {
            eprintln!("Failed initializing async runtime: {}", err);
            return 1;
        }
    };
    let cfg = MarketplaceEndpointsConfig::from_env();
    let skills_root = McpAgentInstaller::local_skills_root();

    if args.github {
        if cfg.skip_remote_scouring {
            eprintln!("Remote GitHub scouring is paused while ENSEMBLE_MARKETPLACE_*_URL overrides are active.");
            return 1;
        }
        let target = match parse_github_repo_shorthand(source) {
            Ok(t) => t,
            Err(err) => {
                eprintln!("Invalid GitHub repository '{}': {}", source, err);
                return 1;
            }
        };
        let outcome = rt.block_on(async {
            let (revocations, _, _) = sync_revocations_internal(&skills_root, &cfg).await;
            if let Some(adv) = match_pack_revocation("", &target.full_repo, 0, &revocations.advisories) {
                return Err(format!("BLOCKED: Repository '{}' is revoked ({}: {}).", target.full_repo, adv.advisory_id, adv.reason));
            }
            let ci = check_github_official_ci(&target.owner, &target.repo, OFFICIAL_PLUGIN_CI_NEEDLE).await?;
            if ci.is_verified() {
                let release = fetch_verified_github_plugin_release(&target.owner, &target.repo, None).await?;
                Ok((release.files, format!("{} @ {} (CI verified, verdict {})", release.repo, release.tag, release.audit_verdict), false))
            } else if !args.allow_unverified_plugins {
                Err(format!(
                    "BLOCKED: {} does not have a passing official Ensemble Plugin CI check.\n  Reason: {}\n  Maintainer fix: Add Ensemble's official CI action ({}v1) and publish a tagged release with plugin-manifest.json, behavioral-audit-report.json, and SHA256SUMS.txt.\n  Wiki: https://github.com/Ensemble-by-MizProject/ensemble-wiki/blob/main/docs/plugins/packaging-and-ci.md\n  To bypass at your own risk, re-run with --allow-unverified-plugins (DANGER: this can endanger your computer by allowing untrusted scripts).",
                    target.full_repo, ci.detail, OFFICIAL_PLUGIN_CI_NEEDLE
                ))
            } else {
                let (sha, files) = fetch_unverified_github_plugins_from_head(&target.owner, &target.repo).await?;
                let short: String = sha.chars().take(12).collect();
                Ok((files, format!("{} @ {} (UNVERIFIED HEAD)", target.full_repo, short), true))
            }
        });
        match outcome {
            Ok((files, label, unverified)) => {
                install_fetched_plugin_files(&files, &filter_ids, args.yes, args.overwrite, &label, unverified)
            }
            Err(err) => {
                eprintln!("{}", err);
                1
            }
        }
    } else {
        let query = source.trim().to_ascii_lowercase();
        let outcome = rt.block_on(async {
            let (revocations, _, _) = sync_revocations_internal(&skills_root, &cfg).await;
            let body = match fetch_feed_json(&cfg.plugins_primary_url, &cfg.plugins_fallback_url, None, cfg.dev_override_active).await {
                FeedFetchResult::Updated { body, .. } => body,
                FeedFetchResult::Failed { error, .. } => return Err(format!("Failed fetching Ensemble Marketplace plugins index: {}", error)),
                FeedFetchResult::NotModified { .. } => return Err("Marketplace plugins index returned 304 without local cache.".to_string()),
            };
            let parsed: RawPluginsIndex = serde_json::from_slice(&body)
                .map_err(|_| "Marketplace plugins index did not match schemaVersion: 1.".to_string())?;
            if parsed.schema_version != 1 {
                return Err("Marketplace plugins index schemaVersion is not 1.".to_string());
            }
            let entry = parsed.plugins.into_iter().find(|p| {
                let repo_l = p.repo.to_ascii_lowercase();
                let name_l = repo_l.rsplit('/').next().unwrap_or(&repo_l);
                repo_l == query || name_l == query || p.repo_url.to_ascii_lowercase() == query
            }).ok_or_else(|| format!("Plugin '{}' was not found in the Ensemble Marketplace index. Use '-gh owner/repo' to fetch directly from GitHub.", source))?;

            if let Some(adv) = match_pack_revocation("", &entry.repo, entry.repo_owner_id.unwrap_or(0), &revocations.advisories) {
                return Err(format!("BLOCKED: Marketplace plugin '{}' is revoked ({}: {}).", entry.repo, adv.advisory_id, adv.reason));
            }
            let target = parse_github_repo_shorthand(&entry.repo)?;
            let tag_opt = (!entry.release_tag.trim().is_empty()).then_some(entry.release_tag.as_str());
            let release = fetch_verified_github_plugin_release(&target.owner, &target.repo, tag_opt).await?;
            Ok((release.files, format!("Marketplace: {} @ {}", release.repo, release.tag)))
        });
        match outcome {
            Ok((files, label)) => {
                install_fetched_plugin_files(&files, &filter_ids, args.yes, args.overwrite, &label, false)
            }
            Err(err) => {
                eprintln!("{}", err);
                1
            }
        }
    }
}

fn run_install_skill_command(args: InstallSkillArgs) -> i32 {
    let mut requested_slugs = Vec::new();
    if let Some(ref raw) = args.slugs {
        requested_slugs.extend(parse_csv_targets(raw));
    }
    if let Some(ref raw) = args.only {
        for s in parse_csv_targets(raw) {
            if !requested_slugs.contains(&s) {
                requested_slugs.push(s);
            }
        }
    }

    if let Some(ref local_path) = args.local {
        return run_local_skill_install(local_path, &requested_slugs, args.yes, args.overwrite);
    }

    let Some(ref source) = args.source else {
        eprintln!(
            "Missing source. Pass a Marketplace skill slug/repo (default), '-gh <owner/repo>' for direct GitHub, or '--local <path>'."
        );
        return 1;
    };

    if args.github {
        run_remote_skill_install_gh(
            source,
            &requested_slugs,
            args.yes,
            args.overwrite,
            args.allow_unverified_skills,
        )
    } else {
        run_marketplace_skill_install(source, &requested_slugs, args.yes, args.overwrite)
    }
}

fn run_marketplace_skill_install(
    query_raw: &str,
    requested_slugs: &[String],
    auto_yes: bool,
    allow_overwrite: bool,
) -> i32 {
    let cfg = MarketplaceEndpointsConfig::from_env();
    let skills_root = McpAgentInstaller::local_skills_root();
    let rt = match tokio::runtime::Runtime::new() {
        Ok(r) => r,
        Err(err) => {
            eprintln!("Failed initializing async runtime: {}", err);
            return 1;
        }
    };
    let query = query_raw.trim().to_ascii_lowercase();
    let result = rt.block_on(async {
        let (revocations, _, _) = sync_revocations_internal(&skills_root, &cfg).await;
        let body = match fetch_feed_json(
            &cfg.catalog_primary_url,
            &cfg.catalog_fallback_url,
            None,
            cfg.dev_override_active,
        )
        .await
        {
            FeedFetchResult::Updated { body, .. } => body,
            FeedFetchResult::Failed { error, .. } => {
                return Err(format!("Failed fetching Ensemble Marketplace skills catalog: {}", error))
            }
            FeedFetchResult::NotModified { .. } => {
                return Err("Marketplace skills catalog returned 304 without local cache.".to_string())
            }
        };
        let catalog: CatalogDto = serde_json::from_slice(&body)
            .map_err(|_| "Marketplace skills catalog did not match schemaVersion: 1.".to_string())?;
        if catalog.validate_schema().is_err() {
            return Err("Marketplace skills catalog schema validation failed.".to_string());
        }

        let matched: Vec<_> = catalog
            .skills
            .into_iter()
            .filter(|s| {
                s.slug.eq_ignore_ascii_case(&query)
                    || format!("{}/{}", s.author, s.slug).eq_ignore_ascii_case(&query)
                    || s.repo.eq_ignore_ascii_case(&query)
                    || s.id.eq_ignore_ascii_case(&query)
            })
            .collect();

        if matched.is_empty() {
            return Err(format!(
                "Skill '{}' was not found in the Ensemble Marketplace catalog. Use '-gh owner/repo' to fetch directly from GitHub.",
                query_raw
            ));
        }

        let mut candidates = BTreeMap::new();
        let mut rows = Vec::new();
        for s in matched {
            if !requested_slugs.is_empty() && !requested_slugs.iter().any(|r| r.eq_ignore_ascii_case(&s.slug)) {
                continue;
            }
            let target = parse_github_repo_shorthand(&s.repo)?;
            let fetched = fetch_single_skill_markdown(
                &target.owner,
                &target.repo,
                &s.commit_sha,
                &s.slug,
            )
            .await?;
            let (dto, staged) = evaluate_skill_candidate(
                &skills_root,
                &revocations.advisories,
                &s.author,
                Some(s.owner_id),
                &s.repo,
                &s.branch,
                s.release_tag.as_deref(),
                &s.commit_sha,
                "single",
                &fetched.slug,
                &fetched.markdown,
                fetched.byte_size,
                &fetched.sha256,
                fetched.extra_non_md_files,
                Some(&s.sha256),
                Some(&s.version),
                None,
                None,
            );
            if let Some(c) = staged {
                candidates.insert(fetched.slug.clone(), c);
            }
            rows.push(dto);
        }
        Ok((format!("Marketplace ({})", query_raw), "PASS".to_string(), rows, candidates, false))
    });

    match result {
        Ok((label, verdict, rows, candidates, unverified)) => {
            finish_skill_candidates_install(&skills_root, cfg.dev_override_active, &label, &verdict, rows, candidates, requested_slugs, auto_yes, allow_overwrite, unverified)
        }
        Err(err) => {
            eprintln!("{}", err);
            1
        }
    }
}

fn run_remote_skill_install_gh(
    source: &str,
    requested_slugs: &[String],
    auto_yes: bool,
    allow_overwrite: bool,
    allow_unverified: bool,
) -> i32 {
    let cfg = MarketplaceEndpointsConfig::from_env();
    if cfg.skip_remote_scouring {
        eprintln!(
            "Remote GitHub scouring is paused while local fixture env overrides (ENSEMBLE_MARKETPLACE_*_URL) are set."
        );
        return 1;
    }

    let target = match parse_skill_source_input(source) {
        Ok(t) => t,
        Err(_) => match parse_github_repo_shorthand(source) {
            Ok(repo) => SkillSourceTarget::Repo(repo),
            Err(err) => {
                eprintln!("Invalid source '{}': {}", source, err);
                return 1;
            }
        },
    };

    let rt = match tokio::runtime::Runtime::new() {
        Ok(r) => r,
        Err(err) => {
            eprintln!("Failed to initialize async runtime: {}", err);
            return 1;
        }
    };

    let skills_root = McpAgentInstaller::local_skills_root();
    let inspected = rt.block_on(async {
        let (revocations, _, _) = sync_revocations_internal(&skills_root, &cfg).await;
        let advisories = revocations.advisories;

        let mut candidates: BTreeMap<String, RemoteSkillInstallCandidate> = BTreeMap::new();
        let mut rows = Vec::new();

        match target {
            SkillSourceTarget::SingleSkill {
                repo,
                slug,
                commit_sha,
                release_tag,
                version_hint,
            } => {
                let ci = check_github_official_ci(&repo.owner, &repo.repo, OFFICIAL_SKILL_CI_NEEDLE).await?;
                let sealed_attempt = match (release_tag, commit_sha) {
                    (Some(tag), _) => probe_github_specific_sealed_tag(&repo.owner, &repo.repo, &tag).await,
                    (None, Some(sha)) => probe_github_sealed_tag_for_commit(&repo.owner, &repo.repo, &sha).await,
                    (None, None) => probe_github_sealed_release(&repo.owner, &repo.repo).await,
                };
                if let Ok(resolved) = sealed_attempt {
                    if ci.is_verified() || !allow_unverified {
                        if !ci.is_verified() {
                            return Err(format!(
                                "BLOCKED: {} does not have a passing official Ensemble Skill CI check.\n  Reason: {}\n  Maintainer fix: Onboard {}v1.\n  To bypass at your own risk, re-run with --allow-unverified-skills.",
                                repo.full_repo, ci.detail, OFFICIAL_SKILL_CI_NEEDLE
                            ));
                        }
                        let manifest = fetch_sealed_bundle_manifest(&repo.owner, &repo.repo, &resolved.tag, Some(&resolved.commit_sha)).await?;
                        let fetched = fetch_single_skill_markdown(&repo.owner, &repo.repo, &resolved.commit_sha, &slug).await?;
                        verify_single_skill_against_sealed_manifest(&manifest, &fetched)?;
                        let (dto, staged) = evaluate_skill_candidate(
                            &skills_root, &advisories, &repo.owner, None, &repo.full_repo, &resolved.tag, Some(&resolved.tag),
                            &resolved.commit_sha, "single", &fetched.slug, &fetched.markdown, fetched.byte_size, &fetched.sha256,
                            fetched.extra_non_md_files, None, version_hint.as_deref(), None, None,
                        );
                        if let Some(c) = staged { candidates.insert(fetched.slug.clone(), c); }
                        rows.push(dto);
                        return Ok::<_, String>((format!("{} @ {}", repo.full_repo, resolved.tag), manifest.verdict, rows, candidates, false));
                    }
                }
                if !allow_unverified {
                    return Err(format!(
                        "BLOCKED: {} does not provide a passing official Ensemble Skill CI release.\n  Reason: {}\n  Maintainer fix: Onboard Ensemble's official CI action ({}v1) and publish a sealed release.\n  Wiki: https://github.com/Ensemble-by-MizProject/ensemble-wiki/blob/main/docs/skills/sealed-releases-and-ci.md\n  To bypass at your own risk, re-run with --allow-unverified-skills (DANGER: this can endanger your computer by allowing untrusted scripts and instructions).",
                        repo.full_repo, ci.detail, OFFICIAL_SKILL_CI_NEEDLE
                    ));
                }
                let (head_sha, all_skills) = fetch_unverified_github_skills_from_head(&repo.owner, &repo.repo).await?;
                let fetched = all_skills.into_iter().find(|s| s.slug.eq_ignore_ascii_case(&slug))
                    .ok_or_else(|| format!("Skill '{}' was not found in {}.", slug, repo.full_repo))?;
                let (dto, staged) = evaluate_skill_candidate(
                    &skills_root, &advisories, &repo.owner, None, &repo.full_repo, "unverified-gh", None, &head_sha,
                    "unverified-gh", &fetched.slug, &fetched.markdown, fetched.byte_size, &fetched.sha256,
                    fetched.extra_non_md_files, None, version_hint.as_deref(), None, None,
                );
                if let Some(c) = staged { candidates.insert(fetched.slug.clone(), c); }
                rows.push(dto);
                let short: String = head_sha.chars().take(12).collect();
                Ok((format!("{} @ {} (UNVERIFIED HEAD)", repo.full_repo, short), "UNVERIFIED".to_string(), rows, candidates, true))
            }
            SkillSourceTarget::Repo(repo) => {
                let ci = check_github_official_ci(&repo.owner, &repo.repo, OFFICIAL_SKILL_CI_NEEDLE).await?;
                if ci.is_verified() {
                    if let Ok(resolved) = probe_github_sealed_release(&repo.owner, &repo.repo).await {
                        let manifest = fetch_sealed_bundle_manifest(&repo.owner, &repo.repo, &resolved.tag, Some(&resolved.commit_sha)).await?;
                        let extracted = fetch_repo_skills_zip_in_memory(&repo.owner, &repo.repo, &resolved.commit_sha).await?;
                        if !extracted.skills.is_empty() {
                            verify_pack_against_sealed_manifest(&manifest, &extracted.skills)?;
                            for fetched in extracted.skills {
                                let (dto, staged) = evaluate_skill_candidate(
                                    &skills_root, &advisories, &repo.owner, None, &repo.full_repo, &resolved.tag, Some(&resolved.tag),
                                    &resolved.commit_sha, "pack-selected", &fetched.slug, &fetched.markdown, fetched.byte_size,
                                    &fetched.sha256, fetched.extra_non_md_files, None, None, None, None,
                                );
                                if let Some(c) = staged { candidates.insert(fetched.slug.clone(), c); }
                                rows.push(dto);
                            }
                            return Ok((format!("{} @ {}", repo.full_repo, resolved.tag), manifest.verdict, rows, candidates, false));
                        }
                    }
                }
                if !allow_unverified {
                    return Err(format!(
                        "BLOCKED: {} does not have a passing official Ensemble Skill CI release.\n  Reason: {}\n  Maintainer fix: Onboard Ensemble's official CI action ({}v1) and publish a sealed release.\n  Wiki: https://github.com/Ensemble-by-MizProject/ensemble-wiki/blob/main/docs/skills/sealed-releases-and-ci.md\n  To bypass at your own risk, re-run with --allow-unverified-skills (DANGER: this can endanger your computer by allowing untrusted scripts and instructions).",
                        repo.full_repo, ci.detail, OFFICIAL_SKILL_CI_NEEDLE
                    ));
                }
                let (head_sha, skills) = fetch_unverified_github_skills_from_head(&repo.owner, &repo.repo).await?;
                if skills.is_empty() {
                    return Err(format!("No root '<slug>/SKILL.md' entries were found in {}.", repo.full_repo));
                }
                for fetched in skills {
                    if let Some(adv) = match_skill_revocation(&fetched.sha256, Some(&head_sha), Some(&repo.full_repo), None, &advisories) {
                        eprintln!("Skipping revoked skill '{}': {}", fetched.slug, adv.reason);
                        continue;
                    }
                    let (dto, staged) = evaluate_skill_candidate(
                        &skills_root, &advisories, &repo.owner, None, &repo.full_repo, "unverified-gh", None, &head_sha,
                        "unverified-gh", &fetched.slug, &fetched.markdown, fetched.byte_size, &fetched.sha256,
                        fetched.extra_non_md_files, None, None, None, None,
                    );
                    if let Some(c) = staged { candidates.insert(fetched.slug.clone(), c); }
                    rows.push(dto);
                }
                let short: String = head_sha.chars().take(12).collect();
                Ok((format!("{} @ {} (UNVERIFIED HEAD)", repo.full_repo, short), "UNVERIFIED".to_string(), rows, candidates, true))
            }
        }
    });

    match inspected {
        Ok((label, verdict, rows, candidates, unverified)) => finish_skill_candidates_install(
            &skills_root,
            cfg.dev_override_active,
            &label,
            &verdict,
            rows,
            candidates,
            requested_slugs,
            auto_yes,
            allow_overwrite,
            unverified,
        ),
        Err(err) => {
            eprintln!("{}", err);
            1
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn finish_skill_candidates_install(
    skills_root: &Path,
    dev_override: bool,
    label: &str,
    verdict: &str,
    rows: Vec<crate::commands::marketplace::RemoteSkillCandidateDto>,
    candidates: BTreeMap<String, RemoteSkillInstallCandidate>,
    requested_slugs: &[String],
    auto_yes: bool,
    allow_overwrite: bool,
    unverified_warning: bool,
) -> i32 {
    if unverified_warning {
        eprintln!("\nDANGER: Installing unverified skill(s) from {}.", label);
        eprintln!(
            "Using --allow-unverified-skills bypasses Ensemble's official CI check and can endanger your computer by allowing untrusted or unaudited instructions and scripts.\n"
        );
    }

    println!("Security Review: {}", label);
    println!("CI verdict: {}", verdict);
    println!("Reminder: Verify you trust this repository and author before installing.\n");

    let mut passing_slugs = Vec::new();
    for (idx, row) in rows.iter().enumerate() {
        let status = if row.revoked {
            "REVOKED"
        } else if row.selectable {
            passing_slugs.push(row.slug.clone());
            "PASS"
        } else {
            "BLOCKED"
        };
        let sha_short: String = row.sha256_hex.chars().take(12).collect();
        let ver = row.version.as_deref().unwrap_or("unversioned");
        println!(
            "  {}. [{}] {} (v{}, sha256: {})",
            idx + 1,
            status,
            row.slug,
            ver,
            sha_short
        );
        if let Some(ref reason) = row.revocation_reason {
            println!("      revoked: {}", reason);
        }
        if !row.report.findings.is_empty() {
            let codes: Vec<String> = row.report.findings.iter().map(|f| f.code.clone()).collect();
            println!("      findings: {}", codes.join(", "));
        }
        if let Some(ref col) = row.collision_message {
            println!("      note: {}", col);
        }
    }

    if passing_slugs.is_empty() {
        eprintln!("\nNo passing skills are available to install.");
        return 1;
    }

    let selected_slugs: Vec<String> = if !requested_slugs.is_empty() {
        let mut chosen = Vec::new();
        for slug in requested_slugs {
            if !candidates.contains_key(slug) {
                eprintln!(
                    "Requested skill '{}' was not found or failed security checks.",
                    slug
                );
                return 1;
            }
            chosen.push(slug.clone());
        }
        chosen
    } else if auto_yes || passing_slugs.len() == 1 {
        passing_slugs
    } else {
        let keys: Vec<String> = rows.iter().map(|r| r.slug.clone()).collect();
        let answer = match prompt_line(
            "\nSelect skills to install ('all', numbers like '1,3', slug names like 'a,b', or 'q' to cancel): ",
        ) {
            Ok(a) => a,
            Err(err) => {
                eprintln!("Failed reading input: {}", err);
                return 1;
            }
        };
        let idxs = match parse_selection_input(&answer, &keys) {
            Ok(v) => v,
            Err(err) => {
                eprintln!("{}", err);
                return 1;
            }
        };
        idxs.into_iter()
            .filter(|&i| candidates.contains_key(&keys[i]))
            .map(|i| keys[i].clone())
            .collect()
    };

    if selected_slugs.is_empty() {
        println!("Cancelled. No skills installed.");
        return 0;
    }

    if !auto_yes
        && !prompt_confirm(&format!(
            "\nInstall {} skill(s) [{}] from {}? [y/N]: ",
            selected_slugs.len(),
            selected_slugs.join(", "),
            label
        ))
    {
        println!("Cancelled. No skills installed.");
        return 0;
    }

    let mut installed = 0usize;
    let mut failed = 0usize;
    for slug in selected_slugs {
        let Some(candidate) = candidates.get(&slug) else {
            continue;
        };
        match install_remote_skill_bytes(skills_root, dev_override, candidate, allow_overwrite) {
            Ok(outcome) if outcome.installed => {
                installed += 1;
                println!("Installed {}/{}", outcome.author, outcome.slug);
            }
            Ok(outcome) => {
                failed += 1;
                let reason = outcome
                    .collision_message
                    .or(outcome.revoked_advisory_id)
                    .unwrap_or(outcome.report.summary);
                eprintln!("Skipped '{}': {}", slug, reason);
            }
            Err(err) => {
                failed += 1;
                eprintln!("Failed installing '{}': {}", slug, err);
            }
        }
    }

    if installed == 0 && failed > 0 { 1 } else { 0 }
}

pub fn discover_local_candidates(path: &Path) -> Result<Vec<LocalCandidateKind>, String> {
    let meta = fs::symlink_metadata(path)
        .map_err(|e| format!("Cannot access '{}': {}", path.display(), e))?;
    if meta.file_type().is_symlink() {
        return Err(format!(
            "Refusing symlink path '{}'. Pass a regular file or directory.",
            path.display()
        ));
    }

    let mut items = Vec::new();
    if meta.is_file() {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext == "er" {
            items.push(inspect_local_er_file(path)?);
        } else if ext == "md" {
            items.push(inspect_local_skill_file(path, None)?);
        } else {
            return Err(format!(
                "Unsupported file '{}'. Expected a .er plugin, .md skill, .tar.gz/.tgz/.zip skill bundle, or directory.",
                path.display()
            ));
        }
        return Ok(items);
    }

    if !meta.is_dir() {
        return Err(format!("Path '{}' is not a file or directory.", path.display()));
    }

    let single_skill = path.join("SKILL.md");
    if single_skill.exists() {
        let sm = fs::symlink_metadata(&single_skill)
            .map_err(|e| format!("Cannot inspect '{}': {}", single_skill.display(), e))?;
        if sm.file_type().is_symlink() {
            return Err("Refusing symlinked SKILL.md.".to_string());
        }
        let dir_slug = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| validate_skill_slug(n).ok());
        items.push(inspect_local_skill_file(&single_skill, dir_slug)?);
        return Ok(items);
    }

    let mut entries: Vec<PathBuf> = fs::read_dir(path)
        .map_err(|e| format!("Cannot read directory '{}': {}", path.display(), e))?
        .filter_map(|e| e.ok().map(|entry| entry.path()))
        .collect();
    entries.sort();

    for entry in entries {
        let Ok(em) = fs::symlink_metadata(&entry) else {
            continue;
        };
        if em.file_type().is_symlink() {
            continue;
        }
        if em.is_dir() {
            let skill_md = entry.join("SKILL.md");
            if skill_md.exists() {
                if let Ok(sm) = fs::symlink_metadata(&skill_md) {
                    if !sm.file_type().is_symlink() && sm.is_file() {
                        let slug_opt = entry
                            .file_name()
                            .and_then(|n| n.to_str())
                            .and_then(|n| validate_skill_slug(n).ok());
                        if let Ok(c) = inspect_local_skill_file(&skill_md, slug_opt) {
                            items.push(c);
                        }
                    }
                }
            }
        } else if em.is_file() {
            let ext = entry
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if ext == "er" {
                if let Ok(c) = inspect_local_er_file(&entry) {
                    items.push(c);
                }
            }
        }
    }

    Ok(items)
}

fn inspect_local_skill_file(
    path: &Path,
    slug_override: Option<String>,
) -> Result<LocalCandidateKind, String> {
    let report = inspect_skill_file(path)?;
    let slug = match slug_override {
        Some(s) => s,
        None => path
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| validate_skill_slug(s).ok())
            .unwrap_or_else(|| "local-skill".to_string()),
    };
    Ok(LocalCandidateKind::Skill {
        slug,
        source_path: path.to_path_buf(),
        report,
    })
}

fn inspect_local_er_file(path: &Path) -> Result<LocalCandidateKind, String> {
    let source = fs::read_to_string(path)
        .map_err(|e| format!("Failed reading '{}': {}", path.display(), e))?;
    let audit = PluginScanner::audit_script(&source);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("plugin");
    let plugin_id = sanitize_plugin_id(stem);
    let display_name = extract_er_meta(&source, "name").unwrap_or_else(|| stem.to_string());
    let version = extract_er_meta(&source, "version").unwrap_or_else(|| "1.0.0".to_string());
    let author = extract_er_meta(&source, "author").unwrap_or_else(|| "Unknown".to_string());
    Ok(LocalCandidateKind::Plugin {
        plugin_id,
        display_name,
        version,
        author,
        source_path: path.to_path_buf(),
        syntax_valid: audit.syntax_valid,
        syntax_error: audit.syntax_error,
        detected_domains: audit.scan_report.detected_domains,
        uses_overlays: audit.uses_editor_overlays,
        uses_diagnostics: audit.uses_linter_diagnostics,
        uses_browser: audit.uses_browser,
        uses_clipboard_read: audit.uses_clipboard_read,
        sha256_hex: audit.sha256_hex,
    })
}

fn run_local_plugin_install(
    raw_path: &Path,
    filter_ids: &[String],
    auto_yes: bool,
    allow_overwrite: bool,
) -> i32 {
    let normalized = normalize_local_path(raw_path);
    let canonical = match fs::canonicalize(&normalized) {
        Ok(p) => p,
        Err(err) => {
            eprintln!("Could not resolve local path '{}': {}", normalized.display(), err);
            return 1;
        }
    };
    let all = match discover_local_candidates(&canonical) {
        Ok(c) => c,
        Err(err) => {
            eprintln!("{}", err);
            return 1;
        }
    };
    let plugins_only: Vec<_> = all
        .iter()
        .filter(|c| matches!(c, LocalCandidateKind::Plugin { .. }))
        .collect();
    if plugins_only.is_empty() {
        let has_skills = all.iter().any(|c| matches!(c, LocalCandidateKind::Skill { .. }));
        if has_skills {
            eprintln!("Only skill files were found at '{}'. Use 'ensemble skill install --local <path>' instead.", canonical.display());
        } else {
            eprintln!("No .er plugin files found under '{}'.", canonical.display());
        }
        return 1;
    }

    let mut fetched = Vec::new();
    for item in plugins_only {
        if let LocalCandidateKind::Plugin { source_path, sha256_hex, .. } = item {
            if let Ok(source) = fs::read_to_string(source_path) {
                let file_name = source_path.file_name().and_then(|n| n.to_str()).unwrap_or("plugin.er").to_string();
                fetched.push(FetchedPluginFile {
                    file_name,
                    byte_size: source.len(),
                    source,
                    sha256: sha256_hex.clone(),
                });
            }
        }
    }
    install_fetched_plugin_files(
        &fetched,
        filter_ids,
        auto_yes,
        allow_overwrite,
        &canonical.display().to_string(),
        false,
    )
}

fn run_local_skill_install(
    raw_path: &Path,
    requested_slugs: &[String],
    auto_yes: bool,
    allow_overwrite: bool,
) -> i32 {
    let normalized = normalize_local_path(raw_path);
    let canonical = match fs::canonicalize(&normalized) {
        Ok(p) => p,
        Err(err) => {
            eprintln!("Could not resolve local path '{}': {}", normalized.display(), err);
            return 1;
        }
    };

    if canonical.is_file()
        && is_supported_skill_package_path(&canonical)
        && canonical
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| !ext.eq_ignore_ascii_case("md"))
    {
        return run_local_skill_archive_install(&canonical, requested_slugs, auto_yes, allow_overwrite);
    }

    let all = match discover_local_candidates(&canonical) {
        Ok(items) => items,
        Err(err) => {
            eprintln!("{}", err);
            return 1;
        }
    };

    let skills_only: Vec<_> = all
        .into_iter()
        .filter(|c| matches!(c, LocalCandidateKind::Skill { .. }))
        .collect();
    if skills_only.is_empty() {
        eprintln!(
            "No skill files found under '{}'. For .er plugins, use 'ensemble plugin install --local <path>'.",
            canonical.display()
        );
        return 1;
    }

    println!("Local Skill Security Review: {}", canonical.display());
    for (idx, item) in skills_only.iter().enumerate() {
        let status = if item.passed() { "PASS" } else { "BLOCKED" };
        println!("  {}. [{}] {}", idx + 1, status, item.label());
    }

    let keys: Vec<String> = skills_only.iter().map(LocalCandidateKind::key).collect();
    let selected_indices: Vec<usize> = if !requested_slugs.is_empty() {
        let mut chosen = Vec::new();
        for req in requested_slugs {
            let Some(pos) = keys.iter().position(|k| k.eq_ignore_ascii_case(req)) else {
                eprintln!("Requested skill '{}' was not found.", req);
                return 1;
            };
            if !skills_only[pos].passed() {
                eprintln!("Requested skill '{}' failed security checks.", req);
                return 1;
            }
            if !chosen.contains(&pos) {
                chosen.push(pos);
            }
        }
        chosen
    } else if auto_yes || skills_only.len() == 1 {
        (0..skills_only.len()).filter(|&i| skills_only[i].passed()).collect()
    } else {
        let answer = match prompt_line("\nSelect skills to install ('all', numbers like '1,2', names, or 'q'): ") {
            Ok(a) => a,
            Err(err) => {
                eprintln!("Failed reading input: {}", err);
                return 1;
            }
        };
        match parse_selection_input(&answer, &keys) {
            Ok(v) => v,
            Err(err) => {
                eprintln!("{}", err);
                return 1;
            }
        }
    };

    let selected: Vec<_> = selected_indices
        .into_iter()
        .filter(|&i| skills_only[i].passed())
        .map(|i| &skills_only[i])
        .collect();
    if selected.is_empty() {
        println!("Cancelled. Nothing installed.");
        return 0;
    }
    if !auto_yes
        && !prompt_confirm(&format!("\nInstall {} skill(s)? [y/N]: ", selected.len()))
    {
        println!("Cancelled. Nothing installed.");
        return 0;
    }

    let skills_root = McpAgentInstaller::local_skills_root();
    let mut installed = 0usize;
    let mut failed = 0usize;
    for item in selected {
        if let LocalCandidateKind::Skill { slug, source_path, .. } = item {
            match import_validated_community_skill(source_path, &skills_root, None, Some(slug)) {
                Ok(res) if res.imported => {
                    installed += 1;
                    println!("Installed skill {}/{}", res.author, res.slug);
                }
                Ok(res) => {
                    failed += 1;
                    eprintln!("Blocked skill '{}': {}", slug, res.report.summary);
                }
                Err(err) => {
                    failed += 1;
                    eprintln!("Failed installing skill '{}': {}", slug, err);
                }
            }
        }
    }
    if installed == 0 && failed > 0 { 1 } else { 0 }
}

fn run_local_skill_archive_install(
    canonical: &Path,
    requested_slugs: &[String],
    auto_yes: bool,
    allow_overwrite: bool,
) -> i32 {
    let skills_root = McpAgentInstaller::local_skills_root();
    let local_dev = MarketplaceEndpointsConfig::from_env().dev_override_active;
    let inspected = match inspect_local_skill_package(canonical, &skills_root, local_dev) {
        Ok(i) => i,
        Err(err) => {
            eprintln!("Failed inspecting skill archive '{}': {}", canonical.display(), err);
            return 1;
        }
    };

    println!(
        "Local Skill Archive Review: {} ({})",
        inspected.source_name, inspected.package_format
    );
    let mut passing_slugs = Vec::new();
    for (idx, cand) in inspected.candidates.iter().enumerate() {
        let status = if cand.revoked {
            "REVOKED"
        } else if cand.selectable {
            passing_slugs.push(cand.slug.clone());
            "PASS"
        } else {
            "BLOCKED"
        };
        println!("  {}. [{}] {} -> {}", idx + 1, status, cand.slug, cand.uri);
    }

    if passing_slugs.is_empty() {
        eprintln!("No passing skills are available to install from this archive.");
        return 1;
    }

    let selected_slugs: Vec<String> = if !requested_slugs.is_empty() {
        let mut chosen = Vec::new();
        for slug in requested_slugs {
            if !inspected.staged_candidates.contains_key(slug) {
                eprintln!("Requested skill '{}' was not found or failed checks in archive.", slug);
                return 1;
            }
            if !chosen.contains(slug) {
                chosen.push(slug.clone());
            }
        }
        chosen
    } else if auto_yes || passing_slugs.len() == 1 {
        passing_slugs
    } else {
        let keys: Vec<String> = inspected.candidates.iter().map(|c| c.slug.clone()).collect();
        let answer = match prompt_line("\nSelect skills to install ('all', numbers, slugs, or 'q'): ") {
            Ok(a) => a,
            Err(err) => {
                eprintln!("Failed reading input: {}", err);
                return 1;
            }
        };
        let idxs = match parse_selection_input(&answer, &keys) {
            Ok(v) => v,
            Err(err) => {
                eprintln!("{}", err);
                return 1;
            }
        };
        idxs.into_iter()
            .filter(|&i| inspected.staged_candidates.contains_key(&keys[i]))
            .map(|i| keys[i].clone())
            .collect()
    };

    if selected_slugs.is_empty() {
        println!("Cancelled. Nothing installed.");
        return 0;
    }
    if !auto_yes && !prompt_confirm(&format!("\nInstall {} skill(s)? [y/N]: ", selected_slugs.len())) {
        println!("Cancelled. Nothing installed.");
        return 0;
    }

    match install_local_skill_package_candidates(
        &skills_root,
        local_dev,
        &inspected.staged_candidates,
        &selected_slugs,
        allow_overwrite,
    ) {
        Ok(outcome) => {
            for uri in &outcome.installed_uris {
                println!("Installed {}", uri);
            }
            for msg in &outcome.skipped_messages {
                eprintln!("Skipped: {}", msg);
            }
            if outcome.installed_slugs.is_empty() && !outcome.skipped_messages.is_empty() {
                1
            } else {
                0
            }
        }
        Err(err) => {
            eprintln!("Installation failed: {}", err);
            1
        }
    }
}

fn run_uninstall_plugins(args: UninstallArgs) -> i32 {
    let mut pm = PluginManager::new();
    pm.initialize_and_load_all();
    let plugins = pm.plugins();
    if plugins.is_empty() {
        println!("No installed .er plugins to uninstall.");
        return 0;
    }
    let targets: Vec<String> = if let Some(ref raw) = args.target {
        parse_csv_targets(raw)
    } else {
        for (idx, p) in plugins.iter().enumerate() {
            println!("  {}. {} ({} v{})", idx + 1, p.id, p.name, p.version);
        }
        let keys: Vec<String> = plugins.iter().map(|p| p.id.clone()).collect();
        let Ok(ans) = prompt_line("\nEnter plugin number(s) or ID(s) to uninstall (or 'q'): ") else {
            return 1;
        };
        let Ok(idxs) = parse_selection_input(&ans, &keys) else {
            eprintln!("Invalid selection.");
            return 1;
        };
        idxs.into_iter().map(|i| keys[i].clone()).collect()
    };
    if targets.is_empty() {
        println!("Cancelled.");
        return 0;
    }
    if !args.yes && !prompt_confirm(&format!("Uninstall {} plugin(s)? [y/N]: ", targets.len())) {
        println!("Cancelled.");
        return 0;
    }
    let mut failed = 0usize;
    for id in targets {
        match pm.uninstall_plugin(&id) {
            Ok(()) => println!("Uninstalled plugin '{}'.", id),
            Err(err) => {
                failed += 1;
                eprintln!("Failed uninstalling plugin '{}': {}", id, err);
            }
        }
    }
    if failed > 0 { 1 } else { 0 }
}

fn run_uninstall_skills(args: UninstallArgs) -> i32 {
    let skills_root = McpAgentInstaller::local_skills_root();
    let community_skills: Vec<_> = list_available_skills(&skills_root)
        .into_iter()
        .filter(|s| s.source != "bundled")
        .collect();
    if community_skills.is_empty() {
        println!("No installed community skills to uninstall.");
        return 0;
    }
    let keys: Vec<String> = community_skills
        .iter()
        .map(|s| format!("{}/{}", s.author, s.slug))
        .collect();
    let selected_indices: Vec<usize> = if let Some(ref raw) = args.target {
        let mut chosen = Vec::new();
        for tok in parse_csv_targets(raw) {
            let matches: Vec<usize> = community_skills
                .iter()
                .enumerate()
                .filter(|(_, s)| {
                    format!("{}/{}", s.author, s.slug).eq_ignore_ascii_case(&tok)
                        || s.slug.eq_ignore_ascii_case(&tok)
                })
                .map(|(i, _)| i)
                .collect();
            if matches.len() != 1 {
                eprintln!("Skill target '{}' was not found or is ambiguous (use author/slug).", tok);
                return 1;
            }
            chosen.push(matches[0]);
        }
        chosen
    } else {
        for (idx, s) in community_skills.iter().enumerate() {
            println!("  {}. {}/{} ({})", idx + 1, s.author, s.slug, s.title);
        }
        let Ok(ans) = prompt_line("\nEnter skill number(s) or slug(s) to uninstall (or 'q'): ") else {
            return 1;
        };
        let Ok(idxs) = parse_selection_input(&ans, &keys) else {
            eprintln!("Invalid selection.");
            return 1;
        };
        idxs
    };
    if selected_indices.is_empty() {
        println!("Cancelled.");
        return 0;
    }
    if !args.yes && !prompt_confirm(&format!("Uninstall {} skill(s)? [y/N]: ", selected_indices.len())) {
        println!("Cancelled.");
        return 0;
    }
    let community_root = fs::canonicalize(skills_root.join("community")).ok();
    let mut failed = 0usize;
    for i in selected_indices {
        let s = &community_skills[i];
        let Some(ref p_str) = s.installed_path else {
            continue;
        };
        let p = Path::new(p_str);
        let dir = if p.is_file() { p.parent() } else { Some(p) };
        let Some(canon_dir) = dir.and_then(|d| fs::canonicalize(d).ok()) else {
            failed += 1;
            continue;
        };
        let contained = community_root
            .as_ref()
            .is_some_and(|root| canon_dir.starts_with(root) && canon_dir != *root);
        if !contained {
            failed += 1;
            eprintln!("Refusing to delete path outside community skills root: {}", canon_dir.display());
            continue;
        }
        if let Err(err) = fs::remove_dir_all(&canon_dir) {
            failed += 1;
            eprintln!("Failed removing '{}/{}': {}", s.author, s.slug, err);
            continue;
        }
        remove_community_source_entry(&skills_root, &s.author, &s.slug);
        println!("Uninstalled community skill '{}/{}'.", s.author, s.slug);
    }
    if failed > 0 { 1 } else { 0 }
}

fn run_agent_cli(action: AgentCliAction) -> i32 {
    let rt = match tokio::runtime::Runtime::new() {
        Ok(r) => r,
        Err(err) => {
            eprintln!("Failed initializing async runtime: {}", err);
            return 1;
        }
    };
    let registry = CloudAgentRegistry::with_defaults();
    let settings = AppSettings::load();
    let chromium_override = (!settings.antigravity_chromium_path.trim().is_empty())
        .then_some(settings.antigravity_chromium_path.as_str());

    rt.block_on(async {
        match action {
            AgentCliAction::Status => {
                let statuses = registry.detect_all_statuses(chromium_override).await;
                for st in statuses {
                    println!("{} ({})", st.display_name, st.provider_id);
                    println!(
                        "  CLI: {}",
                        if st.cli_installed {
                            format!(
                                "installed ({}{})",
                                st.cli_version.as_deref().unwrap_or("unknown"),
                                st.cli_path.as_deref().map(|p| format!(", {}", p)).unwrap_or_default()
                            )
                        } else {
                            "not found".to_string()
                        }
                    );
                    println!(
                        "  Auth: {}",
                        if st.signed_in {
                            "signed in".to_string()
                        } else {
                            format!("signed out (run '{}')", st.sign_in_command)
                        }
                    );
                    println!(
                        "  Integration: plugin={}, mcp={}, synced skills={}",
                        st.plugin_installed, st.mcp_registered, st.synced_skill_count
                    );
                    println!(
                        "  Chromium (Full Power browser): {}",
                        if st.chromium_status.configured {
                            st.chromium_status
                                .detected_binary
                                .as_deref()
                                .unwrap_or("configured")
                                .to_string()
                        } else {
                            "not configured".to_string()
                        }
                    );
                    for note in st.notes {
                        println!("  Note: {}", note);
                    }
                }
                0
            }
            AgentCliAction::Usage => {
                let board = registry.build_peer_quota_board(chromium_override).await;
                println!("{}", board.cloud_only_notice);
                for entry in board.entries {
                    println!("\n{} ({}): {}", entry.display_name, entry.provider_id, entry.status_summary);
                    for grp in entry.groups {
                        println!("  {}", grp.name);
                        for b in grp.buckets {
                            let reset = b
                                .reset_time
                                .as_deref()
                                .map(|r| format!(" (resets {})", r))
                                .unwrap_or_default();
                            println!("    - {}: {}%{}", b.name, b.remaining_percent, reset);
                        }
                    }
                }
                0
            }
            AgentCliAction::Models { provider } => {
                let Some(p) = registry.get(&provider) else {
                    eprintln!("Unknown cloud agent provider '{}'.", provider);
                    return 1;
                };
                match p.list_models().await {
                    Ok(models) => {
                        for m in models {
                            let tag = if m.is_orchestrator { " [orchestrator]" } else { "" };
                            println!("  - {}\t{}{}", m.id, m.display_name, tag);
                        }
                        0
                    }
                    Err(err) => {
                        eprintln!("{}", err);
                        1
                    }
                }
            }
            AgentCliAction::Install { provider, force } => {
                let Some(p) = registry.get(&provider) else {
                    eprintln!("Unknown cloud agent provider '{}'.", provider);
                    return 1;
                };
                let exe = std::env::current_exe()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_else(|_| "ensemble".to_string());
                let skills_root = McpAgentInstaller::local_skills_root();
                let report = if force {
                    p.reinstall_integration(&exe, &skills_root).await
                } else {
                    p.install_integration(&exe, &skills_root).await
                };
                println!(
                    "Integration install for {}: {}",
                    report.provider_id,
                    if report.success { "OK" } else { "FAILED" }
                );
                if let Some(dir) = report.plugin_dir {
                    println!("  Plugin dir: {}", dir);
                }
                if report.provider_id == "antigravity" {
                    println!("  Skills synced: {} bundled, {} community",
                        report.bundled_skills_synced, report.community_skills_synced);
                    println!("  agy mcp add: {}", report.agy_mcp_registered);
                }
                println!("  MCP config updated: {}", report.mcp_config_updated);
                for w in report.warnings {
                    println!("  Warning: {}", w);
                }
                for e in &report.errors {
                    eprintln!("  Error: {}", e);
                }
                if report.success { 0 } else { 1 }
            }
            AgentCliAction::Ask {
                provider,
                model,
                effort,
                conversation,
                full_power,
                side_question,
                prompt,
            } => {
                let Some(p) = registry.get(&provider) else {
                    eprintln!("Unknown cloud agent provider '{}'.", provider);
                    return 1;
                };
                let prompt_text = match read_prompt_arg(prompt) {
                    Ok(t) => t,
                    Err(err) => {
                        eprintln!("{}", err);
                        return 1;
                    }
                };
                let sink: StreamSink = Arc::new(|event| match event {
                    AgentStreamEvent::TextDelta { text, .. } => {
                        print!("{}", text);
                        let _ = io::stdout().flush();
                    }
                    AgentStreamEvent::BrowserSetupRequired { message, .. } => {
                        eprintln!("\n[Browser Setup Notice] {}", message);
                    }
                    _ => {}
                });
                let turn_id = uuid::Uuid::new_v4().to_string();
                let res = if side_question {
                    p.ask_side_question(
                        SideQuestionRequest {
                            turn_id,
                            provider_id: provider,
                            question: prompt_text,
                            model: (!model.trim().is_empty()).then_some(model),
                            effort: AgentEffortLevel::from_setting(&effort),
                            context_summary: None,
                        },
                        sink,
                    )
                    .await
                } else {
                    p.run_turn(
                        AgentTurnRequest {
                            turn_id,
                            provider_id: provider,
                            prompt: prompt_text,
                            model: (!model.trim().is_empty()).then_some(model),
                            effort: AgentEffortLevel::from_setting(&effort),
                            execution_mode: if full_power {
                                AgentExecutionMode::FullPower
                            } else {
                                AgentExecutionMode::SafeMode
                            },
                            conversation_id: (!conversation.trim().is_empty()).then_some(conversation),
                            chapter_context: None,
                            working_dir: None,
                            chromium_override: chromium_override.map(str::to_string),
                            studio_context: None,
                        },
                        sink,
                    )
                    .await
                };
                match res {
                    Ok(result) => {
                        if !side_question && !result.conversation_id.is_empty() {
                            eprintln!("Conversation ID: {}", result.conversation_id);
                        }
                        println!();
                        0
                    }
                    Err(err) => {
                        eprintln!("\n{}", err);
                        1
                    }
                }
            }
            AgentCliAction::Orchestrate {
                planner_provider,
                planner_model,
                worker_provider,
                worker_model,
                effort,
                max_review_rounds,
                no_review,
                full_power,
                prompt,
            } => {
                let prompt_text = match read_prompt_arg(prompt) {
                    Ok(t) => t,
                    Err(err) => {
                        eprintln!("{}", err);
                        return 1;
                    }
                };
                let sink: StreamSink = Arc::new(|event| match event {
                    AgentStreamEvent::Phase { label, .. } => {
                        eprintln!("[Orchestrator] {}", label);
                    }
                    AgentStreamEvent::StepMessage {
                        sender_alias,
                        turn_kind,
                        review_verdict,
                        duration_seconds,
                        ..
                    } => {
                        let v = review_verdict
                            .map(|ver| format!(" [{}]", ver.as_str().to_uppercase()))
                            .unwrap_or_default();
                        eprintln!(
                            "[Step] {} ({}{}) in {:.1}s",
                            sender_alias, turn_kind, v, duration_seconds
                        );
                    }
                    AgentStreamEvent::TextDelta { text, .. } => {
                        print!("{}", text);
                        let _ = io::stdout().flush();
                    }
                    AgentStreamEvent::BrowserSetupRequired { message, .. } => {
                        eprintln!("\n[Browser Setup Notice] {}", message);
                    }
                    _ => {}
                });
                let registry = registry.filtered(|id| id == planner_provider || id == worker_provider);
                let res = run_orchestrated_turn(
                    &registry,
                    OrchestratorRequest {
                        turn_id: uuid::Uuid::new_v4().to_string(),
                        prompt: prompt_text,
                        planner_provider,
                        planner_model: (!planner_model.trim().is_empty()).then_some(planner_model),
                        planner_alias: Some("Agent A".to_string()),
                        worker_provider,
                        worker_model: (!worker_model.trim().is_empty()).then_some(worker_model),
                        worker_alias: Some("Agent B".to_string()),
                        effort: AgentEffortLevel::from_setting(&effort),
                        execution_mode: if full_power {
                            AgentExecutionMode::FullPower
                        } else {
                            AgentExecutionMode::SafeMode
                        },
                        conversation_id: None,
                        chapter_context: None,
                        working_dir: None,
                        chromium_override: chromium_override.map(str::to_string),
                        max_review_rounds,
                        require_planner_review: !no_review,
                        studio_context: None,
                    },
                    sink,
                )
                .await;
                match res {
                    Ok(done) => {
                        println!();
                        if let Some(v) = done.review_verdict {
                            eprintln!("Final Verdict: {}", v.as_str().to_uppercase());
                        }
                        if let Some(trace) = done.orchestrator_trace {
                            for line in trace {
                                eprintln!("  - {}", line);
                            }
                        }
                        0
                    }
                    Err(err) => {
                        eprintln!("\n{}", err);
                        1
                    }
                }
            }
            AgentCliAction::Haa2a {
                provider,
                order,
                agents,
                execute_with,
                full_power,
                prompt,
            } => {
                use ensemble_core::{default_haa2a_participants, AgentParticipantConfig};
                use ensemble_third_party_agents_integration::{
                    run_haa2a_discussion, run_haa2a_plan_and_execute, Haa2aPlanExecuteRequest,
                    Haa2aTurnOrder, Haa2aTurnRequest,
                };
                let prompt_text = match read_prompt_arg(prompt) {
                    Ok(t) => t,
                    Err(err) => {
                        eprintln!("{}", err);
                        return 1;
                    }
                };
                let registry = registry.filtered(|id| id == provider);
                if registry.get(&provider).is_none() {
                    eprintln!("Unknown cloud agent provider '{provider}'.");
                    return 1;
                }
                let participants: Vec<AgentParticipantConfig> = if agents.trim().is_empty() {
                    default_haa2a_participants().into_iter().map(|mut p| {
                        if p.provider_id != provider {
                            p.provider_id = provider.clone();
                            p.model = None;
                        }
                        p
                    }).collect()
                } else {
                    agents
                        .split(',')
                        .filter_map(|item| {
                            let clean = item.trim();
                            if clean.is_empty() {
                                return None;
                            }
                            let (alias, model) = clean.split_once(':').unwrap_or((clean, ""));
                            Some(AgentParticipantConfig {
                                alias: alias.trim().to_string(),
                                provider_id: provider.clone(),
                                model: (!model.trim().is_empty())
                                    .then(|| model.trim().to_string()),
                                role: "Participant".to_string(),
                                enabled: true,
                            })
                        })
                        .collect()
                };
                let exec_mode = if full_power {
                    AgentExecutionMode::FullPower
                } else {
                    AgentExecutionMode::SafeMode
                };
                let sink: StreamSink = Arc::new(|event| {
                    if let AgentStreamEvent::Phase { label, .. } = event {
                        eprintln!("[HAA2A] {}", label);
                    }
                });
                let res = if !execute_with.trim().is_empty() {
                    run_haa2a_plan_and_execute(
                        &registry,
                        Haa2aPlanExecuteRequest {
                            turn_id: uuid::Uuid::new_v4().to_string(),
                            prompt: prompt_text,
                            lead_provider: provider.clone(),
                            lead_model: participants.first().and_then(|p| p.model.clone()),
                            lead_alias: participants
                                .first()
                                .map(|p| p.alias.clone())
                                .unwrap_or_else(|| "Lead".to_string()),
                            executor_provider: provider.clone(),
                            executor_model: Some(execute_with.trim().to_string()),
                            executor_alias: "Executor".to_string(),
                            history: Vec::new(),
                            effort: AgentEffortLevel::Medium,
                            execution_mode: exec_mode,
                            max_review_rounds: 2,
                            working_dir: None,
                            chromium_override: chromium_override.map(str::to_string),
                            studio_context: None,
                        },
                        sink,
                    )
                    .await
                } else {
                    run_haa2a_discussion(
                        &registry,
                        Haa2aTurnRequest {
                            max_autonomous_calls: None,
                            turn_id: uuid::Uuid::new_v4().to_string(),
                            prompt: prompt_text,
                            order: Haa2aTurnOrder::from_setting(&order),
                            participants,
                            history: Vec::new(),
                            stats_summary: String::new(),
                            effort: AgentEffortLevel::Medium,
                            execution_mode: exec_mode,
                            working_dir: None,
                            chromium_override: chromium_override.map(str::to_string),
                            studio_context: None,
                        },
                        sink,
                    )
                    .await
                };
                match res {
                    Ok(done) => {
                        for step in done.step_messages {
                            let tag = step
                                .review_verdict
                                .map(|v| format!(" [{}]", v.as_str().to_uppercase()))
                                .unwrap_or_default();
                            println!(
                                "\n=== {} ({}, {:.1}s, {} tok){} ===\n{}",
                                step.sender_alias,
                                if step.model.is_empty() { "auto" } else { &step.model },
                                step.duration_seconds,
                                step.usage_tokens.total_tokens,
                                tag,
                                step.text
                            );
                        }
                        0
                    }
                    Err(err) => {
                        eprintln!("{}", err);
                        1
                    }
                }
            }
            AgentCliAction::Chats { project } => {
                let store = ensemble_core::AgentChatStore::from_app_paths();
                let chats = store.list_conversations(&project);
                if chats.is_empty() {
                    println!("No saved agent chats found for project '{}'.", project);
                } else {
                    println!("Saved Agent Chats for '{}' ({}):", project, chats.len());
                    for c in chats {
                        println!(
                            "  - {} [{}] '{}' ({} msg, {} agents tracked)",
                            c.chat_id,
                            c.kind.as_str(),
                            c.title,
                            c.message_count,
                            c.agent_stats.len()
                        );
                        for st in c.agent_stats {
                            println!(
                                "      * {} ({}): {} turns, {} tok, avg {:.1}s, approved {}, rev {}",
                                st.alias,
                                if st.model.is_empty() { "auto" } else { &st.model },
                                st.turns_completed,
                                st.total_tokens,
                                st.avg_duration_seconds,
                                st.reviews_approved,
                                st.revisions_requested
                            );
                        }
                    }
                }
                0
            }
        }
    })
}
