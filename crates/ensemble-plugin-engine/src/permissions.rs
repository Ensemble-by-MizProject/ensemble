use crate::lexer::ScriptLexer;
use crate::parser::{AstNode, ScriptParser};
use ensemble_core::prompt_guard::{scan_strict_invisible_unicode, UnicodeSmugglingFinding};
use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginPermissions {
    pub allow_editor_read: bool,
    pub allow_editor_write: bool,
    pub allow_storage: bool,
    pub allow_ui: bool,
    pub allow_network: bool,
    #[serde(default)]
    pub allow_editor_overlays: bool,
    #[serde(default)]
    pub allow_linter_diagnostics: bool,
    #[serde(default)]
    pub allow_browser: bool,
    #[serde(default)]
    pub allow_external_files: bool,
    /// Per-domain allow/deny map (domain -> true if allowed, false if denied)
    pub allowed_domains: BTreeMap<String, bool>,
}

impl Default for PluginPermissions {
    fn default() -> Self {
        Self {
            allow_editor_read: true,
            allow_editor_write: false,
            allow_storage: false,
            allow_ui: true,
            allow_network: false,
            allow_editor_overlays: false,
            allow_linter_diagnostics: false,
            allow_browser: false,
            allow_external_files: false,
            allowed_domains: BTreeMap::new(),
        }
    }
}

impl PluginPermissions {
    pub fn is_domain_allowed(&self, host: &str) -> bool {
        if !self.allow_network {
            return false;
        }
        let clean_host = host.trim().to_lowercase();
        if clean_host.is_empty() {
            return false;
        }
        // Explicitly denied exact host takes precedence
        if let Some(&allowed) = self.allowed_domains.get(&clean_host) {
            return allowed;
        }
        if matches!(clean_host.as_str(), "localhost" | "127.0.0.1") {
            return false;
        }
        // Check wildcard domain entries like "*.example.com" or "*"
        for (pattern, &allowed) in &self.allowed_domains {
            if !allowed {
                continue;
            }
            let clean_pat = pattern.trim().to_lowercase();
            if clean_pat == "*" {
                return true;
            }
            if let Some(suffix) = clean_pat.strip_prefix("*.") {
                if clean_host == suffix || clean_host.ends_with(&format!(".{}", suffix)) {
                    return true;
                }
            }
        }
        false
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SuspiciousCharInfo {
    pub ch: char,
    pub char_index: usize,
    pub codepoint_hex: String,
    pub codepoint_dec: u32,
    pub script_name: String,
    pub spoofed_ascii: Option<char>,
    pub spoofed_ascii_hex: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UrlSecurityAnalysis {
    pub raw_url: String,
    pub is_valid_url: bool,
    pub scheme: String,
    pub is_https: bool,
    pub raw_host: String,
    pub parsed_host: String,
    pub has_homograph_or_non_ascii: bool,
    pub is_punycode_idn: bool,
    pub suspicious_chars: Vec<SuspiciousCharInfo>,
    pub character_id_representation: String,
    pub host_character_id_dump: String,
    pub violation_summary: Option<String>,
}

fn identify_homograph_lookalike(ch: char) -> (&'static str, Option<char>) {
    let cp = ch as u32;
    let lookalike = match ch {
        // Cyrillic lowercase & uppercase homographs that mimic Latin letters
        '\u{0430}' => Some('a'), // Cyrillic Small Letter A
        '\u{0410}' => Some('A'), // Cyrillic Capital Letter A
        '\u{0432}' => Some('b'), // Cyrillic Small Letter Ve
        '\u{0412}' => Some('B'), // Cyrillic Capital Letter Ve
        '\u{0441}' => Some('c'), // Cyrillic Small Letter Es
        '\u{0421}' => Some('C'), // Cyrillic Capital Letter Es
        '\u{0435}' => Some('e'), // Cyrillic Small Letter Ie
        '\u{0415}' => Some('E'), // Cyrillic Capital Letter Ie
        '\u{0454}' => Some('e'), // Ukrainian Ie
        '\u{0456}' => Some('i'), // Byelorussian-Ukrainian I
        '\u{0406}' => Some('I'), // Capital Byelorussian-Ukrainian I
        '\u{0458}' => Some('j'), // Cyrillic Small Letter Je
        '\u{0408}' => Some('J'), // Cyrillic Capital Letter Je
        '\u{043A}' => Some('k'), // Cyrillic Small Letter Ka
        '\u{041A}' => Some('K'), // Cyrillic Capital Letter Ka
        '\u{043C}' => Some('m'), // Cyrillic Small Letter Em
        '\u{041C}' => Some('M'), // Cyrillic Capital Letter Em
        '\u{043D}' => Some('h'), // Cyrillic Small Letter En
        '\u{041D}' => Some('H'), // Cyrillic Capital Letter En
        '\u{043E}' => Some('o'), // Cyrillic Small Letter O
        '\u{041E}' => Some('O'), // Cyrillic Capital Letter O
        '\u{0440}' => Some('p'), // Cyrillic Small Letter Er
        '\u{0420}' => Some('P'), // Cyrillic Capital Letter Er
        '\u{0455}' => Some('s'), // Cyrillic Small Letter Dze
        '\u{0405}' => Some('S'), // Cyrillic Capital Letter Dze
        '\u{0442}' => Some('t'), // Cyrillic Small Letter Te
        '\u{0422}' => Some('T'), // Cyrillic Capital Letter Te
        '\u{0443}' => Some('y'), // Cyrillic Small Letter U
        '\u{0423}' => Some('Y'), // Cyrillic Capital Letter U
        '\u{0445}' => Some('x'), // Cyrillic Small Letter Ha
        '\u{0425}' => Some('X'), // Cyrillic Capital Letter Ha
        '\u{04BB}' => Some('h'), // Cyrillic Small Letter Shha
        // Greek homographs that mimic Latin letters
        '\u{03B1}' => Some('a'), // Greek Small Letter Alpha
        '\u{0391}' => Some('A'), // Greek Capital Letter Alpha
        '\u{0392}' => Some('B'), // Greek Capital Letter Beta
        '\u{0395}' => Some('E'), // Greek Capital Letter Epsilon
        '\u{03B5}' => Some('e'), // Greek Small Letter Epsilon
        '\u{0397}' => Some('H'), // Greek Capital Letter Eta
        '\u{0399}' => Some('I'), // Greek Capital Letter Iota
        '\u{03B9}' => Some('i'), // Greek Small Letter Iota
        '\u{039A}' => Some('K'), // Greek Capital Letter Kappa
        '\u{03BA}' => Some('k'), // Greek Small Letter Kappa
        '\u{039C}' => Some('M'), // Greek Capital Letter Mu
        '\u{039D}' => Some('N'), // Greek Capital Letter Nu
        '\u{03BD}' => Some('v'), // Greek Small Letter Nu
        '\u{039F}' => Some('O'), // Greek Capital Letter Omicron
        '\u{03BF}' => Some('o'), // Greek Small Letter Omicron
        '\u{03A1}' => Some('P'), // Greek Capital Letter Rho
        '\u{03C1}' => Some('p'), // Greek Small Letter Rho
        '\u{03A4}' => Some('T'), // Greek Capital Letter Tau
        '\u{03C4}' => Some('t'), // Greek Small Letter Tau
        '\u{03A5}' => Some('Y'), // Greek Capital Letter Upsilon
        '\u{03C5}' => Some('u'), // Greek Small Letter Upsilon
        '\u{03A7}' => Some('X'), // Greek Capital Letter Chi
        '\u{03C7}' => Some('x'), // Greek Small Letter Chi
        '\u{0396}' => Some('Z'), // Greek Capital Letter Zeta
        _ => None,
    };

    let script = match cp {
        0x061C | 0x2000..=0x206F | 0xFEFF => "Zero-Width / BiDi Formatting Control",
        0x0400..=0x052F | 0x2DE0..=0x2DFF | 0xA640..=0xA69F => "Cyrillic",
        0x0370..=0x03FF | 0x1F00..=0x1FFF => "Greek",
        0x0530..=0x058F => "Armenian",
        0x0590..=0x05FF => "Hebrew",
        0x0600..=0x06FF => "Arabic",
        0x13A0..=0x13FF => "Cherokee",
        0x0080..=0x024F => "Latin Extended / Diacritic",
        0xFE00..=0xFE0F | 0xE0100..=0xE01EF => "Variation Selector / GlassWorm Steganography",
        0xE0000..=0xE007F => "Unicode Tag Smuggling",
        0xFDD0..=0xFDEF => "Unicode Noncharacter",
        c if (c & 0xFFFF) >= 0xFFFE => "Unicode Noncharacter",
        0x115F..=0x1160 | 0x3164 | 0xFFA0 | 0x180E | 0x17B4..=0x17B5 => {
            "Invisible Format / Filler Control"
        }
        0xFF00..=0xFFEF => "Fullwidth / Halfwidth Form",
        0x0000..=0x0020 | 0x007F => "Control / Whitespace Character",
        _ => "Non-ASCII Unicode",
    };

    (script, lookalike)
}

/// Converts a URL or hostname into an explicit Character-ID representation
/// where non-ASCII / deceptive characters are replaced by their Unicode codepoint IDs,
/// alongside a per-character codepoint breakdown.
pub fn format_link_as_character_ids(raw_url: &str) -> String {
    let mut out = String::with_capacity(raw_url.len() + 32);
    for ch in raw_url.chars() {
        if ch.is_ascii_graphic() {
            out.push(ch);
        } else {
            let (script, lookalike) = identify_homograph_lookalike(ch);
            if let Some(ascii_eq) = lookalike {
                out.push_str(&format!(
                    "[CHAR_ID:U+{:04X} ({} lookalike for ASCII '{}' U+{:04X})]",
                    ch as u32, script, ascii_eq, ascii_eq as u32
                ));
            } else {
                out.push_str(&format!("[CHAR_ID:U+{:04X} ({})]", ch as u32, script));
            }
        }
    }
    out
}

fn extract_raw_host_and_scheme(raw_url: &str) -> (String, String) {
    let trimmed = raw_url.trim();
    let (scheme, after_scheme) = if let Some(idx) = trimmed.find("://") {
        (trimmed[..idx].to_lowercase(), &trimmed[idx + 3..])
    } else if let Some(idx) = trimmed.find(':') {
        let candidate = &trimmed[..idx];
        if candidate.chars().all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '-' || c == '.') {
            (candidate.to_lowercase(), &trimmed[idx + 1..])
        } else {
            (String::new(), trimmed)
        }
    } else {
        (String::new(), trimmed)
    };

    let authority = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = if host_port.starts_with('[') {
        host_port.to_string()
    } else {
        host_port.split(':').next().unwrap_or(host_port).to_string()
    };

    (scheme, host)
}

pub fn analyze_url_security(raw_url: &str) -> UrlSecurityAnalysis {
    let trimmed = raw_url.trim();
    let (raw_scheme, raw_host) = extract_raw_host_and_scheme(trimmed);

    let mut suspicious_chars = Vec::new();
    for (idx, ch) in trimmed.chars().enumerate() {
        if !ch.is_ascii_graphic() {
            let (script_name, spoofed_ascii) = identify_homograph_lookalike(ch);
            suspicious_chars.push(SuspiciousCharInfo {
                ch,
                char_index: idx,
                codepoint_hex: format!("U+{:04X}", ch as u32),
                codepoint_dec: ch as u32,
                script_name: script_name.to_string(),
                spoofed_ascii,
                spoofed_ascii_hex: spoofed_ascii.map(|a| format!("U+{:04X}", a as u32)),
            });
        }
    }

    let parsed_opt = url::Url::parse(trimmed).ok();
    let is_valid_url = parsed_opt.is_some() && !raw_scheme.is_empty();
    let scheme = if !raw_scheme.is_empty() {
        raw_scheme
    } else {
        parsed_opt
            .as_ref()
            .map(|u| u.scheme().to_lowercase())
            .unwrap_or_default()
    };
    let is_https = scheme == "https";
    let parsed_host = parsed_opt
        .as_ref()
        .and_then(|u| u.host_str())
        .unwrap_or("")
        .to_lowercase();

    let is_punycode_idn = raw_host
        .split('.')
        .any(|label| label.to_ascii_lowercase().starts_with("xn--"))
        || parsed_host
            .split('.')
            .any(|label| label.to_ascii_lowercase().starts_with("xn--"));

    let has_homograph_or_non_ascii = !suspicious_chars.is_empty() || is_punycode_idn;
    let character_id_representation = format_link_as_character_ids(trimmed);

    let host_target = if !raw_host.is_empty() {
        &raw_host
    } else {
        &parsed_host
    };
    let host_character_id_dump = host_target
        .chars()
        .map(|c| {
            if c.is_ascii_graphic() {
                format!("'{}'(U+{:04X})", c, c as u32)
            } else {
                let (script, lookalike) = identify_homograph_lookalike(c);
                if let Some(la) = lookalike {
                    format!(
                        "[SPOOFED:U+{:04X} {}!='{}'(U+{:04X})]",
                        c as u32, script, la, la as u32
                    )
                } else {
                    format!("[NON_ASCII:U+{:04X} {}]", c as u32, script)
                }
            }
        })
        .collect::<Vec<_>>()
        .join(" ");

    let violation_summary = if !suspicious_chars.is_empty() {
        let details = suspicious_chars
            .iter()
            .map(|sc| {
                if let (Some(ascii_ch), Some(ascii_hex)) =
                    (sc.spoofed_ascii, sc.spoofed_ascii_hex.as_ref())
                {
                    format!(
                        "Character ID {} (decimal {}, {} script) disguising as ASCII '{}' ({}) at position {}",
                        sc.codepoint_hex, sc.codepoint_dec, sc.script_name, ascii_ch, ascii_hex, sc.char_index
                    )
                } else {
                    format!(
                        "Character ID {} (decimal {}, {} script) at position {}",
                        sc.codepoint_hex, sc.codepoint_dec, sc.script_name, sc.char_index
                    )
                }
            })
            .collect::<Vec<_>>()
            .join("; ");

        Some(format!(
            "Deceptive Homograph / Spoofed Link Detected! Instead of rendering the misleading link text, Ensemble invoked its raw Character IDs:\n  Link Character-ID View: {}\n  Host Character-ID Map: {}\n  Detected Spoofed Character(s): {}\n\nThis is strictly not allowed in Ensemble as it is an attempt to misguide users into connecting to a spoofed or malicious service.",
            character_id_representation, host_character_id_dump, details
        ))
    } else if is_punycode_idn {
        Some(format!(
            "Deceptive IDN Punycode Homograph Link Detected! Host '{}' (Link Character-ID View: {}) uses Punycode ('xn--') internationalized domain encoding. This is not allowed in Ensemble as it is an attempt to misguide users with lookalike characters.",
            parsed_host, character_id_representation
        ))
    } else if is_valid_url && !is_https
        && !(scheme == "http" && ensemble_core::is_exact_loopback_url(trimmed, &parsed_host))
    {
        Some(format!(
            "Non-HTTPS communication attempted via '{}://' ('{}'). Only approved localhost and 127.0.0.1 requests may use HTTP by default.",
            scheme, character_id_representation
        ))
    } else {
        None
    };

    UrlSecurityAnalysis {
        raw_url: trimmed.to_string(),
        is_valid_url,
        scheme,
        is_https,
        raw_host,
        parsed_host,
        has_homograph_or_non_ascii,
        is_punycode_idn,
        suspicious_chars,
        character_id_representation,
        host_character_id_dump,
        violation_summary,
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PluginScanReport {
    pub uses_editor_read: bool,
    pub uses_editor_write: bool,
    pub uses_storage: bool,
    pub uses_ui: bool,
    pub uses_network: bool,
    #[serde(default)]
    pub uses_editor_overlays: bool,
    #[serde(default)]
    pub uses_linter_diagnostics: bool,
    #[serde(default)]
    pub uses_browser: bool,
    #[serde(default)]
    pub uses_clipboard_read: bool,
    #[serde(default)]
    pub uses_external_files: bool,
    #[serde(default)]
    pub uses_vfs: bool,
    pub detected_urls: Vec<String>,
    pub detected_domains: Vec<String>,
    pub url_security_findings: Vec<UrlSecurityAnalysis>,
    #[serde(default)]
    pub unicode_smuggling_findings: Vec<UnicodeSmugglingFinding>,
}

pub const LOCAL_SERVICE_WARNING: &str = "Check which program listens on the local port. It could act as a proxy and forward your writing elsewhere. Leave access off unless you trust both the plugin and that program.";

impl PluginScanReport {
    pub fn has_local_host(&self) -> bool {
        self.detected_domains.iter().any(|h| matches!(h.as_str(), "localhost" | "127.0.0.1"))
    }
}

fn analyze_browser_url(raw: &str) -> UrlSecurityAnalysis {
    let mut analysis = analyze_url_security(raw);
    if analysis.scheme == "http" && analysis.violation_summary.is_none() {
        analysis.violation_summary = Some("The plugin browser requires HTTPS by default, including for local pages.".into());
    }
    analysis
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PluginStaticSecurityAudit {
    pub sha256_hex: String,
    pub byte_size: usize,
    pub line_count: usize,
    pub syntax_valid: bool,
    pub syntax_error: Option<String>,
    pub scan_report: PluginScanReport,
    pub detected_apis: Vec<String>,
    pub uses_multi_chapter_read: bool,
    pub uses_work_skin_write: bool,
    pub uses_http_get: bool,
    pub uses_http_post: bool,
    pub uses_http_inspect: bool,
    pub uses_dynamic_urls: bool,
    pub uses_plugin_ipc: bool,
    #[serde(default)]
    pub uses_editor_overlays: bool,
    #[serde(default)]
    pub uses_linter_diagnostics: bool,
    #[serde(default)]
    pub uses_browser: bool,
    #[serde(default)]
    pub uses_clipboard_read: bool,
    #[serde(default)]
    pub uses_external_files: bool,
    #[serde(default)]
    pub uses_vfs: bool,
    pub runs_on_chapter_change: bool,
    pub runs_top_level_code: bool,
    pub toolbar_hooks: Vec<String>,
    pub context_menu_hooks: Vec<String>,
    pub risk_level: String,
    pub risk_reasons: Vec<String>,
    pub recommended_permissions: PluginPermissions,
}

#[derive(Default)]
struct AuditWalkContext {
    detected_apis: BTreeSet<String>,
    uses_editor_read: bool,
    uses_multi_chapter_read: bool,
    uses_editor_write: bool,
    uses_work_skin_write: bool,
    uses_storage: bool,
    uses_ui: bool,
    uses_editor_overlays: bool,
    uses_linter_diagnostics: bool,
    uses_browser: bool,
    uses_clipboard_read: bool,
    uses_external_files: bool,
    uses_vfs: bool,
    uses_http_get: bool,
    uses_http_post: bool,
    uses_http_inspect: bool,
    uses_dynamic_urls: bool,
    uses_plugin_ipc: bool,
    browser_literal_urls: Vec<String>,
    runs_on_chapter_change: bool,
    runs_top_level_code: bool,
    toolbar_hooks: Vec<String>,
    context_menu_hooks: Vec<String>,
}

fn push_unique_hook(list: &mut Vec<String>, label: String) {
    let trimmed = label.trim().to_string();
    if !trimmed.is_empty() && !list.contains(&trimmed) {
        list.push(trimmed);
    }
}

fn walk_ast_for_audit(node: &AstNode, ctx: &mut AuditWalkContext) {
    match node {
        AstNode::Program { statements, .. } => {
            for stmt in statements {
                if !matches!(stmt, AstNode::FuncDef(_)) {
                    ctx.runs_top_level_code = true;
                }
                walk_ast_for_audit(stmt, ctx);
            }
        }
        AstNode::Block(block) => {
            for stmt in &block.statements {
                walk_ast_for_audit(stmt, ctx);
            }
        }
        AstNode::FuncDef(fn_node) => {
            for dec in &fn_node.decorators {
                match dec.name.as_str() {
                    "on_chapter_change" => ctx.runs_on_chapter_change = true,
                    "on_message" => ctx.uses_plugin_ipc = true,
                    "on_toolbar_click" => {
                        let label = match dec.arguments.first() {
                            Some(AstNode::StringExpr { value, .. }) if !value.trim().is_empty() => {
                                value.clone()
                            }
                            _ => fn_node.name.clone(),
                        };
                        push_unique_hook(&mut ctx.toolbar_hooks, label);
                    }
                    "on_context_menu" => {
                        let label = match dec.arguments.first() {
                            Some(AstNode::StringExpr { value, .. }) if !value.trim().is_empty() => {
                                value.clone()
                            }
                            _ => fn_node.name.clone(),
                        };
                        push_unique_hook(&mut ctx.context_menu_hooks, label);
                    }
                    _ => {}
                }
                for arg in &dec.arguments {
                    walk_ast_for_audit(arg, ctx);
                }
            }
            for stmt in &fn_node.body.statements {
                walk_ast_for_audit(stmt, ctx);
            }
        }
        AstNode::IfStmt {
            branches,
            else_branch,
            ..
        } => {
            for (cond, block) in branches {
                walk_ast_for_audit(cond, ctx);
                for stmt in &block.statements {
                    walk_ast_for_audit(stmt, ctx);
                }
            }
            if let Some(block) = else_branch {
                for stmt in &block.statements {
                    walk_ast_for_audit(stmt, ctx);
                }
            }
        }
        AstNode::ForStmt { iterable, body, .. } => {
            walk_ast_for_audit(iterable, ctx);
            for stmt in &body.statements {
                walk_ast_for_audit(stmt, ctx);
            }
        }
        AstNode::WhileStmt {
            condition, body, ..
        } => {
            walk_ast_for_audit(condition, ctx);
            for stmt in &body.statements {
                walk_ast_for_audit(stmt, ctx);
            }
        }
        AstNode::ReturnStmt { value, .. } => {
            if let Some(expr) = value {
                walk_ast_for_audit(expr, ctx);
            }
        }
        AstNode::BreakStmt { .. } | AstNode::ContinueStmt { .. } | AstNode::PassStmt { .. } => {}
        AstNode::AssignStmt { value, .. } => {
            walk_ast_for_audit(value, ctx);
        }
        AstNode::SubscriptAssignStmt {
            target,
            index,
            value,
            ..
        } => {
            walk_ast_for_audit(target, ctx);
            walk_ast_for_audit(index, ctx);
            walk_ast_for_audit(value, ctx);
        }
        AstNode::MemberAssignStmt { target, value, .. } => {
            walk_ast_for_audit(target, ctx);
            walk_ast_for_audit(value, ctx);
        }
        AstNode::ExprStmt { expr, .. } => {
            walk_ast_for_audit(expr, ctx);
        }
        AstNode::BinaryExpr { left, right, .. } => {
            walk_ast_for_audit(left, ctx);
            walk_ast_for_audit(right, ctx);
        }
        AstNode::UnaryExpr { expr, .. } => {
            walk_ast_for_audit(expr, ctx);
        }
        AstNode::CallExpr {
            callee, arguments, ..
        } => {
            if let AstNode::MemberExpr { target, member, .. } = callee.as_ref() {
                if let AstNode::IdentifierExpr { name: ns, .. } = target.as_ref() {
                    if matches!(
                        ns.as_str(),
                        "editor"
                            | "storage"
                            | "status"
                            | "plugins"
                            | "ui"
                            | "http"
                            | "linter"
                            | "browser"
                            | "clipboard"
                            | "files"
                    ) {
                        ctx.detected_apis.insert(format!("{}.{}", ns, member));
                    }

                    match ns.as_str() {
                        "editor" => {
                            if matches!(
                                member.as_str(),
                                "add_overlay" | "remove_overlay" | "clear_overlays"
                            ) {
                                ctx.uses_editor_overlays = true;
                            } else if member == "get_clipboard" {
                                ctx.uses_clipboard_read = true;
                            } else if matches!(
                                member.as_str(),
                                "get_chapter_count"
                                    | "get_chapter_info"
                                    | "get_all_chapters"
                                    | "get_chapter"
                            ) {
                                ctx.uses_multi_chapter_read = true;
                                ctx.uses_editor_read = true;
                            } else if member == "set_work_skin_css" {
                                ctx.uses_work_skin_write = true;
                                ctx.uses_editor_write = true;
                            } else if member.starts_with("get_") {
                                ctx.uses_editor_read = true;
                            } else if member.starts_with("set_")
                                || member.starts_with("insert_")
                                || member == "replace_selection"
                            {
                                ctx.uses_editor_write = true;
                            }
                        }
                        "linter" => {
                            if matches!(
                                member.as_str(),
                                "report_error"
                                    | "report_warning"
                                    | "add_diagnostic"
                                    | "clear_diagnostics"
                            ) {
                                ctx.uses_linter_diagnostics = true;
                            }
                        }
                        "browser" => {
                            if member == "open" {
                                ctx.uses_browser = true;
                                if let Some(AstNode::StringExpr { value, .. }) = arguments.first() {
                                    let trimmed = value.trim();
                                    if !trimmed.is_empty()
                                        && !ctx.browser_literal_urls.iter().any(|u| u == trimmed)
                                    {
                                        ctx.browser_literal_urls.push(trimmed.to_string());
                                    }
                                } else {
                                    ctx.uses_dynamic_urls = true;
                                }
                            } else if member == "close" {
                                ctx.uses_browser = true;
                            }
                        }
                        "clipboard" => {
                            if matches!(member.as_str(), "read" | "get_text") {
                                ctx.uses_clipboard_read = true;
                            }
                        }
                        "storage" => ctx.uses_storage = true,
                        "files" => {
                            ctx.uses_vfs = true;
                            if let Some(AstNode::StringExpr { value, .. }) = arguments.first() {
                                if value.trim().starts_with("/picked") {
                                    ctx.uses_external_files = true;
                                }
                            }
                            if let Some(AstNode::StringExpr { value, .. }) = arguments.get(1) {
                                if value.trim().starts_with("/picked") {
                                    ctx.uses_external_files = true;
                                }
                            }
                            if member == "list"
                                && arguments.is_empty()
                                && ctx.uses_external_files
                            {
                                ctx.uses_external_files = true;
                            }
                        }
                        "ui" => {
                            ctx.uses_ui = true;
                            if member == "register_context_menu" {
                                if let Some(AstNode::StringExpr { value, .. }) = arguments.first() {
                                    push_unique_hook(&mut ctx.context_menu_hooks, value.clone());
                                }
                            } else if member == "add_file_picker" {
                                ctx.uses_external_files = true;
                                ctx.uses_vfs = true;
                            }
                        }
                        "plugins" => {
                            if member == "send_message" {
                                ctx.uses_plugin_ipc = true;
                            }
                        }
                        "http" => match member.as_str() {
                            "get" => {
                                ctx.uses_http_get = true;
                                if !matches!(arguments.first(), Some(AstNode::StringExpr { .. })) {
                                    ctx.uses_dynamic_urls = true;
                                }
                            }
                            "post" => {
                                ctx.uses_http_post = true;
                                if !matches!(arguments.first(), Some(AstNode::StringExpr { .. })) {
                                    ctx.uses_dynamic_urls = true;
                                }
                            }
                            "inspect_link" => ctx.uses_http_inspect = true,
                            _ => {}
                        },
                        _ => {}
                    }
                }
            }
            walk_ast_for_audit(callee, ctx);
            for arg in arguments {
                walk_ast_for_audit(arg, ctx);
            }
        }
        AstNode::SubscriptExpr { target, index, .. } => {
            walk_ast_for_audit(target, ctx);
            walk_ast_for_audit(index, ctx);
        }
        AstNode::MemberExpr { target, .. } => {
            walk_ast_for_audit(target, ctx);
        }
        AstNode::ListExpr { elements, .. } => {
            for elem in elements {
                walk_ast_for_audit(elem, ctx);
            }
        }
        AstNode::DictExpr { entries, .. } => {
            for (k, v) in entries {
                walk_ast_for_audit(k, ctx);
                walk_ast_for_audit(v, ctx);
            }
        }
        AstNode::IdentifierExpr { .. }
        | AstNode::NumberExpr { .. }
        | AstNode::StringExpr { .. }
        | AstNode::BooleanExpr { .. }
        | AstNode::NoneExpr { .. } => {}
    }
}

pub struct PluginScanner;

impl PluginScanner {
    pub fn scan_script(source_code: &str) -> PluginScanReport {
        static URL_RE: Lazy<Regex> =
            Lazy::new(|| Regex::new(r#"(?i)[a-z][a-z0-9+.-]*://[^\s"'<>()]+"#).unwrap());
        static HTTP_CALL_RE: Lazy<Regex> = Lazy::new(|| {
            Regex::new(r#"http\.(?:get|post|inspect_link)\s*\(\s*["']([^"']+)["']"#).unwrap()
        });
        static BROWSER_CALL_RE: Lazy<Regex> = Lazy::new(|| {
            Regex::new(r#"browser\.open\s*\(\s*["']([^"']+)["']"#).unwrap()
        });
        static DOMAIN_RE: Lazy<Regex> = Lazy::new(|| {
            Regex::new(
                r#"\b(?:[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?\.)+(?:com|org|net|io|dev|app|edu|gov|co|me|info|ai|xyz|gg|tv|cc|uk|jp|de|fr|ru|cn|au|ca|br|in)\b"#,
            )
            .unwrap()
        });

        let mut report = PluginScanReport::default();

        // 1. Editor read / write detection
        if source_code.contains("editor.get_html")
            || source_code.contains("editor.get_plain_text")
            || source_code.contains("editor.get_selection")
            || source_code.contains("editor.get_chapter_title")
            || source_code.contains("editor.get_chapter_count")
            || source_code.contains("editor.get_chapter_info")
            || source_code.contains("editor.get_work_skin_css")
            || source_code.contains("editor.get_word_count")
            || source_code.contains("editor.get_chapter_text")
            || source_code.contains("editor.get_all_chapters")
            || source_code.contains("editor.get_chapter")
        {
            report.uses_editor_read = true;
        }

        if source_code.contains("editor.set_html")
            || source_code.contains("editor.insert_html")
            || source_code.contains("editor.replace_selection")
            || source_code.contains("editor.set_work_skin_css")
            || source_code.contains("editor.set_chapter_title")
            || source_code.contains("editor.insert_text")
            || source_code.contains("editor.set_chapter_text")
        {
            report.uses_editor_write = true;
        }

        // 2. Storage detection
        if source_code.contains("storage.") {
            report.uses_storage = true;
        }

        // 3. UI window / compositing detection
        if source_code.contains("ui.") {
            report.uses_ui = true;
        }

        // 3b. Read-only editor overlays detection
        if source_code.contains("editor.add_overlay")
            || source_code.contains("editor.remove_overlay")
            || source_code.contains("editor.clear_overlays")
        {
            report.uses_editor_overlays = true;
        }

        // 3c. Linter diagnostics detection
        if source_code.contains("linter.report_error")
            || source_code.contains("linter.report_warning")
            || source_code.contains("linter.add_diagnostic")
            || source_code.contains("linter.clear_diagnostics")
        {
            report.uses_linter_diagnostics = true;
        }

        // 3d. Sandboxed browser detection
        if source_code.contains("browser.open") || source_code.contains("browser.close") {
            report.uses_browser = true;
            report.uses_network = true;
        }

        // 3e. Clipboard read detection
        if source_code.contains("clipboard.read")
            || source_code.contains("clipboard.get_text")
            || source_code.contains("editor.get_clipboard")
        {
            report.uses_clipboard_read = true;
        }

        // 3f. Sandboxed pseudo-FS and external file picker detection
        if source_code.contains("files.") {
            report.uses_vfs = true;
        }
        if source_code.contains("ui.add_file_picker") || source_code.contains("\"/picked") || source_code.contains("'/picked") {
            report.uses_external_files = true;
            report.uses_vfs = true;
        }

        // 4. Network & URL / Domain detection
        if source_code.contains("http.") {
            report.uses_network = true;
        }

        let mut candidate_urls = Vec::new();
        for m in URL_RE.find_iter(source_code) {
            let mut url_str = m.as_str().to_string();
            while url_str.ends_with(['.', ',', ';', ')', ']', '\'', '"']) {
                url_str.pop();
            }
            if !url_str.is_empty() && !candidate_urls.contains(&url_str) {
                candidate_urls.push(url_str);
            }
        }
        for caps in HTTP_CALL_RE.captures_iter(source_code) {
            if let Some(m) = caps.get(1) {
                let target = m.as_str().trim().to_string();
                if !target.is_empty() && !candidate_urls.contains(&target) {
                    candidate_urls.push(target);
                }
            }
        }
        let mut browser_urls = std::collections::HashSet::new();
        for caps in BROWSER_CALL_RE.captures_iter(source_code) {
            if let Some(m) = caps.get(1) {
                browser_urls.insert(m.as_str().trim());
                let target = m.as_str().trim().to_string();
                if !target.is_empty() && !candidate_urls.contains(&target) {
                    candidate_urls.push(target);
                }
            }
        }

        for url_str in candidate_urls {
            if !report.detected_urls.contains(&url_str) {
                report.detected_urls.push(url_str.clone());
            }
            let analysis = if browser_urls.contains(url_str.as_str()) {
                analyze_browser_url(&url_str)
            } else {
                analyze_url_security(&url_str)
            };
            if !analysis.raw_host.is_empty() && !analysis.has_homograph_or_non_ascii {
                let host_lower = analysis.raw_host.to_lowercase();
                if !report.detected_domains.contains(&host_lower) {
                    report.detected_domains.push(host_lower);
                }
            }
            report.uses_network = true;
            report.url_security_findings.push(analysis);
        }

        // Scan for domain-like patterns inside strings if http.* is used
        if report.uses_network {
            for m in DOMAIN_RE.find_iter(source_code) {
                let d = m.as_str().to_lowercase();
                if d != "editor.get"
                    && d != "storage.get"
                    && d != "http.get"
                    && d != "http.post"
                    && d != "http.encode_component"
                    && d != "http.inspect_link"
                    && d != "json.parse"
                    && d != "json.try_parse"
                    && d != "json.stringify"
                    && !d.ends_with(".er")
                    && !report.detected_domains.contains(&d)
                {
                    report.detected_domains.push(d);
                }
            }
        }

        report.unicode_smuggling_findings = scan_strict_invisible_unicode(source_code);
        report.detected_domains.sort();
        report
    }

    pub fn audit_script(source_code: &str) -> PluginStaticSecurityAudit {
        let digest = Sha256::digest(source_code.as_bytes());
        let sha256_hex: String = digest.iter().map(|b| format!("{:02x}", b)).collect();
        let byte_size = source_code.len();
        let line_count = source_code.lines().count();

        let mut scan_report = Self::scan_script(source_code);
        let mut ctx = AuditWalkContext::default();
        let mut syntax_valid = true;
        let mut syntax_error = None;

        let parse_res = (|| -> Result<AstNode, String> {
            let mut lexer = ScriptLexer::new(source_code);
            let tokens = lexer.tokenize().map_err(|e| e.to_string())?;
            let mut parser = ScriptParser::new(tokens);
            parser.parse_program().map_err(|e| e.to_string())
        })();

        match parse_res {
            Ok(ast) => {
                walk_ast_for_audit(&ast, &mut ctx);
            }
            Err(err) => {
                syntax_valid = false;
                syntax_error = Some(err);
            }
        }

        if ctx.uses_editor_read {
            scan_report.uses_editor_read = true;
        }
        if ctx.uses_editor_write {
            scan_report.uses_editor_write = true;
        }
        if ctx.uses_storage {
            scan_report.uses_storage = true;
        }
        if ctx.uses_ui {
            scan_report.uses_ui = true;
        }
        if ctx.uses_editor_overlays {
            scan_report.uses_editor_overlays = true;
        }
        if ctx.uses_linter_diagnostics {
            scan_report.uses_linter_diagnostics = true;
        }
        if ctx.uses_browser {
            scan_report.uses_browser = true;
            scan_report.uses_network = true;
        }
        if ctx.uses_clipboard_read {
            scan_report.uses_clipboard_read = true;
        }
        if ctx.uses_external_files {
            scan_report.uses_external_files = true;
        }
        if ctx.uses_vfs {
            scan_report.uses_vfs = true;
        }
        if ctx.uses_http_get || ctx.uses_http_post {
            scan_report.uses_network = true;
        }
        for url_str in &ctx.browser_literal_urls {
            if !scan_report.detected_urls.contains(url_str) {
                scan_report.detected_urls.push(url_str.clone());
                let analysis = analyze_browser_url(url_str);
                if !analysis.raw_host.is_empty() && !analysis.has_homograph_or_non_ascii {
                    let host_lower = analysis.raw_host.to_lowercase();
                    if !scan_report.detected_domains.contains(&host_lower) {
                        scan_report.detected_domains.push(host_lower);
                    }
                }
                scan_report.url_security_findings.push(analysis);
            }
        }
        scan_report.detected_domains.sort();

        let has_url_violation = scan_report
            .url_security_findings
            .iter()
            .any(|f| f.violation_summary.is_some());
        let has_unicode_smuggling = !scan_report.unicode_smuggling_findings.is_empty();
        let requests_outbound_http = ctx.uses_http_get || ctx.uses_http_post;

        let mut risk_reasons = Vec::new();
        if has_unicode_smuggling {
            let summary_parts: Vec<String> = scan_report
                .unicode_smuggling_findings
                .iter()
                .take(4)
                .map(|f| {
                    format!(
                        "{} (line {}, {})",
                        f.code,
                        f.line,
                        f.sample_codepoints.join(", ")
                    )
                })
                .collect();
            risk_reasons.push(format!(
                "Contains hidden Unicode smuggling characters (GlassWorm / Trojan Source risk): {}. Plugin is quarantined and blocked from loading.",
                summary_parts.join("; ")
            ));
        }
        if scan_report.has_local_host() {
            risk_reasons.push(LOCAL_SERVICE_WARNING.to_string());
        }
        if !syntax_valid {
            risk_reasons.push("Script has syntax errors and cannot be loaded safely.".to_string());
        }
        if has_url_violation {
            risk_reasons.push(
                "Contains non-HTTPS or deceptive Unicode/IDN links that the sandbox blocks."
                    .to_string(),
            );
        }
        if scan_report.uses_clipboard_read {
            risk_reasons.push(
                "Attempts to read clipboard data; Ensemble blocks OS clipboard reads and returns null unless you explicitly supply text."
                    .to_string(),
            );
        }
        if scan_report.uses_browser {
            risk_reasons.push(
                "Requests the sandboxed browser pane; browser access is off by default, HTTPS-only, and enforces no redirects."
                    .to_string(),
            );
        }
        if scan_report.uses_external_files {
            risk_reasons.push(
                "Requests user-picked files from outside Ensemble's boundary. Access is off by default; selected files are copied into an isolated virtual pseudo-FS (/picked/, /storage/, /project/) so host folder paths are never exposed."
                    .to_string(),
            );
        } else if scan_report.uses_vfs {
            risk_reasons.push(
                "Uses the isolated virtual pseudo-FS (files.*) scoped strictly to virtual paths under /picked/, /storage/, and /project/."
                    .to_string(),
            );
        }
        if scan_report.uses_editor_read && ctx.uses_http_post {
            risk_reasons.push(
                "Can read chapter content and send outbound HTTP POST requests.".to_string(),
            );
        }
        if ctx.uses_dynamic_urls {
            risk_reasons.push(
                "Builds URLs at runtime. Each destination still needs permission."
                    .to_string(),
            );
        }
        if requests_outbound_http {
            risk_reasons.push(
                "Contains http.get or http.post calls; network access stays disabled unless you enable it."
                    .to_string(),
            );
        }
        if ctx.uses_multi_chapter_read {
            risk_reasons.push(
                "Reads across multiple chapters in your project, not just the active chapter."
                    .to_string(),
            );
        }
        if ctx.uses_work_skin_write {
            risk_reasons.push("Can modify your project's #workskin CSS.".to_string());
        }
        if scan_report.uses_editor_write && !ctx.uses_work_skin_write {
            risk_reasons.push("Can modify chapter HTML or chapter titles.".to_string());
        }
        if scan_report.uses_editor_overlays {
            risk_reasons.push(
                "Can display read-only highlight, badge, or callout overlays over editor prose without modifying your manuscript."
                    .to_string(),
            );
        }
        if scan_report.uses_linter_diagnostics {
            risk_reasons.push(
                "Can report read-only error or warning diagnostics in the linter panel.".to_string(),
            );
        }
        if ctx.runs_on_chapter_change {
            risk_reasons.push(
                "Registers an @on_chapter_change hook that runs automatically when switching chapters."
                    .to_string(),
            );
        }
        if ctx.uses_plugin_ipc {
            risk_reasons.push("Exchanges messages with other installed plugins.".to_string());
        }

        let risk_level = if !syntax_valid
            || has_url_violation
            || has_unicode_smuggling
            || (scan_report.uses_editor_read && ctx.uses_http_post)
            || (scan_report.uses_external_files && ctx.uses_http_post)
            || (scan_report.uses_clipboard_read
                && (requests_outbound_http || scan_report.uses_browser))
        {
            "alert".to_string()
        } else if requests_outbound_http
            || scan_report.uses_browser
            || scan_report.uses_external_files
            || scan_report.uses_clipboard_read
            || scan_report.uses_editor_write
            || ctx.uses_multi_chapter_read
            || ctx.uses_work_skin_write
            || ctx.runs_on_chapter_change
            || ctx.uses_plugin_ipc
            || ctx.uses_dynamic_urls
        {
            "elevated".to_string()
        } else {
            "standard".to_string()
        };

        let mut allowed_domains = BTreeMap::new();
        for domain in &scan_report.detected_domains {
            allowed_domains.insert(domain.clone(), false);
        }

        let recommended_permissions = PluginPermissions {
            allow_editor_read: scan_report.uses_editor_read,
            allow_editor_write: scan_report.uses_editor_write,
            allow_storage: scan_report.uses_storage,
            allow_ui: scan_report.uses_ui
                || !ctx.toolbar_hooks.is_empty()
                || !ctx.context_menu_hooks.is_empty(),
            allow_network: false,
            allow_editor_overlays: scan_report.uses_editor_overlays,
            allow_linter_diagnostics: scan_report.uses_linter_diagnostics,
            allow_browser: false,
            allow_external_files: false,
            allowed_domains,
        };

        let uses_editor_overlays = scan_report.uses_editor_overlays;
        let uses_linter_diagnostics = scan_report.uses_linter_diagnostics;
        let uses_browser = scan_report.uses_browser;
        let uses_clipboard_read = scan_report.uses_clipboard_read;
        let uses_external_files = scan_report.uses_external_files;
        let uses_vfs = scan_report.uses_vfs;

        PluginStaticSecurityAudit {
            sha256_hex,
            byte_size,
            line_count,
            syntax_valid,
            syntax_error,
            scan_report,
            detected_apis: ctx.detected_apis.into_iter().collect(),
            uses_multi_chapter_read: ctx.uses_multi_chapter_read,
            uses_work_skin_write: ctx.uses_work_skin_write,
            uses_http_get: ctx.uses_http_get,
            uses_http_post: ctx.uses_http_post,
            uses_http_inspect: ctx.uses_http_inspect,
            uses_dynamic_urls: ctx.uses_dynamic_urls,
            uses_plugin_ipc: ctx.uses_plugin_ipc,
            uses_editor_overlays,
            uses_linter_diagnostics,
            uses_browser,
            uses_clipboard_read,
            uses_external_files,
            uses_vfs,
            runs_on_chapter_change: ctx.runs_on_chapter_change,
            runs_top_level_code: ctx.runs_top_level_code,
            toolbar_hooks: ctx.toolbar_hooks,
            context_menu_hooks: ctx.context_menu_hooks,
            risk_level,
            risk_reasons,
            recommended_permissions,
        }
    }
}

