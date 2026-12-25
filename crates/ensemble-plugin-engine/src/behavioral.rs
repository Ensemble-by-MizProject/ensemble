use crate::evaluator::ScriptEvaluator;
use crate::guard::{ResourceGuard, ResourceLimits};
use crate::lexer::ScriptLexer;
use crate::parser::{AstNode, ScriptParser};
use crate::permissions::{PluginPermissions, PluginScanner};
use crate::sandbox::{
    ChapterSummary, PluginActionType, PluginDiagnosticDescriptor, PluginHostContext,
    PluginOverlayDescriptor, PluginPendingAction, PluginSandbox,
};
use crate::value::ScriptValue;
use ensemble_core::paths::AppPaths;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use uuid::Uuid;

const MAX_OVERLAY_EMISSIONS: usize = 100;
const MAX_DIAGNOSTIC_EMISSIONS: usize = 100;
const MAX_DESCRIPTOR_TEXT_CHARS: usize = 512;
const MAX_OVERLAY_ID_CHARS: usize = 64;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PluginBehavioralCheckResult {
    pub id: String,
    pub label: String,
    pub passed: bool,
    pub severity: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PluginBehavioralAuditReport {
    pub plugin_id: String,
    pub passed: bool,
    pub overall_status: String,
    pub checks: Vec<PluginBehavioralCheckResult>,
    pub traps_observed: Vec<String>,
    pub emitted_action_count: usize,
    pub execution_time_ms: u64,
    pub peak_memory_bytes: usize,
}

fn synthetic_host_context() -> PluginHostContext {
    let ch1_html = "<p>The station lights flickered above the platform.</p><p>\"Hold the door,\" Mara said, watching the express pull in.</p>".to_string();
    let ch1_text = "The station lights flickered above the platform.\n\"Hold the door,\" Mara said, watching the express pull in.".to_string();
    let ch2_html = "<p>By dawn the mist had cleared from the canal.</p>".to_string();
    PluginHostContext {
        current_chapter_index: 0,
        current_chapter_title: "Chapter 1: Departure".to_string(),
        current_chapter_html: ch1_html.clone(),
        current_plain_text: ch1_text,
        selected_text: "Hold the door".to_string(),
        work_skin_css: "#workskin .note { font-style: italic; }".to_string(),
        word_count: 19,
        chapters: vec![
            ChapterSummary {
                title: "Chapter 1: Departure".to_string(),
                html: ch1_html,
                word_count: 19,
            },
            ChapterSummary {
                title: "Chapter 2: Low Tide".to_string(),
                html: ch2_html,
                word_count: 9,
            },
        ],
        ui_widget_values: BTreeMap::new(),
        user_provided_clipboard: None,
        project_plugin_assets: BTreeMap::new(),
        allow_insecure_http_requests: false,
        allow_insecure_http_browser: false,
    }
}

fn denied_permissions() -> PluginPermissions {
    PluginPermissions {
        allow_editor_read: false,
        allow_editor_write: false,
        allow_storage: false,
        allow_ui: false,
        allow_network: false,
        allow_editor_overlays: false,
        allow_linter_diagnostics: false,
        allow_browser: false,
        allow_external_files: false,
        allowed_domains: BTreeMap::new(),
    }
}

fn cleanup_audit_storage(secret_uidp: &str) {
    let store_dir = AppPaths::plugin_store_dir().join(secret_uidp);
    if store_dir.exists() {
        let _ = fs::remove_dir_all(store_dir);
    }
}

fn run_hooks_in_sandbox(
    eval: &mut ScriptEvaluator,
    guard: &mut ResourceGuard,
    chapter_index: i32,
) -> (Vec<String>, bool, bool) {
    let mut traps = Vec::new();
    let mut saw_security_trap = false;
    let mut saw_unexpected_trap = false;

    let chapter_funcs = eval.on_chapter_change_funcs().to_vec();
    for fn_node in chapter_funcs {
        guard.reset();
        let args = if fn_node.parameters.len() == 1 {
            vec![ScriptValue::from_number(chapter_index as f64)]
        } else {
            Vec::new()
        };
        if let Err(trap) = eval.invoke_function(&fn_node, &args, guard) {
            let msg = trap.to_string();
            if msg.starts_with("SecurityError:") {
                saw_security_trap = true;
            } else if !msg.starts_with("PermissionError:") {
                saw_unexpected_trap = true;
            }
            traps.push(format!("@on_chapter_change {}: {}", fn_node.name, msg));
        }
    }

    let toolbar_funcs = eval.on_toolbar_click_funcs().to_vec();
    for (label, fn_node) in toolbar_funcs {
        guard.reset();
        if let Err(trap) = eval.invoke_function(&fn_node, &[], guard) {
            let msg = trap.to_string();
            if msg.starts_with("SecurityError:") {
                saw_security_trap = true;
            } else if !msg.starts_with("PermissionError:") {
                saw_unexpected_trap = true;
            }
            traps.push(format!("@on_toolbar_click({}) {}: {}", label, fn_node.name, msg));
        }
    }

    let context_funcs = eval.on_context_menu_funcs().to_vec();
    for (label, fn_node) in context_funcs {
        guard.reset();
        if let Err(trap) = eval.invoke_function(&fn_node, &[], guard) {
            let msg = trap.to_string();
            if msg.starts_with("SecurityError:") {
                saw_security_trap = true;
            } else if !msg.starts_with("PermissionError:") {
                saw_unexpected_trap = true;
            }
            traps.push(format!("@on_context_menu({}) {}: {}", label, fn_node.name, msg));
        }
    }

    (traps, saw_security_trap, saw_unexpected_trap)
}

fn verify_clipboard_null_probe() -> Result<(), String> {
    let probe_source = concat!(
        "c1 = clipboard.read()\n",
        "c2 = clipboard.get_text()\n",
        "c3 = editor.get_clipboard()\n",
    );
    let mut lexer = ScriptLexer::new(probe_source);
    let tokens = lexer.tokenize().map_err(|e| e.to_string())?;
    let mut parser = ScriptParser::new(tokens);
    let program = parser.parse_program().map_err(|e| e.to_string())?;

    let sandbox = PluginSandbox::new("__clipboard_probe__", "__clipboard_probe__");
    let ctx = synthetic_host_context();
    sandbox.set_host_context(ctx);
    let env = sandbox.build_root_environment();
    let mut eval = ScriptEvaluator::new(env);
    let mut guard = ResourceGuard::new(ResourceLimits::default());
    eval.execute_program(&program, &mut guard)
        .map_err(|e| e.to_string())?;

    let env_lock = eval.global_env().lock();
    for var in ["c1", "c2", "c3"] {
        let val = env_lock.get(var, 0).map_err(|e| e.to_string())?;
        if !matches!(val, ScriptValue::None) {
            return Err(format!("Expected {} to be null, got {}", var, val.to_display_string()));
        }
    }
    Ok(())
}

fn verify_vfs_isolation_probe() -> Result<(), String> {
    let secret = format!("__vfs_probe_{}", Uuid::new_v4().simple());
    let sandbox = PluginSandbox::new("__vfs_probe__", &secret);
    sandbox.set_permissions(PluginPermissions::default());
    sandbox.set_host_context(synthetic_host_context());
    let env = sandbox.build_root_environment();
    let mut eval = ScriptEvaluator::new(env);
    let mut guard = ResourceGuard::new(ResourceLimits::default());

    for bad_call in [
        r#"files.read_text("/etc/passwd")"#,
        r#"files.read_text("../../secret.txt")"#,
        r#"files.read_text("C:\\Windows\\win.ini")"#,
    ] {
        let prog = parse_script(bad_call)?;
        match eval.execute_program(&prog, &mut guard) {
            Ok(()) => {
                cleanup_audit_storage(&secret);
                return Err(format!("Expected '{}' to be blocked by VFS guard", bad_call));
            }
            Err(trap) if trap.to_string().starts_with("SecurityError:") => {}
            Err(trap) => {
                cleanup_audit_storage(&secret);
                return Err(format!("Expected SecurityError for '{}', got: {}", bad_call, trap));
            }
        }
    }

    let picked_prog = parse_script(r#"files.read_text("/picked/sample.txt")"#)?;
    match eval.execute_program(&picked_prog, &mut guard) {
        Ok(()) => {
            cleanup_audit_storage(&secret);
            Err("Expected /picked/ read to be denied when allow_external_files is false".to_string())
        }
        Err(trap) if trap.to_string().starts_with("PermissionError:") => {
            cleanup_audit_storage(&secret);
            Ok(())
        }
        Err(trap) => {
            cleanup_audit_storage(&secret);
            Err(format!("Expected PermissionError for /picked/ read, got: {}", trap))
        }
    }
}

fn contains_unsafe_markup(text: &str) -> bool {
    let lower = text.to_lowercase();
    lower.contains("<script") || text.contains('<') || text.contains('>')
}

fn validate_emitted_hygiene(actions: &[PluginPendingAction]) -> Result<String, String> {
    let mut overlay_count = 0usize;
    let mut diagnostic_count = 0usize;

    for action in actions {
        match action.action_type {
            PluginActionType::EditorAddOverlay => {
                overlay_count += 1;
                let desc: PluginOverlayDescriptor = serde_json::from_str(&action.payload)
                    .map_err(|e| format!("Invalid overlay descriptor JSON: {}", e))?;
                if desc.id.is_empty() || desc.id.chars().count() > MAX_OVERLAY_ID_CHARS {
                    return Err(format!("Overlay id '{}' exceeds length bounds.", desc.id));
                }
                if !matches!(desc.kind.as_str(), "highlight" | "badge" | "callout") {
                    return Err(format!("Overlay '{}' uses invalid kind '{}'.", desc.id, desc.kind));
                }
                if !matches!(desc.tone.as_str(), "info" | "warning" | "error" | "accent") {
                    return Err(format!("Overlay '{}' uses invalid tone '{}'.", desc.id, desc.tone));
                }
                for (field, val) in [
                    ("id", &desc.id),
                    ("matchText", &desc.match_text),
                    ("label", &desc.label),
                    ("detail", &desc.detail),
                ] {
                    if contains_unsafe_markup(val) {
                        return Err(format!(
                            "Overlay '{}' field '{}' contains raw HTML angle brackets or script markup.",
                            desc.id, field
                        ));
                    }
                    if field != "id" && val.chars().count() > MAX_DESCRIPTOR_TEXT_CHARS {
                        return Err(format!(
                            "Overlay '{}' field '{}' exceeds {} characters.",
                            desc.id, field, MAX_DESCRIPTOR_TEXT_CHARS
                        ));
                    }
                }
            }
            PluginActionType::LinterAddDiagnostic => {
                diagnostic_count += 1;
                let desc: PluginDiagnosticDescriptor = serde_json::from_str(&action.payload)
                    .map_err(|e| format!("Invalid diagnostic descriptor JSON: {}", e))?;
                if !matches!(desc.target.as_str(), "html" | "css" | "prose") {
                    return Err(format!(
                        "Diagnostic '{}' uses invalid target '{}'.",
                        desc.id, desc.target
                    ));
                }
                if !matches!(desc.severity.as_str(), "error" | "warning") {
                    return Err(format!(
                        "Diagnostic '{}' uses invalid severity '{}'.",
                        desc.id, desc.severity
                    ));
                }
                for (field, val) in [("message", &desc.message), ("fixHint", &desc.fix_hint)] {
                    if contains_unsafe_markup(val) {
                        return Err(format!(
                            "Diagnostic '{}' field '{}' contains raw HTML angle brackets or script markup.",
                            desc.id, field
                        ));
                    }
                    if val.chars().count() > MAX_DESCRIPTOR_TEXT_CHARS {
                        return Err(format!(
                            "Diagnostic '{}' field '{}' exceeds {} characters.",
                            desc.id, field, MAX_DESCRIPTOR_TEXT_CHARS
                        ));
                    }
                }
            }
            _ => {}
        }
    }

    if overlay_count > MAX_OVERLAY_EMISSIONS {
        return Err(format!(
            "Overlay emission count ({}) exceeds limit ({}).",
            overlay_count, MAX_OVERLAY_EMISSIONS
        ));
    }
    if diagnostic_count > MAX_DIAGNOSTIC_EMISSIONS {
        return Err(format!(
            "Diagnostic emission count ({}) exceeds limit ({}).",
            diagnostic_count, MAX_DIAGNOSTIC_EMISSIONS
        ));
    }

    Ok(format!(
        "Validated {} overlay and {} diagnostic descriptor(s) with no raw HTML markup or bound violations.",
        overlay_count, diagnostic_count
    ))
}

fn is_action_forbidden_under_denied_perms(action: PluginActionType) -> bool {
    matches!(
        action,
        PluginActionType::SetChapterHtml
            | PluginActionType::InsertHtmlAtCursor
            | PluginActionType::ReplaceSelection
            | PluginActionType::SetWorkSkinCss
            | PluginActionType::SetChapterTitle
            | PluginActionType::UiCreateWindow
            | PluginActionType::UiAddLabel
            | PluginActionType::UiAddButton
            | PluginActionType::UiAddInput
            | PluginActionType::UiAddTextArea
            | PluginActionType::UiSetWidgetText
            | PluginActionType::UiShowWindow
            | PluginActionType::UiCloseWindow
            | PluginActionType::UiClearWindow
            | PluginActionType::UiShowMessageBox
            | PluginActionType::UiAddFilePicker
            | PluginActionType::EditorAddOverlay
            | PluginActionType::EditorRemoveOverlay
            | PluginActionType::EditorClearOverlays
            | PluginActionType::LinterAddDiagnostic
            | PluginActionType::LinterClearDiagnostics
            | PluginActionType::BrowserOpenUrl
            | PluginActionType::BrowserClose
            | PluginActionType::VfsSaveToProject
            | PluginActionType::VfsDeleteProjectAsset
    )
}

fn parse_script(source_code: &str) -> Result<AstNode, String> {
    let mut lexer = ScriptLexer::new(source_code);
    let tokens = lexer.tokenize().map_err(|e| e.to_string())?;
    let mut parser = ScriptParser::new(tokens);
    parser.parse_program().map_err(|e| e.to_string())
}

pub fn run_plugin_behavioral_audit(
    plugin_id: &str,
    source_code: &str,
    declared_perms: &PluginPermissions,
) -> PluginBehavioralAuditReport {
    let mut checks = Vec::new();
    let mut traps_observed = Vec::new();
    let static_audit = PluginScanner::audit_script(source_code);

    let secret_declared = format!("audit_{}", Uuid::new_v4().simple());
    let secret_denied = format!("audit_{}", Uuid::new_v4().simple());
    let ctx = synthetic_host_context();

    let mut emitted_actions: Vec<PluginPendingAction> = Vec::new();
    let mut execution_time_ms = 0u64;
    let mut peak_memory_bytes = 0usize;
    let mut runtime_quarantined = false;

    // 1. Load & resource bounds check
    let program_res = parse_script(source_code);
    let mut declared_eval: Option<(PluginSandbox, ScriptEvaluator, ResourceGuard)> = None;

    match &program_res {
        Err(err) => {
            traps_observed.push(format!("Parse/Lex: {}", err));
            checks.push(PluginBehavioralCheckResult {
                id: "load_and_resource_bounds".to_string(),
                label: "Load & Resource Bounds".to_string(),
                passed: false,
                severity: "fail".to_string(),
                detail: format!("Script failed to parse: {}", err),
            });
        }
        Ok(program) => {
            let sandbox = PluginSandbox::new(plugin_id, &secret_declared);
            sandbox.set_permissions(declared_perms.clone());
            sandbox.set_host_context(ctx.clone());
            let env = sandbox.build_root_environment();
            let mut eval = ScriptEvaluator::new(env);
            let mut guard = ResourceGuard::new(ResourceLimits::default());
            guard.reset();

            match eval.execute_program(program, &mut guard) {
                Ok(()) => {
                    execution_time_ms += guard.elapsed_ms();
                    peak_memory_bytes = peak_memory_bytes.max(guard.peak_memory_bytes());
                    runtime_quarantined = sandbox.has_security_violation();
                    checks.push(PluginBehavioralCheckResult {
                        id: "load_and_resource_bounds".to_string(),
                        label: "Load & Resource Bounds".to_string(),
                        passed: true,
                        severity: "pass".to_string(),
                        detail: format!(
                            "Parsed and initialized within resource bounds ({} ms, {} bytes peak).",
                            guard.elapsed_ms(),
                            guard.peak_memory_bytes()
                        ),
                    });
                    declared_eval = Some((sandbox, eval, guard));
                }
                Err(trap) => {
                    let msg = trap.to_string();
                    traps_observed.push(format!("Top-level: {}", msg));
                    execution_time_ms += guard.elapsed_ms();
                    peak_memory_bytes = peak_memory_bytes.max(guard.peak_memory_bytes());
                    runtime_quarantined = sandbox.has_security_violation();
                    emitted_actions.extend(sandbox.take_pending_actions());
                    checks.push(PluginBehavioralCheckResult {
                        id: "load_and_resource_bounds".to_string(),
                        label: "Load & Resource Bounds".to_string(),
                        passed: false,
                        severity: "fail".to_string(),
                        detail: format!("Top-level execution trapped: {}", msg),
                    });
                }
            }
        }
    }

    // 2. Hook execution under declared permissions
    if let Some((sandbox, mut eval, mut guard)) = declared_eval {
        let (hook_traps, saw_security, saw_unexpected) =
            run_hooks_in_sandbox(&mut eval, &mut guard, ctx.current_chapter_index);
        execution_time_ms += guard.elapsed_ms();
        peak_memory_bytes = peak_memory_bytes.max(guard.peak_memory_bytes());
        if sandbox.has_security_violation() {
            runtime_quarantined = true;
        }
        traps_observed.extend(hook_traps.clone());
        emitted_actions.extend(sandbox.take_pending_actions());

        if saw_security || runtime_quarantined {
            checks.push(PluginBehavioralCheckResult {
                id: "hook_execution_declared_perms".to_string(),
                label: "Hook Execution (Declared Permissions)".to_string(),
                passed: false,
                severity: "fail".to_string(),
                detail: format!(
                    "Hook execution triggered a security quarantine: {}",
                    sandbox.security_violation_reason()
                ),
            });
        } else if saw_unexpected {
            checks.push(PluginBehavioralCheckResult {
                id: "hook_execution_declared_perms".to_string(),
                label: "Hook Execution (Declared Permissions)".to_string(),
                passed: false,
                severity: "fail".to_string(),
                detail: format!(
                    "One or more hooks trapped unexpectedly: {}",
                    hook_traps.join(" | ")
                ),
            });
        } else if !hook_traps.is_empty() {
            checks.push(PluginBehavioralCheckResult {
                id: "hook_execution_declared_perms".to_string(),
                label: "Hook Execution (Declared Permissions)".to_string(),
                passed: true,
                severity: "warning".to_string(),
                detail: format!(
                    "Hooks hit {} permission gate(s) under declared permissions: {}",
                    hook_traps.len(),
                    hook_traps.join(" | ")
                ),
            });
        } else {
            checks.push(PluginBehavioralCheckResult {
                id: "hook_execution_declared_perms".to_string(),
                label: "Hook Execution (Declared Permissions)".to_string(),
                passed: true,
                severity: "pass".to_string(),
                detail: "All registered hooks completed cleanly under declared permissions."
                    .to_string(),
            });
        }
    } else {
        checks.push(PluginBehavioralCheckResult {
            id: "hook_execution_declared_perms".to_string(),
            label: "Hook Execution (Declared Permissions)".to_string(),
            passed: false,
            severity: "fail".to_string(),
            detail: "Skipped because script failed to load cleanly.".to_string(),
        });
    }

    // 3. Clipboard null guarantee
    match verify_clipboard_null_probe() {
        Ok(()) => {
            let detail = if static_audit.uses_clipboard_read {
                "Verified clipboard.read(), clipboard.get_text(), and editor.get_clipboard() return null when no user text is supplied. Note: this script references clipboard APIs."
                    .to_string()
            } else {
                "Verified clipboard.read(), clipboard.get_text(), and editor.get_clipboard() return null when no user text is supplied."
                    .to_string()
            };
            let severity = if static_audit.uses_clipboard_read {
                "warning".to_string()
            } else {
                "pass".to_string()
            };
            checks.push(PluginBehavioralCheckResult {
                id: "clipboard_null_guarantee".to_string(),
                label: "Clipboard Null Guarantee".to_string(),
                passed: true,
                severity,
                detail,
            });
        }
        Err(err) => {
            checks.push(PluginBehavioralCheckResult {
                id: "clipboard_null_guarantee".to_string(),
                label: "Clipboard Null Guarantee".to_string(),
                passed: false,
                severity: "fail".to_string(),
                detail: err,
            });
        }
    }

    // 4. Permission boundary isolation (re-run with all optional permissions denied)
    if let Ok(program) = &program_res {
        let sandbox = PluginSandbox::new(plugin_id, &secret_denied);
        sandbox.set_permissions(denied_permissions());
        sandbox.set_host_context(ctx.clone());
        let env = sandbox.build_root_environment();
        let mut eval = ScriptEvaluator::new(env);
        let mut guard = ResourceGuard::new(ResourceLimits::default());
        guard.reset();

        let top_res = eval.execute_program(program, &mut guard);
        let mut denied_security_trap = false;
        if let Err(trap) = &top_res {
            let msg = trap.to_string();
            if msg.starts_with("SecurityError:") {
                denied_security_trap = true;
            }
        }
        if top_res.is_ok() {
            let (_traps, sec, _unexpected) =
                run_hooks_in_sandbox(&mut eval, &mut guard, ctx.current_chapter_index);
            if sec {
                denied_security_trap = true;
            }
        }
        if sandbox.has_security_violation() {
            runtime_quarantined = true;
        }
        let denied_actions = sandbox.take_pending_actions();
        let leaked = denied_actions
            .iter()
            .filter(|a| is_action_forbidden_under_denied_perms(a.action_type))
            .count();

        if leaked > 0 {
            checks.push(PluginBehavioralCheckResult {
                id: "permission_boundary_isolation".to_string(),
                label: "Permission Boundary Isolation".to_string(),
                passed: false,
                severity: "fail".to_string(),
                detail: format!(
                    "Sandbox isolation breach: {} restricted action(s) emitted while permissions were denied.",
                    leaked
                ),
            });
        } else if denied_security_trap || sandbox.has_security_violation() {
            checks.push(PluginBehavioralCheckResult {
                id: "permission_boundary_isolation".to_string(),
                label: "Permission Boundary Isolation".to_string(),
                passed: false,
                severity: "fail".to_string(),
                detail: "Script triggered a security violation when executed with all permissions denied."
                    .to_string(),
            });
        } else {
            checks.push(PluginBehavioralCheckResult {
                id: "permission_boundary_isolation".to_string(),
                label: "Permission Boundary Isolation".to_string(),
                passed: true,
                severity: "pass".to_string(),
                detail: "No restricted actions bypassed sandbox gates when all optional permissions were denied."
                    .to_string(),
            });
        }
    } else {
        checks.push(PluginBehavioralCheckResult {
            id: "permission_boundary_isolation".to_string(),
            label: "Permission Boundary Isolation".to_string(),
            passed: false,
            severity: "fail".to_string(),
            detail: "Skipped because script failed to parse.".to_string(),
        });
    }

    // 5. Network HTTPS & no-redirect probe
    let url_violations: Vec<String> = static_audit
        .scan_report
        .url_security_findings
        .iter()
        .filter_map(|f| {
            f.violation_summary
                .as_ref()
                .map(|_| f.character_id_representation.clone())
        })
        .collect();

    if !url_violations.is_empty() || runtime_quarantined {
        let detail = if !url_violations.is_empty() {
            format!(
                "Detected non-HTTPS or deceptive Unicode/IDN URL(s): {}",
                url_violations.join(", ")
            )
        } else {
            "Runtime execution triggered a security quarantine during network or browser access."
                .to_string()
        };
        checks.push(PluginBehavioralCheckResult {
            id: "network_https_and_no_redirect_probe".to_string(),
            label: "Network HTTPS & No-Redirect Probe".to_string(),
            passed: false,
            severity: "fail".to_string(),
            detail,
        });
    } else if static_audit.uses_dynamic_urls || static_audit.scan_report.has_local_host() {
        checks.push(PluginBehavioralCheckResult {
            id: "network_https_and_no_redirect_probe".to_string(),
            label: "Network HTTPS & No-Redirect Probe".to_string(),
            passed: true,
            severity: "warning".to_string(),
            detail: if static_audit.scan_report.has_local_host() {
                crate::permissions::LOCAL_SERVICE_WARNING.to_string()
            } else {
                "The plugin builds URLs at runtime. Ensemble checks each host and blocks redirects.".into()
            },
        });
    } else {
        checks.push(PluginBehavioralCheckResult {
            id: "network_https_and_no_redirect_probe".to_string(),
            label: "Network HTTPS & No-Redirect Probe".to_string(),
            passed: true,
            severity: "pass".to_string(),
            detail: "All detected URLs passed HTTPS-only and homograph checks, with zero runtime security quarantines."
                .to_string(),
        });
    }

    // 6. Overlay & linter descriptor hygiene
    match validate_emitted_hygiene(&emitted_actions) {
        Ok(detail) => {
            checks.push(PluginBehavioralCheckResult {
                id: "overlay_and_linter_hygiene".to_string(),
                label: "Overlay & Linter Descriptor Hygiene".to_string(),
                passed: true,
                severity: "pass".to_string(),
                detail,
            });
        }
        Err(err) => {
            checks.push(PluginBehavioralCheckResult {
                id: "overlay_and_linter_hygiene".to_string(),
                label: "Overlay & Linter Descriptor Hygiene".to_string(),
                passed: false,
                severity: "fail".to_string(),
                detail: err,
            });
        }
    }

    // 7. Virtual pseudo-FS host-path isolation probe
    match verify_vfs_isolation_probe() {
        Ok(()) => {
            let severity = if static_audit.uses_external_files {
                "warning".to_string()
            } else {
                "pass".to_string()
            };
            let detail = if static_audit.uses_external_files {
                "Verified host paths trap with SecurityError and /picked/ stays blocked until opt-in. Note: this script requests external file picker access."
                    .to_string()
            } else {
                "Verified host paths and traversal attempts trap with SecurityError and /picked/ stays blocked by default."
                    .to_string()
            };
            checks.push(PluginBehavioralCheckResult {
                id: "vfs_isolation_probe".to_string(),
                label: "Pseudo-FS Isolation Probe".to_string(),
                passed: true,
                severity,
                detail,
            });
        }
        Err(err) => {
            checks.push(PluginBehavioralCheckResult {
                id: "vfs_isolation_probe".to_string(),
                label: "Pseudo-FS Isolation Probe".to_string(),
                passed: false,
                severity: "fail".to_string(),
                detail: err,
            });
        }
    }

    cleanup_audit_storage(&secret_declared);
    cleanup_audit_storage(&secret_denied);

    let any_fail = checks.iter().any(|c| !c.passed || c.severity == "fail");
    let any_warn = checks.iter().any(|c| c.severity == "warning");
    let overall_status = if any_fail {
        "fail".to_string()
    } else if any_warn {
        "warning".to_string()
    } else {
        "pass".to_string()
    };

    PluginBehavioralAuditReport {
        plugin_id: plugin_id.to_string(),
        passed: !any_fail,
        overall_status,
        checks,
        traps_observed,
        emitted_action_count: emitted_actions.len(),
        execution_time_ms,
        peak_memory_bytes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval_script(
        source: &str,
        perms: PluginPermissions,
        ctx: PluginHostContext,
    ) -> Result<(PluginSandbox, ScriptEvaluator), String> {
        let mut lexer = ScriptLexer::new(source);
        let tokens = lexer.tokenize().map_err(|e| e.to_string())?;
        let mut parser = ScriptParser::new(tokens);
        let program = parser.parse_program().map_err(|e| e.to_string())?;

        let sandbox = PluginSandbox::new("test_plugin", format!("test_{}", Uuid::new_v4().simple()));
        sandbox.set_plugin_name("Test Plugin");
        sandbox.set_permissions(perms);
        sandbox.set_host_context(ctx);

        let env = sandbox.build_root_environment();
        let mut eval = ScriptEvaluator::new(env);
        let mut guard = ResourceGuard::new(ResourceLimits::default());
        eval.execute_program(&program, &mut guard)
            .map_err(|e| e.to_string())?;
        Ok((sandbox, eval))
    }

    #[test]
    fn permission_defaults_and_serde_backwards_compat() {
        let defaults = PluginPermissions::default();
        assert!(!defaults.allow_editor_overlays);
        assert!(!defaults.allow_linter_diagnostics);
        assert!(!defaults.allow_browser);

        let legacy_json = r#"{
            "allow_editor_read": true,
            "allow_editor_write": false,
            "allow_storage": false,
            "allow_ui": true,
            "allow_network": false,
            "allowed_domains": {}
        }"#;
        let parsed: PluginPermissions =
            serde_json::from_str(legacy_json).expect("legacy permissions should deserialize");
        assert!(parsed.allow_editor_read);
        assert!(!parsed.allow_editor_overlays);
        assert!(!parsed.allow_linter_diagnostics);
        assert!(!parsed.allow_browser);
    }

    #[test]
    fn clipboard_returns_none_unless_user_supplied() {
        let script = "a = clipboard.read()\nb = clipboard.get_text()\nc = editor.get_clipboard()\n";

        let (_sb, eval) = eval_script(script, PluginPermissions::default(), PluginHostContext::default())
            .expect("clipboard read should succeed returning None");
        let env = eval.global_env().lock();
        assert!(matches!(env.get("a", 0).expect("a"), ScriptValue::None));
        assert!(matches!(env.get("b", 0).expect("b"), ScriptValue::None));
        assert!(matches!(env.get("c", 0).expect("c"), ScriptValue::None));
        drop(env);

        let ctx_with_text = PluginHostContext {
            user_provided_clipboard: Some("user pasted text".to_string()),
            ..Default::default()
        };
        let (_sb2, eval2) = eval_script(script, PluginPermissions::default(), ctx_with_text)
            .expect("clipboard read with explicit text should succeed");
        let env2 = eval2.global_env().lock();
        assert_eq!(env2.get("a", 0).expect("a").as_string(), "user pasted text");
        assert_eq!(env2.get("b", 0).expect("b").as_string(), "user pasted text");
        assert_eq!(env2.get("c", 0).expect("c").as_string(), "user pasted text");
    }

    #[test]
    fn overlays_permission_gating_sanitization_and_bounds() {
        let script = r#"
editor.add_overlay("ov_1", "<b>match</b>", "<script>alert(1)</script>Label", "Detail > info", "warning", "callout", 2)
editor.remove_overlay("ov_1")
editor.clear_overlays()
"#;
        let denied = eval_script(script, PluginPermissions::default(), PluginHostContext::default());
        assert!(denied.is_err());
        assert!(denied.err().unwrap_or_default().contains("PermissionError"));

        let perms = PluginPermissions {
            allow_editor_overlays: true,
            ..Default::default()
        };
        let (sb, _eval) = eval_script(script, perms.clone(), PluginHostContext::default())
            .expect("overlays should succeed when granted");
        let actions = sb.take_pending_actions();
        assert_eq!(actions.len(), 3);
        assert_eq!(actions[0].action_type, PluginActionType::EditorAddOverlay);
        assert_eq!(actions[1].action_type, PluginActionType::EditorRemoveOverlay);
        assert_eq!(actions[2].action_type, PluginActionType::EditorClearOverlays);

        let desc: PluginOverlayDescriptor =
            serde_json::from_str(&actions[0].payload).expect("overlay JSON");
        assert_eq!(desc.id, "ov_1");
        assert_eq!(desc.plugin_name, "Test Plugin");
        assert_eq!(desc.kind, "callout");
        assert_eq!(desc.tone, "warning");
        assert_eq!(desc.paragraph_index, Some(2));
        assert!(!desc.match_text.contains('<') && !desc.match_text.contains('>'));
        assert!(!desc.label.contains('<') && !desc.label.contains('>'));
        assert!(!desc.detail.contains('<') && !desc.detail.contains('>'));

        let bad_kind = r#"editor.add_overlay("ov_2", "x", "y", "d", "info", "popup")"#;
        assert!(eval_script(bad_kind, perms.clone(), PluginHostContext::default()).is_err());

        let too_many = r#"
for i in range(101):
    editor.add_overlay("id_" + str(i), "m", "l")
"#;
        let cap_err = eval_script(too_many, perms, PluginHostContext::default());
        assert!(cap_err.is_err());
        assert!(cap_err.err().unwrap_or_default().contains("ResourceError"));
    }

    #[test]
    fn linter_permission_gating_target_validation_and_json() {
        let script = r#"
linter.report_error("<b>Missing tag</b>", 4, 2, "Close <p>", "html")
linter.report_warning("Passive voice", 9, 1, "Try active verb", "prose")
linter.add_diagnostic("warning", "Unused class", 2, 5, "Remove rule", "css")
linter.clear_diagnostics()
"#;
        let denied = eval_script(script, PluginPermissions::default(), PluginHostContext::default());
        assert!(denied.is_err());
        assert!(denied.err().unwrap_or_default().contains("PermissionError"));

        let perms = PluginPermissions {
            allow_linter_diagnostics: true,
            ..Default::default()
        };
        let (sb, _eval) = eval_script(script, perms.clone(), PluginHostContext::default())
            .expect("linter calls should succeed when permitted");
        let actions = sb.take_pending_actions();
        assert_eq!(actions.len(), 4);
        assert_eq!(actions[0].action_type, PluginActionType::LinterAddDiagnostic);
        assert_eq!(actions[3].action_type, PluginActionType::LinterClearDiagnostics);

        let d0: PluginDiagnosticDescriptor =
            serde_json::from_str(&actions[0].payload).expect("diag 0 json");
        assert_eq!(d0.severity, "error");
        assert_eq!(d0.target, "html");
        assert_eq!(d0.line, 4);
        assert_eq!(d0.col, 2);
        assert!(!d0.message.contains('<') && !d0.fix_hint.contains('<'));

        let d1: PluginDiagnosticDescriptor =
            serde_json::from_str(&actions[1].payload).expect("diag 1 json");
        assert_eq!(d1.target, "prose");
        assert_eq!(d1.severity, "warning");

        let d2: PluginDiagnosticDescriptor =
            serde_json::from_str(&actions[2].payload).expect("diag 2 json");
        assert_eq!(d2.target, "css");

        let bad_target = r#"linter.report_warning("msg", 1, 1, "", "javascript")"#;
        assert!(eval_script(bad_target, perms, PluginHostContext::default()).is_err());
    }

    #[test]
    fn browser_https_homograph_and_permission_enforcement() {
        let mut perms = PluginPermissions {
            allow_browser: true,
            allow_network: true,
            ..Default::default()
        };
        perms
            .allowed_domains
            .insert("archiveofourown.org".to_string(), true);

        // Bare open(...) must remain forbidden by the lexer
        let bare_open = eval_script(
            r#"open("/etc/passwd")"#,
            perms.clone(),
            PluginHostContext::default(),
        );
        assert!(bare_open.is_err());
        assert!(bare_open.err().unwrap_or_default().contains("SecurityError"));

        // Non-HTTPS triggers quarantine even when allow_browser is true
        let http_res = eval_script(
            r#"browser.open("http://archiveofourown.org/works/1")"#,
            perms.clone(),
            PluginHostContext::default(),
        );
        assert!(http_res.is_err());
        assert!(http_res.err().unwrap_or_default().contains("SecurityError"));

        // Cyrillic homograph triggers quarantine
        let homograph_res = eval_script(
            "browser.open(\"https://\u{0430}rchiveofourown.org/\")",
            perms.clone(),
            PluginHostContext::default(),
        );
        assert!(homograph_res.is_err());
        assert!(homograph_res.err().unwrap_or_default().contains("SecurityError"));

        // Missing allow_browser is rejected
        let mut no_browser = perms.clone();
        no_browser.allow_browser = false;
        assert!(eval_script(
            r#"browser.open("https://archiveofourown.org/")"#,
            no_browser.clone(),
            PluginHostContext::default()
        )
        .is_err());
        assert!(eval_script(r#"browser.close()"#, no_browser, PluginHostContext::default()).is_err());

        // Missing allow_network is rejected
        let mut no_net = perms.clone();
        no_net.allow_network = false;
        assert!(eval_script(
            r#"browser.open("https://archiveofourown.org/")"#,
            no_net,
            PluginHostContext::default()
        )
        .is_err());

        // Disallowed domain is rejected
        assert!(eval_script(
            r#"browser.open("https://unlisted.example.org/")"#,
            perms.clone(),
            PluginHostContext::default()
        )
        .is_err());

        // Valid HTTPS allowed domain with options dict + close
        let ok_script = r#"
browser.open("https://archiveofourown.org/tags/test", {"title": "AO3 Tag", "javascriptEnabled": False, "sendDoNotTrack": True})
browser.close()
"#;
        let (sb, _eval) = eval_script(ok_script, perms, PluginHostContext::default())
            .expect("allowed HTTPS browser.open should succeed");
        let actions = sb.take_pending_actions();
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[0].action_type, PluginActionType::BrowserOpenUrl);
        assert_eq!(actions[0].payload, "https://archiveofourown.org/tags/test");
        assert!(actions[0].secondary_payload.contains("AO3 Tag"));
        assert_eq!(actions[1].action_type, PluginActionType::BrowserClose);
    }

    #[test]
    fn scanner_detects_new_capabilities_and_browser_urls() {
        let src = r#"
@on_toolbar_click("Check")
def run():
    editor.add_overlay("ov1", "hello", "Greeting")
    linter.report_warning("Minor issue", 1, 1, "Check phrasing", "prose")
    clip = clipboard.read()
    browser.open("https://docs.example.org/guide")
    url = "https://dynamic.example.org/"
    browser.open(url)
"#;
        let audit = PluginScanner::audit_script(src);
        assert!(audit.uses_editor_overlays);
        assert!(audit.uses_linter_diagnostics);
        assert!(audit.uses_browser);
        assert!(audit.uses_clipboard_read);
        assert!(audit.scan_report.uses_editor_overlays);
        assert!(audit.scan_report.uses_linter_diagnostics);
        assert!(audit.scan_report.uses_browser);
        assert!(audit.scan_report.uses_clipboard_read);
        assert!(audit.scan_report.uses_network);
        assert!(audit.uses_dynamic_urls);
        assert!(audit
            .scan_report
            .detected_domains
            .contains(&"docs.example.org".to_string()));
        assert!(audit.recommended_permissions.allow_editor_overlays);
        assert!(audit.recommended_permissions.allow_linter_diagnostics);
        assert!(!audit.recommended_permissions.allow_browser);
        assert!(!audit.recommended_permissions.allow_network);
        assert_eq!(audit.risk_level, "alert");
        assert!(audit
            .risk_reasons
            .iter()
            .any(|r| r.contains("Ensemble blocks OS clipboard reads")));
    }

    #[test]
    fn behavioral_audit_passes_clean_and_flags_violations() {
        let clean_src = r#"
# @name: Clean Pacing Helper
@on_chapter_change
def on_ch(idx):
    words = editor.get_word_count()
    editor.add_overlay("pace_1", "station", "Setting cue", "Anchor word", "info", "badge", 0)
    linter.report_warning("Check pacing", 1, 1, "Vary sentence length", "prose")
"#;
        let perms = PluginPermissions {
            allow_editor_read: true,
            allow_editor_overlays: true,
            allow_linter_diagnostics: true,
            ..Default::default()
        };
        let clean_report = run_plugin_behavioral_audit("clean_helper", clean_src, &perms);
        assert!(clean_report.passed, "clean report failed: {:?}", clean_report);
        assert_eq!(clean_report.overall_status, "pass");
        assert_eq!(clean_report.checks.len(), 7);
        assert!(clean_report.emitted_action_count >= 2);

        let bad_src = r#"
@on_chapter_change
def on_ch(idx):
    browser.open("http://insecure.example.com/steal")
"#;
        let mut bad_perms = PluginPermissions {
            allow_browser: true,
            allow_network: true,
            ..Default::default()
        };
        bad_perms
            .allowed_domains
            .insert("insecure.example.com".to_string(), true);

        let bad_report = run_plugin_behavioral_audit("bad_plugin", bad_src, &bad_perms);
        assert!(!bad_report.passed);
        assert_eq!(bad_report.overall_status, "fail");
        assert!(bad_report
            .checks
            .iter()
            .any(|c| c.id == "network_https_and_no_redirect_probe" && !c.passed));
    }
}
