use crate::evaluator::Environment;
use crate::guard::ScriptTrap;
use crate::logger::PluginLogger;
use crate::permissions::PluginPermissions;
use crate::value::ScriptValue;
use crate::vfs::{
    parse_virtual_path, sanitize_vfs_filename, PluginVfsEntry, PluginVfsStore, VfsMount,
    MAX_VFS_BASE64_READ_BYTES, MAX_VFS_FILE_BYTES, MAX_VFS_TEXT_READ_BYTES,
};
use base64::Engine as _;
use ensemble_core::paths::AppPaths;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

const MAX_OVERLAY_EMISSIONS_PER_BATCH: usize = 100;
const MAX_DIAGNOSTIC_EMISSIONS_PER_BATCH: usize = 100;
const MAX_DESCRIPTOR_TEXT_CHARS: usize = 512;
const MAX_OVERLAY_ID_CHARS: usize = 64;
const MAX_BROWSER_TITLE_CHARS: usize = 128;

#[derive(Debug, Clone, Default)]
pub struct ChapterSummary {
    pub title: String,
    pub html: String,
    pub word_count: usize,
}

#[derive(Debug, Clone, Default)]
pub struct PluginHostContext {
    pub current_chapter_index: i32,
    pub current_chapter_title: String,
    pub current_chapter_html: String,
    pub current_plain_text: String,
    pub selected_text: String,
    pub work_skin_css: String,
    pub word_count: usize,
    pub chapters: Vec<ChapterSummary>,
    pub ui_widget_values: BTreeMap<String, String>,
    pub user_provided_clipboard: Option<String>,
    pub project_plugin_assets: BTreeMap<String, Vec<u8>>,
    pub allow_insecure_http_requests: bool,
    pub allow_insecure_http_browser: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PluginOverlayDescriptor {
    pub id: String,
    pub plugin_id: String,
    pub plugin_name: String,
    pub kind: String,
    pub tone: String,
    pub match_text: String,
    pub paragraph_index: Option<usize>,
    pub label: String,
    pub detail: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PluginDiagnosticDescriptor {
    pub id: String,
    pub plugin_id: String,
    pub plugin_name: String,
    pub target: String,
    pub severity: String,
    pub line: usize,
    pub col: usize,
    pub message: String,
    pub fix_hint: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginActionType {
    SetChapterHtml,
    InsertHtmlAtCursor,
    ReplaceSelection,
    SetWorkSkinCss,
    SetChapterTitle,
    ShowStatusBadge,
    ClearStatusBadge,
    ShowToastNotification,
    SendPluginMessage,
    UiCreateWindow,
    UiAddLabel,
    UiAddButton,
    UiAddInput,
    UiAddTextArea,
    UiSetWidgetText,
    UiShowWindow,
    UiCloseWindow,
    UiClearWindow,
    UiShowMessageBox,
    UiAddFilePicker,
    EditorAddOverlay,
    EditorRemoveOverlay,
    EditorClearOverlays,
    LinterAddDiagnostic,
    LinterClearDiagnostics,
    BrowserOpenUrl,
    BrowserClose,
    VfsSaveToProject,
    VfsDeleteProjectAsset,
}

#[derive(Debug, Clone)]
pub struct PluginPendingAction {
    pub action_type: PluginActionType,
    pub source_plugin_id: String,
    pub target_plugin_id: String,
    pub payload: String,
    pub secondary_payload: String,
    pub tertiary_payload: String,
    pub meta_json: String,
    pub width: i32,
    pub height: i32,
}

impl Default for PluginPendingAction {
    fn default() -> Self {
        Self {
            action_type: PluginActionType::SetChapterHtml,
            source_plugin_id: String::new(),
            target_plugin_id: String::new(),
            payload: String::new(),
            secondary_payload: String::new(),
            tertiary_payload: String::new(),
            meta_json: String::new(),
            width: 420,
            height: 320,
        }
    }
}

const MAX_JSON_BYTES: usize = 512 * 1024;
const MAX_JSON_DEPTH: usize = 32;

fn percent_encode_component(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push('%');
            out.push_str(&format!("{:02X}", byte));
        }
    }
    out
}

fn json_to_script_value(
    val: &serde_json::Value,
    depth: usize,
    guard: &mut crate::guard::ResourceGuard,
) -> Result<ScriptValue, ScriptTrap> {
    if depth > MAX_JSON_DEPTH {
        return Err(ScriptTrap::new(
            format!("ValueError: JSON nesting depth exceeds {} levels", MAX_JSON_DEPTH),
            0,
        ));
    }
    match val {
        serde_json::Value::Null => Ok(ScriptValue::None),
        serde_json::Value::Bool(b) => Ok(ScriptValue::from_bool(*b)),
        serde_json::Value::Number(n) => {
            let f = n.as_f64().unwrap_or(0.0);
            Ok(ScriptValue::from_number(f))
        }
        serde_json::Value::String(s) => {
            guard.alloc_bytes(s.len().saturating_add(32), 0)?;
            Ok(ScriptValue::from_string(s.clone()))
        }
        serde_json::Value::Array(items) => {
            guard.alloc_bytes(32usize.saturating_mul(items.len().max(1)), 0)?;
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(json_to_script_value(item, depth + 1, guard)?);
            }
            Ok(ScriptValue::from_list(out))
        }
        serde_json::Value::Object(map) => {
            guard.alloc_bytes(32usize.saturating_mul(map.len().max(1)), 0)?;
            let mut out = BTreeMap::new();
            for (k, v) in map {
                guard.alloc_bytes(k.len(), 0)?;
                out.insert(k.clone(), json_to_script_value(v, depth + 1, guard)?);
            }
            Ok(ScriptValue::from_dict(out))
        }
    }
}

fn script_value_to_json(
    val: &ScriptValue,
    depth: usize,
) -> Result<serde_json::Value, ScriptTrap> {
    if depth > MAX_JSON_DEPTH {
        return Err(ScriptTrap::new(
            format!("ValueError: JSON nesting depth exceeds {} levels", MAX_JSON_DEPTH),
            0,
        ));
    }
    match val {
        ScriptValue::None => Ok(serde_json::Value::Null),
        ScriptValue::Bool(b) => Ok(serde_json::Value::Bool(*b)),
        ScriptValue::Number(n) => {
            if n.is_finite() {
                if (n.fract()).abs() < 1e-12 && n.abs() < 1e15 {
                    Ok(serde_json::json!(*n as i64))
                } else {
                    Ok(serde_json::Number::from_f64(*n)
                        .map(serde_json::Value::Number)
                        .unwrap_or(serde_json::Value::Null))
                }
            } else {
                Ok(serde_json::Value::Null)
            }
        }
        ScriptValue::String(s) => Ok(serde_json::Value::String(s.clone())),
        ScriptValue::List(list) => {
            let items = list.lock();
            let mut out = Vec::with_capacity(items.len());
            for item in items.iter() {
                out.push(script_value_to_json(item, depth + 1)?);
            }
            Ok(serde_json::Value::Array(out))
        }
        ScriptValue::Dict(dict) => {
            let map = dict.lock();
            let mut out = serde_json::Map::new();
            for (k, v) in map.iter() {
                out.insert(k.clone(), script_value_to_json(v, depth + 1)?);
            }
            Ok(serde_json::Value::Object(out))
        }
        ScriptValue::NativeFunc(_, _) | ScriptValue::UserFunc(_) => Err(ScriptTrap::new(
            "TypeError: functions cannot be serialized to JSON",
            0,
        )),
    }
}

fn sanitize_plain_text(raw: &str, max_chars: usize) -> String {
    raw.chars()
        .filter(|c| !matches!(c, '<' | '>'))
        .take(max_chars)
        .collect::<String>()
        .trim()
        .to_string()
}

struct DiagnosticInput<'a> {
    severity: &'a str,
    message: &'a str,
    line: usize,
    col: usize,
    fix_hint: &'a str,
    target: &'a str,
}

struct SandboxInner {
    plugin_id: String,
    plugin_name: String,
    secret_uidp: String,
    permissions: PluginPermissions,
    context: PluginHostContext,
    pending_actions: Vec<PluginPendingAction>,
    context_menu_actions: Vec<(String, String)>,
    overlay_emissions_in_batch: usize,
    diagnostic_emissions_in_batch: usize,
    security_violation: bool,
    violation_reason: String,
    violation_target_url: String,
}

impl SandboxInner {
    fn trigger_security_quarantine(&mut self, reason: &str, target_url: &str) {
        self.security_violation = true;
        self.violation_reason = reason.to_string();
        self.violation_target_url = target_url.to_string();
        PluginLogger::log_event(
            &self.plugin_id,
            "SECURITY_VIOLATION",
            reason,
            false,
            target_url,
        );
    }

    fn storage_dir(&self) -> PathBuf {
        let base = AppPaths::plugin_store_dir();
        let dir = base.join(&self.secret_uidp);
        let _ = fs::create_dir_all(&dir);
        dir
    }

    fn validate_storage_key(key: &str) -> Result<String, ScriptTrap> {
        if key.is_empty() || key.len() > 64 {
            return Err(ScriptTrap::new(
                "StorageError: key must be between 1 and 64 characters",
                0,
            ));
        }
        for c in key.chars() {
            if !c.is_ascii_alphanumeric() && c != '_' && c != '-' {
                return Err(ScriptTrap::new(
                    "SecurityError: storage key may only contain alphanumeric characters, '_', or '-' (path traversal blocked)",
                    0,
                ));
            }
        }
        Ok(key.to_string())
    }

    fn current_storage_bytes(&self) -> usize {
        let dir = self.storage_dir();
        let mut total = 0usize;
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                if let Ok(meta) = entry.metadata() {
                    if meta.is_file() {
                        total += meta.len() as usize;
                    }
                }
            }
        }
        total
    }
}

#[derive(Clone)]
pub struct PluginSandbox {
    inner: Arc<Mutex<SandboxInner>>,
}

impl PluginSandbox {
    pub fn new(plugin_id: impl Into<String>, secret_uidp: impl Into<String>) -> Self {
        let plugin_id_str = plugin_id.into();
        Self {
            inner: Arc::new(Mutex::new(SandboxInner {
                plugin_name: plugin_id_str.clone(),
                plugin_id: plugin_id_str,
                secret_uidp: secret_uidp.into(),
                permissions: PluginPermissions::default(),
                context: PluginHostContext::default(),
                pending_actions: Vec::new(),
                context_menu_actions: Vec::new(),
                overlay_emissions_in_batch: 0,
                diagnostic_emissions_in_batch: 0,
                security_violation: false,
                violation_reason: String::new(),
                violation_target_url: String::new(),
            })),
        }
    }

    pub fn set_plugin_name(&self, name: impl Into<String>) {
        let n = name.into();
        let mut lock = self.inner.lock();
        if !n.trim().is_empty() {
            lock.plugin_name = n;
        }
    }

    pub fn plugin_name(&self) -> String {
        self.inner.lock().plugin_name.clone()
    }

    pub fn set_permissions(&self, perms: PluginPermissions) {
        self.inner.lock().permissions = perms;
    }

    pub fn permissions(&self) -> PluginPermissions {
        self.inner.lock().permissions.clone()
    }

    pub fn has_security_violation(&self) -> bool {
        self.inner.lock().security_violation
    }

    pub fn security_violation_reason(&self) -> String {
        self.inner.lock().violation_reason.clone()
    }

    pub fn security_violation_target_url(&self) -> String {
        self.inner.lock().violation_target_url.clone()
    }

    pub fn clear_security_violation(&self) {
        let mut lock = self.inner.lock();
        lock.security_violation = false;
        lock.violation_reason.clear();
        lock.violation_target_url.clear();
    }

    pub fn set_host_context(&self, ctx: PluginHostContext) {
        self.inner.lock().context = ctx;
    }

    pub fn host_context(&self) -> PluginHostContext {
        self.inner.lock().context.clone()
    }

    pub fn take_pending_actions(&self) -> Vec<PluginPendingAction> {
        let mut lock = self.inner.lock();
        lock.overlay_emissions_in_batch = 0;
        lock.diagnostic_emissions_in_batch = 0;
        std::mem::take(&mut lock.pending_actions)
    }

    pub fn plugin_id(&self) -> String {
        self.inner.lock().plugin_id.clone()
    }

    pub fn context_menu_actions(&self) -> Vec<(String, String)> {
        self.inner.lock().context_menu_actions.clone()
    }

    pub fn build_root_environment(&self) -> Arc<Mutex<Environment>> {
        let env = Arc::new(Mutex::new(Environment::new(None)));
        {
            let mut e = env.lock();

            // Built-in functions
            e.define(
                "len",
                ScriptValue::from_native(
                    "len",
                    Arc::new(|args, _guard| {
                        if args.len() != 1 {
                            return Err(ScriptTrap::new(
                                "TypeError: len() takes exactly one argument",
                                0,
                            ));
                        }
                        match &args[0] {
                            ScriptValue::String(s) => {
                                Ok(ScriptValue::from_number(s.chars().count() as f64))
                            }
                            ScriptValue::List(l) => {
                                Ok(ScriptValue::from_number(l.lock().len() as f64))
                            }
                            ScriptValue::Dict(d) => {
                                Ok(ScriptValue::from_number(d.lock().len() as f64))
                            }
                            _ => Err(ScriptTrap::new(
                                "TypeError: object of this type has no len()",
                                0,
                            )),
                        }
                    }),
                ),
            );

            e.define(
                "str",
                ScriptValue::from_native(
                    "str",
                    Arc::new(|args, guard| {
                        if args.is_empty() {
                            return Ok(ScriptValue::from_string(""));
                        }
                        let s = args[0].to_display_string();
                        guard.alloc_bytes(s.len(), 0)?;
                        Ok(ScriptValue::from_string(s))
                    }),
                ),
            );

            e.define(
                "int",
                ScriptValue::from_native(
                    "int",
                    Arc::new(|args, _guard| {
                        if args.is_empty() {
                            return Ok(ScriptValue::from_number(0.0));
                        }
                        Ok(ScriptValue::from_number(
                            (args[0].as_number() as i64) as f64,
                        ))
                    }),
                ),
            );

            e.define(
                "float",
                ScriptValue::from_native(
                    "float",
                    Arc::new(|args, _guard| {
                        if args.is_empty() {
                            return Ok(ScriptValue::from_number(0.0));
                        }
                        Ok(ScriptValue::from_number(args[0].as_number()))
                    }),
                ),
            );

            e.define(
                "bool",
                ScriptValue::from_native(
                    "bool",
                    Arc::new(|args, _guard| {
                        if args.is_empty() {
                            return Ok(ScriptValue::from_bool(false));
                        }
                        Ok(ScriptValue::from_bool(args[0].is_truthy()))
                    }),
                ),
            );

            e.define(
                "type",
                ScriptValue::from_native(
                    "type",
                    Arc::new(|args, _guard| {
                        let name = match args.first() {
                            None | Some(ScriptValue::None) => "NoneType",
                            Some(ScriptValue::Bool(_)) => "bool",
                            Some(ScriptValue::Number(_)) => "number",
                            Some(ScriptValue::String(_)) => "str",
                            Some(ScriptValue::List(_)) => "list",
                            Some(ScriptValue::Dict(_)) => "dict",
                            Some(ScriptValue::NativeFunc(_, _) | ScriptValue::UserFunc(_)) => {
                                "function"
                            }
                        };
                        Ok(ScriptValue::from_string(name))
                    }),
                ),
            );

            e.define(
                "round",
                ScriptValue::from_native(
                    "round",
                    Arc::new(|args, _guard| {
                        if args.is_empty() {
                            return Err(ScriptTrap::new(
                                "TypeError: round() requires at least 1 argument",
                                0,
                            ));
                        }
                        let val = args[0].as_number();
                        let digits = if args.len() >= 2 {
                            args[1].as_number() as i32
                        } else {
                            0
                        };
                        if digits <= 0 {
                            return Ok(ScriptValue::from_number(val.round()));
                        }
                        let factor = 10f64.powi(digits);
                        Ok(ScriptValue::from_number((val * factor).round() / factor))
                    }),
                ),
            );

            e.define(
                "min",
                ScriptValue::from_native(
                    "min",
                    Arc::new(|args, _guard| {
                        if args.len() < 2 {
                            return Err(ScriptTrap::new(
                                "TypeError: min() requires at least 2 arguments",
                                0,
                            ));
                        }
                        let mut m = args[0].as_number();
                        for a in &args[1..] {
                            m = m.min(a.as_number());
                        }
                        Ok(ScriptValue::from_number(m))
                    }),
                ),
            );

            e.define(
                "max",
                ScriptValue::from_native(
                    "max",
                    Arc::new(|args, _guard| {
                        if args.len() < 2 {
                            return Err(ScriptTrap::new(
                                "TypeError: max() requires at least 2 arguments",
                                0,
                            ));
                        }
                        let mut m = args[0].as_number();
                        for a in &args[1..] {
                            m = m.max(a.as_number());
                        }
                        Ok(ScriptValue::from_number(m))
                    }),
                ),
            );

            e.define(
                "abs",
                ScriptValue::from_native(
                    "abs",
                    Arc::new(|args, _guard| {
                        if args.len() != 1 {
                            return Err(ScriptTrap::new(
                                "TypeError: abs() takes exactly 1 argument",
                                0,
                            ));
                        }
                        Ok(ScriptValue::from_number(args[0].as_number().abs()))
                    }),
                ),
            );

            e.define(
                "range",
                ScriptValue::from_native(
                    "range",
                    Arc::new(|args, guard| {
                        if args.is_empty() || args.len() > 3 {
                            return Err(ScriptTrap::new(
                                "TypeError: range() expects 1 to 3 arguments",
                                0,
                            ));
                        }
                        let mut start = 0i64;
                        let stop: i64;
                        let mut step = 1i64;
                        if args.len() == 1 {
                            stop = args[0].as_number() as i64;
                        } else if args.len() == 2 {
                            start = args[0].as_number() as i64;
                            stop = args[1].as_number() as i64;
                        } else {
                            start = args[0].as_number() as i64;
                            stop = args[1].as_number() as i64;
                            step = args[2].as_number() as i64;
                        }
                        if step == 0 {
                            return Err(ScriptTrap::new(
                                "ValueError: range() arg 3 must not be zero",
                                0,
                            ));
                        }
                        let count = if (step > 0 && stop > start) || (step < 0 && stop < start) {
                            ((stop - start).abs() / step.abs()) as usize
                        } else {
                            0
                        };
                        if count > 10_000 {
                            return Err(ScriptTrap::new(
                                "ResourceError: range() cannot exceed 10,000 items in sandbox",
                                0,
                            ));
                        }
                        guard.alloc_bytes(count * 32, 0)?;
                        let mut list = Vec::with_capacity(count);
                        let mut i = start;
                        while (step > 0 && i < stop) || (step < 0 && i > stop) {
                            list.push(ScriptValue::from_number(i as f64));
                            i += step;
                        }
                        Ok(ScriptValue::from_list(list))
                    }),
                ),
            );

            let inner_print = Arc::clone(&self.inner);
            e.define(
                "print",
                ScriptValue::from_native(
                    "print",
                    Arc::new(move |args, _guard| {
                        let msg = args
                            .iter()
                            .map(|a| a.to_display_string())
                            .collect::<Vec<_>>()
                            .join(" ");
                        let pid = inner_print.lock().plugin_id.clone();
                        PluginLogger::log_event(&pid, "CONSOLE", "print", true, &msg);
                        Ok(ScriptValue::None)
                    }),
                ),
            );

            // 1. `editor` namespace
            e.define("editor", self.build_editor_namespace());

            // 2. `storage` namespace
            e.define("storage", self.build_storage_namespace());

            // 3. `status` namespace
            e.define("status", self.build_status_namespace());

            // 4. `plugins` namespace
            e.define("plugins", self.build_plugins_namespace());

            // 5. `ui` namespace
            e.define("ui", self.build_ui_namespace());

            // 6. `http` namespace
            e.define("http", self.build_http_namespace());

            // 7. `linter` namespace
            e.define("linter", self.build_linter_namespace());

            // 8. `browser` namespace
            e.define("browser", self.build_browser_namespace());

            // 9. `clipboard` namespace (always null unless user explicitly supplied text)
            e.define("clipboard", self.build_clipboard_namespace());

            // 10. `files` namespace (isolated virtual pseudo-FS: /picked, /storage, /project)
            e.define("files", self.build_files_namespace());

            // 11. `json` namespace (pure local JSON parsing and serialization)
            e.define("json", self.build_json_namespace());
        }
        env
    }

    fn build_json_namespace(&self) -> ScriptValue {
        let mut ns = BTreeMap::new();

        ns.insert(
            "parse".to_string(),
            ScriptValue::from_native(
                "json.parse",
                Arc::new(|args, guard| {
                    if args.len() != 1 {
                        return Err(ScriptTrap::new(
                            "TypeError: json.parse(text) requires 1 argument",
                            0,
                        ));
                    }
                    let raw = args[0].as_string();
                    if raw.len() > MAX_JSON_BYTES {
                        return Err(ScriptTrap::new(
                            format!(
                                "ResourceError: JSON input ({} bytes) exceeds 512 KiB limit",
                                raw.len()
                            ),
                            0,
                        ));
                    }
                    let parsed: serde_json::Value = serde_json::from_str(&raw).map_err(|e| {
                        ScriptTrap::new(format!("ValueError: invalid JSON: {}", e), 0)
                    })?;
                    json_to_script_value(&parsed, 0, guard)
                }),
            ),
        );

        ns.insert(
            "try_parse".to_string(),
            ScriptValue::from_native(
                "json.try_parse",
                Arc::new(|args, guard| {
                    if args.is_empty() || args.len() > 2 {
                        return Err(ScriptTrap::new(
                            "TypeError: json.try_parse(text, [default]) requires 1 or 2 arguments",
                            0,
                        ));
                    }
                    let raw = args[0].as_string();
                    if raw.len() > MAX_JSON_BYTES {
                        return Err(ScriptTrap::new(
                            format!(
                                "ResourceError: JSON input ({} bytes) exceeds 512 KiB limit",
                                raw.len()
                            ),
                            0,
                        ));
                    }
                    let fallback = if args.len() >= 2 {
                        args[1].clone()
                    } else {
                        ScriptValue::None
                    };
                    match serde_json::from_str::<serde_json::Value>(&raw) {
                        Ok(parsed) => json_to_script_value(&parsed, 0, guard),
                        Err(_) => Ok(fallback),
                    }
                }),
            ),
        );

        ns.insert(
            "stringify".to_string(),
            ScriptValue::from_native(
                "json.stringify",
                Arc::new(|args, guard| {
                    if args.is_empty() || args.len() > 2 {
                        return Err(ScriptTrap::new(
                            "TypeError: json.stringify(value, [pretty]) requires 1 or 2 arguments",
                            0,
                        ));
                    }
                    let pretty = args.get(1).is_some_and(ScriptValue::is_truthy);
                    let json_val = script_value_to_json(&args[0], 0)?;
                    let encoded = if pretty {
                        serde_json::to_string_pretty(&json_val)
                    } else {
                        serde_json::to_string(&json_val)
                    }
                    .map_err(|e| {
                        ScriptTrap::new(format!("ValueError: JSON serialization failed: {}", e), 0)
                    })?;
                    if encoded.len() > MAX_JSON_BYTES {
                        return Err(ScriptTrap::new(
                            format!(
                                "ResourceError: JSON output ({} bytes) exceeds 512 KiB limit",
                                encoded.len()
                            ),
                            0,
                        ));
                    }
                    guard.alloc_bytes(encoded.len(), 0)?;
                    Ok(ScriptValue::from_string(encoded))
                }),
            ),
        );

        ScriptValue::from_dict(ns)
    }

    fn build_editor_namespace(&self) -> ScriptValue {
        let mut ns = BTreeMap::new();

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "get_html".to_string(),
            ScriptValue::from_native(
                "editor.get_html",
                Arc::new(move |_args, guard| {
                    let lock = inner.lock();
                    if !lock.permissions.allow_editor_read {
                        PluginLogger::log_event(
                            &lock.plugin_id,
                            "EDITOR",
                            "get_html",
                            false,
                            "Permission denied",
                        );
                        return Err(ScriptTrap::new(
                            "PermissionError: editor read access is disabled for this plugin",
                            0,
                        ));
                    }
                    PluginLogger::log_event(&lock.plugin_id, "EDITOR", "get_html", true, "");
                    let html = lock.context.current_chapter_html.clone();
                    guard.alloc_bytes(html.len(), 0)?;
                    Ok(ScriptValue::from_string(html))
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "set_html".to_string(),
            ScriptValue::from_native(
                "editor.set_html",
                Arc::new(move |args, _guard| {
                    let mut lock = inner.lock();
                    if !lock.permissions.allow_editor_write {
                        PluginLogger::log_event(
                            &lock.plugin_id,
                            "EDITOR",
                            "set_html",
                            false,
                            "Permission denied",
                        );
                        return Err(ScriptTrap::new(
                            "PermissionError: editor write access is disabled for this plugin",
                            0,
                        ));
                    }
                    if args.len() != 1 {
                        return Err(ScriptTrap::new(
                            "TypeError: editor.set_html(html) requires 1 argument",
                            0,
                        ));
                    }
                    let html = args[0].as_string();
                    PluginLogger::log_event(
                        &lock.plugin_id,
                        "EDITOR",
                        "set_html",
                        true,
                        &format!("bytes={}", html.len()),
                    );
                    lock.context.current_chapter_html = html.clone();
                    let pid = lock.plugin_id.clone();
                    lock.pending_actions.push(PluginPendingAction {
                        action_type: PluginActionType::SetChapterHtml,
                        source_plugin_id: pid,
                        payload: html,
                        ..Default::default()
                    });
                    Ok(ScriptValue::None)
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "get_plain_text".to_string(),
            ScriptValue::from_native(
                "editor.get_plain_text",
                Arc::new(move |_args, guard| {
                    let lock = inner.lock();
                    if !lock.permissions.allow_editor_read {
                        PluginLogger::log_event(
                            &lock.plugin_id,
                            "EDITOR",
                            "get_plain_text",
                            false,
                            "Permission denied",
                        );
                        return Err(ScriptTrap::new(
                            "PermissionError: editor read access is disabled for this plugin",
                            0,
                        ));
                    }
                    PluginLogger::log_event(&lock.plugin_id, "EDITOR", "get_plain_text", true, "");
                    let txt = lock.context.current_plain_text.clone();
                    guard.alloc_bytes(txt.len(), 0)?;
                    Ok(ScriptValue::from_string(txt))
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "get_selection".to_string(),
            ScriptValue::from_native(
                "editor.get_selection",
                Arc::new(move |_args, guard| {
                    let lock = inner.lock();
                    if !lock.permissions.allow_editor_read {
                        PluginLogger::log_event(
                            &lock.plugin_id,
                            "EDITOR",
                            "get_selection",
                            false,
                            "Permission denied",
                        );
                        return Err(ScriptTrap::new(
                            "PermissionError: editor read access is disabled for this plugin",
                            0,
                        ));
                    }
                    PluginLogger::log_event(&lock.plugin_id, "EDITOR", "get_selection", true, "");
                    let sel = lock.context.selected_text.clone();
                    guard.alloc_bytes(sel.len(), 0)?;
                    Ok(ScriptValue::from_string(sel))
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "replace_selection".to_string(),
            ScriptValue::from_native(
                "editor.replace_selection",
                Arc::new(move |args, _guard| {
                    let mut lock = inner.lock();
                    if !lock.permissions.allow_editor_write {
                        PluginLogger::log_event(
                            &lock.plugin_id,
                            "EDITOR",
                            "replace_selection",
                            false,
                            "Permission denied",
                        );
                        return Err(ScriptTrap::new(
                            "PermissionError: editor write access is disabled for this plugin",
                            0,
                        ));
                    }
                    if args.len() != 1 {
                        return Err(ScriptTrap::new(
                            "TypeError: editor.replace_selection(text) requires 1 argument",
                            0,
                        ));
                    }
                    let payload = args[0].as_string();
                    PluginLogger::log_event(
                        &lock.plugin_id,
                        "EDITOR",
                        "replace_selection",
                        true,
                        "",
                    );
                    let pid = lock.plugin_id.clone();
                    lock.pending_actions.push(PluginPendingAction {
                        action_type: PluginActionType::ReplaceSelection,
                        source_plugin_id: pid,
                        payload,
                        ..Default::default()
                    });
                    Ok(ScriptValue::None)
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "insert_html".to_string(),
            ScriptValue::from_native(
                "editor.insert_html",
                Arc::new(move |args, _guard| {
                    let mut lock = inner.lock();
                    if !lock.permissions.allow_editor_write {
                        PluginLogger::log_event(
                            &lock.plugin_id,
                            "EDITOR",
                            "insert_html",
                            false,
                            "Permission denied",
                        );
                        return Err(ScriptTrap::new(
                            "PermissionError: editor write access is disabled for this plugin",
                            0,
                        ));
                    }
                    if args.len() != 1 {
                        return Err(ScriptTrap::new(
                            "TypeError: editor.insert_html(html) requires 1 argument",
                            0,
                        ));
                    }
                    let payload = args[0].as_string();
                    PluginLogger::log_event(&lock.plugin_id, "EDITOR", "insert_html", true, "");
                    let pid = lock.plugin_id.clone();
                    lock.pending_actions.push(PluginPendingAction {
                        action_type: PluginActionType::InsertHtmlAtCursor,
                        source_plugin_id: pid,
                        payload,
                        ..Default::default()
                    });
                    Ok(ScriptValue::None)
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "get_chapter_title".to_string(),
            ScriptValue::from_native(
                "editor.get_chapter_title",
                Arc::new(move |_args, _guard| {
                    let lock = inner.lock();
                    if !lock.permissions.allow_editor_read {
                        return Err(ScriptTrap::new(
                            "PermissionError: editor read access is disabled for this plugin",
                            0,
                        ));
                    }
                    Ok(ScriptValue::from_string(
                        lock.context.current_chapter_title.clone(),
                    ))
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "set_chapter_title".to_string(),
            ScriptValue::from_native(
                "editor.set_chapter_title",
                Arc::new(move |args, _guard| {
                    let mut lock = inner.lock();
                    if !lock.permissions.allow_editor_write {
                        return Err(ScriptTrap::new(
                            "PermissionError: editor write access is disabled for this plugin",
                            0,
                        ));
                    }
                    if args.len() != 1 {
                        return Err(ScriptTrap::new(
                            "TypeError: editor.set_chapter_title(title) requires 1 argument",
                            0,
                        ));
                    }
                    let title = args[0].as_string();
                    lock.context.current_chapter_title = title.clone();
                    let pid = lock.plugin_id.clone();
                    lock.pending_actions.push(PluginPendingAction {
                        action_type: PluginActionType::SetChapterTitle,
                        source_plugin_id: pid,
                        payload: title,
                        ..Default::default()
                    });
                    Ok(ScriptValue::None)
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "get_chapter_count".to_string(),
            ScriptValue::from_native(
                "editor.get_chapter_count",
                Arc::new(move |_args, _guard| {
                    let lock = inner.lock();
                    if !lock.permissions.allow_editor_read {
                        return Err(ScriptTrap::new(
                            "PermissionError: editor read access is disabled for this plugin",
                            0,
                        ));
                    }
                    Ok(ScriptValue::from_number(lock.context.chapters.len() as f64))
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "get_chapter_info".to_string(),
            ScriptValue::from_native(
                "editor.get_chapter_info",
                Arc::new(move |args, _guard| {
                    let lock = inner.lock();
                    if !lock.permissions.allow_editor_read {
                        return Err(ScriptTrap::new(
                            "PermissionError: editor read access is disabled for this plugin",
                            0,
                        ));
                    }
                    if args.len() != 1 {
                        return Err(ScriptTrap::new(
                            "TypeError: editor.get_chapter_info(index) requires 1 argument",
                            0,
                        ));
                    }
                    let idx = args[0].as_number() as isize;
                    if idx < 0 || (idx as usize) >= lock.context.chapters.len() {
                        return Err(ScriptTrap::new(
                            "IndexError: chapter index out of range",
                            0,
                        ));
                    }
                    let ch = &lock.context.chapters[idx as usize];
                    let mut d = BTreeMap::new();
                    d.insert("title".to_string(), ScriptValue::from_string(ch.title.clone()));
                    d.insert(
                        "word_count".to_string(),
                        ScriptValue::from_number(ch.word_count as f64),
                    );
                    d.insert("html".to_string(), ScriptValue::from_string(ch.html.clone()));
                    Ok(ScriptValue::from_dict(d))
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "get_work_skin_css".to_string(),
            ScriptValue::from_native(
                "editor.get_work_skin_css",
                Arc::new(move |_args, guard| {
                    let lock = inner.lock();
                    if !lock.permissions.allow_editor_read {
                        return Err(ScriptTrap::new(
                            "PermissionError: editor read access is disabled for this plugin",
                            0,
                        ));
                    }
                    let css = lock.context.work_skin_css.clone();
                    guard.alloc_bytes(css.len(), 0)?;
                    Ok(ScriptValue::from_string(css))
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "set_work_skin_css".to_string(),
            ScriptValue::from_native(
                "editor.set_work_skin_css",
                Arc::new(move |args, _guard| {
                    let mut lock = inner.lock();
                    if !lock.permissions.allow_editor_write {
                        return Err(ScriptTrap::new(
                            "PermissionError: editor write access is disabled for this plugin",
                            0,
                        ));
                    }
                    if args.len() != 1 {
                        return Err(ScriptTrap::new(
                            "TypeError: editor.set_work_skin_css(css) requires 1 argument",
                            0,
                        ));
                    }
                    let css = args[0].as_string();
                    lock.context.work_skin_css = css.clone();
                    let pid = lock.plugin_id.clone();
                    lock.pending_actions.push(PluginPendingAction {
                        action_type: PluginActionType::SetWorkSkinCss,
                        source_plugin_id: pid,
                        payload: css,
                        ..Default::default()
                    });
                    Ok(ScriptValue::None)
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "get_word_count".to_string(),
            ScriptValue::from_native(
                "editor.get_word_count",
                Arc::new(move |_args, _guard| {
                    let lock = inner.lock();
                    if !lock.permissions.allow_editor_read {
                        return Err(ScriptTrap::new(
                            "PermissionError: editor read access is disabled for this plugin",
                            0,
                        ));
                    }
                    Ok(ScriptValue::from_number(lock.context.word_count as f64))
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "add_overlay".to_string(),
            ScriptValue::from_native(
                "editor.add_overlay",
                Arc::new(move |args, _guard| {
                    let mut lock = inner.lock();
                    if !lock.permissions.allow_editor_overlays {
                        PluginLogger::log_event(
                            &lock.plugin_id,
                            "EDITOR",
                            "add_overlay",
                            false,
                            "Permission denied",
                        );
                        return Err(ScriptTrap::new(
                            "PermissionError: editor overlay access is disabled for this plugin",
                            0,
                        ));
                    }
                    if args.len() < 3 {
                        return Err(ScriptTrap::new(
                            "TypeError: editor.add_overlay(overlay_id, match_text, label, [detail], [tone], [kind], [paragraph_index]) requires at least 3 arguments",
                            0,
                        ));
                    }
                    if lock.overlay_emissions_in_batch >= MAX_OVERLAY_EMISSIONS_PER_BATCH {
                        return Err(ScriptTrap::new(
                            "ResourceError: editor overlay emission limit (100) exceeded for this batch",
                            0,
                        ));
                    }

                    let overlay_id = sanitize_plain_text(&args[0].as_string(), MAX_OVERLAY_ID_CHARS);
                    if overlay_id.is_empty() {
                        return Err(ScriptTrap::new(
                            "ValueError: overlay_id must be a non-empty string up to 64 characters",
                            0,
                        ));
                    }
                    let match_text = sanitize_plain_text(&args[1].as_string(), MAX_DESCRIPTOR_TEXT_CHARS);
                    let label = sanitize_plain_text(&args[2].as_string(), MAX_DESCRIPTOR_TEXT_CHARS);
                    let detail = if args.len() >= 4 {
                        sanitize_plain_text(&args[3].as_string(), MAX_DESCRIPTOR_TEXT_CHARS)
                    } else {
                        String::new()
                    };
                    let tone = if args.len() >= 5 && !matches!(args[4], ScriptValue::None) {
                        let t = args[4].as_string().trim().to_lowercase();
                        match t.as_str() {
                            "info" | "warning" | "error" | "accent" => t,
                            _ => {
                                return Err(ScriptTrap::new(
                                    "ValueError: overlay tone must be 'info', 'warning', 'error', or 'accent'",
                                    0,
                                ));
                            }
                        }
                    } else {
                        "info".to_string()
                    };
                    let kind = if args.len() >= 6 && !matches!(args[5], ScriptValue::None) {
                        let k = args[5].as_string().trim().to_lowercase();
                        match k.as_str() {
                            "highlight" | "badge" | "callout" => k,
                            _ => {
                                return Err(ScriptTrap::new(
                                    "ValueError: overlay kind must be 'highlight', 'badge', or 'callout'",
                                    0,
                                ));
                            }
                        }
                    } else {
                        "highlight".to_string()
                    };
                    let paragraph_index = if args.len() >= 7 && !matches!(args[6], ScriptValue::None) {
                        Some(args[6].as_number().max(0.0) as usize)
                    } else {
                        None
                    };

                    let descriptor = PluginOverlayDescriptor {
                        id: overlay_id.clone(),
                        plugin_id: lock.plugin_id.clone(),
                        plugin_name: lock.plugin_name.clone(),
                        kind,
                        tone,
                        match_text,
                        paragraph_index,
                        label,
                        detail,
                    };
                    let payload = serde_json::to_string(&descriptor)
                        .map_err(|e| ScriptTrap::new(format!("SerializationError: {}", e), 0))?;

                    lock.overlay_emissions_in_batch += 1;
                    PluginLogger::log_event(
                        &lock.plugin_id,
                        "EDITOR",
                        "add_overlay",
                        true,
                        &overlay_id,
                    );
                    let pid = lock.plugin_id.clone();
                    lock.pending_actions.push(PluginPendingAction {
                        action_type: PluginActionType::EditorAddOverlay,
                        source_plugin_id: pid,
                        payload,
                        secondary_payload: overlay_id,
                        ..Default::default()
                    });
                    Ok(ScriptValue::None)
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "remove_overlay".to_string(),
            ScriptValue::from_native(
                "editor.remove_overlay",
                Arc::new(move |args, _guard| {
                    let mut lock = inner.lock();
                    if !lock.permissions.allow_editor_overlays {
                        PluginLogger::log_event(
                            &lock.plugin_id,
                            "EDITOR",
                            "remove_overlay",
                            false,
                            "Permission denied",
                        );
                        return Err(ScriptTrap::new(
                            "PermissionError: editor overlay access is disabled for this plugin",
                            0,
                        ));
                    }
                    if args.len() != 1 {
                        return Err(ScriptTrap::new(
                            "TypeError: editor.remove_overlay(overlay_id) requires 1 argument",
                            0,
                        ));
                    }
                    let overlay_id = sanitize_plain_text(&args[0].as_string(), MAX_OVERLAY_ID_CHARS);
                    if overlay_id.is_empty() {
                        return Err(ScriptTrap::new(
                            "ValueError: overlay_id must be a non-empty string up to 64 characters",
                            0,
                        ));
                    }
                    PluginLogger::log_event(
                        &lock.plugin_id,
                        "EDITOR",
                        "remove_overlay",
                        true,
                        &overlay_id,
                    );
                    let pid = lock.plugin_id.clone();
                    lock.pending_actions.push(PluginPendingAction {
                        action_type: PluginActionType::EditorRemoveOverlay,
                        source_plugin_id: pid,
                        payload: overlay_id,
                        ..Default::default()
                    });
                    Ok(ScriptValue::None)
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "clear_overlays".to_string(),
            ScriptValue::from_native(
                "editor.clear_overlays",
                Arc::new(move |_args, _guard| {
                    let mut lock = inner.lock();
                    if !lock.permissions.allow_editor_overlays {
                        PluginLogger::log_event(
                            &lock.plugin_id,
                            "EDITOR",
                            "clear_overlays",
                            false,
                            "Permission denied",
                        );
                        return Err(ScriptTrap::new(
                            "PermissionError: editor overlay access is disabled for this plugin",
                            0,
                        ));
                    }
                    PluginLogger::log_event(&lock.plugin_id, "EDITOR", "clear_overlays", true, "");
                    let pid = lock.plugin_id.clone();
                    lock.pending_actions.push(PluginPendingAction {
                        action_type: PluginActionType::EditorClearOverlays,
                        source_plugin_id: pid,
                        ..Default::default()
                    });
                    Ok(ScriptValue::None)
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "get_clipboard".to_string(),
            ScriptValue::from_native(
                "editor.get_clipboard",
                Arc::new(move |_args, guard| {
                    Self::read_clipboard_safe(&inner, "editor.get_clipboard", guard)
                }),
            ),
        );

        ScriptValue::from_dict(ns)
    }

    fn build_storage_namespace(&self) -> ScriptValue {
        let mut ns = BTreeMap::new();

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "get".to_string(),
            ScriptValue::from_native(
                "storage.get",
                Arc::new(move |args, guard| {
                    let lock = inner.lock();
                    if !lock.permissions.allow_storage {
                        PluginLogger::log_event(
                            &lock.plugin_id,
                            "STORAGE",
                            "get",
                            false,
                            "Permission denied",
                        );
                        return Err(ScriptTrap::new(
                            "PermissionError: storage access is disabled for this plugin",
                            0,
                        ));
                    }
                    if args.is_empty() {
                        return Err(ScriptTrap::new(
                            "TypeError: storage.get(key, [default]) requires at least 1 argument",
                            0,
                        ));
                    }
                    let key = SandboxInner::validate_storage_key(&args[0].as_string())?;
                    PluginLogger::log_event(&lock.plugin_id, "STORAGE", "get", true, &key);
                    let path = lock.storage_dir().join(format!("{}.dat", key));
                    let Ok(data) = fs::read_to_string(&path) else {
                        if args.len() >= 2 {
                            return Ok(args[1].clone());
                        }
                        return Ok(ScriptValue::None);
                    };
                    guard.alloc_bytes(data.len(), 0)?;
                    Ok(ScriptValue::from_string(data))
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "set".to_string(),
            ScriptValue::from_native(
                "storage.set",
                Arc::new(move |args, guard| {
                    let lock = inner.lock();
                    if !lock.permissions.allow_storage {
                        PluginLogger::log_event(
                            &lock.plugin_id,
                            "STORAGE",
                            "set",
                            false,
                            "Permission denied",
                        );
                        return Err(ScriptTrap::new(
                            "PermissionError: storage access is disabled for this plugin",
                            0,
                        ));
                    }
                    if args.len() != 2 {
                        return Err(ScriptTrap::new(
                            "TypeError: storage.set(key, value) requires 2 arguments",
                            0,
                        ));
                    }
                    let key = SandboxInner::validate_storage_key(&args[0].as_string())?;
                    let val = args[1].as_string();

                    let current_usage = lock.current_storage_bytes();
                    if current_usage + val.len() > guard.limits().max_disk_storage_bytes {
                        return Err(ScriptTrap::new(
                            "StorageQuotaError: plugin exceeded its 5 MB isolated storage quota",
                            0,
                        ));
                    }

                    PluginLogger::log_event(&lock.plugin_id, "STORAGE", "set", true, &key);
                    let path = lock.storage_dir().join(format!("{}.dat", key));
                    if fs::write(&path, val.as_bytes()).is_err() {
                        return Ok(ScriptValue::from_bool(false));
                    }
                    Ok(ScriptValue::from_bool(true))
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "remove".to_string(),
            ScriptValue::from_native(
                "storage.remove",
                Arc::new(move |args, _guard| {
                    let lock = inner.lock();
                    if !lock.permissions.allow_storage {
                        PluginLogger::log_event(
                            &lock.plugin_id,
                            "STORAGE",
                            "remove",
                            false,
                            "Permission denied",
                        );
                        return Err(ScriptTrap::new(
                            "PermissionError: storage access is disabled for this plugin",
                            0,
                        ));
                    }
                    if args.len() != 1 {
                        return Err(ScriptTrap::new(
                            "TypeError: storage.remove(key) requires 1 argument",
                            0,
                        ));
                    }
                    let key = SandboxInner::validate_storage_key(&args[0].as_string())?;
                    PluginLogger::log_event(&lock.plugin_id, "STORAGE", "remove", true, &key);
                    let path = lock.storage_dir().join(format!("{}.dat", key));
                    Ok(ScriptValue::from_bool(fs::remove_file(&path).is_ok()))
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "list_keys".to_string(),
            ScriptValue::from_native(
                "storage.list_keys",
                Arc::new(move |_args, _guard| {
                    let lock = inner.lock();
                    if !lock.permissions.allow_storage {
                        return Err(ScriptTrap::new(
                            "PermissionError: storage access is disabled for this plugin",
                            0,
                        ));
                    }
                    let mut keys = Vec::new();
                    if let Ok(entries) = fs::read_dir(lock.storage_dir()) {
                        for entry in entries.flatten() {
                            let path = entry.path();
                            if path.extension().and_then(|e| e.to_str()) == Some("dat") {
                                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                                    keys.push(ScriptValue::from_string(stem.to_string()));
                                }
                            }
                        }
                    }
                    Ok(ScriptValue::from_list(keys))
                }),
            ),
        );

        ScriptValue::from_dict(ns)
    }

    fn build_status_namespace(&self) -> ScriptValue {
        let mut ns = BTreeMap::new();

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "set_badge".to_string(),
            ScriptValue::from_native(
                "status.set_badge",
                Arc::new(move |args, _guard| {
                    if args.len() != 1 {
                        return Err(ScriptTrap::new(
                            "TypeError: status.set_badge(text) requires 1 argument",
                            0,
                        ));
                    }
                    let mut lock = inner.lock();
                    let pid = lock.plugin_id.clone();
                    lock.pending_actions.push(PluginPendingAction {
                        action_type: PluginActionType::ShowStatusBadge,
                        source_plugin_id: pid,
                        payload: args[0].as_string(),
                        ..Default::default()
                    });
                    Ok(ScriptValue::None)
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "clear_badge".to_string(),
            ScriptValue::from_native(
                "status.clear_badge",
                Arc::new(move |_args, _guard| {
                    let mut lock = inner.lock();
                    let pid = lock.plugin_id.clone();
                    lock.pending_actions.push(PluginPendingAction {
                        action_type: PluginActionType::ClearStatusBadge,
                        source_plugin_id: pid,
                        ..Default::default()
                    });
                    Ok(ScriptValue::None)
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "notify".to_string(),
            ScriptValue::from_native(
                "status.notify",
                Arc::new(move |args, _guard| {
                    if args.len() != 1 {
                        return Err(ScriptTrap::new(
                            "TypeError: status.notify(message) requires 1 argument",
                            0,
                        ));
                    }
                    let mut lock = inner.lock();
                    let pid = lock.plugin_id.clone();
                    lock.pending_actions.push(PluginPendingAction {
                        action_type: PluginActionType::ShowToastNotification,
                        source_plugin_id: pid,
                        payload: args[0].as_string(),
                        ..Default::default()
                    });
                    Ok(ScriptValue::None)
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "register_context_menu".to_string(),
            ScriptValue::from_native(
                "ui.register_context_menu",
                Arc::new(move |args, _guard| {
                    let mut lock = inner.lock();
                    if !lock.permissions.allow_ui {
                        return Err(ScriptTrap::new(
                            "PermissionError: UI access is disabled for this plugin",
                            0,
                        ));
                    }
                    if args.len() < 2 {
                        return Err(ScriptTrap::new(
                            "TypeError: ui.register_context_menu(label, callback_func_name) requires 2 arguments",
                            0,
                        ));
                    }
                    let label = args[0].as_string().trim().to_string();
                    let func_name = args[1].as_string().trim().to_string();
                    if label.is_empty() || func_name.is_empty() {
                        return Err(ScriptTrap::new(
                            "ValueError: ui.register_context_menu requires non-empty label and callback name",
                            0,
                        ));
                    }
                    if !lock
                        .context_menu_actions
                        .iter()
                        .any(|(_, f)| f == &func_name)
                    {
                        lock.context_menu_actions.push((label.clone(), func_name.clone()));
                    }
                    PluginLogger::log_event(
                        &lock.plugin_id,
                        "UI",
                        "register_context_menu",
                        true,
                        &format!("{} -> {}", label, func_name),
                    );
                    Ok(ScriptValue::None)
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "add_file_picker".to_string(),
            ScriptValue::from_native(
                "ui.add_file_picker",
                Arc::new(move |args, _guard| {
                    let mut lock = inner.lock();
                    if !lock.permissions.allow_ui {
                        return Err(ScriptTrap::new(
                            "PermissionError: UI access is disabled for this plugin",
                            0,
                        ));
                    }
                    if args.is_empty() {
                        return Err(ScriptTrap::new(
                            "TypeError: ui.add_file_picker(widget_id, [label], [accept_csv], [callback_func_name]) requires at least 1 argument",
                            0,
                        ));
                    }
                    let wid = sanitize_plain_text(&args[0].as_string(), 64);
                    if wid.is_empty() {
                        return Err(ScriptTrap::new(
                            "ValueError: ui.add_file_picker requires a non-empty widget_id",
                            0,
                        ));
                    }
                    let label = if args.len() >= 2 {
                        sanitize_plain_text(&args[1].as_string(), MAX_DESCRIPTOR_TEXT_CHARS)
                    } else {
                        "Attach file into sandbox".to_string()
                    };
                    let accept = if args.len() >= 3 {
                        sanitize_plain_text(&args[2].as_string(), 128)
                    } else {
                        String::new()
                    };
                    let callback = if args.len() >= 4 {
                        sanitize_plain_text(&args[3].as_string(), 128)
                    } else {
                        String::new()
                    };
                    let meta = serde_json::json!({
                        "accept": accept,
                        "callback": callback,
                    })
                    .to_string();
                    let pid = lock.plugin_id.clone();
                    lock.pending_actions.push(PluginPendingAction {
                        action_type: PluginActionType::UiAddFilePicker,
                        source_plugin_id: pid,
                        payload: wid,
                        secondary_payload: label,
                        tertiary_payload: meta,
                        ..Default::default()
                    });
                    Ok(ScriptValue::None)
                }),
            ),
        );

        ScriptValue::from_dict(ns)
    }

    fn build_plugins_namespace(&self) -> ScriptValue {
        let mut ns = BTreeMap::new();

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "get_self_id".to_string(),
            ScriptValue::from_native(
                "plugins.get_self_id",
                Arc::new(move |_args, _guard| {
                    Ok(ScriptValue::from_string(inner.lock().plugin_id.clone()))
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "send_message".to_string(),
            ScriptValue::from_native(
                "plugins.send_message",
                Arc::new(move |args, _guard| {
                    if args.len() < 2 {
                        return Err(ScriptTrap::new(
                            "TypeError: plugins.send_message(target_plugin_id, topic, [payload]) requires at least 2 arguments",
                            0,
                        ));
                    }
                    let mut lock = inner.lock();
                    let pid = lock.plugin_id.clone();
                    lock.pending_actions.push(PluginPendingAction {
                        action_type: PluginActionType::SendPluginMessage,
                        source_plugin_id: pid,
                        target_plugin_id: args[0].as_string(),
                        payload: args[1].as_string(),
                        secondary_payload: if args.len() >= 3 {
                            args[2].as_string()
                        } else {
                            String::new()
                        },
                        ..Default::default()
                    });
                    Ok(ScriptValue::None)
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "register_context_menu".to_string(),
            ScriptValue::from_native(
                "ui.register_context_menu",
                Arc::new(move |args, _guard| {
                    let mut lock = inner.lock();
                    if !lock.permissions.allow_ui {
                        return Err(ScriptTrap::new(
                            "PermissionError: UI access is disabled for this plugin",
                            0,
                        ));
                    }
                    if args.len() < 2 {
                        return Err(ScriptTrap::new(
                            "TypeError: ui.register_context_menu(label, callback_func_name) requires 2 arguments",
                            0,
                        ));
                    }
                    let label = args[0].as_string().trim().to_string();
                    let func_name = args[1].as_string().trim().to_string();
                    if label.is_empty() || func_name.is_empty() {
                        return Err(ScriptTrap::new(
                            "ValueError: ui.register_context_menu requires non-empty label and callback name",
                            0,
                        ));
                    }
                    if !lock
                        .context_menu_actions
                        .iter()
                        .any(|(_, f)| f == &func_name)
                    {
                        lock.context_menu_actions.push((label.clone(), func_name.clone()));
                    }
                    PluginLogger::log_event(
                        &lock.plugin_id,
                        "UI",
                        "register_context_menu",
                        true,
                        &format!("{} -> {}", label, func_name),
                    );
                    Ok(ScriptValue::None)
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "add_file_picker".to_string(),
            ScriptValue::from_native(
                "ui.add_file_picker",
                Arc::new(move |args, _guard| {
                    let mut lock = inner.lock();
                    if !lock.permissions.allow_ui {
                        return Err(ScriptTrap::new(
                            "PermissionError: UI access is disabled for this plugin",
                            0,
                        ));
                    }
                    if args.is_empty() {
                        return Err(ScriptTrap::new(
                            "TypeError: ui.add_file_picker(widget_id, [label], [accept_csv], [callback_func_name]) requires at least 1 argument",
                            0,
                        ));
                    }
                    let wid = sanitize_plain_text(&args[0].as_string(), 64);
                    if wid.is_empty() {
                        return Err(ScriptTrap::new(
                            "ValueError: ui.add_file_picker requires a non-empty widget_id",
                            0,
                        ));
                    }
                    let label = if args.len() >= 2 {
                        sanitize_plain_text(&args[1].as_string(), MAX_DESCRIPTOR_TEXT_CHARS)
                    } else {
                        "Attach file into sandbox".to_string()
                    };
                    let accept = if args.len() >= 3 {
                        sanitize_plain_text(&args[2].as_string(), 128)
                    } else {
                        String::new()
                    };
                    let callback = if args.len() >= 4 {
                        sanitize_plain_text(&args[3].as_string(), 128)
                    } else {
                        String::new()
                    };
                    let meta = serde_json::json!({
                        "accept": accept,
                        "callback": callback,
                    })
                    .to_string();
                    let pid = lock.plugin_id.clone();
                    lock.pending_actions.push(PluginPendingAction {
                        action_type: PluginActionType::UiAddFilePicker,
                        source_plugin_id: pid,
                        payload: wid,
                        secondary_payload: label,
                        tertiary_payload: meta,
                        ..Default::default()
                    });
                    Ok(ScriptValue::None)
                }),
            ),
        );

        ScriptValue::from_dict(ns)
    }

    fn build_ui_namespace(&self) -> ScriptValue {
        let mut ns = BTreeMap::new();

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "create_window".to_string(),
            ScriptValue::from_native(
                "ui.create_window",
                Arc::new(move |args, _guard| {
                    let mut lock = inner.lock();
                    if !lock.permissions.allow_ui {
                        PluginLogger::log_event(
                            &lock.plugin_id,
                            "UI",
                            "create_window",
                            false,
                            "Permission denied",
                        );
                        return Err(ScriptTrap::new(
                            "PermissionError: UI window creation is disabled for this plugin",
                            0,
                        ));
                    }
                    let title = if !args.is_empty() {
                        args[0].as_string()
                    } else {
                        lock.plugin_id.clone()
                    };
                    let width = if args.len() >= 2 {
                        (args[1].as_number() as i32).clamp(200, 1200)
                    } else {
                        440
                    };
                    let height = if args.len() >= 3 {
                        (args[2].as_number() as i32).clamp(150, 900)
                    } else {
                        360
                    };
                    PluginLogger::log_event(&lock.plugin_id, "UI", "create_window", true, &title);
                    let pid = lock.plugin_id.clone();
                    lock.pending_actions.push(PluginPendingAction {
                        action_type: PluginActionType::UiCreateWindow,
                        source_plugin_id: pid,
                        payload: title,
                        width,
                        height,
                        ..Default::default()
                    });
                    Ok(ScriptValue::None)
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "add_label".to_string(),
            ScriptValue::from_native(
                "ui.add_label",
                Arc::new(move |args, _guard| {
                    let mut lock = inner.lock();
                    if !lock.permissions.allow_ui {
                        return Err(ScriptTrap::new(
                            "PermissionError: UI access is disabled for this plugin",
                            0,
                        ));
                    }
                    if args.len() < 2 {
                        return Err(ScriptTrap::new(
                            "TypeError: ui.add_label(widget_id, text) requires 2 arguments",
                            0,
                        ));
                    }
                    let wid = args[0].as_string();
                    let text = args[1].as_string();
                    let pid = lock.plugin_id.clone();
                    lock.pending_actions.push(PluginPendingAction {
                        action_type: PluginActionType::UiAddLabel,
                        source_plugin_id: pid,
                        payload: wid,
                        secondary_payload: text,
                        ..Default::default()
                    });
                    Ok(ScriptValue::None)
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "add_button".to_string(),
            ScriptValue::from_native(
                "ui.add_button",
                Arc::new(move |args, _guard| {
                    let mut lock = inner.lock();
                    if !lock.permissions.allow_ui {
                        return Err(ScriptTrap::new(
                            "PermissionError: UI access is disabled for this plugin",
                            0,
                        ));
                    }
                    if args.len() < 2 {
                        return Err(ScriptTrap::new(
                            "TypeError: ui.add_button(widget_id, label, [callback_func_name]) requires at least 2 arguments",
                            0,
                        ));
                    }
                    let wid = args[0].as_string();
                    let label = args[1].as_string();
                    let cb = if args.len() >= 3 {
                        args[2].as_string()
                    } else {
                        String::new()
                    };
                    let variant = if args.len() >= 4 {
                        match args[3].as_string().trim().to_lowercase().as_str() {
                            "primary" | "tonal" | "outlined" | "text" | "chip" => {
                                args[3].as_string().trim().to_lowercase()
                            }
                            _ => "primary".to_string(),
                        }
                    } else {
                        String::new()
                    };
                    let meta_json = if variant.is_empty() {
                        String::new()
                    } else {
                        serde_json::json!({ "variant": variant }).to_string()
                    };
                    let pid = lock.plugin_id.clone();
                    lock.pending_actions.push(PluginPendingAction {
                        action_type: PluginActionType::UiAddButton,
                        source_plugin_id: pid,
                        payload: wid,
                        secondary_payload: label,
                        tertiary_payload: cb,
                        meta_json,
                        ..Default::default()
                    });
                    Ok(ScriptValue::None)
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "add_input".to_string(),
            ScriptValue::from_native(
                "ui.add_input",
                Arc::new(move |args, _guard| {
                    let mut lock = inner.lock();
                    if !lock.permissions.allow_ui {
                        return Err(ScriptTrap::new(
                            "PermissionError: UI access is disabled for this plugin",
                            0,
                        ));
                    }
                    if args.is_empty() {
                        return Err(ScriptTrap::new(
                            "TypeError: ui.add_input(widget_id, [placeholder], [default_value]) requires at least 1 argument",
                            0,
                        ));
                    }
                    let wid = args[0].as_string();
                    let ph = if args.len() >= 2 {
                        args[1].as_string()
                    } else {
                        String::new()
                    };
                    let def = if args.len() >= 3 {
                        args[2].as_string()
                    } else {
                        String::new()
                    };
                    let submit_cb = if args.len() >= 4 {
                        sanitize_plain_text(&args[3].as_string(), 128)
                    } else {
                        String::new()
                    };
                    let meta_json = if submit_cb.is_empty() {
                        String::new()
                    } else {
                        serde_json::json!({ "callback": submit_cb }).to_string()
                    };
                    lock.context.ui_widget_values.insert(wid.clone(), def.clone());
                    let pid = lock.plugin_id.clone();
                    lock.pending_actions.push(PluginPendingAction {
                        action_type: PluginActionType::UiAddInput,
                        source_plugin_id: pid,
                        payload: wid,
                        secondary_payload: ph,
                        tertiary_payload: def,
                        meta_json,
                        ..Default::default()
                    });
                    Ok(ScriptValue::None)
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "add_text_area".to_string(),
            ScriptValue::from_native(
                "ui.add_text_area",
                Arc::new(move |args, _guard| {
                    let mut lock = inner.lock();
                    if !lock.permissions.allow_ui {
                        return Err(ScriptTrap::new(
                            "PermissionError: UI access is disabled for this plugin",
                            0,
                        ));
                    }
                    if args.is_empty() {
                        return Err(ScriptTrap::new(
                            "TypeError: ui.add_text_area(widget_id, [default_value]) requires at least 1 argument",
                            0,
                        ));
                    }
                    let wid = args[0].as_string();
                    let def = if args.len() >= 2 {
                        args[1].as_string()
                    } else {
                        String::new()
                    };
                    let read_only = args.get(2).is_some_and(ScriptValue::is_truthy);
                    let label = if args.len() >= 4 {
                        sanitize_plain_text(&args[3].as_string(), MAX_DESCRIPTOR_TEXT_CHARS)
                    } else {
                        String::new()
                    };
                    let meta_json = if read_only || !label.is_empty() {
                        serde_json::json!({
                            "readOnly": read_only,
                            "label": label,
                        })
                        .to_string()
                    } else {
                        String::new()
                    };
                    lock.context.ui_widget_values.insert(wid.clone(), def.clone());
                    let pid = lock.plugin_id.clone();
                    lock.pending_actions.push(PluginPendingAction {
                        action_type: PluginActionType::UiAddTextArea,
                        source_plugin_id: pid,
                        payload: wid,
                        secondary_payload: def,
                        meta_json,
                        ..Default::default()
                    });
                    Ok(ScriptValue::None)
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "set_text".to_string(),
            ScriptValue::from_native(
                "ui.set_text",
                Arc::new(move |args, _guard| {
                    let mut lock = inner.lock();
                    if !lock.permissions.allow_ui {
                        return Err(ScriptTrap::new(
                            "PermissionError: UI access is disabled for this plugin",
                            0,
                        ));
                    }
                    if args.len() < 2 {
                        return Err(ScriptTrap::new(
                            "TypeError: ui.set_text(widget_id, text) requires 2 arguments",
                            0,
                        ));
                    }
                    let wid = args[0].as_string();
                    let text = args[1].as_string();
                    lock.context
                        .ui_widget_values
                        .insert(wid.clone(), text.clone());
                    let pid = lock.plugin_id.clone();
                    lock.pending_actions.push(PluginPendingAction {
                        action_type: PluginActionType::UiSetWidgetText,
                        source_plugin_id: pid,
                        payload: wid,
                        secondary_payload: text,
                        ..Default::default()
                    });
                    Ok(ScriptValue::None)
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "get_text".to_string(),
            ScriptValue::from_native(
                "ui.get_text",
                Arc::new(move |args, _guard| {
                    let lock = inner.lock();
                    if !lock.permissions.allow_ui {
                        return Err(ScriptTrap::new(
                            "PermissionError: UI access is disabled for this plugin",
                            0,
                        ));
                    }
                    if args.len() != 1 {
                        return Err(ScriptTrap::new(
                            "TypeError: ui.get_text(widget_id) requires 1 argument",
                            0,
                        ));
                    }
                    let wid = args[0].as_string();
                    let val = lock
                        .context
                        .ui_widget_values
                        .get(&wid)
                        .cloned()
                        .unwrap_or_default();
                    Ok(ScriptValue::from_string(val))
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "show_window".to_string(),
            ScriptValue::from_native(
                "ui.show_window",
                Arc::new(move |_args, _guard| {
                    let mut lock = inner.lock();
                    if !lock.permissions.allow_ui {
                        return Err(ScriptTrap::new(
                            "PermissionError: UI access is disabled for this plugin",
                            0,
                        ));
                    }
                    PluginLogger::log_event(&lock.plugin_id, "UI", "show_window", true, "");
                    let pid = lock.plugin_id.clone();
                    lock.pending_actions.push(PluginPendingAction {
                        action_type: PluginActionType::UiShowWindow,
                        source_plugin_id: pid,
                        ..Default::default()
                    });
                    Ok(ScriptValue::None)
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "close_window".to_string(),
            ScriptValue::from_native(
                "ui.close_window",
                Arc::new(move |_args, _guard| {
                    let mut lock = inner.lock();
                    if !lock.permissions.allow_ui {
                        return Err(ScriptTrap::new(
                            "PermissionError: UI access is disabled for this plugin",
                            0,
                        ));
                    }
                    let pid = lock.plugin_id.clone();
                    lock.pending_actions.push(PluginPendingAction {
                        action_type: PluginActionType::UiCloseWindow,
                        source_plugin_id: pid,
                        ..Default::default()
                    });
                    Ok(ScriptValue::None)
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "clear_window".to_string(),
            ScriptValue::from_native(
                "ui.clear_window",
                Arc::new(move |_args, _guard| {
                    let mut lock = inner.lock();
                    if !lock.permissions.allow_ui {
                        return Err(ScriptTrap::new(
                            "PermissionError: UI access is disabled for this plugin",
                            0,
                        ));
                    }
                    let pid = lock.plugin_id.clone();
                    lock.pending_actions.push(PluginPendingAction {
                        action_type: PluginActionType::UiClearWindow,
                        source_plugin_id: pid,
                        ..Default::default()
                    });
                    Ok(ScriptValue::None)
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "message_box".to_string(),
            ScriptValue::from_native(
                "ui.message_box",
                Arc::new(move |args, _guard| {
                    let mut lock = inner.lock();
                    if !lock.permissions.allow_ui {
                        return Err(ScriptTrap::new(
                            "PermissionError: UI access is disabled for this plugin",
                            0,
                        ));
                    }
                    if args.is_empty() {
                        return Err(ScriptTrap::new(
                            "TypeError: ui.message_box(title, [message]) requires at least 1 argument",
                            0,
                        ));
                    }
                    let pid = lock.plugin_id.clone();
                    let payload = args[0].as_string();
                    let secondary = if args.len() >= 2 {
                        args[1].as_string()
                    } else {
                        args[0].as_string()
                    };
                    lock.pending_actions.push(PluginPendingAction {
                        action_type: PluginActionType::UiShowMessageBox,
                        source_plugin_id: pid,
                        payload,
                        secondary_payload: secondary,
                        ..Default::default()
                    });
                    Ok(ScriptValue::None)
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "register_context_menu".to_string(),
            ScriptValue::from_native(
                "ui.register_context_menu",
                Arc::new(move |args, _guard| {
                    let mut lock = inner.lock();
                    if !lock.permissions.allow_ui {
                        return Err(ScriptTrap::new(
                            "PermissionError: UI access is disabled for this plugin",
                            0,
                        ));
                    }
                    if args.len() < 2 {
                        return Err(ScriptTrap::new(
                            "TypeError: ui.register_context_menu(label, callback_func_name) requires 2 arguments",
                            0,
                        ));
                    }
                    let label = args[0].as_string().trim().to_string();
                    let func_name = args[1].as_string().trim().to_string();
                    if label.is_empty() || func_name.is_empty() {
                        return Err(ScriptTrap::new(
                            "ValueError: ui.register_context_menu requires non-empty label and callback name",
                            0,
                        ));
                    }
                    if !lock
                        .context_menu_actions
                        .iter()
                        .any(|(_, f)| f == &func_name)
                    {
                        lock.context_menu_actions.push((label.clone(), func_name.clone()));
                    }
                    PluginLogger::log_event(
                        &lock.plugin_id,
                        "UI",
                        "register_context_menu",
                        true,
                        &format!("{} -> {}", label, func_name),
                    );
                    Ok(ScriptValue::None)
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "add_file_picker".to_string(),
            ScriptValue::from_native(
                "ui.add_file_picker",
                Arc::new(move |args, _guard| {
                    let mut lock = inner.lock();
                    if !lock.permissions.allow_ui {
                        return Err(ScriptTrap::new(
                            "PermissionError: UI access is disabled for this plugin",
                            0,
                        ));
                    }
                    if args.is_empty() {
                        return Err(ScriptTrap::new(
                            "TypeError: ui.add_file_picker(widget_id, [label], [accept_csv], [callback_func_name]) requires at least 1 argument",
                            0,
                        ));
                    }
                    let wid = sanitize_plain_text(&args[0].as_string(), 64);
                    if wid.is_empty() {
                        return Err(ScriptTrap::new(
                            "ValueError: ui.add_file_picker requires a non-empty widget_id",
                            0,
                        ));
                    }
                    let label = if args.len() >= 2 {
                        sanitize_plain_text(&args[1].as_string(), MAX_DESCRIPTOR_TEXT_CHARS)
                    } else {
                        "Attach file into sandbox".to_string()
                    };
                    let accept = if args.len() >= 3 {
                        sanitize_plain_text(&args[2].as_string(), 128)
                    } else {
                        String::new()
                    };
                    let callback = if args.len() >= 4 {
                        sanitize_plain_text(&args[3].as_string(), 128)
                    } else {
                        String::new()
                    };
                    let meta = serde_json::json!({
                        "accept": accept,
                        "callback": callback,
                    })
                    .to_string();
                    let pid = lock.plugin_id.clone();
                    lock.pending_actions.push(PluginPendingAction {
                        action_type: PluginActionType::UiAddFilePicker,
                        source_plugin_id: pid,
                        payload: wid,
                        secondary_payload: label,
                        tertiary_payload: meta,
                        ..Default::default()
                    });
                    Ok(ScriptValue::None)
                }),
            ),
        );

        ScriptValue::from_dict(ns)
    }

    fn build_http_namespace(&self) -> ScriptValue {
        let mut ns = BTreeMap::new();

        let inner = Arc::clone(&self.inner);
        let check_and_perform_http = Arc::new(
            move |method: &str,
                  url_str: &str,
                  body: &str,
                  content_type: &str,
                  custom_headers: &BTreeMap<String, String>,
                  guard: &mut crate::guard::ResourceGuard|
                  -> Result<ScriptValue, ScriptTrap> {
                let analysis = crate::permissions::analyze_url_security(url_str);

                let (plugin_id, parsed_url, allow_http) = {
                    let mut lock = inner.lock();

                    // 1. Homograph / Cyrillic / Non-ASCII Character-ID Spoofing Check (Always enforced!)
                    if analysis.has_homograph_or_non_ascii || analysis.is_punycode_idn {
                        let violation_msg = analysis.violation_summary.clone().unwrap_or_else(|| {
                            format!(
                                "Deceptive Homograph / Spoofed Link Detected! Link Character-ID View: {} (Host Character IDs: {}). This is not allowed as it is an attempt to misguide users.",
                                analysis.character_id_representation,
                                analysis.host_character_id_dump
                            )
                        });
                        lock.trigger_security_quarantine(
                            &violation_msg,
                            &analysis.character_id_representation,
                        );
                        return Err(ScriptTrap::new(
                            format!(
                                "SecurityError: {} The plugin was forcibly terminated and quarantined.",
                                violation_msg
                            ),
                            0,
                        ));
                    }

                    let parsed = url::Url::parse(url_str).map_err(|_| {
                        PluginLogger::log_event(
                            &lock.plugin_id,
                            "NETWORK",
                            method,
                            false,
                            &format!("Invalid URL: {}", analysis.character_id_representation),
                        );
                        ScriptTrap::new(
                            format!(
                                "NetworkError: Invalid URL '{}' passed to http mediator",
                                analysis.character_id_representation
                            ),
                            0,
                        )
                    })?;

                    let allow_http = lock.context.allow_insecure_http_requests
                        || ensemble_core::is_exact_loopback_url(url_str.trim(), &analysis.parsed_host);
                    let scheme = parsed.scheme().to_lowercase();
                    let scheme_allowed = scheme == "https" || (allow_http && scheme == "http");
                    if !scheme_allowed {
                        let violation_msg = format!(
                            "Security Violation: Non-HTTPS communication attempted via '{}://' ('{}'). Only approved localhost and 127.0.0.1 requests may use HTTP by default.",
                            scheme, analysis.character_id_representation
                        );
                        lock.trigger_security_quarantine(
                            &violation_msg,
                            &analysis.character_id_representation,
                        );
                        return Err(ScriptTrap::new(
                            format!(
                                "SecurityError: {} The plugin was forcibly terminated and quarantined.",
                                violation_msg
                            ),
                            0,
                        ));
                    }

                    let host = parsed.host_str().unwrap_or("").to_lowercase();
                    if host.is_empty() {
                        return Err(ScriptTrap::new(
                            "NetworkError: Missing hostname in URL",
                            0,
                        ));
                    }

                    // 3. Permission & Domain Whitelist Checks
                    if !lock.permissions.allow_network {
                        PluginLogger::log_event(
                            &lock.plugin_id,
                            "NETWORK",
                            method,
                            false,
                            &format!(
                                "Network access disabled for plugin. Endpoint: {}",
                                analysis.character_id_representation
                            ),
                        );
                        return Err(ScriptTrap::new(
                            "PermissionError: Internet access is disabled for this plugin in Plugin Manager",
                            0,
                        ));
                    }

                    if !lock.permissions.is_domain_allowed(&host) {
                        PluginLogger::log_event(
                            &lock.plugin_id,
                            "NETWORK",
                            method,
                            false,
                            &format!(
                                "Domain '{}' not in allowed whitelist ({})",
                                host, analysis.character_id_representation
                            ),
                        );
                        return Err(ScriptTrap::new(
                            format!(
                                "PermissionError: Domain '{}' is not authorized for this plugin. Approve it in Plugin Manager -> Internet & Domain Whitelist.",
                                host
                            ),
                            0,
                        ));
                    }

                    const MAX_HTTP_REQUEST_BODY_BYTES: usize = 512 * 1024;
                    if method == "POST" && body.len() > MAX_HTTP_REQUEST_BODY_BYTES {
                        return Err(ScriptTrap::new(
                            format!(
                                "NetworkError: POST request body size ({} bytes) exceeds 512 KiB limit.",
                                body.len()
                            ),
                            0,
                        ));
                    }

                    PluginLogger::log_event(
                        &lock.plugin_id,
                        "NETWORK",
                        method,
                        true,
                        &analysis.character_id_representation,
                    );
                    (lock.plugin_id.clone(), parsed, allow_http)
                };

                let local = matches!(parsed_url.host_str(), Some("localhost" | "127.0.0.1"));
                let mut builder = reqwest::blocking::Client::builder()
                    .redirect(reqwest::redirect::Policy::none())
                    .https_only(!allow_http)
                    .timeout(Duration::from_secs(10))
                    .user_agent(format!("EnsemblePluginEngine/1.0 (Plugin: {})", plugin_id));
                if local {
                    builder = builder.no_proxy().resolve("localhost", ([127, 0, 0, 1], 0).into());
                }
                let client = builder
                    .build()
                    .map_err(|e| ScriptTrap::new(format!("NetworkError: {}", e), 0))?;

                let mut req_builder = if method == "POST" {
                    client
                        .post(parsed_url.clone())
                        .header(reqwest::header::CONTENT_TYPE, content_type)
                        .body(body.to_string())
                } else {
                    client.get(parsed_url.clone())
                };

                for (hk, hv) in custom_headers {
                    if local && hk.eq_ignore_ascii_case("host") {
                        return Err(ScriptTrap::new("PermissionError: Cannot override the local Host header", 0));
                    }
                    req_builder = req_builder.header(hk.as_str(), hv.as_str());
                }

                let io_started = guard.begin_http_call(0)?;
                let send_result = req_builder.send();
                let resp = match send_result {
                    Ok(r) => r,
                    Err(err) => {
                        guard.end_http_call(io_started, 0)?;
                        let mut res = BTreeMap::new();
                        res.insert("status".to_string(), ScriptValue::from_number(0.0));
                        res.insert("ok".to_string(), ScriptValue::from_bool(false));
                        res.insert("body".to_string(), ScriptValue::from_string(""));
                        res.insert(
                            "error".to_string(),
                            ScriptValue::from_string(err.to_string()),
                        );
                        return Ok(ScriptValue::from_dict(res));
                    }
                };

                let status_code = resp.status().as_u16();
                let redirect_header = resp
                    .headers()
                    .get(reqwest::header::LOCATION)
                    .or_else(|| resp.headers().get(reqwest::header::REFRESH))
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("")
                    .to_string();

                // 5. Anti-Redirection / Anti-Diversion Enforcement:
                // Any 3xx redirect (except 304 Not Modified) or Location/Refresh header terminates & quarantines the plugin.
                if ((300..400).contains(&status_code) && status_code != 304)
                    || !redirect_header.is_empty()
                {
                    let _ = guard.end_http_call(io_started, 0);
                    let raw_target = if redirect_header.is_empty() {
                        "<unknown diversion endpoint>".to_string()
                    } else if let Ok(resolved) = parsed_url.join(&redirect_header) {
                        resolved.to_string()
                    } else {
                        redirect_header
                    };
                    let target_analysis = crate::permissions::analyze_url_security(&raw_target);
                    let safe_target_display = if target_analysis.has_homograph_or_non_ascii {
                        format!(
                            "{} [Spoofed Character IDs: {}]",
                            target_analysis.character_id_representation,
                            target_analysis.host_character_id_dump
                        )
                    } else {
                        target_analysis.character_id_representation
                    };

                    let violation_msg = format!(
                        "Security Warning: The plugin or plugin provider or the link that the plugin used ({}) attempted to redivert to a different website ({}). Ensemble does not cater to malicious or redirecting services. The plugin was forcibly terminated and quarantined for a security violation. Report this immediately to Ensemble developers regarding this incident.",
                        analysis.character_id_representation, safe_target_display
                    );
                    inner
                        .lock()
                        .trigger_security_quarantine(&violation_msg, &safe_target_display);
                    return Err(ScriptTrap::new(
                        format!("SecurityError: {}", violation_msg),
                        0,
                    ));
                }

                use std::io::Read;
                let mut raw_bytes = Vec::new();
                let read_res = resp.take(512 * 1024).read_to_end(&mut raw_bytes);
                guard.end_http_call(io_started, 0)?;
                read_res.map_err(|e| ScriptTrap::new(format!("NetworkError: {e}"), 0))?;
                guard.alloc_bytes(raw_bytes.len(), 0)?;
                let body_str = String::from_utf8_lossy(&raw_bytes).into_owned();

                PluginLogger::log_event(
                    &plugin_id,
                    "HTTP_RESPONSE",
                    method,
                    true,
                    &format!("Status: {}, size: {} bytes", status_code, raw_bytes.len()),
                );

                let mut res = BTreeMap::new();
                res.insert(
                    "status".to_string(),
                    ScriptValue::from_number(status_code as f64),
                );
                res.insert(
                    "ok".to_string(),
                    ScriptValue::from_bool((200..300).contains(&status_code)),
                );
                res.insert("body".to_string(), ScriptValue::from_string(body_str));
                res.insert("error".to_string(), ScriptValue::from_string(""));
                Ok(ScriptValue::from_dict(res))
            },
        );

        let http_fn = Arc::clone(&check_and_perform_http);
        ns.insert(
            "get".to_string(),
            ScriptValue::from_native(
                "http.get",
                Arc::new(move |args, guard| {
                    if args.is_empty() || args.len() > 2 {
                        return Err(ScriptTrap::new(
                            "TypeError: http.get(url, [headers_dict]) requires 1 or 2 arguments",
                            0,
                        ));
                    }
                    let mut headers = BTreeMap::new();
                    if args.len() == 2 {
                        if let ScriptValue::Dict(d) = &args[1] {
                            for (k, v) in d.lock().iter() {
                                headers.insert(k.clone(), v.as_string());
                            }
                        }
                    }
                    http_fn("GET", &args[0].as_string(), "", "text/plain", &headers, guard)
                }),
            ),
        );

        let http_fn = Arc::clone(&check_and_perform_http);
        ns.insert(
            "post".to_string(),
            ScriptValue::from_native(
                "http.post",
                Arc::new(move |args, guard| {
                    if args.is_empty() || args.len() > 3 {
                        return Err(ScriptTrap::new(
                            "TypeError: http.post(url, [body], [content_type_or_headers]) requires 1 to 3 arguments",
                            0,
                        ));
                    }
                    let body = if args.len() >= 2 {
                        args[1].as_string()
                    } else {
                        String::new()
                    };
                    let mut ct = "application/x-www-form-urlencoded".to_string();
                    let mut headers = BTreeMap::new();
                    if args.len() >= 3 {
                        match &args[2] {
                            ScriptValue::Dict(d) => {
                                for (k, v) in d.lock().iter() {
                                    if k.eq_ignore_ascii_case("content-type") {
                                        ct = v.as_string();
                                    } else {
                                        headers.insert(k.clone(), v.as_string());
                                    }
                                }
                            }
                            other => {
                                ct = other.as_string();
                            }
                        }
                    }
                    http_fn("POST", &args[0].as_string(), &body, &ct, &headers, guard)
                }),
            ),
        );

        ns.insert(
            "inspect_link".to_string(),
            ScriptValue::from_native(
                "http.inspect_link",
                Arc::new(move |args, _guard| {
                    if args.len() != 1 {
                        return Err(ScriptTrap::new(
                            "TypeError: http.inspect_link(url) requires 1 argument",
                            0,
                        ));
                    }
                    let raw = args[0].as_string();
                    let analysis = crate::permissions::analyze_url_security(&raw);
                    let mut d = BTreeMap::new();
                    let safe = analysis.is_valid_url
                        && analysis.is_https
                        && !analysis.has_homograph_or_non_ascii
                        && !analysis.is_punycode_idn;
                    d.insert("safe".to_string(), ScriptValue::from_bool(safe));
                    d.insert("https".to_string(), ScriptValue::from_bool(analysis.is_https));
                    d.insert("host".to_string(), ScriptValue::from_string(analysis.raw_host));
                    d.insert(
                        "homograph_detected".to_string(),
                        ScriptValue::from_bool(
                            analysis.has_homograph_or_non_ascii || analysis.is_punycode_idn,
                        ),
                    );
                    d.insert(
                        "character_id_link".to_string(),
                        ScriptValue::from_string(analysis.character_id_representation),
                    );
                    d.insert(
                        "host_character_ids".to_string(),
                        ScriptValue::from_string(analysis.host_character_id_dump),
                    );
                    d.insert(
                        "warning".to_string(),
                        ScriptValue::from_string(analysis.violation_summary.unwrap_or_default()),
                    );
                    Ok(ScriptValue::from_dict(d))
                }),
            ),
        );

        ns.insert(
            "encode_component".to_string(),
            ScriptValue::from_native(
                "http.encode_component",
                Arc::new(|args, guard| {
                    if args.len() != 1 {
                        return Err(ScriptTrap::new(
                            "TypeError: http.encode_component(text) requires 1 argument",
                            0,
                        ));
                    }
                    let encoded = percent_encode_component(&args[0].as_string());
                    guard.alloc_bytes(encoded.len(), 0)?;
                    Ok(ScriptValue::from_string(encoded))
                }),
            ),
        );

        ScriptValue::from_dict(ns)
    }

    fn read_clipboard_safe(
        inner: &Arc<Mutex<SandboxInner>>,
        api_name: &str,
        guard: &mut crate::guard::ResourceGuard,
    ) -> Result<ScriptValue, ScriptTrap> {
        let lock = inner.lock();
        if let Some(ref text) = lock.context.user_provided_clipboard {
            PluginLogger::log_event(
                &lock.plugin_id,
                "CLIPBOARD",
                api_name,
                true,
                "Returned explicit user-supplied text",
            );
            guard.alloc_bytes(text.len(), 0)?;
            Ok(ScriptValue::from_string(text.clone()))
        } else {
            PluginLogger::log_event(
                &lock.plugin_id,
                "CLIPBOARD",
                api_name,
                false,
                "OS clipboard blocked; returned null",
            );
            Ok(ScriptValue::None)
        }
    }

    fn emit_linter_diagnostic(
        inner: &Arc<Mutex<SandboxInner>>,
        api_name: &str,
        input: DiagnosticInput<'_>,
    ) -> Result<ScriptValue, ScriptTrap> {
        let mut lock = inner.lock();
        if !lock.permissions.allow_linter_diagnostics {
            PluginLogger::log_event(
                &lock.plugin_id,
                "LINTER",
                api_name,
                false,
                "Permission denied",
            );
            return Err(ScriptTrap::new(
                "PermissionError: linter diagnostics access is disabled for this plugin",
                0,
            ));
        }
        if lock.diagnostic_emissions_in_batch >= MAX_DIAGNOSTIC_EMISSIONS_PER_BATCH {
            return Err(ScriptTrap::new(
                "ResourceError: linter diagnostic emission limit (100) exceeded for this batch",
                0,
            ));
        }

        let sev = input.severity.trim().to_lowercase();
        if sev != "error" && sev != "warning" {
            return Err(ScriptTrap::new(
                "ValueError: diagnostic severity must be 'error' or 'warning'",
                0,
            ));
        }
        let tgt = input.target.trim().to_lowercase();
        if tgt != "html" && tgt != "css" && tgt != "prose" {
            return Err(ScriptTrap::new(
                "ValueError: diagnostic target must be 'html', 'css', or 'prose'",
                0,
            ));
        }

        let clean_msg = sanitize_plain_text(input.message, MAX_DESCRIPTOR_TEXT_CHARS);
        let clean_hint = sanitize_plain_text(input.fix_hint, MAX_DESCRIPTOR_TEXT_CHARS);
        let diag_id = format!("diag_{}", Uuid::new_v4().simple());
        let descriptor = PluginDiagnosticDescriptor {
            id: diag_id.clone(),
            plugin_id: lock.plugin_id.clone(),
            plugin_name: lock.plugin_name.clone(),
            target: tgt,
            severity: sev,
            line: input.line,
            col: input.col,
            message: clean_msg,
            fix_hint: clean_hint,
        };
        let payload = serde_json::to_string(&descriptor)
            .map_err(|e| ScriptTrap::new(format!("SerializationError: {}", e), 0))?;

        lock.diagnostic_emissions_in_batch += 1;
        PluginLogger::log_event(&lock.plugin_id, "LINTER", api_name, true, &diag_id);
        let pid = lock.plugin_id.clone();
        lock.pending_actions.push(PluginPendingAction {
            action_type: PluginActionType::LinterAddDiagnostic,
            source_plugin_id: pid,
            payload,
            secondary_payload: diag_id,
            ..Default::default()
        });
        Ok(ScriptValue::None)
    }

    fn build_linter_namespace(&self) -> ScriptValue {
        let mut ns = BTreeMap::new();

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "report_error".to_string(),
            ScriptValue::from_native(
                "linter.report_error",
                Arc::new(move |args, _guard| {
                    if args.is_empty() {
                        return Err(ScriptTrap::new(
                            "TypeError: linter.report_error(message, [line], [col], [fix_hint], [target]) requires at least 1 argument",
                            0,
                        ));
                    }
                    let msg = args[0].as_string();
                    let line = args
                        .get(1)
                        .map(|v| v.as_number().max(0.0) as usize)
                        .unwrap_or(1);
                    let col = args
                        .get(2)
                        .map(|v| v.as_number().max(0.0) as usize)
                        .unwrap_or(1);
                    let fix_hint = args.get(3).map(|v| v.as_string()).unwrap_or_default();
                    let target = args
                        .get(4)
                        .filter(|v| !matches!(v, ScriptValue::None))
                        .map(|v| v.as_string())
                        .unwrap_or_else(|| "html".to_string());
                    Self::emit_linter_diagnostic(
                        &inner,
                        "report_error",
                        DiagnosticInput {
                            severity: "error",
                            message: &msg,
                            line,
                            col,
                            fix_hint: &fix_hint,
                            target: &target,
                        },
                    )
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "report_warning".to_string(),
            ScriptValue::from_native(
                "linter.report_warning",
                Arc::new(move |args, _guard| {
                    if args.is_empty() {
                        return Err(ScriptTrap::new(
                            "TypeError: linter.report_warning(message, [line], [col], [fix_hint], [target]) requires at least 1 argument",
                            0,
                        ));
                    }
                    let msg = args[0].as_string();
                    let line = args
                        .get(1)
                        .map(|v| v.as_number().max(0.0) as usize)
                        .unwrap_or(1);
                    let col = args
                        .get(2)
                        .map(|v| v.as_number().max(0.0) as usize)
                        .unwrap_or(1);
                    let fix_hint = args.get(3).map(|v| v.as_string()).unwrap_or_default();
                    let target = args
                        .get(4)
                        .filter(|v| !matches!(v, ScriptValue::None))
                        .map(|v| v.as_string())
                        .unwrap_or_else(|| "html".to_string());
                    Self::emit_linter_diagnostic(
                        &inner,
                        "report_warning",
                        DiagnosticInput {
                            severity: "warning",
                            message: &msg,
                            line,
                            col,
                            fix_hint: &fix_hint,
                            target: &target,
                        },
                    )
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "add_diagnostic".to_string(),
            ScriptValue::from_native(
                "linter.add_diagnostic",
                Arc::new(move |args, _guard| {
                    if args.len() < 2 {
                        return Err(ScriptTrap::new(
                            "TypeError: linter.add_diagnostic(severity, message, [line], [col], [fix_hint], [target]) requires at least 2 arguments",
                            0,
                        ));
                    }
                    let severity = args[0].as_string();
                    let msg = args[1].as_string();
                    let line = args
                        .get(2)
                        .map(|v| v.as_number().max(0.0) as usize)
                        .unwrap_or(1);
                    let col = args
                        .get(3)
                        .map(|v| v.as_number().max(0.0) as usize)
                        .unwrap_or(1);
                    let fix_hint = args.get(4).map(|v| v.as_string()).unwrap_or_default();
                    let target = args
                        .get(5)
                        .filter(|v| !matches!(v, ScriptValue::None))
                        .map(|v| v.as_string())
                        .unwrap_or_else(|| "html".to_string());
                    Self::emit_linter_diagnostic(
                        &inner,
                        "add_diagnostic",
                        DiagnosticInput {
                            severity: &severity,
                            message: &msg,
                            line,
                            col,
                            fix_hint: &fix_hint,
                            target: &target,
                        },
                    )
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "clear_diagnostics".to_string(),
            ScriptValue::from_native(
                "linter.clear_diagnostics",
                Arc::new(move |_args, _guard| {
                    let mut lock = inner.lock();
                    if !lock.permissions.allow_linter_diagnostics {
                        PluginLogger::log_event(
                            &lock.plugin_id,
                            "LINTER",
                            "clear_diagnostics",
                            false,
                            "Permission denied",
                        );
                        return Err(ScriptTrap::new(
                            "PermissionError: linter diagnostics access is disabled for this plugin",
                            0,
                        ));
                    }
                    PluginLogger::log_event(
                        &lock.plugin_id,
                        "LINTER",
                        "clear_diagnostics",
                        true,
                        "",
                    );
                    let pid = lock.plugin_id.clone();
                    lock.pending_actions.push(PluginPendingAction {
                        action_type: PluginActionType::LinterClearDiagnostics,
                        source_plugin_id: pid,
                        ..Default::default()
                    });
                    Ok(ScriptValue::None)
                }),
            ),
        );

        ScriptValue::from_dict(ns)
    }

    fn build_browser_namespace(&self) -> ScriptValue {
        let mut ns = BTreeMap::new();

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "open".to_string(),
            ScriptValue::from_native(
                "browser.open",
                Arc::new(move |args, _guard| {
                    if args.is_empty() || args.len() > 2 {
                        return Err(ScriptTrap::new(
                            "TypeError: browser.open(url, [title_or_options]) requires 1 or 2 arguments",
                            0,
                        ));
                    }
                    let url_str = args[0].as_string();
                    let analysis = crate::permissions::analyze_url_security(&url_str);
                    let mut lock = inner.lock();

                    // 1. Homograph / Cyrillic / Non-ASCII / Punycode check (always enforced)
                    if analysis.has_homograph_or_non_ascii || analysis.is_punycode_idn {
                        let violation_msg = analysis.violation_summary.clone().unwrap_or_else(|| {
                            format!(
                                "Deceptive Homograph / Spoofed Link Detected! Link Character-ID View: {} (Host Character IDs: {}). This is not allowed as it is an attempt to misguide users.",
                                analysis.character_id_representation,
                                analysis.host_character_id_dump
                            )
                        });
                        lock.trigger_security_quarantine(
                            &violation_msg,
                            &analysis.character_id_representation,
                        );
                        return Err(ScriptTrap::new(
                            format!(
                                "SecurityError: {} The plugin was forcibly terminated and quarantined.",
                                violation_msg
                            ),
                            0,
                        ));
                    }

                    // 2. Parse URL and enforce strict HTTPS-only protocol (always enforced)
                    let parsed = url::Url::parse(&url_str).map_err(|_| {
                        PluginLogger::log_event(
                            &lock.plugin_id,
                            "BROWSER",
                            "open",
                            false,
                            &format!("Invalid URL: {}", analysis.character_id_representation),
                        );
                        ScriptTrap::new(
                            format!(
                                "NetworkError: Invalid URL '{}' passed to browser.open",
                                analysis.character_id_representation
                            ),
                            0,
                        )
                    })?;

                    let allow_http = lock.context.allow_insecure_http_browser;
                    let scheme = parsed.scheme().to_lowercase();
                    let scheme_allowed = scheme == "https" || (allow_http && scheme == "http");
                    if !scheme_allowed {
                        let violation_msg = format!(
                            "Security Violation: Non-HTTPS browser navigation attempted via '{}://' ('{}'). The sandboxed browser strictly requires HTTPS.",
                            scheme, analysis.character_id_representation
                        );
                        lock.trigger_security_quarantine(
                            &violation_msg,
                            &analysis.character_id_representation,
                        );
                        return Err(ScriptTrap::new(
                            format!(
                                "SecurityError: {} The plugin was forcibly terminated and quarantined.",
                                violation_msg
                            ),
                            0,
                        ));
                    }

                    let host = parsed.host_str().unwrap_or("").to_lowercase();
                    if host.is_empty() {
                        return Err(ScriptTrap::new(
                            "NetworkError: Missing hostname in URL",
                            0,
                        ));
                    }

                    // 3. Enforce allow_browser, allow_network, and explicit domain allowlist
                    if !lock.permissions.allow_browser {
                        PluginLogger::log_event(
                            &lock.plugin_id,
                            "BROWSER",
                            "open",
                            false,
                            &format!(
                                "Browser access disabled for plugin. Endpoint: {}",
                                analysis.character_id_representation
                            ),
                        );
                        return Err(ScriptTrap::new(
                            "PermissionError: Sandboxed browser access is disabled for this plugin in Plugin Manager",
                            0,
                        ));
                    }
                    if !lock.permissions.allow_network {
                        PluginLogger::log_event(
                            &lock.plugin_id,
                            "BROWSER",
                            "open",
                            false,
                            &format!(
                                "Network access disabled for plugin. Endpoint: {}",
                                analysis.character_id_representation
                            ),
                        );
                        return Err(ScriptTrap::new(
                            "PermissionError: Internet access is disabled for this plugin in Plugin Manager",
                            0,
                        ));
                    }
                    if !lock.permissions.is_domain_allowed(&host) {
                        PluginLogger::log_event(
                            &lock.plugin_id,
                            "BROWSER",
                            "open",
                            false,
                            &format!(
                                "Domain '{}' not in allowed whitelist ({})",
                                host, analysis.character_id_representation
                            ),
                        );
                        return Err(ScriptTrap::new(
                            format!(
                                "PermissionError: Domain '{}' is not authorized for this plugin. Approve it in Plugin Manager -> Internet & Domain Whitelist.",
                                host
                            ),
                            0,
                        ));
                    }

                    let secondary_payload = match args.get(1) {
                        Some(ScriptValue::String(s)) => {
                            sanitize_plain_text(s, MAX_BROWSER_TITLE_CHARS)
                        }
                        Some(ScriptValue::Dict(d)) => {
                            let d_lock = d.lock();
                            let title = d_lock
                                .get("title")
                                .map(|v| sanitize_plain_text(&v.as_string(), MAX_BROWSER_TITLE_CHARS))
                                .unwrap_or_default();
                            let js_enabled = d_lock
                                .get("javascriptEnabled")
                                .or_else(|| d_lock.get("javascript_enabled"))
                                .map(|v| v.is_truthy())
                                .unwrap_or(false);
                            let send_dnt = d_lock
                                .get("sendDoNotTrack")
                                .or_else(|| d_lock.get("send_do_not_track"))
                                .map(|v| v.is_truthy())
                                .unwrap_or(true);
                            let opts = serde_json::json!({
                                "title": title,
                                "javascriptEnabled": js_enabled,
                                "sendDoNotTrack": send_dnt,
                            });
                            opts.to_string()
                        }
                        _ => String::new(),
                    };

                    PluginLogger::log_event(
                        &lock.plugin_id,
                        "BROWSER",
                        "open",
                        true,
                        &analysis.character_id_representation,
                    );
                    let pid = lock.plugin_id.clone();
                    lock.pending_actions.push(PluginPendingAction {
                        action_type: PluginActionType::BrowserOpenUrl,
                        source_plugin_id: pid,
                        payload: parsed.to_string(),
                        secondary_payload,
                        ..Default::default()
                    });
                    Ok(ScriptValue::None)
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "close".to_string(),
            ScriptValue::from_native(
                "browser.close",
                Arc::new(move |_args, _guard| {
                    let mut lock = inner.lock();
                    if !lock.permissions.allow_browser {
                        PluginLogger::log_event(
                            &lock.plugin_id,
                            "BROWSER",
                            "close",
                            false,
                            "Permission denied",
                        );
                        return Err(ScriptTrap::new(
                            "PermissionError: Sandboxed browser access is disabled for this plugin",
                            0,
                        ));
                    }
                    PluginLogger::log_event(&lock.plugin_id, "BROWSER", "close", true, "");
                    let pid = lock.plugin_id.clone();
                    lock.pending_actions.push(PluginPendingAction {
                        action_type: PluginActionType::BrowserClose,
                        source_plugin_id: pid,
                        ..Default::default()
                    });
                    Ok(ScriptValue::None)
                }),
            ),
        );

        ScriptValue::from_dict(ns)
    }

    fn entry_to_script_dict(entry: &PluginVfsEntry) -> ScriptValue {
        let mut map = BTreeMap::new();
        map.insert(
            "virtual_path".to_string(),
            ScriptValue::from_string(entry.virtual_path.clone()),
        );
        map.insert(
            "mount".to_string(),
            ScriptValue::from_string(entry.mount.as_str().to_string()),
        );
        map.insert("name".to_string(), ScriptValue::from_string(entry.name.clone()));
        map.insert(
            "size_bytes".to_string(),
            ScriptValue::from_number(entry.size_bytes as f64),
        );
        map.insert(
            "mime_type".to_string(),
            ScriptValue::from_string(entry.mime_type.clone()),
        );
        map.insert(
            "sha256".to_string(),
            ScriptValue::from_string(entry.sha256.clone()),
        );
        map.insert(
            "modified_at".to_string(),
            ScriptValue::from_string(entry.modified_at.clone()),
        );
        ScriptValue::from_dict(map)
    }

    fn check_vfs_mount_read(lock: &SandboxInner, mount: VfsMount) -> Result<(), ScriptTrap> {
        match mount {
            VfsMount::Picked if !lock.permissions.allow_external_files => Err(ScriptTrap::new(
                "PermissionError: external file access (/picked/) is disabled. Enable 'Allow grabbing files outside Ensemble's boundary' in Plugins > Permissions.",
                0,
            )),
            VfsMount::Storage if !lock.permissions.allow_storage => Err(ScriptTrap::new(
                "PermissionError: plugin storage access (/storage/) is disabled for this plugin",
                0,
            )),
            VfsMount::Project
                if !(lock.permissions.allow_storage || lock.permissions.allow_editor_read) =>
            {
                Err(ScriptTrap::new(
                    "PermissionError: reading project assets (/project/) requires storage or editor read permission",
                    0,
                ))
            }
            _ => Ok(()),
        }
    }

    fn check_vfs_mount_write(lock: &SandboxInner, mount: VfsMount) -> Result<(), ScriptTrap> {
        match mount {
            VfsMount::Picked => Err(ScriptTrap::new(
                "PermissionError: /picked/ is read-only to plugins; copy into /storage/ or /project/ instead",
                0,
            )),
            VfsMount::Storage if !lock.permissions.allow_storage => Err(ScriptTrap::new(
                "PermissionError: writing to /storage/ requires storage permission",
                0,
            )),
            VfsMount::Project if !lock.permissions.allow_editor_write => Err(ScriptTrap::new(
                "PermissionError: writing to /project/ requires editor write permission",
                0,
            )),
            _ => Ok(()),
        }
    }

    fn read_vfs_bytes(lock: &SandboxInner, mount: VfsMount, name: &str) -> Result<Vec<u8>, ScriptTrap> {
        Self::check_vfs_mount_read(lock, mount)?;
        match mount {
            VfsMount::Project => {
                let safe = sanitize_vfs_filename(name).map_err(|e| ScriptTrap::new(e, 0))?;
                lock.context
                    .project_plugin_assets
                    .get(&safe)
                    .cloned()
                    .ok_or_else(|| {
                        ScriptTrap::new(
                            format!(
                                "FileNotFoundError: '{}' does not exist in active project assets.",
                                mount.virtual_path(&safe)
                            ),
                            0,
                        )
                    })
            }
            VfsMount::Picked | VfsMount::Storage => {
                let store = PluginVfsStore::for_secret(&lock.secret_uidp);
                store
                    .read_disk_bytes(mount, name)
                    .map_err(|e| ScriptTrap::new(e, 0))
            }
        }
    }

    fn write_vfs_bytes(
        lock: &mut SandboxInner,
        mount: VfsMount,
        name: &str,
        bytes: Vec<u8>,
    ) -> Result<PluginVfsEntry, ScriptTrap> {
        Self::check_vfs_mount_write(lock, mount)?;
        if bytes.len() > MAX_VFS_FILE_BYTES {
            return Err(ScriptTrap::new(
                format!(
                    "ResourceError: file exceeds maximum allowed size ({} bytes).",
                    MAX_VFS_FILE_BYTES
                ),
                0,
            ));
        }
        let safe = sanitize_vfs_filename(name).map_err(|e| ScriptTrap::new(e, 0))?;
        match mount {
            VfsMount::Picked => Err(ScriptTrap::new(
                "PermissionError: /picked/ is read-only to plugins",
                0,
            )),
            VfsMount::Storage => {
                let store = PluginVfsStore::for_secret(&lock.secret_uidp);
                store
                    .write_storage_bytes(&safe, &bytes)
                    .map_err(|e| ScriptTrap::new(e, 0))
            }
            VfsMount::Project => {
                let entry = PluginVfsStore::project_entry(&safe, &bytes)
                    .map_err(|e| ScriptTrap::new(e, 0))?;
                let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                lock.context.project_plugin_assets.insert(safe.clone(), bytes);
                let pid = lock.plugin_id.clone();
                lock.pending_actions.push(PluginPendingAction {
                    action_type: PluginActionType::VfsSaveToProject,
                    source_plugin_id: pid,
                    payload: safe,
                    secondary_payload: b64,
                    ..Default::default()
                });
                Ok(entry)
            }
        }
    }

    fn build_files_namespace(&self) -> ScriptValue {
        let mut ns = BTreeMap::new();

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "list".to_string(),
            ScriptValue::from_native(
                "files.list",
                Arc::new(move |args, guard| {
                    let lock = inner.lock();
                    let explicit_mount = if let Some(first) = args.first() {
                        let m = VfsMount::parse_name(&first.as_string())
                            .map_err(|e| ScriptTrap::new(e, 0))?;
                        Self::check_vfs_mount_read(&lock, m)?;
                        Some(m)
                    } else {
                        None
                    };

                    let store = PluginVfsStore::for_secret(&lock.secret_uidp);
                    let mut entries: Vec<PluginVfsEntry> = Vec::new();
                    match explicit_mount {
                        Some(VfsMount::Picked) => {
                            entries.extend(store.list_disk_entries(Some(VfsMount::Picked)));
                        }
                        Some(VfsMount::Storage) => {
                            entries.extend(store.list_disk_entries(Some(VfsMount::Storage)));
                        }
                        Some(VfsMount::Project) => {
                            for (name, bytes) in &lock.context.project_plugin_assets {
                                if let Ok(e) = PluginVfsStore::project_entry(name, bytes) {
                                    entries.push(e);
                                }
                            }
                        }
                        None => {
                            if lock.permissions.allow_external_files {
                                entries.extend(store.list_disk_entries(Some(VfsMount::Picked)));
                            }
                            if lock.permissions.allow_storage {
                                entries.extend(store.list_disk_entries(Some(VfsMount::Storage)));
                            }
                            if lock.permissions.allow_storage || lock.permissions.allow_editor_read {
                                for (name, bytes) in &lock.context.project_plugin_assets {
                                    if let Ok(e) = PluginVfsStore::project_entry(name, bytes) {
                                        entries.push(e);
                                    }
                                }
                            }
                        }
                    }
                    entries.sort_by(|a, b| a.virtual_path.cmp(&b.virtual_path));
                    guard.alloc_bytes(entries.len().saturating_mul(256), 0)?;
                    PluginLogger::log_event(
                        &lock.plugin_id,
                        "FILES",
                        "list",
                        true,
                        &format!("count={}", entries.len()),
                    );
                    Ok(ScriptValue::from_list(
                        entries.iter().map(Self::entry_to_script_dict).collect(),
                    ))
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "stat".to_string(),
            ScriptValue::from_native(
                "files.stat",
                Arc::new(move |args, _guard| {
                    if args.len() != 1 {
                        return Err(ScriptTrap::new(
                            "TypeError: files.stat(virtual_path) requires 1 argument",
                            0,
                        ));
                    }
                    let (mount, name) = parse_virtual_path(&args[0].as_string())
                        .map_err(|e| ScriptTrap::new(e, 0))?;
                    let lock = inner.lock();
                    Self::check_vfs_mount_read(&lock, mount)?;
                    let entry = match mount {
                        VfsMount::Project => lock
                            .context
                            .project_plugin_assets
                            .get(&name)
                            .and_then(|bytes| PluginVfsStore::project_entry(&name, bytes).ok()),
                        VfsMount::Picked | VfsMount::Storage => {
                            let store = PluginVfsStore::for_secret(&lock.secret_uidp);
                            store
                                .stat_disk_entry(mount, &name)
                                .map_err(|e| ScriptTrap::new(e, 0))?
                        }
                    };
                    Ok(match entry {
                        Some(e) => Self::entry_to_script_dict(&e),
                        None => ScriptValue::None,
                    })
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "exists".to_string(),
            ScriptValue::from_native(
                "files.exists",
                Arc::new(move |args, _guard| {
                    if args.len() != 1 {
                        return Err(ScriptTrap::new(
                            "TypeError: files.exists(virtual_path) requires 1 argument",
                            0,
                        ));
                    }
                    let (mount, name) = parse_virtual_path(&args[0].as_string())
                        .map_err(|e| ScriptTrap::new(e, 0))?;
                    let lock = inner.lock();
                    Self::check_vfs_mount_read(&lock, mount)?;
                    let exists = match mount {
                        VfsMount::Project => lock.context.project_plugin_assets.contains_key(&name),
                        VfsMount::Picked | VfsMount::Storage => {
                            let store = PluginVfsStore::for_secret(&lock.secret_uidp);
                            store
                                .stat_disk_entry(mount, &name)
                                .map_err(|e| ScriptTrap::new(e, 0))?
                                .is_some()
                        }
                    };
                    Ok(ScriptValue::from_bool(exists))
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "read_text".to_string(),
            ScriptValue::from_native(
                "files.read_text",
                Arc::new(move |args, guard| {
                    if args.len() != 1 {
                        return Err(ScriptTrap::new(
                            "TypeError: files.read_text(virtual_path) requires 1 argument",
                            0,
                        ));
                    }
                    let (mount, name) = parse_virtual_path(&args[0].as_string())
                        .map_err(|e| ScriptTrap::new(e, 0))?;
                    let lock = inner.lock();
                    let bytes = Self::read_vfs_bytes(&lock, mount, &name)?;
                    if bytes.len() > MAX_VFS_TEXT_READ_BYTES {
                        return Err(ScriptTrap::new(
                            format!(
                                "ResourceError: text read exceeds {} bytes limit; use smaller file",
                                MAX_VFS_TEXT_READ_BYTES
                            ),
                            0,
                        ));
                    }
                    let text = String::from_utf8(bytes).map_err(|_| {
                        ScriptTrap::new(
                            "ValueError: file is not valid UTF-8 text; use files.read_base64()",
                            0,
                        )
                    })?;
                    guard.alloc_bytes(text.len(), 0)?;
                    PluginLogger::log_event(
                        &lock.plugin_id,
                        "FILES",
                        "read_text",
                        true,
                        &mount.virtual_path(&name),
                    );
                    Ok(ScriptValue::from_string(text))
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "read_base64".to_string(),
            ScriptValue::from_native(
                "files.read_base64",
                Arc::new(move |args, guard| {
                    if args.len() != 1 {
                        return Err(ScriptTrap::new(
                            "TypeError: files.read_base64(virtual_path) requires 1 argument",
                            0,
                        ));
                    }
                    let (mount, name) = parse_virtual_path(&args[0].as_string())
                        .map_err(|e| ScriptTrap::new(e, 0))?;
                    let lock = inner.lock();
                    let bytes = Self::read_vfs_bytes(&lock, mount, &name)?;
                    if bytes.len() > MAX_VFS_BASE64_READ_BYTES {
                        return Err(ScriptTrap::new(
                            format!(
                                "ResourceError: base64 read exceeds {} bytes limit",
                                MAX_VFS_BASE64_READ_BYTES
                            ),
                            0,
                        ));
                    }
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                    guard.alloc_bytes(b64.len(), 0)?;
                    PluginLogger::log_event(
                        &lock.plugin_id,
                        "FILES",
                        "read_base64",
                        true,
                        &mount.virtual_path(&name),
                    );
                    Ok(ScriptValue::from_string(b64))
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "write_text".to_string(),
            ScriptValue::from_native(
                "files.write_text",
                Arc::new(move |args, _guard| {
                    if args.len() != 2 {
                        return Err(ScriptTrap::new(
                            "TypeError: files.write_text(virtual_path, text) requires 2 arguments",
                            0,
                        ));
                    }
                    let (mount, name) = parse_virtual_path(&args[0].as_string())
                        .map_err(|e| ScriptTrap::new(e, 0))?;
                    let bytes = args[1].as_string().into_bytes();
                    let mut lock = inner.lock();
                    let entry = Self::write_vfs_bytes(&mut lock, mount, &name, bytes)?;
                    PluginLogger::log_event(
                        &lock.plugin_id,
                        "FILES",
                        "write_text",
                        true,
                        &entry.virtual_path,
                    );
                    Ok(Self::entry_to_script_dict(&entry))
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "write_base64".to_string(),
            ScriptValue::from_native(
                "files.write_base64",
                Arc::new(move |args, _guard| {
                    if args.len() != 2 {
                        return Err(ScriptTrap::new(
                            "TypeError: files.write_base64(virtual_path, base64_data) requires 2 arguments",
                            0,
                        ));
                    }
                    let (mount, name) = parse_virtual_path(&args[0].as_string())
                        .map_err(|e| ScriptTrap::new(e, 0))?;
                    let raw_b64 = args[1].as_string();
                    let bytes = base64::engine::general_purpose::STANDARD
                        .decode(raw_b64.trim())
                        .map_err(|e| ScriptTrap::new(format!("ValueError: invalid base64: {}", e), 0))?;
                    let mut lock = inner.lock();
                    let entry = Self::write_vfs_bytes(&mut lock, mount, &name, bytes)?;
                    PluginLogger::log_event(
                        &lock.plugin_id,
                        "FILES",
                        "write_base64",
                        true,
                        &entry.virtual_path,
                    );
                    Ok(Self::entry_to_script_dict(&entry))
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "copy".to_string(),
            ScriptValue::from_native(
                "files.copy",
                Arc::new(move |args, _guard| {
                    if args.len() != 2 {
                        return Err(ScriptTrap::new(
                            "TypeError: files.copy(src_virtual_path, dest_virtual_path) requires 2 arguments",
                            0,
                        ));
                    }
                    let (src_mount, src_name) = parse_virtual_path(&args[0].as_string())
                        .map_err(|e| ScriptTrap::new(e, 0))?;
                    let (dst_mount, dst_name) = parse_virtual_path(&args[1].as_string())
                        .map_err(|e| ScriptTrap::new(e, 0))?;
                    let mut lock = inner.lock();
                    let bytes = Self::read_vfs_bytes(&lock, src_mount, &src_name)?;
                    let entry = Self::write_vfs_bytes(&mut lock, dst_mount, &dst_name, bytes)?;
                    PluginLogger::log_event(
                        &lock.plugin_id,
                        "FILES",
                        "copy",
                        true,
                        &format!("{} -> {}", src_mount.virtual_path(&src_name), entry.virtual_path),
                    );
                    Ok(Self::entry_to_script_dict(&entry))
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "delete".to_string(),
            ScriptValue::from_native(
                "files.delete",
                Arc::new(move |args, _guard| {
                    if args.len() != 1 {
                        return Err(ScriptTrap::new(
                            "TypeError: files.delete(virtual_path) requires 1 argument",
                            0,
                        ));
                    }
                    let (mount, name) = parse_virtual_path(&args[0].as_string())
                        .map_err(|e| ScriptTrap::new(e, 0))?;
                    let mut lock = inner.lock();
                    let deleted = match mount {
                        VfsMount::Picked => {
                            if !lock.permissions.allow_external_files {
                                return Err(ScriptTrap::new(
                                    "PermissionError: deleting from /picked/ requires external file access",
                                    0,
                                ));
                            }
                            let store = PluginVfsStore::for_secret(&lock.secret_uidp);
                            store
                                .delete_disk_file(VfsMount::Picked, &name)
                                .map_err(|e| ScriptTrap::new(e, 0))?
                        }
                        VfsMount::Storage => {
                            if !lock.permissions.allow_storage {
                                return Err(ScriptTrap::new(
                                    "PermissionError: deleting from /storage/ requires storage permission",
                                    0,
                                ));
                            }
                            let store = PluginVfsStore::for_secret(&lock.secret_uidp);
                            store
                                .delete_disk_file(VfsMount::Storage, &name)
                                .map_err(|e| ScriptTrap::new(e, 0))?
                        }
                        VfsMount::Project => {
                            if !lock.permissions.allow_editor_write {
                                return Err(ScriptTrap::new(
                                    "PermissionError: deleting from /project/ requires editor write permission",
                                    0,
                                ));
                            }
                            let existed = lock.context.project_plugin_assets.remove(&name).is_some();
                            if existed {
                                let pid = lock.plugin_id.clone();
                                lock.pending_actions.push(PluginPendingAction {
                                    action_type: PluginActionType::VfsDeleteProjectAsset,
                                    source_plugin_id: pid,
                                    payload: name.clone(),
                                    ..Default::default()
                                });
                            }
                            existed
                        }
                    };
                    PluginLogger::log_event(
                        &lock.plugin_id,
                        "FILES",
                        "delete",
                        true,
                        &format!("{} deleted={}", mount.virtual_path(&name), deleted),
                    );
                    Ok(ScriptValue::from_bool(deleted))
                }),
            ),
        );

        ScriptValue::from_dict(ns)
    }

    fn build_clipboard_namespace(&self) -> ScriptValue {
        let mut ns = BTreeMap::new();

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "read".to_string(),
            ScriptValue::from_native(
                "clipboard.read",
                Arc::new(move |_args, guard| {
                    Self::read_clipboard_safe(&inner, "clipboard.read", guard)
                }),
            ),
        );

        let inner = Arc::clone(&self.inner);
        ns.insert(
            "get_text".to_string(),
            ScriptValue::from_native(
                "clipboard.get_text",
                Arc::new(move |_args, guard| {
                    Self::read_clipboard_safe(&inner, "clipboard.get_text", guard)
                }),
            ),
        );

        ScriptValue::from_dict(ns)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guard::{ResourceGuard, ResourceLimits};

    fn invoke_ns_fn(
        sandbox: &PluginSandbox,
        ns_name: &str,
        fn_name: &str,
        args: Vec<ScriptValue>,
    ) -> Result<ScriptValue, ScriptTrap> {
        let env = sandbox.build_root_environment();
        let func = {
            let e = env.lock();
            let ns = e.get(ns_name, 0)?;
            match ns {
                ScriptValue::Dict(d) => d
                    .lock()
                    .get(fn_name)
                    .cloned()
                    .ok_or_else(|| ScriptTrap::new("missing fn", 0))?,
                _ => return Err(ScriptTrap::new("ns not dict", 0)),
            }
        };
        let mut guard = ResourceGuard::new(ResourceLimits::default());
        match func {
            ScriptValue::NativeFunc(_, callable) => callable(&args, &mut guard),
            _ => Err(ScriptTrap::new("not native fn", 0)),
        }
    }

    #[test]
    fn loopback_requires_exact_permission_and_never_exempts_browser() {
        let sandbox = PluginSandbox::new("local", "local_test");
        let local = "http://localhost:8080/v1/models";
        let request = |url: &str| invoke_ns_fn(&sandbox, "http", "get", vec![ScriptValue::from_string(url)]);
        assert!(request(local).unwrap_err().message.contains("disabled"));
        sandbox.set_permissions(PluginPermissions {
            allow_network: true,
            allowed_domains: BTreeMap::from([("*".into(), true)]),
            ..Default::default()
        });
        assert!(request(local).unwrap_err().message.contains("not authorized"));
        assert!(!sandbox.has_security_violation());
        for url in [
            "http://localhost.example", "http://127.0.0.2", "http://127.1",
            "http://2130706433", "http://local%68ost", "http://localhost@other.example",
            "http://user@localhost", "http://[::1]", "http://localhost.",
        ] {
            assert!(request(url).is_err(), "{url}");
            assert!(sandbox.has_security_violation(), "{url}");
            sandbox.clear_security_violation();
        }
        assert!(invoke_ns_fn(&sandbox, "browser", "open", vec![ScriptValue::from_string(local)]).is_err());
        assert!(sandbox.has_security_violation());
        let audit = crate::PluginScanner::audit_script(&format!("http.get(\"{local}\")"));
        assert!(audit.risk_reasons.iter().any(|reason| reason.contains("proxy")));
        assert!(!audit.recommended_permissions.allow_network);
        assert!(audit.scan_report.url_security_findings[0].violation_summary.is_none());
        let browser = crate::PluginScanner::audit_script(&format!("browser.open(\"{local}\")"));
        assert!(browser.scan_report.url_security_findings[0].violation_summary.is_some());
    }

    #[test]
    fn default_loopback_post_reaches_local_service_and_blocks_redirects() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            for status in ["200 OK", "307 Temporary Redirect"] {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = [0; 1024];
                let n = stream.read(&mut buf).unwrap();
                assert!(buf[..n].starts_with(b"POST /v1/chat/completions "));
                write!(stream, "HTTP/1.1 {status}\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok").unwrap();
            }
        });
        let sandbox = PluginSandbox::new("loopback", "loopback_test");
        sandbox.set_permissions(PluginPermissions {
            allow_network: true,
            allowed_domains: BTreeMap::from([("localhost".into(), true), ("127.0.0.1".into(), true)]),
            ..Default::default()
        });
        let post = |host: &str| invoke_ns_fn(&sandbox, "http", "post", vec![
            ScriptValue::from_string(format!("http://{host}:{port}/v1/chat/completions")),
            ScriptValue::from_string("{}"),
            ScriptValue::from_string("application/json"),
        ]);
        let ScriptValue::Dict(response) = post("localhost").unwrap() else { panic!("missing response") };
        assert_eq!(response.lock()["status"].as_number(), 200.0);
        assert!(post("127.0.0.1").is_err());
        assert!(sandbox.has_security_violation());
        server.join().unwrap();
    }

    #[test]
    fn default_flags_quarantine_http_in_http_and_browser() {
        let sb_http = PluginSandbox::new("test_http_default", "uid_http_default");
        let res = invoke_ns_fn(
            &sb_http,
            "http",
            "get",
            vec![ScriptValue::from_string("http://example.com")],
        );
        assert!(res.is_err());
        assert!(sb_http.has_security_violation());

        let sb_browser = PluginSandbox::new("test_browser_default", "uid_browser_default");
        let res = invoke_ns_fn(
            &sb_browser,
            "browser",
            "open",
            vec![ScriptValue::from_string("http://example.com")],
        );
        assert!(res.is_err());
        assert!(sb_browser.has_security_violation());
    }

    #[test]
    fn allow_insecure_http_browser_passes_scheme_but_keeps_guards() {
        let sb = PluginSandbox::new("test_http_browser_flag", "uid_http_browser_flag");
        sb.set_host_context(PluginHostContext {
            allow_insecure_http_browser: true,
            ..Default::default()
        });

        // Passes scheme check, fails allow_browser without quarantine.
        let err_no_browser = invoke_ns_fn(
            &sb,
            "browser",
            "open",
            vec![ScriptValue::from_string("http://example.com")],
        )
        .expect_err("should fail without allow_browser");
        assert!(err_no_browser.message.contains("browser access is disabled"));
        assert!(!sb.has_security_violation());

        // Still fails allow_network without quarantine.
        let mut perms = PluginPermissions {
            allow_browser: true,
            ..Default::default()
        };
        sb.set_permissions(perms.clone());
        let err_no_net = invoke_ns_fn(
            &sb,
            "browser",
            "open",
            vec![ScriptValue::from_string("http://example.com")],
        )
        .expect_err("should fail without allow_network");
        assert!(err_no_net.message.contains("Internet access is disabled"));
        assert!(!sb.has_security_violation());

        // Still fails domain allowlist without quarantine.
        perms.allow_network = true;
        sb.set_permissions(perms.clone());
        let err_domain = invoke_ns_fn(
            &sb,
            "browser",
            "open",
            vec![ScriptValue::from_string("http://example.com")],
        )
        .expect_err("should fail without allowed domain");
        assert!(err_domain.message.contains("not authorized"));
        assert!(!sb.has_security_violation());

        // Succeeds when allow_browser, allow_network, and domain allowlist are granted.
        perms.allowed_domains.insert("example.com".to_string(), true);
        sb.set_permissions(perms);
        invoke_ns_fn(
            &sb,
            "browser",
            "open",
            vec![ScriptValue::from_string("http://example.com")],
        )
        .expect("http browser.open should succeed with flag and permissions");
        assert!(!sb.has_security_violation());
        let actions = sb.take_pending_actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action_type, PluginActionType::BrowserOpenUrl);

        // Non-http/https schemes are still quarantined even with flag enabled.
        let res_ftp = invoke_ns_fn(
            &sb,
            "browser",
            "open",
            vec![ScriptValue::from_string("ftp://example.com")],
        );
        assert!(res_ftp.is_err());
        assert!(sb.has_security_violation());

        // Homograph URLs are still quarantined even with flag enabled.
        sb.clear_security_violation();
        let res_homograph = invoke_ns_fn(
            &sb,
            "browser",
            "open",
            vec![ScriptValue::from_string("http://еxample.com")],
        );
        assert!(res_homograph.is_err());
        assert!(sb.has_security_violation());
    }

    #[test]
    fn allow_insecure_http_requests_passes_scheme_but_keeps_guards() {
        let sb = PluginSandbox::new("test_http_req_flag", "uid_http_req_flag");
        sb.set_host_context(PluginHostContext {
            allow_insecure_http_requests: true,
            ..Default::default()
        });

        // Passes scheme check, fails allow_network without quarantine.
        let err_no_net = invoke_ns_fn(
            &sb,
            "http",
            "get",
            vec![ScriptValue::from_string("http://example.com")],
        )
        .expect_err("should fail without allow_network");
        assert!(err_no_net.message.contains("Internet access is disabled"));
        assert!(!sb.has_security_violation());

        // Still fails domain allowlist without quarantine.
        let mut perms = PluginPermissions {
            allow_network: true,
            ..Default::default()
        };
        sb.set_permissions(perms.clone());
        let err_domain = invoke_ns_fn(
            &sb,
            "http",
            "get",
            vec![ScriptValue::from_string("http://example.com")],
        )
        .expect_err("should fail without allowed domain");
        assert!(err_domain.message.contains("not authorized"));
        assert!(!sb.has_security_violation());

        // Local HTTP listener verifies client allows HTTP and zero-redirect still quarantines.
        use std::io::{Read, Write};
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().expect("local addr").port();
        let server = std::thread::spawn(move || {
            for (idx, stream) in listener.incoming().take(2).enumerate() {
                if let Ok(mut s) = stream {
                    let mut buf = [0u8; 1024];
                    let _ = s.read(&mut buf);
                    let resp = if idx == 0 {
                        "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok"
                    } else {
                        "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    };
                    let _ = s.write_all(resp.as_bytes());
                }
            }
        });

        perms.allowed_domains.insert("127.0.0.1".to_string(), true);
        sb.set_permissions(perms);
        let ok_res = invoke_ns_fn(
            &sb,
            "http",
            "get",
            vec![ScriptValue::from_string(format!("http://127.0.0.1:{}/ok", port))],
        )
        .expect("loopback HTTP 200 should succeed with flag");
        assert!(!sb.has_security_violation());
        match ok_res {
            ScriptValue::Dict(d) => {
                let map = d.lock();
                assert_eq!(map.get("status").map(|v| v.as_number()), Some(200.0));
                assert_eq!(map.get("body").map(|v| v.as_string()).as_deref(), Some("ok"));
            }
            _ => panic!("expected dict response"),
        }

        let redir_res = invoke_ns_fn(
            &sb,
            "http",
            "get",
            vec![ScriptValue::from_string(format!("http://127.0.0.1:{}/redir", port))],
        );
        assert!(redir_res.is_err());
        assert!(sb.has_security_violation());
        let _ = server.join();

        // Homograph URLs are still quarantined even with flag enabled.
        sb.clear_security_violation();
        let res_homograph = invoke_ns_fn(
            &sb,
            "http",
            "get",
            vec![ScriptValue::from_string("http://еxample.com")],
        );
        assert!(res_homograph.is_err());
        assert!(sb.has_security_violation());
    }

    #[test]
    fn vfs_files_namespace_enforces_permissions_and_copy_flows() {
        let uidp = format!("vfs_sb_{}", Uuid::new_v4().simple());
        let sb = PluginSandbox::new("vfs_tester", &uidp);
        let store = PluginVfsStore::for_secret(&uidp);

        let host_tmp = tempfile::tempdir().expect("host tmpdir");
        let sample_host_file = host_tmp.path().join("note.txt");
        fs::write(&sample_host_file, b"hello pseudo fs").expect("write sample");
        let imported = store
            .import_host_file_into_picked(&sample_host_file)
            .expect("import host file");
        assert_eq!(imported.virtual_path, "/picked/note.txt");

        // By default allow_external_files is false, so /picked/ read is denied.
        let denied = invoke_ns_fn(
            &sb,
            "files",
            "read_text",
            vec![ScriptValue::from_string("/picked/note.txt")],
        );
        assert!(denied
            .expect_err("picked read must be denied by default")
            .message
            .contains("PermissionError"));

        // Host path traversal always raises SecurityError regardless of permissions.
        sb.set_permissions(PluginPermissions {
            allow_external_files: true,
            allow_storage: true,
            allow_editor_read: true,
            allow_editor_write: true,
            ..Default::default()
        });
        let trav = invoke_ns_fn(
            &sb,
            "files",
            "read_text",
            vec![ScriptValue::from_string("/etc/passwd")],
        );
        assert!(trav
            .expect_err("host path must raise SecurityError")
            .message
            .contains("SecurityError"));

        // Valid /picked/ read succeeds and never exposes host dir path.
        let read_ok = invoke_ns_fn(
            &sb,
            "files",
            "read_text",
            vec![ScriptValue::from_string("/picked/note.txt")],
        )
        .expect("picked read should succeed");
        assert_eq!(read_ok.as_string(), "hello pseudo fs");

        // Writing directly to /picked/ is blocked.
        let ro_err = invoke_ns_fn(
            &sb,
            "files",
            "write_text",
            vec![
                ScriptValue::from_string("/picked/note.txt"),
                ScriptValue::from_string("overwrite"),
            ],
        );
        assert!(ro_err
            .expect_err("/picked/ must be read-only to plugins")
            .message
            .contains("PermissionError"));

        // Copy /picked/ -> /storage/ and /picked/ -> /project/.
        let copied_storage = invoke_ns_fn(
            &sb,
            "files",
            "copy",
            vec![
                ScriptValue::from_string("/picked/note.txt"),
                ScriptValue::from_string("/storage/saved.txt"),
            ],
        )
        .expect("copy to /storage/ should succeed");
        if let ScriptValue::Dict(d) = copied_storage {
            assert_eq!(d.lock()["virtual_path"].as_string(), "/storage/saved.txt");
        } else {
            panic!("expected entry dict");
        }

        let copied_project = invoke_ns_fn(
            &sb,
            "files",
            "copy",
            vec![
                ScriptValue::from_string("/picked/note.txt"),
                ScriptValue::from_string("/project/attached.txt"),
            ],
        )
        .expect("copy to /project/ should succeed");
        if let ScriptValue::Dict(d) = copied_project {
            assert_eq!(d.lock()["virtual_path"].as_string(), "/project/attached.txt");
        } else {
            panic!("expected entry dict");
        }
        let actions = sb.take_pending_actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action_type, PluginActionType::VfsSaveToProject);
        assert_eq!(actions[0].payload, "attached.txt");

        let _ = fs::remove_dir_all(AppPaths::plugin_store_dir().join(&uidp));
    }

    #[test]
    fn json_encode_component_builtins_and_ui_metadata() {
        let sb = PluginSandbox::new("dict_test", "uidp_dict_test");
        let perms = PluginPermissions {
            allow_ui: true,
            ..Default::default()
        };
        sb.set_permissions(perms);

        let script = r#"
parsed = json.parse('[{"word":"ephemeral","meanings":[{"partOfSpeech":"adj"}]}]')
bad = json.try_parse("{bad json", {"fallback": True})
encoded = json.stringify(bad)
q = http.encode_component("a/b c?d='e'&é")
t_list = type(parsed)
t_num = type(42)
t_bool = type(bool("yes"))
t_empty = bool("")
trimmed = "...hello!!!".strip(".!")
ltrimmed = "  hi  ".lstrip()
rtrimmed = "  hi  ".rstrip()
joined = ", ".join(["one", "two", "three"])
found = "ephemeral".find("hem")
missing = "ephemeral".find("xyz")
cnt = "banana".count("na")
items = ["a", "b", "c"]
popped = items.pop()
popped_first = items.pop(0)
d = {"k1": 1, "k2": 2}
d_vals = d.values()
d_items = d.items()
ui.create_window("Dict", 520, 480)
ui.add_input("inp_word", "Word", "ephemeral", "on_lookup")
ui.add_text_area("out_entry", "ready", True, "Definitions")
ui.add_button("btn_syn", "fleeting", "on_synonym_click", "chip")
ui.show_window()
"#;
        let mut lexer = crate::lexer::ScriptLexer::new(script);
        let tokens = lexer.tokenize().expect("tokenize");
        let mut parser = crate::parser::ScriptParser::new(tokens);
        let ast = parser.parse_program().expect("parse");
        let env = sb.build_root_environment();
        let mut guard = crate::guard::ResourceGuard::default();
        let mut eval = crate::evaluator::ScriptEvaluator::new(env);
        eval.execute_program(&ast, &mut guard).expect("execute");

        let e = eval.global_env();
        let g = e.lock();
        assert_eq!(g.get("q", 0).unwrap().as_string(), "a%2Fb%20c%3Fd%3D%27e%27%26%C3%A9");
        assert_eq!(g.get("t_list", 0).unwrap().as_string(), "list");
        assert_eq!(g.get("t_num", 0).unwrap().as_string(), "number");
        assert_eq!(g.get("t_bool", 0).unwrap().as_string(), "bool");
        assert!(!g.get("t_empty", 0).unwrap().is_truthy());
        assert_eq!(g.get("trimmed", 0).unwrap().as_string(), "hello");
        assert_eq!(g.get("ltrimmed", 0).unwrap().as_string(), "hi  ");
        assert_eq!(g.get("rtrimmed", 0).unwrap().as_string(), "  hi");
        assert_eq!(g.get("joined", 0).unwrap().as_string(), "one, two, three");
        assert_eq!(g.get("found", 0).unwrap().as_number() as i32, 2);
        assert_eq!(g.get("missing", 0).unwrap().as_number() as i32, -1);
        assert_eq!(g.get("cnt", 0).unwrap().as_number() as i32, 2);
        assert_eq!(g.get("popped", 0).unwrap().as_string(), "c");
        assert_eq!(g.get("popped_first", 0).unwrap().as_string(), "a");
        assert!(g.get("encoded", 0).unwrap().as_string().contains("\"fallback\":true"));
        assert!(matches!(g.get("d_vals", 0), Ok(ScriptValue::List(_))));
        assert!(matches!(g.get("d_items", 0), Ok(ScriptValue::List(_))));
        drop(g);

        let actions = sb.take_pending_actions();
        let input_act = actions
            .iter()
            .find(|a| a.action_type == PluginActionType::UiAddInput)
            .expect("input action");
        assert!(input_act.meta_json.contains("\"callback\":\"on_lookup\""));
        let ta_act = actions
            .iter()
            .find(|a| a.action_type == PluginActionType::UiAddTextArea)
            .expect("textarea action");
        assert!(ta_act.meta_json.contains("\"readOnly\":true"));
        assert!(ta_act.meta_json.contains("\"label\":\"Definitions\""));
        let btn_act = actions
            .iter()
            .find(|a| a.action_type == PluginActionType::UiAddButton)
            .expect("button action");
        assert!(btn_act.meta_json.contains("\"variant\":\"chip\""));
    }

    #[test]
    fn json_rejects_oversize_deep_nesting_and_functions() {
        let sb = PluginSandbox::new("json_guard", "uidp_json_guard");
        let deep = format!("{}{}", "[".repeat(40), "]".repeat(40));
        let err = invoke_ns_fn(&sb, "json", "parse", vec![ScriptValue::from_string(deep)])
            .expect_err("deep JSON must fail");
        assert!(err.message.contains("depth"), "unexpected: {}", err.message);

        let big = format!("\"{}\"", "a".repeat(MAX_JSON_BYTES + 16));
        let err = invoke_ns_fn(&sb, "json", "parse", vec![ScriptValue::from_string(big)])
            .expect_err("oversized JSON must fail");
        assert!(err.message.contains("ResourceError"), "unexpected: {}", err.message);

        let func_val = ScriptValue::from_native("noop", Arc::new(|_, _| Ok(ScriptValue::None)));
        let err = invoke_ns_fn(&sb, "json", "stringify", vec![func_val])
            .expect_err("function must not serialize");
        assert!(err.message.contains("TypeError"), "unexpected: {}", err.message);
    }

    #[test]
    fn resource_guard_pauses_cpu_clock_during_http_io_and_caps_calls() {
        let mut guard = crate::guard::ResourceGuard::default();
        let started = guard.begin_http_call(1).expect("first call allowed");
        std::thread::sleep(Duration::from_millis(280));
        guard.end_http_call(started, 1).expect("io wait within 30s");
        for _ in 0..600 {
            guard.step(1).expect("pure CPU time must stay under 250ms after I/O wait");
        }
        assert!(guard.elapsed_ms() < 200);

        for _ in 1..guard.limits().max_http_calls {
            let s = guard.begin_http_call(1).expect("call within limit");
            guard.end_http_call(s, 1).expect("end call");
        }
        let trap = guard
            .begin_http_call(1)
            .expect_err("exceeding max_http_calls must trap");
        assert!(trap.message.contains("ResourceError"));
    }

    #[test]
    fn dictionary_plugin_script_executes_and_formats_fixture_payloads() {
        let plugin_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../dictionary-ensemble-plugin/plugins/dictionary_thesaurus.er");
        if !plugin_path.exists() {
            return;
        }
        let source = fs::read_to_string(&plugin_path).expect("read dictionary_thesaurus.er");
        let audit = crate::permissions::PluginScanner::audit_script(&source);
        assert!(audit.syntax_valid, "syntax error: {:?}", audit.syntax_error);
        assert!(audit.scan_report.uses_editor_read);
        assert!(audit.scan_report.uses_editor_write);
        assert!(audit.scan_report.uses_storage);
        assert!(audit.scan_report.uses_ui);
        assert!(audit.scan_report.uses_network);
        assert!(audit
            .scan_report
            .detected_domains
            .contains(&"api.dictionaryapi.dev".to_string()));
        assert!(!audit
            .scan_report
            .detected_domains
            .iter()
            .any(|d| d.starts_with("json.") || d.starts_with("http.")));

        let sb = PluginSandbox::new("dictionary_thesaurus", "uidp_dict_fixture");
        let perms = PluginPermissions {
            allow_ui: true,
            allow_storage: true,
            allow_editor_read: true,
            allow_editor_write: true,
            ..Default::default()
        };
        sb.set_permissions(perms);

        let mut lexer = crate::lexer::ScriptLexer::new(&source);
        let tokens = lexer.tokenize().expect("tokenize dictionary plugin");
        let mut parser = crate::parser::ScriptParser::new(tokens);
        let ast = parser.parse_program().expect("parse dictionary plugin");
        let env = sb.build_root_environment();
        let mut guard = crate::guard::ResourceGuard::default();
        let mut eval = crate::evaluator::ScriptEvaluator::new(env);
        eval.execute_program(&ast, &mut guard).expect("load dictionary plugin");

        let fixture = r#"[{"word":"ephemeral","phonetic":"/əˈfɛ.mə.ɹəl/","meanings":[{"partOfSpeech":"adjective","definitions":[{"definition":"Lasting for a short period of time.","example":"Fashions are ephemeral.","synonyms":["fleeting","brief"],"antonyms":["eternal"]}],"synonyms":["transient"]}]}]"#;
        let func_val = eval
            .global_env()
            .lock()
            .get("collect_entry_text_and_synonyms", 0)
            .expect("collect func");
        let parsed = match func_val {
            ScriptValue::UserFunc(func) => eval
                .invoke_function(
                    &func,
                    &[invoke_ns_fn(
                        &sb,
                        "json",
                        "parse",
                        vec![ScriptValue::from_string(fixture)],
                    )
                    .unwrap()],
                    &mut guard,
                )
                .expect("format fixture"),
            _ => panic!("expected user function"),
        };
        if let ScriptValue::Dict(d) = parsed {
            let text = d.lock()["text"].as_string();
            assert!(text.contains("ephemeral"));
            assert!(text.contains("[adjective]"));
            assert!(text.contains("Lasting for a short period of time."));
            assert!(text.contains("Example: \"Fashions are ephemeral.\""));
            assert!(text.contains("fleeting"));
            assert!(text.contains("eternal"));
        } else {
            panic!("expected formatted dict");
        }
    }
}
