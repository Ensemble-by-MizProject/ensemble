pub mod agent_probe_cache;
pub mod agent_runtime;
pub mod cli_plugins;
pub mod commands;
pub mod error;
pub mod path_guard;
pub mod single_instance;
pub mod state;
pub mod tls_inspect;

use clap::Parser;
use ensemble_core::debug::init_debug_system;
use ensemble_core::serializer::ProjectSerializer;
use ensemble_mcp::{McpAgentInstaller, McpBridge, McpHandler, McpServer};
use single_instance::{SingleInstanceAction, SingleInstanceManager};
use state::AppState;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{Emitter, Manager};

#[derive(Parser, Debug)]
#[command(
    name = "ensemble",
    version = "1.3.0",
    about = "Ensemble - AO3 Fanfiction Writing Studio (Tauri v2)",
    args_conflicts_with_subcommands = true
)]
pub struct CliArgs {
    #[command(subcommand)]
    pub command: Option<cli_plugins::CliCommand>,

    /// Run as an MCP stdio JSON-RPC bridge connected to the active Ensemble instance
    #[arg(long = "mcp-bridge")]
    pub mcp_bridge: bool,

    /// Check MCP server status and print connection diagnostics
    #[arg(long = "mcp-status")]
    pub mcp_status: bool,

    /// Install MCP server configuration and manual into local AI agent directories
    #[arg(long = "send-mcp-manual-to-agents")]
    pub send_mcp_manual: bool,

    /// Disable hardware GPU acceleration for rendering
    #[arg(long = "disable-gpu")]
    pub disable_gpu: bool,

    /// Allow multiple Ensemble instances to run simultaneously
    #[arg(long = "allow-multiple-instances")]
    pub allow_multiple_instances: bool,

    /// Enable embedded MCP WebSocket server (enabled by default)
    #[arg(long = "enable-mcp", default_value_t = true)]
    pub enable_mcp: bool,

    /// Preferred port for the embedded MCP WebSocket server
    #[arg(long = "mcp-port", default_value_t = 26303)]
    pub mcp_port: u16,

    /// Optional .ao3proj file path to open on launch
    #[arg(value_name = "PROJECT_FILE")]
    pub project_file: Option<String>,
}

pub fn normalize_cli_argv<I, T>(iter: I) -> Vec<std::ffi::OsString>
where
    I: IntoIterator<Item = T>,
    T: Into<std::ffi::OsString>,
{
    let mut out = Vec::new();
    let mut after_double_dash = false;
    for raw in iter {
        let os = raw.into();
        if !after_double_dash {
            if os == "--" {
                after_double_dash = true;
            } else if os == "-gh" {
                out.push(std::ffi::OsString::from("--gh"));
                continue;
            }
        }
        out.push(os);
    }
    out
}

pub fn parse_cli_args_from<I, T>(iter: I) -> Result<CliArgs, clap::Error>
where
    I: IntoIterator<Item = T>,
    T: Into<std::ffi::OsString> + Clone,
{
    CliArgs::try_parse_from(normalize_cli_argv(iter))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let args = CliArgs::parse_from(normalize_cli_argv(std::env::args_os()));

    // A prompt from another process must not truncate the studio's active debug log.
    if !matches!(
        args.command,
        Some(cli_plugins::CliCommand::Llama { .. } | cli_plugins::CliCommand::Agent { .. })
    ) {
        init_debug_system();
        log::info!("Starting Ensemble v1.3.0 (Tauri v2)");
    }

    if let Some(cmd) = args.command {
        let exit_code = cli_plugins::run_cli_command(cmd);
        std::process::exit(exit_code);
    }

    if args.mcp_bridge {
        let exit_code = McpBridge::run_bridge();
        std::process::exit(exit_code);
    }

    if args.mcp_status {
        let exit_code = McpBridge::run_status_check();
        std::process::exit(exit_code);
    }

    if args.send_mcp_manual {
        let exe = std::env::current_exe()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| "ensemble".to_string());
        let results = McpAgentInstaller::install_all(&exe, args.mcp_port);
        println!(
            "Installed MCP configurations: {} updated, {} manuals, {} errors",
            results.updated_configs.len(),
            results.installed_manuals.len(),
            results.errors.len()
        );
        std::process::exit(0);
    }

    let single_instance_action = SingleInstanceManager::check_and_handle(
        args.allow_multiple_instances,
        args.project_file.as_deref(),
    );
    if single_instance_action == SingleInstanceAction::ExitApplication {
        log::info!("Forwarded request to running Ensemble instance. Exiting.");
        std::process::exit(0);
    }

    if args.disable_gpu {
        std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
    }

    let initial_settings = ensemble_theme::ThemeManager::instance().settings().clone();
    let initial_cfg = commands::mcp::security_config_from_settings(&initial_settings);
    let mcp_server = Arc::new(McpServer::new());
    let handler = McpHandler::new_with_config(&mcp_server, initial_cfg.clone());

    if args.enable_mcp && initial_settings.allow_mcp_access {
        if mcp_server.start_with_options(args.mcp_port, initial_cfg.http_enabled) {
            log::info!("MCP Local OS IPC listening at {}", mcp_server.ipc_path());
            if mcp_server.is_http_enabled() {
                log::info!(
                    "MCP opt-in Streamable HTTP listening at {}",
                    mcp_server.url()
                );
            }
        } else {
            log::warn!(
                "Failed to start MCP server (preferred HTTP port {})",
                args.mcp_port
            );
        }
    } else {
        log::info!("MCP server is disabled on launch (enable in Settings > AI & MCP Server)");
    }

    if let Some(ref path_str) = args.project_file {
        let path = PathBuf::from(path_str);
        if path.exists() {
            let mut proj = ensemble_core::Ao3Project::new();
            let report = ProjectSerializer::load_with_validation(&path, &mut proj, None);
            if report.success {
                proj.mark_all_chapters_saved();
                proj.offload_inactive_chapters();
                let total_words: usize = proj.chapters.iter().map(|c| c.word_count()).sum();
                AppState::record_recent_project(
                    &proj.file_path,
                    &proj.title,
                    proj.chapters.len(),
                    total_words,
                );
                handler.set_project(Some(proj));
            } else {
                log::warn!(
                    "Could not open initial project file '{}': {}",
                    path_str,
                    report.summary_error
                );
            }
        }
    }

    let app_state = AppState::new(Arc::clone(&handler), Arc::clone(&mcp_server), args.mcp_port);
    if let Some(ref path_str) = args.project_file {
        let p = PathBuf::from(path_str);
        if p.exists() {
            app_state.approved_paths.lock().approve_project_open(&p);
        }
    }
    let mut single_instance = SingleInstanceManager::new();
    let allow_multiple = args.allow_multiple_instances;
    let mcp_server_for_exit = Arc::clone(&mcp_server);

    let build_res = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(app_state)
        .on_window_event(|window, event| {
            if window.label() == "main" && matches!(event, tauri::WindowEvent::Destroyed) {
                commands::browser::close_all_browser_windows(window.app_handle());
            }
        })
        .setup(move |app| {
            let app_handle = app.handle().clone();

            let preview_handle = app_handle.clone();
            handler.preview.configure(
                || {
                    let settings = ensemble_theme::ThemeManager::instance();
                    ensemble_third_party_agents_integration::detect_chromium_browser(
                        Some(&settings.settings().antigravity_chromium_path),
                        None,
                    ).detected_binary
                },
                move |shot| {
                    preview_handle.emit_to("main", "preview-captured", shot)
                        .map_err(|e| e.to_string())
                },
            );

            let refresh_handle = app_handle.clone();
            handler.on_ui_refresh(move || {
                let _ = refresh_handle.emit("workspace-updated", ());
            });

            let activity_handle = app_handle.clone();
            handler.on_agent_activity(move |event| {
                let payload = commands::mcp::AgentActivityDto::from(event);
                let _ = activity_handle.emit("agent-activity", payload);
            });

            let status_handle = app_handle.clone();
            handler.on_status_changed(move || {
                let st = status_handle.state::<AppState>();
                let _ = status_handle.emit("mcp-status-changed", commands::mcp::build_mcp_status(&st));
            });

            let grants_handle = app_handle.clone();
            handler.on_grants_changed(move || {
                let st = grants_handle.state::<AppState>();
                let _ = grants_handle.emit("mcp-status-changed", commands::mcp::build_mcp_status(&st));
            });

            let req_handle = app_handle.clone();
            handler.on_approval_requested(move |req| {
                let _ = req_handle.emit("mcp-approval-requested", req);
                let st = req_handle.state::<AppState>();
                let _ = req_handle.emit("mcp-status-changed", commands::mcp::build_mcp_status(&st));
            });

            let res_handle = app_handle.clone();
            handler.on_approval_resolved(move |request_id| {
                let _ = res_handle.emit("mcp-approval-resolved", request_id);
                let st = res_handle.state::<AppState>();
                let _ = res_handle.emit("mcp-status-changed", commands::mcp::build_mcp_status(&st));
            });

            let del_handle = app_handle.clone();
            handler.on_chapter_deleted(move |index, chapter| {
                let st = del_handle.state::<AppState>();
                st.deleted_chapters_undo
                    .lock()
                    .push(crate::state::DeletedChapterEntry { index, chapter });
            });

            if !allow_multiple {
                let si_handle = app_handle.clone();
                single_instance.start_listening_with_callback(move |msg| {
                    if let Some(win) = si_handle.get_webview_window("main") {
                        let _ = win.unminimize();
                        let _ = win.set_focus();
                    }
                    if let Some(file_path) = msg.strip_prefix("OPEN:") {
                        let trimmed = file_path.trim();
                        if !trimmed.is_empty() {
                            let st = si_handle.state::<AppState>();
                            st.approved_paths
                                .lock()
                                .approve_project_open(std::path::Path::new(trimmed));
                            let _ = si_handle.emit("single-instance-open-file", trimmed.to_string());
                        }
                    }
                });
            }

            // Keep single_instance alive inside Tauri managed state for app lifetime
            app.manage(parking_lot::Mutex::new(single_instance));

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::project::get_workspace_state,
            commands::project::create_new_project,
            commands::project::pick_open_project_file,
            commands::project::pick_save_project_file,
            commands::project::open_project_file,
            commands::project::save_project,
            commands::project::close_project_to_welcome,
            commands::project::update_project_metadata,
            commands::project::update_work_skin_css,
            commands::project::select_chapter,
            commands::project::read_search_chapter,
            commands::project::apply_search_edits,
            commands::project::add_chapter,
            commands::project::rename_chapter,
            commands::project::update_chapter_html,
            commands::project::delete_chapter,
            commands::project::restore_deleted_chapter,
            commands::project::duplicate_chapter,
            commands::project::reorder_chapter,
            commands::project::list_snapshots,
            commands::project::create_snapshot,
            commands::project::get_snapshot_diff,
            commands::project::preview_snapshot_restore,
            commands::project::restore_snapshot,
            commands::html::lint_html,
            commands::html::lint_css,
            commands::html::sanitize_ao3_html,
            commands::html::format_html,
            commands::html::export_ao3_html,
            commands::html::generate_image_embed_html,
            commands::theme::get_theme_state,
            commands::theme::set_theme,
            commands::theme::set_skin_flavor,
            commands::theme::update_app_settings,
            commands::theme::reset_app_settings,
            commands::theme::rescan_wallpaper_color,
            commands::plugins::list_installed_plugins,
            commands::plugins::pick_plugin_file,
            commands::plugins::inspect_local_plugin,
            commands::plugins::inspect_sample_plugin,
            commands::plugins::inspect_installed_plugin,
            commands::plugins::update_plugin_permissions,
            commands::plugins::list_sample_plugin_catalog,
            commands::plugins::install_sample_plugin,
            commands::plugins::install_local_plugin,
            commands::plugins::toggle_plugin_enabled,
            commands::plugins::uninstall_plugin,
            commands::plugins::run_plugin_action,
            commands::plugins::trigger_plugin_widget_callback,
            commands::plugins::get_plugin_window,
            commands::plugins::get_plugin_overlays,
            commands::plugins::clear_plugin_overlays,
            commands::plugins::get_plugin_diagnostics,
            commands::plugins::clear_plugin_diagnostics,
            commands::plugins::pick_plugin_sandbox_files,
            commands::plugins::list_plugin_vfs_files,
            commands::plugins::copy_plugin_vfs_file,
            commands::plugins::delete_plugin_vfs_file,
            commands::plugins::get_marketplace_repo_url,
            commands::plugins::set_marketplace_repo_url,
            commands::plugins::trust_plugin_hash,
            commands::mcp::get_mcp_status,
            commands::mcp::set_mcp_enabled,
            commands::mcp::acknowledge_mcp_warning,
            commands::mcp::test_mcp_connection,
            commands::mcp::ask_llama,
            commands::mcp::resolve_mcp_approval,
            commands::mcp::revoke_mcp_grants,
            commands::mcp::rotate_mcp_token,
            commands::mcp::install_mcp_agent_configs,
            commands::mcp::pick_skill_file,
            commands::mcp::inspect_skill_import,
            commands::mcp::inspect_skill_package,
            commands::mcp::install_staged_skill_package,
            commands::mcp::import_local_skill,
            commands::mcp::list_installed_skills,
            commands::mcp::toggle_skill_enabled,
            commands::mcp::uninstall_local_skill,
            commands::mcp::list_agent_activity,
            commands::marketplace::get_marketplace_runtime_info,
            commands::marketplace::sync_skill_revocations,
            commands::marketplace::fetch_plugins_marketplace_catalog,
            commands::marketplace::fetch_skills_marketplace_catalog,
            commands::marketplace::inspect_community_skill_source,
            commands::marketplace::install_staged_community_skills,
            commands::marketplace::check_community_skill_updates,
            commands::marketplace::fetch_marketplace_comments,
            commands::marketplace::post_marketplace_comment,
            commands::marketplace::edit_marketplace_comment,
            commands::marketplace::delete_marketplace_comment,
            commands::marketplace::report_marketplace_comment,
            commands::marketplace::solve_portal_altcha,
            commands::marketplace::open_marketplace_portal_url,
            commands::account::account_get_status,
            commands::account::account_begin_oauth_sign_in,
            commands::account::account_sign_out,
            commands::account::account_sign_out_all_devices,
            commands::account::account_list_device_sessions,
            commands::account::account_revoke_device_session,
            commands::account::account_check_device_session,
            commands::account::account_refresh_sync,
            commands::account::account_update_skill_sync_mode,
            commands::account::account_remove_synced_skill,
            commands::account::account_sync_missing_skills,
            commands::lore::get_lore_workspace,
            commands::lore::add_lore_entity,
            commands::lore::delete_lore_entity,
            commands::lore::add_lore_history_event,
            commands::lore::create_lore_graph,
            commands::lore::delete_lore_graph,
            commands::lore::delete_agentic_note,
            commands::lore::update_lore_graph_dsl,
            commands::lore::upsert_lore_graph_node,
            commands::lore::move_lore_graph_node,
            commands::lore::delete_lore_graph_node,
            commands::lore::connect_lore_graph_nodes,
            commands::lore::delete_lore_graph_connector,
            commands::lore::auto_layout_lore_graph,
            commands::net::ao3_get_auth_status,
            commands::net::ao3_login_with_cookie,
            commands::net::ao3_logout,
            commands::net::ao3_fetch_works,
            commands::net::ao3_fetch_work_skins,
            commands::net::ao3_import_work,
            commands::net::ao3_preview_html_import,
            commands::net::ao3_import_from_html,
            commands::net::ao3_extract_work_skin_css,
            commands::net::ao3_open_external_url,
            commands::net::ao3_webview_status,
            commands::net::ao3_webview_open,
            commands::net::ao3_webview_navigate,
            commands::net::ao3_webview_history_back,
            commands::net::ao3_webview_history_forward,
            commands::net::ao3_webview_reload,
            commands::net::ao3_webview_close,
            commands::net::ao3_webview_capture_work,
            commands::net::ao3_webview_capture_skin,
            commands::net::ao3_webview_import_captured_download,
            commands::ao3_upload::ao3_upload_get_status,
            commands::ao3_upload::ao3_upload_set_mode,
            commands::ao3_upload::ao3_upload_open_auth_browser,
            commands::ao3_upload::ao3_upload_capture_browser_auth,
            commands::ao3_upload::ao3_upload_verify_session,
            commands::ao3_upload::ao3_upload_clear_auth,
            commands::ao3_upload::ao3_upload_inspect_project,
            commands::ao3_upload::ao3_upload_execute,
            commands::browser::browser_session_status,
            commands::browser::browser_open_plugin_url,
            commands::browser::browser_navigate,
            commands::browser::browser_history_back,
            commands::browser::browser_history_forward,
            commands::browser::browser_reload,
            commands::browser::browser_close,
            commands::browser::browser_update_session_settings,
            commands::browser::browser_inspect_ssl,
            commands::browser::browser_set_chrome_panel_height,
            commands::browser::browser_clear_browsing_data,
            commands::system::get_task_manager_telemetry,
            commands::system::get_local_ai_readiness,
            commands::system::get_help_topics,
            commands::system::get_about_info,
            commands::system::check_for_updates,
            commands::system::open_external_reference_url,
            commands::wrangling::get_wrangling_cache_status,
            commands::wrangling::check_wrangling_updates,
            commands::wrangling::sync_wrangling_cache,
            commands::wrangling::clear_wrangling_cache,
            commands::wrangling::search_wrangling_tags,
            commands::agents::agents_get_status,
            commands::agents::agents_list_models,
            commands::agents::agents_get_usage,
            commands::agents::agents_get_peer_quota_board,
            commands::agents::agents_install_integration,
            commands::agents::agents_set_antigravity_enabled,
            commands::agents::agents_set_codex_enabled,
            commands::agents::agents_list_project_chats,
            commands::agents::agents_create_project_chat,
            commands::agents::agents_load_project_chat,
            commands::agents::agents_load_project_chat_window,
            commands::agents::agents_get_active_turn,
            commands::agents::agents_delete_project_chat,
            commands::agents::agents_rename_project_chat,
            commands::agents::agents_fork_project_chat,
            commands::agents::agents_clear_project_chat,
            commands::agents::agents_get_context_diagnostics,
            commands::agents::agents_compact_project_chat,
            commands::agents::agents_send_message,
            commands::agents::agents_run_haa2a_turn,
            commands::agents::agents_ask_side_question,
            commands::agents::agents_cancel_turn,
        ])
        .run(tauri::generate_context!());

    if let Err(err) = build_res {
        log::error!("Tauri runtime exited with error: {}", err);
    }

    mcp_server_for_exit.stop();
}
