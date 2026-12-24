use crate::commands::marketplace::{evaluate_skill_candidate, sync_revocations_internal};
use clap::{Args, Subcommand};
use ensemble_mcp::{
    import_validated_community_skill, inspect_skill_file, install_remote_skill_bytes,
    list_available_skills, remove_community_source_entry, validate_skill_slug,
    McpAgentInstaller, RemoteSkillInstallCandidate, SkillSecurityReport,
};
use ensemble_net::skill_fetcher::{
    fetch_repo_skills_zip_in_memory, fetch_sealed_bundle_manifest, fetch_single_skill_markdown,
    parse_skill_source_input, probe_github_sealed_release, probe_github_sealed_tag_for_commit,
    probe_github_specific_sealed_tag, verify_pack_against_sealed_manifest,
    verify_single_skill_against_sealed_manifest, MarketplaceEndpointsConfig, SkillSourceTarget,
};
use ensemble_plugin_engine::{PluginManager, PluginPermissions, PluginScanner};
use ensemble_theme::AppSettings;
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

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
    /// Manage Ensemble plugins and community skills from GitHub or local paths
    #[command(visible_alias = "skill")]
    Plugin {
        #[command(subcommand)]
        action: PluginCliAction,
    },
}

#[derive(Subcommand, Debug, Clone, PartialEq, Eq)]
pub enum PluginCliAction {
    /// Inspect, security-audit, and install a remote GitHub skill bundle or local plugin/skill
    Install(InstallPluginArgs),
    /// Uninstall installed .er plugins or community skills
    Uninstall(UninstallPluginArgs),
    /// List installed .er plugins and community skills
    List,
}

#[derive(Args, Debug, Clone, PartialEq, Eq)]
pub struct InstallPluginArgs {
    /// Install from a local file or directory path (supports Windows and Linux paths)
    #[arg(long = "local", value_name = "PATH", conflicts_with = "source")]
    pub local: Option<PathBuf>,

    /// GitHub URL, owner/repo, owner/repo#slug, or ensemble://install-skill URI
    #[arg(value_name = "SOURCE")]
    pub source: Option<String>,

    /// Optional comma-separated skill slugs to install (for example: neutral-lover,slow-burn)
    #[arg(value_name = "SLUGS")]
    pub slugs: Option<String>,

    /// Optional comma-separated skill or plugin filter (useful alongside --local)
    #[arg(long = "only", alias = "skills", value_name = "SLUGS")]
    pub only: Option<String>,

    /// Skip confirmation prompts after security audit passes (never bypasses blocked items)
    #[arg(short = 'y', long = "yes")]
    pub yes: bool,

    /// Allow overwriting an existing skill or plugin with the same slot
    #[arg(long = "overwrite")]
    pub overwrite: bool,
}

#[derive(Args, Debug, Clone, PartialEq, Eq)]
pub struct UninstallPluginArgs {
    /// Target plugin ID, skill slug, author/slug, or comma-separated list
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

#[derive(Debug, Clone)]
enum UninstallTarget {
    Plugin {
        plugin_id: String,
        name: String,
        version: String,
    },
    Skill {
        author: String,
        slug: String,
        title: String,
        version: Option<String>,
        installed_path: PathBuf,
    },
}

impl UninstallTarget {
    fn label(&self) -> String {
        match self {
            Self::Plugin {
                plugin_id,
                name,
                version,
            } => format!("[plugin] {} ({} v{})", plugin_id, name, version),
            Self::Skill {
                author,
                slug,
                title,
                version,
                ..
            } => match version.as_deref() {
                Some(v) if !v.is_empty() => format!("[skill] {}/{} ({} v{})", author, slug, title, v),
                _ => format!("[skill] {}/{} ({})", author, slug, title),
            },
        }
    }
}

pub fn run_cli_command(cmd: CliCommand) -> i32 {
    match cmd {
        CliCommand::Llama { endpoint, model, include_project, prompt } => {
            match run_llama(&endpoint, &model, include_project, prompt) {
                Ok(reply) => {
                    println!("{}", reply.text);
                    0
                }
                Err(err) => {
                    eprintln!("{err}");
                    1
                }
            }
        }
        CliCommand::Plugin { action } => match action {
            PluginCliAction::List => run_list_command(),
            PluginCliAction::Install(args) => {
                if !ensure_cli_flag_enabled() {
                    return 2;
                }
                run_install_command(args)
            }
            PluginCliAction::Uninstall(args) => {
                if !ensure_cli_flag_enabled() {
                    return 2;
                }
                run_uninstall_command(args)
            }
        },
    }
}

fn run_llama(
    endpoint: &str,
    model: &str,
    include_project: bool,
    mut prompt: String,
) -> Result<ensemble_mcp::llama::LlamaReply, Box<dyn std::error::Error>> {
    use std::io::Read;
    if prompt == "-" {
        prompt.clear();
        io::stdin().take(16_001).read_to_string(&mut prompt)?;
    }
    let ipc = include_project.then(ensemble_mcp::McpBridge::resolve_ipc_path);
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    Ok(runtime.block_on(ensemble_mcp::llama::ask(endpoint, model, &prompt, ipc.as_deref()))?)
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

fn run_list_command() -> i32 {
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

    let skills_root = McpAgentInstaller::local_skills_root();
    let community_skills: Vec<_> = list_available_skills(&skills_root)
        .into_iter()
        .filter(|s| s.source != "bundled")
        .collect();

    println!("\nInstalled Community Skills ({}):", community_skills.len());
    if community_skills.is_empty() {
        println!("  (none)");
    } else {
        for s in &community_skills {
            let ver = s.version.as_deref().unwrap_or("unversioned");
            let origin = s.repo.as_deref().unwrap_or("local");
            println!(
                "  - {}/{} ({} v{}) [{}]",
                s.author, s.slug, s.title, ver, origin
            );
        }
    }
    0
}

fn run_install_command(args: InstallPluginArgs) -> i32 {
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
        return run_local_install(local_path, &requested_slugs, args.yes, args.overwrite);
    }

    let Some(ref source) = args.source else {
        eprintln!(
            "Missing source. Pass a GitHub link (for example: ensemble plugin install https://github.com/owner/repo [slug1,slug2]) or --local <path>."
        );
        return 1;
    };

    run_remote_install(source, &requested_slugs, args.yes, args.overwrite)
}

fn run_remote_install(
    source: &str,
    requested_slugs: &[String],
    auto_yes: bool,
    allow_overwrite: bool,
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
        Err(err) => {
            eprintln!("Invalid source '{}': {}", source, err);
            return 1;
        }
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
                let resolved = match (release_tag, commit_sha) {
                    (Some(tag), _) => {
                        probe_github_specific_sealed_tag(&repo.owner, &repo.repo, &tag).await?
                    }
                    (None, Some(sha)) => {
                        probe_github_sealed_tag_for_commit(&repo.owner, &repo.repo, &sha).await?
                    }
                    (None, None) => probe_github_sealed_release(&repo.owner, &repo.repo).await?,
                };
                let manifest = fetch_sealed_bundle_manifest(
                    &repo.owner,
                    &repo.repo,
                    &resolved.tag,
                    Some(&resolved.commit_sha),
                )
                .await?;
                let fetched = fetch_single_skill_markdown(
                    &repo.owner,
                    &repo.repo,
                    &resolved.commit_sha,
                    &slug,
                )
                .await?;
                verify_single_skill_against_sealed_manifest(&manifest, &fetched)?;
                let (dto, staged) = evaluate_skill_candidate(
                    &skills_root,
                    &advisories,
                    &repo.owner,
                    None,
                    &repo.full_repo,
                    &resolved.tag,
                    Some(&resolved.tag),
                    &resolved.commit_sha,
                    "single",
                    &fetched.slug,
                    &fetched.markdown,
                    fetched.byte_size,
                    &fetched.sha256,
                    fetched.extra_non_md_files,
                    None,
                    version_hint.as_deref(),
                    None,
                    None,
                );
                if let Some(c) = staged {
                    candidates.insert(fetched.slug.clone(), c);
                }
                rows.push(dto);
                Ok::<_, String>((repo.full_repo, resolved.tag, resolved.commit_sha, manifest.verdict, rows, candidates))
            }
            SkillSourceTarget::Repo(repo) => {
                let resolved = probe_github_sealed_release(&repo.owner, &repo.repo).await?;
                let manifest = fetch_sealed_bundle_manifest(
                    &repo.owner,
                    &repo.repo,
                    &resolved.tag,
                    Some(&resolved.commit_sha),
                )
                .await?;
                let extracted =
                    fetch_repo_skills_zip_in_memory(&repo.owner, &repo.repo, &resolved.commit_sha)
                        .await?;
                if extracted.skills.is_empty() {
                    return Err(format!(
                        "No root '<slug>/SKILL.md' entries were found in {}.",
                        repo.full_repo
                    ));
                }
                verify_pack_against_sealed_manifest(&manifest, &extracted.skills)?;
                for fetched in extracted.skills {
                    let (dto, staged) = evaluate_skill_candidate(
                        &skills_root,
                        &advisories,
                        &repo.owner,
                        None,
                        &repo.full_repo,
                        &resolved.tag,
                        Some(&resolved.tag),
                        &resolved.commit_sha,
                        "pack-selected",
                        &fetched.slug,
                        &fetched.markdown,
                        fetched.byte_size,
                        &fetched.sha256,
                        fetched.extra_non_md_files,
                        None,
                        None,
                        None,
                        None,
                    );
                    if let Some(c) = staged {
                        candidates.insert(fetched.slug.clone(), c);
                    }
                    rows.push(dto);
                }
                Ok((repo.full_repo, resolved.tag, resolved.commit_sha, manifest.verdict, rows, candidates))
            }
        }
    });

    let (full_repo, tag, commit_sha, verdict, rows, candidates) = match inspected {
        Ok(data) => data,
        Err(err) => {
            eprintln!("Inspection failed: {}", err);
            return 1;
        }
    };

    let short_sha: String = commit_sha.chars().take(12).collect();
    println!("Security Review: {} @ {} ({})", full_repo, tag, short_sha);
    println!("Sealed CI verdict: {}", verdict);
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
            let codes: Vec<String> = row
                .report
                .findings
                .iter()
                .map(|f| f.code.clone())
                .collect();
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
        passing_slugs.clone()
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
        let mut chosen = Vec::new();
        for idx in idxs {
            let slug = &keys[idx];
            if !candidates.contains_key(slug) {
                eprintln!("Skipping blocked or revoked skill '{}'.", slug);
                continue;
            }
            chosen.push(slug.clone());
        }
        chosen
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
            full_repo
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
        let mut overwrite_this = allow_overwrite;
        if !overwrite_this && !auto_yes {
            let has_collision = rows
                .iter()
                .find(|r| r.slug == slug)
                .and_then(|r| r.collision_message.as_ref())
                .is_some();
            if has_collision {
                overwrite_this = prompt_confirm(&format!(
                    "Skill '{}' already exists locally. Overwrite it? [y/N]: ",
                    slug
                ));
            }
        }
        match install_remote_skill_bytes(
            &skills_root,
            cfg.dev_override_active,
            candidate,
            overwrite_this,
        ) {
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

    if installed == 0 && failed > 0 {
        1
    } else {
        0
    }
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
                "Unsupported file '{}'. Expected a .er plugin, .md skill, or directory.",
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

fn run_local_install(
    raw_path: &Path,
    requested_slugs: &[String],
    auto_yes: bool,
    allow_overwrite: bool,
) -> i32 {
    let normalized = normalize_local_path(raw_path);
    let canonical = match fs::canonicalize(&normalized) {
        Ok(p) => p,
        Err(err) => {
            eprintln!(
                "Could not resolve local path '{}': {}",
                normalized.display(),
                err
            );
            return 1;
        }
    };

    let candidates = match discover_local_candidates(&canonical) {
        Ok(items) => items,
        Err(err) => {
            eprintln!("{}", err);
            return 1;
        }
    };

    if candidates.is_empty() {
        eprintln!(
            "No .er plugins or <slug>/SKILL.md files found under '{}'.",
            canonical.display()
        );
        return 1;
    }

    println!("Local Security Review: {}", canonical.display());
    println!("Reminder: Verify you trust local scripts and skills before installing.\n");

    let mut passing_keys = Vec::new();
    for (idx, item) in candidates.iter().enumerate() {
        let status = if item.passed() {
            passing_keys.push(item.key());
            "PASS"
        } else {
            "BLOCKED"
        };
        println!("  {}. [{}] {}", idx + 1, status, item.label());
        match item {
            LocalCandidateKind::Skill { report, .. } => {
                let sha_short: String = report.sha256_hex.chars().take(12).collect();
                println!("      sha256: {} ({} bytes)", sha_short, report.byte_size);
                if !report.findings.is_empty() {
                    let codes: Vec<String> = report
                        .findings
                        .iter()
                        .map(|f| f.code.clone())
                        .collect();
                    println!("      findings: {}", codes.join(", "));
                }
            }
            LocalCandidateKind::Plugin {
                author,
                syntax_error,
                detected_domains,
                uses_overlays,
                uses_diagnostics,
                uses_browser,
                uses_clipboard_read,
                sha256_hex,
                ..
            } => {
                let sha_short: String = sha256_hex.chars().take(12).collect();
                println!("      author: {}, sha256: {}", author, sha_short);
                let mut caps = Vec::new();
                if *uses_overlays {
                    caps.push("overlays");
                }
                if *uses_diagnostics {
                    caps.push("diagnostics");
                }
                if *uses_browser {
                    caps.push("browser");
                }
                if *uses_clipboard_read {
                    caps.push("clipboard-read (returns null)");
                }
                if !caps.is_empty() {
                    println!("      capabilities: {}", caps.join(", "));
                }
                if !detected_domains.is_empty() {
                    println!("      domains: {}", detected_domains.join(", "));
                    if detected_domains.iter().any(|d| matches!(d.as_str(), "localhost" | "127.0.0.1")) {
                        println!("      Warning: {}", ensemble_plugin_engine::permissions::LOCAL_SERVICE_WARNING);
                    }
                }
                if let Some(ref err) = syntax_error {
                    println!("      syntax error: {}", err);
                }
            }
        }
    }

    if passing_keys.is_empty() {
        eprintln!("\nNo passing local plugins or skills are available to install.");
        return 1;
    }

    let keys: Vec<String> = candidates.iter().map(|c| c.key()).collect();
    let selected_indices: Vec<usize> = if !requested_slugs.is_empty() {
        let mut chosen = Vec::new();
        for req in requested_slugs {
            let Some(pos) = keys.iter().position(|k| k.eq_ignore_ascii_case(req)) else {
                eprintln!("Requested local item '{}' was not found.", req);
                return 1;
            };
            if !candidates[pos].passed() {
                eprintln!("Requested item '{}' failed security checks.", req);
                return 1;
            }
            if !chosen.contains(&pos) {
                chosen.push(pos);
            }
        }
        chosen
    } else if auto_yes || candidates.len() == 1 {
        (0..candidates.len())
            .filter(|&i| candidates[i].passed())
            .collect()
    } else {
        let answer = match prompt_line(
            "\nSelect items to install ('all', numbers like '1,2', names like 'a,b', or 'q' to cancel): ",
        ) {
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

    let selected: Vec<&LocalCandidateKind> = selected_indices
        .into_iter()
        .filter(|&i| candidates[i].passed())
        .map(|i| &candidates[i])
        .collect();

    if selected.is_empty() {
        println!("Cancelled. Nothing installed.");
        return 0;
    }

    if !auto_yes
        && !prompt_confirm(&format!(
            "\nInstall {} item(s) from '{}'? [y/N]: ",
            selected.len(),
            canonical.display()
        ))
    {
        println!("Cancelled. Nothing installed.");
        return 0;
    }

    let skills_root = McpAgentInstaller::local_skills_root();
    let plugins_dir = PluginManager::plugins_dir();
    let mut installed = 0usize;
    let mut failed = 0usize;

    for item in selected {
        match item {
            LocalCandidateKind::Skill {
                slug, source_path, ..
            } => {
                match import_validated_community_skill(
                    source_path,
                    &skills_root,
                    None,
                    Some(slug),
                ) {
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
            LocalCandidateKind::Plugin {
                plugin_id,
                display_name,
                source_path,
                ..
            } => {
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
                if let Err(err) = fs::copy(source_path, &dest) {
                    failed += 1;
                    eprintln!("Failed copying plugin '{}': {}", plugin_id, err);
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
                            plugin_id, display_name
                        );
                    }
                    Err(err) => {
                        failed += 1;
                        let _ = fs::remove_file(&dest);
                        eprintln!("Plugin '{}' failed validation: {}", plugin_id, err);
                    }
                }
            }
        }
    }

    if installed == 0 && failed > 0 {
        1
    } else {
        0
    }
}

fn run_uninstall_command(args: UninstallPluginArgs) -> i32 {
    let mut pm = PluginManager::new();
    pm.initialize_and_load_all();
    let skills_root = McpAgentInstaller::local_skills_root();
    let community_skills: Vec<_> = list_available_skills(&skills_root)
        .into_iter()
        .filter(|s| s.source != "bundled")
        .collect();

    let mut available: Vec<UninstallTarget> = Vec::new();
    for p in pm.plugins() {
        available.push(UninstallTarget::Plugin {
            plugin_id: p.id,
            name: p.name,
            version: p.version,
        });
    }
    for s in community_skills {
        if let Some(ref p) = s.installed_path {
            available.push(UninstallTarget::Skill {
                author: s.author,
                slug: s.slug,
                title: s.title,
                version: s.version,
                installed_path: PathBuf::from(p),
            });
        }
    }

    if available.is_empty() {
        println!("No installed .er plugins or community skills to uninstall.");
        return 0;
    }

    let selected: Vec<UninstallTarget> = if let Some(ref raw) = args.target {
        let tokens = parse_csv_targets(raw);
        let mut chosen = Vec::new();
        for token in tokens {
            let matches: Vec<&UninstallTarget> = available
                .iter()
                .filter(|item| match item {
                    UninstallTarget::Plugin { plugin_id, name, .. } => {
                        plugin_id.eq_ignore_ascii_case(&token)
                            || name.eq_ignore_ascii_case(&token)
                    }
                    UninstallTarget::Skill { author, slug, .. } => {
                        format!("{}/{}", author, slug).eq_ignore_ascii_case(&token)
                            || slug.eq_ignore_ascii_case(&token)
                    }
                })
                .collect();

            if matches.is_empty() {
                eprintln!("No installed plugin or community skill matched '{}'.", token);
                return 1;
            }
            if matches.len() > 1 {
                eprintln!("Ambiguous target '{}'. Specify one of:", token);
                for m in matches {
                    eprintln!("  - {}", m.label());
                }
                return 1;
            }
            chosen.push(matches[0].clone());
        }
        chosen
    } else {
        println!("Installed plugins and community skills:");
        for (idx, item) in available.iter().enumerate() {
            println!("  {}. {}", idx + 1, item.label());
        }
        let keys: Vec<String> = available
            .iter()
            .map(|item| match item {
                UninstallTarget::Plugin { plugin_id, .. } => plugin_id.clone(),
                UninstallTarget::Skill { author, slug, .. } => format!("{}/{}", author, slug),
            })
            .collect();
        let answer = match prompt_line(
            "\nEnter number(s) or names to uninstall (for example '1', '1,2', or 'q' to cancel): ",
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
        idxs.into_iter().map(|i| available[i].clone()).collect()
    };

    if selected.is_empty() {
        println!("Cancelled. Nothing removed.");
        return 0;
    }

    println!("\nReady to uninstall:");
    for item in &selected {
        println!("  - {}", item.label());
    }

    if !args.yes
        && !prompt_confirm(&format!(
            "\nUninstall {} item(s)? [y/N]: ",
            selected.len()
        ))
    {
        println!("Cancelled. Nothing removed.");
        return 0;
    }

    let community_root = fs::canonicalize(skills_root.join("community")).ok();
    let mut failed = 0usize;

    for item in selected {
        match item {
            UninstallTarget::Plugin { plugin_id, .. } => match pm.uninstall_plugin(&plugin_id) {
                Ok(()) => println!("Uninstalled plugin '{}'.", plugin_id),
                Err(err) => {
                    failed += 1;
                    eprintln!("Failed uninstalling plugin '{}': {}", plugin_id, err);
                }
            },
            UninstallTarget::Skill {
                author,
                slug,
                installed_path,
                ..
            } => {
                let target_dir = if installed_path.is_file() {
                    installed_path.parent().map(Path::to_path_buf)
                } else {
                    Some(installed_path.clone())
                };
                let Some(dir) = target_dir else {
                    failed += 1;
                    eprintln!("Invalid installed path for '{}/{}'.", author, slug);
                    continue;
                };
                let canon_dir = match fs::canonicalize(&dir) {
                    Ok(p) => p,
                    Err(err) => {
                        failed += 1;
                        eprintln!("Failed resolving '{}/{}': {}", author, slug, err);
                        continue;
                    }
                };
                let contained = community_root
                    .as_ref()
                    .is_some_and(|root| canon_dir.starts_with(root) && canon_dir != *root);
                if !contained {
                    failed += 1;
                    eprintln!(
                        "Refusing to delete path outside community skills root: {}",
                        canon_dir.display()
                    );
                    continue;
                }
                if let Err(err) = fs::remove_dir_all(&canon_dir) {
                    failed += 1;
                    eprintln!("Failed removing '{}/{}': {}", author, slug, err);
                    continue;
                }
                remove_community_source_entry(&skills_root, &author, &slug);
                println!("Uninstalled community skill '{}/{}'.", author, slug);
            }
        }
    }

    if failed > 0 {
        1
    } else {
        0
    }
}
