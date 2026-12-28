use crate::error::{AppError, AppResult};
use crate::path_guard::validate_plugin_file_path;
use crate::state::{AppState, PluginWidgetDescriptor, PluginWindowDescriptor};
use ensemble_core::AppPaths;
use ensemble_plugin_engine::{
    analyze_url_security, parse_virtual_path, sanitize_vfs_filename, ChapterSummary,
    PluginActionType, PluginDiagnosticDescriptor, PluginHostContext, PluginManager,
    PluginMetadata, PluginOverlayDescriptor, PluginPendingAction, PluginPermissions,
    PluginScanner, PluginStaticSecurityAudit, PluginVfsEntry, PluginVfsStore, VfsMount,
    MAX_VFS_FILE_BYTES, MAX_VFS_TOTAL_BYTES,
};
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::{DialogExt, FilePath};

const DEFAULT_MARKETPLACE_REPO_URL: &str =
    "https://mizproject.bluepearl394.workers.dev/repository/tree.json";
const MAX_PLUGIN_OVERLAYS_PER_PLUGIN: usize = 100;
const MAX_PLUGIN_DIAGNOSTICS_PER_PLUGIN: usize = 100;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginPermissionScopeDto {
    pub label: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginToolbarActionDto {
    pub label: String,
    pub func_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginPermissionsDto {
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
    pub allowed_domains: BTreeMap<String, bool>,
}

impl From<PluginPermissions> for PluginPermissionsDto {
    fn from(p: PluginPermissions) -> Self {
        Self {
            allow_editor_read: p.allow_editor_read,
            allow_editor_write: p.allow_editor_write,
            allow_storage: p.allow_storage,
            allow_ui: p.allow_ui,
            allow_network: p.allow_network,
            allow_editor_overlays: p.allow_editor_overlays,
            allow_linter_diagnostics: p.allow_linter_diagnostics,
            allow_browser: p.allow_browser,
            allow_external_files: p.allow_external_files,
            allowed_domains: p.allowed_domains,
        }
    }
}

impl From<PluginPermissionsDto> for PluginPermissions {
    fn from(dto: PluginPermissionsDto) -> Self {
        let mut domains = BTreeMap::new();
        for (k, v) in dto.allowed_domains {
            let clean = k.trim().to_lowercase();
            if !clean.is_empty() {
                domains.insert(clean, v);
            }
        }
        Self {
            allow_editor_read: dto.allow_editor_read,
            allow_editor_write: dto.allow_editor_write,
            allow_storage: dto.allow_storage,
            allow_ui: dto.allow_ui,
            allow_network: dto.allow_network,
            allow_editor_overlays: dto.allow_editor_overlays,
            allow_linter_diagnostics: dto.allow_linter_diagnostics,
            allow_browser: dto.allow_browser,
            allow_external_files: dto.allow_external_files,
            allowed_domains: domains,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginUrlFindingDto {
    pub raw_url: String,
    pub scheme: String,
    pub is_https: bool,
    pub host: String,
    pub has_homograph_or_non_ascii: bool,
    pub is_punycode_idn: bool,
    pub character_id_representation: String,
    pub violation_summary: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginCapabilityItemDto {
    pub id: String,
    pub title: String,
    pub detail: String,
    pub icon: String,
    pub severity: String,
    pub permission_key: Option<String>,
    pub apis: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginSecurityReviewDto {
    pub plugin_id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub source_kind: String,
    pub source_label: String,
    pub source_path: String,
    pub already_installed: bool,
    pub existing_version: Option<String>,
    pub sha256_hex: String,
    pub trust_status: String,
    pub trust_source_label: String,
    pub byte_size: usize,
    pub line_count: usize,
    pub syntax_valid: bool,
    pub syntax_error: Option<String>,
    pub risk_level: String,
    pub risk_reasons: Vec<String>,
    pub capabilities: Vec<PluginCapabilityItemDto>,
    pub unused_capabilities: Vec<String>,
    pub hooks: Vec<String>,
    pub uses_network: bool,
    pub uses_http_get: bool,
    pub uses_http_post: bool,
    pub uses_http_inspect: bool,
    pub uses_dynamic_urls: bool,
    pub uses_editor_overlays: bool,
    pub uses_linter_diagnostics: bool,
    pub uses_browser: bool,
    pub uses_clipboard_read: bool,
    pub uses_external_files: bool,
    pub uses_vfs: bool,
    pub detected_domains: Vec<String>,
    pub url_findings: Vec<PluginUrlFindingDto>,
    pub recommended_permissions: PluginPermissionsDto,
    pub current_permissions: Option<PluginPermissionsDto>,
    pub source_preview: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginInfoDto {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub file_path: String,
    pub enabled: bool,
    pub quarantined: bool,
    pub quarantine_reason: String,
    pub last_error: String,
    pub peak_memory_bytes: usize,
    pub last_exec_ms: u64,
    pub allowed_domains: Vec<String>,
    pub detected_domains: Vec<String>,
    pub permissions: PluginPermissionsDto,
    pub scopes: Vec<PluginPermissionScopeDto>,
    pub toolbar_actions: Vec<PluginToolbarActionDto>,
    pub context_menu_actions: Vec<PluginToolbarActionDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SamplePluginCatalogItemDto {
    pub id: String,
    pub filename: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub category: String,
    pub scopes: Vec<PluginPermissionScopeDto>,
    pub installed: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginQuarantineDto {
    pub plugin_id: String,
    pub plugin_name: String,
    pub reason: String,
    pub target_url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginExecutionResultDto {
    pub workspace_modified: bool,
    pub status_message: Option<String>,
    pub toast_message: Option<String>,
    pub logs: Vec<String>,
    pub open_window: Option<PluginWindowDescriptor>,
    pub overlays_updated: bool,
    pub diagnostics_updated: bool,
    pub browser_session_opened: Option<String>,
    pub pending_selection_replacement: Option<String>,
    pub pending_cursor_insert_html: Option<String>,
    pub quarantines: Vec<PluginQuarantineDto>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "event", content = "data", rename_all = "camelCase")]
pub enum PluginInstallProgressEvent {
    #[serde(rename_all = "camelCase")]
    Started { plugin_id: String, name: String },
    #[serde(rename_all = "camelCase")]
    Progress {
        plugin_id: String,
        percent: u8,
        stage: String,
    },
    #[serde(rename_all = "camelCase")]
    Completed {
        plugin_id: String,
        success: bool,
        message: String,
    },
}

struct BuiltinSamplePlugin {
    id: &'static str,
    filename: &'static str,
    name: &'static str,
    version: &'static str,
    author: &'static str,
    category: &'static str,
    description: &'static str,
    scopes: &'static [(&'static str, &'static str)],
    source: &'static str,
}

const BUILTIN_SAMPLE_PLUGINS: &[BuiltinSamplePlugin] = &[
    BuiltinSamplePlugin {
        id: "ao3_dialogue_builder",
        filename: "ao3_dialogue_builder.er",
        name: "AO3 Chat Bubble & SMS Dialogue Builder",
        version: "1.2.0",
        author: "Ensemble Studio",
        category: "Work Skins",
        description: "Compose SMS and chat message bubbles via Ensemble's ui.* widgets and append scoped #workskin CSS.",
        scopes: &[
            ("Work Skin CSS", "chapter"),
            ("Sandbox UI", "ui"),
            ("No Network", "sandbox"),
        ],
        source: concat!(
            "# @name: AO3 Chat Bubble & SMS Dialogue Builder\n",
            "# @version: 1.2.0\n",
            "# @author: Ensemble Studio\n",
            "# @description: Interactive custom UI window to insert AO3 chat bubbles and Work Skin CSS.\n",
            "\n",
            "@on_toolbar_click(\"Open Chat Bubble Builder UI\")\n",
            "@on_context_menu(\"Chat Bubble from Selection\")\n",
            "def open_chat_builder():\n",
            "    sel = editor.get_selection()\n",
            "    ui.create_window(\"AO3 Chat Bubble & SMS Builder\", 480, 420)\n",
            "    ui.add_label(\"lbl_head\", \"Compose an SMS or chat message bubble using Ensemble's exposed UI widgets:\")\n",
            "    ui.add_input(\"inp_sender\", \"Character Name (e.g. Character A)\", \"Character A\")\n",
            "    ui.add_input(\"inp_align\", \"Bubble Style: left or right\", \"left\")\n",
            "    ui.add_text_area(\"txt_msg\", sel)\n",
            "    ui.add_button(\"btn_add_bubble\", \"Insert Chat Bubble into Chapter\", \"on_insert_bubble\")\n",
            "    ui.add_button(\"btn_inject_css\", \"Add Chat Bubble CSS to Work Skin\", \"on_inject_css\")\n",
            "    ui.show_window()\n",
            "\n",
            "def on_insert_bubble(widget_id):\n",
            "    sender = ui.get_text(\"inp_sender\")\n",
            "    side = ui.get_text(\"inp_align\")\n",
            "    msg = ui.get_text(\"txt_msg\")\n",
            "    cls = \"chat-bubble-left\"\n",
            "    if side == \"right\":\n",
            "        cls = \"chat-bubble-right\"\n",
            "    html = '<div class=\"chat-row\"><p class=\"chat-sender\"><b>' + sender + '</b></p><p class=\"' + cls + '\">' + msg + '</p></div>'\n",
            "    editor.insert_html(html)\n",
            "    status.notify(\"Inserted chat bubble for \" + sender)\n",
            "\n",
            "def on_inject_css(widget_id):\n",
            "    css = editor.get_work_skin_css()\n",
            "    snippet = \"\\n#workskin .chat-row { margin: 10px 0; }\\n#workskin .chat-sender { font-size: 0.85em; opacity: 0.75; margin-bottom: 2px; }\\n#workskin .chat-bubble-left { display: inline-block; background: #e5e5ea; color: #111; padding: 8px 14px; border-radius: 16px 16px 16px 4px; max-width: 78%; }\\n#workskin .chat-bubble-right { display: inline-block; background: #3584e4; color: #fff; padding: 8px 14px; border-radius: 16px 16px 4px 16px; max-width: 78%; }\\n\"\n",
            "    editor.set_work_skin_css(css + snippet)\n",
            "    status.notify(\"Injected AO3 Chat Bubble rules into Work Skin CSS!\")\n",
        ),
    },
    BuiltinSamplePlugin {
        id: "reading_time_helper",
        filename: "reading_time_helper.er",
        name: "Reading Time & Dialogue Counter",
        version: "1.1.0",
        author: "Ensemble Studio",
        category: "Formatting",
        description: "Calculates estimated reading time in the status bar and opens a Chapter Statistics window.",
        scopes: &[
            ("Active Chapter", "chapter"),
            ("Sandbox UI", "ui"),
            ("No Network", "sandbox"),
        ],
        source: concat!(
            "# @name: Reading Time & Dialogue Counter\n",
            "# @version: 1.1.0\n",
            "# @author: Ensemble Studio\n",
            "# @description: Calculates estimated reading time and opens a custom plugin stats window.\n",
            "\n",
            "@on_chapter_change\n",
            "def update_reading_badge(chapter_idx):\n",
            "    words = editor.get_word_count()\n",
            "    mins = int(words / 200)\n",
            "    if mins < 1 and words > 0:\n",
            "        mins = 1\n",
            "    status.set_badge(\"~\" + str(mins) + \" min read\")\n",
            "    storage.set(\"last_word_count\", str(words))\n",
            "\n",
            "@on_toolbar_click(\"Chapter Stats Window\")\n",
            "@on_context_menu(\"Chapter Reading Stats\")\n",
            "def show_stats_popup():\n",
            "    text = editor.get_plain_text()\n",
            "    words = editor.get_word_count()\n",
            "    title = editor.get_chapter_title()\n",
            "    mins = int(words / 200)\n",
            "    if mins < 1 and words > 0:\n",
            "        mins = 1\n",
            "    ui.create_window(\"Chapter Statistics: \" + title, 420, 300)\n",
            "    ui.add_label(\"lbl_title\", \"Chapter: \" + title)\n",
            "    ui.add_label(\"lbl_words\", \"Word Count: \" + str(words) + \" words\")\n",
            "    ui.add_label(\"lbl_chars\", \"Character Count: \" + str(len(text)) + \" characters\")\n",
            "    ui.add_label(\"lbl_time\", \"Estimated Reading Time: ~\" + str(mins) + \" min (at 200 WPM)\")\n",
            "    ui.show_window()\n",
        ),
    },
    BuiltinSamplePlugin {
        id: "scene_divider_tool",
        filename: "scene_divider_tool.er",
        name: "Aesthetic AO3 Scene Break Inserter",
        version: "1.0.0",
        author: "Ensemble Studio",
        category: "Formatting",
        description: "Custom UI picker for inserting centered ornamental AO3 scene dividers and horizontal rules.",
        scopes: &[
            ("Active Chapter", "chapter"),
            ("Sandbox UI", "ui"),
            ("No Network", "sandbox"),
        ],
        source: concat!(
            "# @name: Aesthetic AO3 Scene Break Inserter\n",
            "# @version: 1.0.0\n",
            "# @author: Ensemble Studio\n",
            "# @description: Custom UI tool to insert ornamental AO3 scene breaks into the active chapter.\n",
            "\n",
            "@on_toolbar_click(\"Scene Break Inserter UI\")\n",
            "@on_context_menu(\"Insert Scene Break\")\n",
            "def open_divider_ui():\n",
            "    ui.create_window(\"AO3 Scene Break Inserter\", 420, 320)\n",
            "    ui.add_label(\"lbl_prompt\", \"Customize or insert an ornamental scene divider:\")\n",
            "    ui.add_input(\"inp_symbol\", \"Ornament symbols\", \"* * *\")\n",
            "    ui.add_button(\"btn_ornament\", \"Insert Ornamental Scene Break\", \"on_insert_ornament\")\n",
            "    ui.add_button(\"btn_hr\", \"Insert Standard <hr> Rule\", \"on_insert_hr\")\n",
            "    ui.show_window()\n",
            "\n",
            "def on_insert_ornament(widget_id):\n",
            "    sym = ui.get_text(\"inp_symbol\")\n",
            "    editor.insert_html('<p align=\"center\">' + sym + '</p>')\n",
            "    status.notify(\"Inserted ornamental scene break: \" + sym)\n",
            "\n",
            "def on_insert_hr(widget_id):\n",
            "    editor.insert_html(\"<hr />\")\n",
            "    status.notify(\"Inserted <hr /> scene break\")\n",
        ),
    },
    BuiltinSamplePlugin {
        id: "word_sprint_tracker",
        filename: "word_sprint_tracker.er",
        name: "Word Sprint & Goal Tracker",
        version: "1.0.0",
        author: "Ensemble Studio",
        category: "Lore & Notes",
        description: "Uses isolated storage.* persistence and a live word-count goal tracker window.",
        scopes: &[
            ("Active Chapter", "chapter"),
            ("Sandbox UI", "ui"),
            ("No Network", "sandbox"),
        ],
        source: concat!(
            "# @name: Word Sprint & Goal Tracker\n",
            "# @version: 1.0.0\n",
            "# @author: Ensemble Studio\n",
            "# @description: Set chapter word goals stored in isolated storage with live progress UI.\n",
            "\n",
            "@on_toolbar_click(\"Word Goal Tracker UI\")\n",
            "@on_context_menu(\"Word Goal Tracker\")\n",
            "def open_goal_ui():\n",
            "    saved_goal = storage.get(\"target_words\", \"2500\")\n",
            "    current = editor.get_word_count()\n",
            "    ui.create_window(\"Word Sprint & Goal Tracker\", 420, 310)\n",
            "    ui.add_label(\"lbl_curr\", \"Current Chapter Words: \" + str(current))\n",
            "    ui.add_input(\"inp_goal\", \"Target word count\", saved_goal)\n",
            "    ui.add_button(\"btn_save_goal\", \"Save & Update Goal Badge\", \"on_save_goal\")\n",
            "    ui.show_window()\n",
            "\n",
            "def on_save_goal(widget_id):\n",
            "    goal_str = ui.get_text(\"inp_goal\")\n",
            "    storage.set(\"target_words\", goal_str)\n",
            "    curr = editor.get_word_count()\n",
            "    status.set_badge(str(curr) + \" / \" + goal_str + \" words\")\n",
            "    status.notify(\"Updated chapter word goal to \" + goal_str + \" words!\")\n",
        ),
    },
    BuiltinSamplePlugin {
        id: "ao3_https_link_inspector",
        filename: "ao3_https_link_inspector.er",
        name: "HTTPS Endpoint & Homograph Link Inspector",
        version: "1.0.0",
        author: "Ensemble Studio",
        category: "AO3 Export",
        description: "Inspects URLs via http.inspect_link() for homograph risks and runs mediated zero-redirect HTTPS requests.",
        scopes: &[
            ("HTTPS: archiveofourown.org", "network"),
            ("Sandbox UI", "ui"),
        ],
        source: concat!(
            "# @name: HTTPS Endpoint & Homograph Link Inspector\n",
            "# @version: 1.0.0\n",
            "# @author: Ensemble Studio\n",
            "# @description: Inspect URLs for Cyrillic/homograph Character IDs and test mediated HTTPS requests.\n",
            "\n",
            "@on_toolbar_click(\"HTTPS & Link Security UI\")\n",
            "@on_context_menu(\"Inspect Link Security\")\n",
            "def open_net_inspector():\n",
            "    ui.create_window(\"HTTPS & Character-ID Link Inspector\", 500, 420)\n",
            "    ui.add_label(\"lbl_info\", \"Enter an HTTPS URL to inspect its Unicode Character IDs or perform a mediated zero-redirect HTTPS request:\")\n",
            "    ui.add_input(\"inp_url\", \"https://archiveofourown.org\", \"https://archiveofourown.org\")\n",
            "    ui.add_button(\"btn_check_chars\", \"Inspect Link Character IDs\", \"on_inspect_link\")\n",
            "    ui.add_button(\"btn_fetch_https\", \"Perform Mediated HTTPS GET\", \"on_fetch_https\")\n",
            "    ui.add_text_area(\"txt_result\", \"Ready. Click 'Inspect Link Character IDs' or enable HTTPS Network Access + domain whitelist to test 'Perform Mediated HTTPS GET'.\")\n",
            "    ui.show_window()\n",
            "\n",
            "def on_inspect_link(widget_id):\n",
            "    target = ui.get_text(\"inp_url\")\n",
            "    info = http.inspect_link(target)\n",
            "    if info[\"homograph_detected\"]:\n",
            "        ui.set_text(\"txt_result\", \"SECURITY WARNING (Homograph Spoofing Attempt):\\n\" + info[\"warning\"] + \"\\n\\nCharacter-ID View: \" + info[\"character_id_link\"])\n",
            "    else:\n",
            "        ui.set_text(\"txt_result\", \"Link Safe: \" + str(info[\"safe\"]) + \"\\nHTTPS: \" + str(info[\"https\"]) + \"\\nHost: \" + info[\"host\"] + \"\\nHost Character IDs: \" + info[\"host_character_ids\"])\n",
            "\n",
            "def on_fetch_https(widget_id):\n",
            "    target = ui.get_text(\"inp_url\")\n",
            "    resp = http.get(target)\n",
            "    ui.set_text(\"txt_result\", \"HTTP Status: \" + str(resp[\"status\"]) + \" (OK: \" + str(resp[\"ok\"]) + \")\\nError: \" + resp[\"error\"] + \"\\nBytes received: \" + str(len(resp[\"body\"])))\n",
        ),
    },
    BuiltinSamplePlugin {
        id: "dictionary_thesaurus",
        filename: "dictionary_thesaurus.er",
        name: "Dictionary & Thesaurus",
        version: "1.0.0",
        author: "Mizumo-prjkt",
        category: "Formatting",
        description: "Look up definitions, phonetics, examples, synonyms, and antonyms via Free Dictionary API (dictionaryapi.dev), with recent history and one-click selection replacement.",
        scopes: &[
            ("Active Chapter", "chapter"),
            ("HTTPS: api.dictionaryapi.dev", "network"),
            ("Local Storage", "sandbox"),
            ("Sandbox UI", "ui"),
        ],
        source: concat!(
            "# @name: Dictionary & Thesaurus\n",
            "# @version: 1.0.0\n",
            "# @author: Mizumo-prjkt\n",
            "# @description: Look up definitions, phonetics, examples, synonyms, and antonyms via Free Dictionary API (dictionaryapi.dev), with recent history and one-click selection replacement.\n",
            "\n",
            "API_BASE = \"https://api.dictionaryapi.dev/api/v2/entries/en/\"\n",
            "PUNCT_CHARS = \".,!?;:\\\"'()[]{}\"\n",
            "MAX_WORD_CHARS = 64\n",
            "MAX_SYNONYMS = 8\n",
            "MAX_HISTORY = 8\n",
            "LAST_RESULT_TEXT = \"Select a word or type one above, then click Look Up or press Enter.\"\n",
            "LAST_WORD = \"\"\n",
            "LAST_SYNONYMS = []\n",
            "SYNONYM_MAP = {}\n",
            "HISTORY_MAP = {}\n",
            "\n",
            "def clean_query(raw):\n",
            "    if raw == None:\n",
            "        return \"\"\n",
            "    return str(raw).strip().strip(PUNCT_CHARS).strip()\n",
            "\n",
            "def load_history():\n",
            "    raw = storage.get(\"recent_words\", \"[]\")\n",
            "    if raw == None or raw == \"\":\n",
            "        return []\n",
            "    parsed = json.try_parse(raw, [])\n",
            "    if type(parsed) != \"list\":\n",
            "        return []\n",
            "    return parsed\n",
            "\n",
            "def save_history(word):\n",
            "    lower_word = word.lower()\n",
            "    updated = [lower_word]\n",
            "    for item in load_history():\n",
            "        if len(updated) >= MAX_HISTORY:\n",
            "            break\n",
            "        item_str = str(item).strip().lower()\n",
            "        if len(item_str) > 0 and item_str != lower_word and not (item_str in updated):\n",
            "            updated.append(item_str)\n",
            "    storage.set(\"recent_words\", json.stringify(updated))\n",
            "\n",
            "def collect_entry_text_and_synonyms(entries):\n",
            "    lines = []\n",
            "    synonyms = []\n",
            "    antonyms = []\n",
            "    entry_idx = 0\n",
            "    for entry in entries:\n",
            "        if entry_idx >= 2:\n",
            "            break\n",
            "        if type(entry) != \"dict\":\n",
            "            continue\n",
            "        entry_idx += 1\n",
            "        word = str(entry.get(\"word\", \"\"))\n",
            "        phonetic = str(entry.get(\"phonetic\", \"\"))\n",
            "        heading = word\n",
            "        if phonetic != \"\":\n",
            "            heading = word + \"  \" + phonetic\n",
            "        if len(lines) > 0:\n",
            "            lines.append(\"\")\n",
            "        lines.append(heading)\n",
            "        meanings = entry.get(\"meanings\", [])\n",
            "        if type(meanings) != \"list\":\n",
            "            continue\n",
            "        for meaning in meanings:\n",
            "            if type(meaning) != \"dict\":\n",
            "                continue\n",
            "            lines.append(\"\")\n",
            "            lines.append(\"[\" + str(meaning.get(\"partOfSpeech\", \"term\")) + \"]\")\n",
            "            for s in meaning.get(\"synonyms\", []):\n",
            "                s_str = str(s).strip()\n",
            "                if s_str != \"\" and not (s_str in synonyms):\n",
            "                    synonyms.append(s_str)\n",
            "            for a in meaning.get(\"antonyms\", []):\n",
            "                a_str = str(a).strip()\n",
            "                if a_str != \"\" and not (a_str in antonyms):\n",
            "                    antonyms.append(a_str)\n",
            "            def_num = 0\n",
            "            for d in meaning.get(\"definitions\", []):\n",
            "                if def_num >= 3:\n",
            "                    break\n",
            "                if type(d) != \"dict\":\n",
            "                    continue\n",
            "                def_text = str(d.get(\"definition\", \"\")).strip()\n",
            "                if def_text == \"\":\n",
            "                    continue\n",
            "                def_num += 1\n",
            "                lines.append(\"  \" + str(def_num) + \". \" + def_text)\n",
            "                example = str(d.get(\"example\", \"\")).strip()\n",
            "                if example != \"\":\n",
            "                    lines.append(\"     Example: \\\"\" + example + \"\\\"\")\n",
            "                for s in d.get(\"synonyms\", []):\n",
            "                    s_str = str(s).strip()\n",
            "                    if s_str != \"\" and not (s_str in synonyms):\n",
            "                        synonyms.append(s_str)\n",
            "                for a in d.get(\"antonyms\", []):\n",
            "                    a_str = str(a).strip()\n",
            "                    if a_str != \"\" and not (a_str in antonyms):\n",
            "                        antonyms.append(a_str)\n",
            "    if len(synonyms) > 0:\n",
            "        syn_preview = []\n",
            "        for s in synonyms:\n",
            "            if len(syn_preview) >= MAX_SYNONYMS:\n",
            "                break\n",
            "            syn_preview.append(s)\n",
            "        lines.append(\"\")\n",
            "        lines.append(\"Synonyms: \" + \", \".join(syn_preview))\n",
            "    if len(antonyms) > 0:\n",
            "        ant_preview = []\n",
            "        for a in antonyms:\n",
            "            if len(ant_preview) >= 6:\n",
            "                break\n",
            "            ant_preview.append(a)\n",
            "        lines.append(\"Antonyms: \" + \", \".join(ant_preview))\n",
            "    return {\"text\": \"\\n\".join(lines), \"synonyms\": synonyms}\n",
            "\n",
            "def render_window(current_word, body_text, synonyms):\n",
            "    LAST_WORD = current_word\n",
            "    LAST_RESULT_TEXT = body_text\n",
            "    LAST_SYNONYMS = synonyms\n",
            "    SYNONYM_MAP = {}\n",
            "    HISTORY_MAP = {}\n",
            "    ui.create_window(\"Dictionary & Thesaurus\", 520, 480)\n",
            "    ui.add_input(\"inp_word\", \"Word to look up (e.g. ephemeral)\", current_word, \"on_lookup\")\n",
            "    ui.add_button(\"btn_lookup\", \"Look Up\", \"on_lookup\", \"primary\")\n",
            "    ui.add_button(\"btn_use_sel\", \"Use Selection\", \"on_use_selection\", \"tonal\")\n",
            "    ui.add_button(\"btn_clear_hist\", \"Clear History\", \"on_clear_history\", \"text\")\n",
            "    ui.add_text_area(\"out_entry\", body_text, True, \"Definitions & Examples\")\n",
            "    if len(synonyms) > 0:\n",
            "        ui.add_label(\"lbl_syns\", \"Synonyms (click to replace active selection, or look up if nothing is selected):\")\n",
            "        idx = 0\n",
            "        for syn in synonyms:\n",
            "            if idx >= MAX_SYNONYMS:\n",
            "                break\n",
            "            wid = \"syn_\" + str(idx)\n",
            "            SYNONYM_MAP[wid] = syn\n",
            "            ui.add_button(wid, syn, \"on_synonym_click\", \"chip\")\n",
            "            idx += 1\n",
            "    recent = load_history()\n",
            "    if len(recent) > 0:\n",
            "        ui.add_label(\"lbl_recent\", \"Recent Lookups:\")\n",
            "        ridx = 0\n",
            "        for item in recent:\n",
            "            if ridx >= MAX_HISTORY:\n",
            "                break\n",
            "            rword = str(item)\n",
            "            wid = \"hist_\" + str(ridx)\n",
            "            HISTORY_MAP[wid] = rword\n",
            "            ui.add_button(wid, rword, \"on_history_click\", \"chip\")\n",
            "            ridx += 1\n",
            "    ui.show_window()\n",
            "\n",
            "def perform_lookup(raw_word):\n",
            "    word = clean_query(raw_word)\n",
            "    if word == \"\":\n",
            "        render_window(\"\", \"Enter a word or select one in the editor, then click Look Up.\", [])\n",
            "        return\n",
            "    if len(word) > MAX_WORD_CHARS:\n",
            "        render_window(word, \"Please enter a shorter word or phrase (up to 64 characters).\", [])\n",
            "        return\n",
            "    encoded = http.encode_component(word.lower())\n",
            "    url = API_BASE + encoded\n",
            "    check = http.inspect_link(url)\n",
            "    if not check.get(\"safe\", False):\n",
            "        render_window(word, \"Lookup URL was blocked by Ensemble's safety guard.\", [])\n",
            "        return\n",
            "    resp = http.get(url)\n",
            "    status_code = int(resp.get(\"status\", 0))\n",
            "    body = str(resp.get(\"body\", \"\"))\n",
            "    if status_code == 0:\n",
            "        render_window(word, \"Could not reach api.dictionaryapi.dev. \" + str(resp.get(\"error\", \"\")), [])\n",
            "        return\n",
            "    if status_code == 404:\n",
            "        err_obj = json.try_parse(body, None)\n",
            "        if type(err_obj) == \"dict\":\n",
            "            render_window(word, str(err_obj.get(\"title\", \"No Definitions Found\")) + \"\\n\\n\" + str(err_obj.get(\"message\", \"\")), [])\n",
            "            return\n",
            "        render_window(word, \"No definitions found for \\\"\" + word + \"\\\".\", [])\n",
            "        return\n",
            "    if status_code == 429:\n",
            "        render_window(word, \"Free Dictionary API rate limit reached. Wait a moment and try again.\", [])\n",
            "        return\n",
            "    if not resp.get(\"ok\", False):\n",
            "        render_window(word, \"Dictionary request returned HTTP \" + str(status_code) + \".\", [])\n",
            "        return\n",
            "    parsed = json.try_parse(body, None)\n",
            "    if type(parsed) == \"list\" and len(parsed) > 0:\n",
            "        formatted = collect_entry_text_and_synonyms(parsed)\n",
            "        save_history(word)\n",
            "        status.set_badge(\"Dictionary: \" + word)\n",
            "        render_window(word, formatted.get(\"text\", \"\"), formatted.get(\"synonyms\", []))\n",
            "        return\n",
            "    render_window(word, \"Unexpected response format from api.dictionaryapi.dev for \\\"\" + word + \"\\\".\", [])\n",
            "\n",
            "@on_toolbar_click(\"Dictionary\")\n",
            "@on_context_menu(\"Look Up Word in Dictionary\")\n",
            "def open_dictionary():\n",
            "    sel = clean_query(editor.get_selection())\n",
            "    if sel != \"\" and len(sel) <= MAX_WORD_CHARS:\n",
            "        perform_lookup(sel)\n",
            "        return\n",
            "    render_window(LAST_WORD, LAST_RESULT_TEXT, LAST_SYNONYMS)\n",
            "\n",
            "def on_lookup(widget_id):\n",
            "    perform_lookup(ui.get_text(\"inp_word\"))\n",
            "\n",
            "def on_use_selection(widget_id):\n",
            "    sel = clean_query(editor.get_selection())\n",
            "    if sel == \"\":\n",
            "        status.notify(\"Select a word in the editor first.\")\n",
            "        return\n",
            "    perform_lookup(sel)\n",
            "\n",
            "def on_synonym_click(widget_id):\n",
            "    if widget_id == None:\n",
            "        return\n",
            "    wid = str(widget_id)\n",
            "    if not (wid in SYNONYM_MAP):\n",
            "        return\n",
            "    syn = SYNONYM_MAP.get(wid, \"\")\n",
            "    if syn == \"\":\n",
            "        return\n",
            "    current_sel = editor.get_selection()\n",
            "    if current_sel != None and str(current_sel).strip() != \"\":\n",
            "        editor.replace_selection(syn)\n",
            "        status.notify(\"Replaced selection with \\\"\" + syn + \"\\\".\")\n",
            "    else:\n",
            "        perform_lookup(syn)\n",
            "\n",
            "def on_history_click(widget_id):\n",
            "    if widget_id == None:\n",
            "        return\n",
            "    wid = str(widget_id)\n",
            "    if not (wid in HISTORY_MAP):\n",
            "        return\n",
            "    word = HISTORY_MAP.get(wid, \"\")\n",
            "    if word != \"\":\n",
            "        perform_lookup(word)\n",
            "\n",
            "def on_clear_history(widget_id):\n",
            "    storage.remove(\"recent_words\")\n",
            "    status.notify(\"Cleared recent dictionary lookups.\")\n",
            "    render_window(LAST_WORD, LAST_RESULT_TEXT, LAST_SYNONYMS)\n",
        ),
    },
];

fn marketplace_repo_config_path() -> PathBuf {
    AppPaths::app_config_dir().join("marketplace_repo_url.txt")
}

fn build_scopes_for_metadata(meta: &PluginMetadata) -> Vec<PluginPermissionScopeDto> {
    let mut scopes = Vec::new();
    if meta.permissions.allow_editor_read
        || meta.permissions.allow_editor_write
        || meta.scan_report.uses_editor_read
        || meta.scan_report.uses_editor_write
    {
        scopes.push(PluginPermissionScopeDto {
            label: "Active Chapter".to_string(),
            kind: "chapter".to_string(),
        });
    }
    if meta.permissions.allow_ui || meta.scan_report.uses_ui {
        scopes.push(PluginPermissionScopeDto {
            label: "Sandbox UI".to_string(),
            kind: "ui".to_string(),
        });
    }
    if meta.permissions.allow_editor_overlays || meta.scan_report.uses_editor_overlays {
        scopes.push(PluginPermissionScopeDto {
            label: "Rich Text Overlays".to_string(),
            kind: "chapter".to_string(),
        });
    }
    if meta.permissions.allow_linter_diagnostics || meta.scan_report.uses_linter_diagnostics {
        scopes.push(PluginPermissionScopeDto {
            label: "Linter Diagnostics".to_string(),
            kind: "chapter".to_string(),
        });
    }
    if meta.permissions.allow_browser || meta.scan_report.uses_browser {
        scopes.push(PluginPermissionScopeDto {
            label: "In-App Browser".to_string(),
            kind: "network".to_string(),
        });
    }
    if meta.permissions.allow_external_files || meta.scan_report.uses_external_files {
        scopes.push(PluginPermissionScopeDto {
            label: "Sandboxed Files (External)".to_string(),
            kind: "sandbox".to_string(),
        });
    }
    if meta.permissions.allow_network || meta.scan_report.uses_network {
        if meta.scan_report.detected_domains.is_empty() {
            scopes.push(PluginPermissionScopeDto {
                label: "Network".to_string(),
                kind: "network".to_string(),
            });
        } else {
            for domain in &meta.scan_report.detected_domains {
                scopes.push(PluginPermissionScopeDto {
                    label: if matches!(domain.as_str(), "localhost" | "127.0.0.1") {
                        format!("Local service: {domain}")
                    } else {
                        format!("HTTPS: {domain}")
                    },
                    kind: "network".to_string(),
                });
            }
        }
    } else {
        scopes.push(PluginPermissionScopeDto {
            label: "No Network".to_string(),
            kind: "sandbox".to_string(),
        });
    }
    scopes
}

fn collect_installed_plugins(pm: &PluginManager) -> Vec<PluginInfoDto> {
    let actions = pm.toolbar_actions();
    let ctx_actions = pm.context_menu_actions();
    pm.plugins()
        .into_iter()
        .map(|meta| {
            let allowed_domains = meta
                .permissions
                .allowed_domains
                .iter()
                .filter(|(_, &allowed)| allowed)
                .map(|(domain, _)| domain.clone())
                .collect();
            let scopes = build_scopes_for_metadata(&meta);
            let toolbar_actions = actions
                .iter()
                .filter(|a| a.plugin_id == meta.id)
                .map(|a| PluginToolbarActionDto {
                    label: a.label.clone(),
                    func_name: a.func_name.clone(),
                })
                .collect();
            let context_menu_actions = ctx_actions
                .iter()
                .filter(|a| a.plugin_id == meta.id)
                .map(|a| PluginToolbarActionDto {
                    label: a.label.clone(),
                    func_name: a.func_name.clone(),
                })
                .collect();

            PluginInfoDto {
                id: meta.id,
                name: meta.name,
                version: meta.version,
                author: meta.author,
                description: meta.description,
                file_path: meta.file_path,
                enabled: meta.enabled,
                quarantined: meta.quarantined,
                quarantine_reason: meta.quarantine_reason,
                last_error: meta.last_error,
                peak_memory_bytes: meta.peak_memory_bytes,
                last_exec_ms: meta.last_exec_ms,
                allowed_domains,
                detected_domains: meta.scan_report.detected_domains,
                permissions: PluginPermissionsDto::from(meta.permissions),
                scopes,
                toolbar_actions,
                context_menu_actions,
            }
        })
        .collect()
}

fn build_host_context(
    state: &AppState,
    widget_values: BTreeMap<String, String>,
    selected_text: String,
    plugin_id: Option<&str>,
) -> PluginHostContext {
    let app_settings = ensemble_theme::AppSettings::load();
    let ws_arc = state.handler.workspace();
    let ws = ws_arc.lock();
    let Some(proj) = ws.project.as_ref() else {
        return PluginHostContext {
            selected_text,
            ui_widget_values: widget_values,
            allow_insecure_http_requests: app_settings.flag_allow_http_plugins,
            allow_insecure_http_browser: app_settings.flag_allow_http_plugin_browser,
            ..Default::default()
        };
    };
    let active_idx = proj.active_chapter_index;
    let project_plugin_assets = plugin_id
        .map(|pid| proj.plugin_assets_for(pid))
        .unwrap_or_default();

    let chapters: Vec<ChapterSummary> = proj
        .chapters
        .iter()
        .map(|ch| ChapterSummary {
            title: ch.title.clone(),
            html: ch.html_for_save(),
            word_count: ch.word_count(),
        })
        .collect();

    let (title, html, plain_text, word_count) = proj
        .chapters
        .get(active_idx)
        .map(|ch| {
            (
                ch.title.clone(),
                ch.html_for_save(),
                ch.to_plain_text(),
                ch.word_count(),
            )
        })
        .unwrap_or_default();

    PluginHostContext {
        current_chapter_index: active_idx as i32,
        current_chapter_title: title,
        current_chapter_html: html,
        current_plain_text: plain_text,
        selected_text,
        work_skin_css: proj.work_skin_css.clone(),
        word_count,
        chapters,
        ui_widget_values: widget_values,
        user_provided_clipboard: None,
        project_plugin_assets,
        allow_insecure_http_requests: app_settings.flag_allow_http_plugins,
        allow_insecure_http_browser: app_settings.flag_allow_http_plugin_browser,
    }
}

fn apply_pending_actions(
    app: &AppHandle,
    state: &AppState,
    actions: Vec<PluginPendingAction>,
    emitted_errors: Vec<(String, String)>,
    emitted_quarantines: Vec<ensemble_plugin_engine::SecurityQuarantineEvent>,
    initial_log: Option<String>,
    has_active_selection: bool,
) -> PluginExecutionResultDto {
    let mut workspace_modified = false;
    let mut status_message: Option<String> = None;
    let mut toast_message: Option<String> = None;
    let mut logs: Vec<String> = Vec::new();
    if let Some(entry) = initial_log {
        logs.push(entry);
    }
    let mut open_window: Option<PluginWindowDescriptor> = None;
    let mut overlays_updated = false;
    let mut diagnostics_updated = false;
    let mut browser_session_opened: Option<String> = None;
    let mut pending_selection_replacement: Option<String> = None;
    let mut pending_cursor_insert_html: Option<String> = None;
    let mut extra_errors: Vec<String> = Vec::new();

    let mut mutating_labels: Vec<&'static str> = Vec::new();
    let mut mutating_plugin_id: Option<String> = None;
    for act in &actions {
        let label = match act.action_type {
            PluginActionType::SetChapterHtml => Some("Replace chapter HTML"),
            PluginActionType::InsertHtmlAtCursor => Some("Insert HTML"),
            PluginActionType::ReplaceSelection => Some("Replace selection"),
            PluginActionType::SetWorkSkinCss => Some("Update Work Skin CSS"),
            PluginActionType::SetChapterTitle => Some("Rename chapter"),
            PluginActionType::VfsSaveToProject => Some("Save plugin file to project"),
            PluginActionType::VfsDeleteProjectAsset => Some("Remove plugin file from project"),
            _ => None,
        };
        if let Some(lbl) = label {
            if mutating_plugin_id.is_none() {
                mutating_plugin_id = Some(act.source_plugin_id.clone());
            }
            if !mutating_labels.contains(&lbl) {
                mutating_labels.push(lbl);
            }
        }
    }

    let auto_snapshot_plugin = if !mutating_labels.is_empty()
        && ensemble_theme::AppSettings::load().flag_auto_snapshot_automation
    {
        let pid = mutating_plugin_id.unwrap_or_else(|| "plugin".to_string());
        let display_name = state
            .plugin_manager
            .lock()
            .plugins()
            .into_iter()
            .find(|p| p.id == pid)
            .map(|p| p.name)
            .unwrap_or_else(|| pid.clone());
        let summary = mutating_labels.join(", ");
        state.handler.with_project_mut(|proj| {
            proj.ensure_pre_automation_baseline(&format!("Plugin ({})", display_name), &summary);
        });
        Some((display_name, summary))
    } else {
        None
    };

    for act in actions {
        let pid = act.source_plugin_id.clone();
        match act.action_type {
            PluginActionType::SetChapterHtml => {
                let updated = state.handler.with_project_mut(|proj| {
                    let idx = proj.active_chapter_index;
                    if let Some(ch) = proj.chapters.get_mut(idx) {
                        ch.set_html_modified(act.payload);
                        proj.mark_dirty_by(&format!("plugin:{}", pid));
                        true
                    } else {
                        false
                    }
                });
                if updated == Some(true) {
                    workspace_modified = true;
                }
            }
            PluginActionType::ReplaceSelection if has_active_selection => {
                pending_selection_replacement = Some(act.payload);
            }
            PluginActionType::InsertHtmlAtCursor | PluginActionType::ReplaceSelection => {
                if matches!(act.action_type, PluginActionType::InsertHtmlAtCursor) {
                    pending_cursor_insert_html = Some(act.payload.clone());
                }
                let updated = state.handler.with_project_mut(|proj| {
                    let idx = proj.active_chapter_index;
                    if let Some(ch) = proj.chapters.get_mut(idx) {
                        let mut current = ch.html_for_save();
                        current.push_str(&act.payload);
                        ch.set_html_modified(current);
                        proj.mark_dirty_by(&format!("plugin:{}", pid));
                        true
                    } else {
                        false
                    }
                });
                if updated == Some(true) {
                    workspace_modified = true;
                }
            }
            PluginActionType::SetWorkSkinCss => {
                let updated = state.handler.with_project_mut(|proj| {
                    proj.work_skin_css = act.payload;
                    proj.mark_dirty_by(&format!("plugin:{}", pid));
                    true
                });
                if updated == Some(true) {
                    workspace_modified = true;
                }
            }
            PluginActionType::SetChapterTitle => {
                let updated = state.handler.with_project_mut(|proj| {
                    let idx = proj.active_chapter_index;
                    if let Some(ch) = proj.chapters.get_mut(idx) {
                        ch.title = act.payload;
                        ch.dirty_chapter = true;
                        proj.mark_dirty_by(&format!("plugin:{}", pid));
                        true
                    } else {
                        false
                    }
                });
                if updated == Some(true) {
                    workspace_modified = true;
                }
            }
            PluginActionType::ShowStatusBadge => {
                status_message = Some(act.payload);
            }
            PluginActionType::ClearStatusBadge => {
                status_message = Some(String::new());
            }
            PluginActionType::ShowToastNotification => {
                toast_message = Some(act.payload);
            }
            PluginActionType::UiCreateWindow => {
                let mut wins = state.plugin_windows.lock();
                wins.insert(
                    pid.clone(),
                    PluginWindowDescriptor {
                        plugin_id: pid,
                        title: act.payload,
                        visible: false,
                        widgets: Vec::new(),
                    },
                );
            }
            PluginActionType::UiAddLabel => {
                let mut wins = state.plugin_windows.lock();
                if let Some(win) = wins.get_mut(&pid) {
                    win.widgets.push(PluginWidgetDescriptor {
                        id: act.payload,
                        kind: "label".to_string(),
                        text: act.secondary_payload,
                        value: String::new(),
                        callback: None,
                        accept: None,
                        variant: None,
                        read_only: None,
                    });
                }
            }
            PluginActionType::UiAddInput => {
                let submit_cb = serde_json::from_str::<serde_json::Value>(&act.meta_json)
                    .ok()
                    .and_then(|meta| {
                        meta.get("callback")
                            .and_then(|v| v.as_str())
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(str::to_string)
                    });
                let mut wins = state.plugin_windows.lock();
                if let Some(win) = wins.get_mut(&pid) {
                    win.widgets.push(PluginWidgetDescriptor {
                        id: act.payload,
                        kind: "input".to_string(),
                        text: act.secondary_payload,
                        value: act.tertiary_payload,
                        callback: submit_cb,
                        accept: None,
                        variant: None,
                        read_only: None,
                    });
                }
            }
            PluginActionType::UiAddTextArea => {
                let (read_only, label) = serde_json::from_str::<serde_json::Value>(&act.meta_json)
                    .ok()
                    .map(|meta| {
                        let ro = meta
                            .get("readOnly")
                            .and_then(|v| v.as_bool())
                            .filter(|v| *v);
                        let lbl = meta
                            .get("label")
                            .and_then(|v| v.as_str())
                            .map(str::trim)
                            .unwrap_or_default()
                            .to_string();
                        (ro, lbl)
                    })
                    .unwrap_or((None, String::new()));
                let mut wins = state.plugin_windows.lock();
                if let Some(win) = wins.get_mut(&pid) {
                    win.widgets.push(PluginWidgetDescriptor {
                        id: act.payload,
                        kind: "textarea".to_string(),
                        text: label,
                        value: act.secondary_payload,
                        callback: None,
                        accept: None,
                        variant: None,
                        read_only,
                    });
                }
            }
            PluginActionType::UiAddButton => {
                let variant = serde_json::from_str::<serde_json::Value>(&act.meta_json)
                    .ok()
                    .and_then(|meta| {
                        meta.get("variant")
                            .and_then(|v| v.as_str())
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(str::to_string)
                    });
                let mut wins = state.plugin_windows.lock();
                if let Some(win) = wins.get_mut(&pid) {
                    win.widgets.push(PluginWidgetDescriptor {
                        id: act.payload,
                        kind: "button".to_string(),
                        text: act.secondary_payload,
                        value: String::new(),
                        callback: if act.tertiary_payload.is_empty() {
                            None
                        } else {
                            Some(act.tertiary_payload)
                        },
                        accept: None,
                        variant,
                        read_only: None,
                    });
                }
            }
            PluginActionType::UiAddFilePicker => {
                let mut accept: Option<String> = None;
                let mut callback: Option<String> = None;
                if let Ok(meta) = serde_json::from_str::<serde_json::Value>(&act.tertiary_payload) {
                    accept = meta
                        .get("accept")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string);
                    callback = meta
                        .get("callback")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string);
                }
                let mut wins = state.plugin_windows.lock();
                if let Some(win) = wins.get_mut(&pid) {
                    win.widgets.push(PluginWidgetDescriptor {
                        id: act.payload,
                        kind: "file_picker".to_string(),
                        text: act.secondary_payload,
                        value: String::new(),
                        callback,
                        accept,
                        variant: None,
                        read_only: None,
                    });
                }
            }
            PluginActionType::VfsSaveToProject => {
                let filename = act.payload;
                match base64::engine::general_purpose::STANDARD.decode(act.secondary_payload.trim()) {
                    Ok(bytes) => {
                        let res = state.handler.with_project_mut(|proj| {
                            let stored = proj.put_plugin_asset(&pid, &filename, bytes)?;
                            proj.mark_dirty_by(&format!("plugin:{}", pid));
                            Ok::<String, String>(stored)
                        });
                        match res {
                            Some(Ok(_)) => {
                                workspace_modified = true;
                            }
                            Some(Err(err)) => {
                                extra_errors.push(format!("{}: {}", pid, err));
                            }
                            None => {
                                extra_errors.push(format!(
                                    "{}: Cannot save '{}' to /project/ because no project is open.",
                                    pid, filename
                                ));
                            }
                        }
                    }
                    Err(e) => {
                        extra_errors.push(format!("{}: Invalid base64 for '{}': {}", pid, filename, e));
                    }
                }
            }
            PluginActionType::VfsDeleteProjectAsset => {
                let filename = act.payload;
                let removed = state.handler.with_project_mut(|proj| {
                    let ok = proj.remove_plugin_asset(&pid, &filename);
                    if ok {
                        proj.mark_dirty_by(&format!("plugin:{}", pid));
                    }
                    ok
                });
                if removed == Some(true) {
                    workspace_modified = true;
                }
            }
            PluginActionType::UiSetWidgetText => {
                let mut wins = state.plugin_windows.lock();
                if let Some(win) = wins.get_mut(&pid) {
                    if let Some(w) = win.widgets.iter_mut().find(|w| w.id == act.payload) {
                        if w.kind == "label" || w.kind == "button" {
                            w.text = act.secondary_payload;
                        } else {
                            w.value = act.secondary_payload;
                        }
                    }
                    if win.visible {
                        open_window = Some(win.clone());
                    }
                }
            }
            PluginActionType::UiShowWindow => {
                let mut wins = state.plugin_windows.lock();
                if let Some(win) = wins.get_mut(&pid) {
                    win.visible = true;
                    open_window = Some(win.clone());
                }
            }
            PluginActionType::UiCloseWindow => {
                let mut wins = state.plugin_windows.lock();
                if let Some(win) = wins.get_mut(&pid) {
                    win.visible = false;
                }
                open_window = None;
            }
            PluginActionType::UiClearWindow => {
                let mut wins = state.plugin_windows.lock();
                if let Some(win) = wins.get_mut(&pid) {
                    win.widgets.clear();
                    if win.visible {
                        open_window = Some(win.clone());
                    }
                }
            }
            PluginActionType::UiShowMessageBox => {
                let msg = if act.payload.is_empty() {
                    act.secondary_payload
                } else if act.secondary_payload.is_empty() || act.payload == act.secondary_payload {
                    act.payload
                } else {
                    format!("{}: {}", act.payload, act.secondary_payload)
                };
                logs.push(msg.clone());
                if toast_message.is_none() {
                    toast_message = Some(msg);
                }
            }
            PluginActionType::SendPluginMessage => {}
            PluginActionType::EditorAddOverlay => {
                match serde_json::from_str::<PluginOverlayDescriptor>(&act.payload) {
                    Ok(mut desc) => {
                        let plugin_name = state
                            .plugin_manager
                            .lock()
                            .plugins()
                            .into_iter()
                            .find(|p| p.id == pid)
                            .map(|p| p.name)
                            .unwrap_or_else(|| pid.clone());
                        desc.plugin_id = pid.clone();
                        if desc.plugin_name.trim().is_empty() {
                            desc.plugin_name = plugin_name;
                        }
                        if desc.id.trim().is_empty() && !act.secondary_payload.trim().is_empty() {
                            desc.id = act.secondary_payload.trim().to_string();
                        }
                        let mut overlays = state.plugin_overlays.lock();
                        if let Some(pos) = overlays
                            .iter()
                            .position(|o| o.plugin_id == pid && o.id == desc.id)
                        {
                            overlays[pos] = desc;
                            overlays_updated = true;
                        } else {
                            let count = overlays.iter().filter(|o| o.plugin_id == pid).count();
                            if count < MAX_PLUGIN_OVERLAYS_PER_PLUGIN {
                                overlays.push(desc);
                                overlays_updated = true;
                            } else {
                                extra_errors.push(format!(
                                    "{}: Overlay cap ({}) reached for this plugin.",
                                    pid, MAX_PLUGIN_OVERLAYS_PER_PLUGIN
                                ));
                            }
                        }
                    }
                    Err(e) => {
                        extra_errors.push(format!("{}: Invalid overlay payload: {}", pid, e));
                    }
                }
            }
            PluginActionType::EditorRemoveOverlay => {
                let target_id = if !act.payload.trim().is_empty() {
                    act.payload.trim()
                } else {
                    act.secondary_payload.trim()
                };
                let mut overlays = state.plugin_overlays.lock();
                let before = overlays.len();
                overlays.retain(|o| !(o.plugin_id == pid && o.id == target_id));
                if overlays.len() != before {
                    overlays_updated = true;
                }
            }
            PluginActionType::EditorClearOverlays => {
                let mut overlays = state.plugin_overlays.lock();
                let before = overlays.len();
                overlays.retain(|o| o.plugin_id != pid);
                if overlays.len() != before {
                    overlays_updated = true;
                }
            }
            PluginActionType::LinterAddDiagnostic => {
                match serde_json::from_str::<PluginDiagnosticDescriptor>(&act.payload) {
                    Ok(mut desc) => {
                        let plugin_name = state
                            .plugin_manager
                            .lock()
                            .plugins()
                            .into_iter()
                            .find(|p| p.id == pid)
                            .map(|p| p.name)
                            .unwrap_or_else(|| pid.clone());
                        desc.plugin_id = pid.clone();
                        if desc.plugin_name.trim().is_empty() {
                            desc.plugin_name = plugin_name;
                        }
                        if desc.id.trim().is_empty() && !act.secondary_payload.trim().is_empty() {
                            desc.id = act.secondary_payload.trim().to_string();
                        }
                        let mut diags = state.plugin_diagnostics.lock();
                        if let Some(pos) = diags
                            .iter()
                            .position(|d| d.plugin_id == pid && d.id == desc.id)
                        {
                            diags[pos] = desc;
                            diagnostics_updated = true;
                        } else {
                            let count = diags.iter().filter(|d| d.plugin_id == pid).count();
                            if count < MAX_PLUGIN_DIAGNOSTICS_PER_PLUGIN {
                                diags.push(desc);
                                diagnostics_updated = true;
                            } else {
                                extra_errors.push(format!(
                                    "{}: Diagnostic cap ({}) reached for this plugin.",
                                    pid, MAX_PLUGIN_DIAGNOSTICS_PER_PLUGIN
                                ));
                            }
                        }
                    }
                    Err(e) => {
                        extra_errors.push(format!("{}: Invalid diagnostic payload: {}", pid, e));
                    }
                }
            }
            PluginActionType::LinterClearDiagnostics => {
                let mut diags = state.plugin_diagnostics.lock();
                let before = diags.len();
                diags.retain(|d| d.plugin_id != pid);
                if diags.len() != before {
                    diagnostics_updated = true;
                }
            }
            PluginActionType::BrowserOpenUrl => {
                let (title_opt, js_opt, dnt_opt) =
                    parse_browser_open_options(&act.secondary_payload);
                let url_str = act.payload.trim().to_string();
                let parsed_url = match url::Url::parse(&url_str) {
                    Ok(u) => u,
                    Err(_) => {
                        extra_errors.push(format!("{}: Invalid browser URL '{}'", pid, url_str));
                        continue;
                    }
                };
                let allow_http = ensemble_theme::AppSettings::load().flag_allow_http_plugin_browser;
                let scheme_ok = parsed_url.scheme() == "https"
                    || (allow_http && parsed_url.scheme() == "http");
                if !scheme_ok {
                    extra_errors.push(format!(
                        "{}: Blocked non-HTTPS browser URL '{}'",
                        pid, url_str
                    ));
                    continue;
                }
                let url_analysis = analyze_url_security(&url_str);
                if url_analysis.has_homograph_or_non_ascii
                    || url_analysis.is_punycode_idn
                    || url_analysis.violation_summary.is_some()
                {
                    extra_errors.push(format!(
                        "{}: Blocked unsafe browser URL '{}'",
                        pid, url_analysis.character_id_representation
                    ));
                    continue;
                }
                let Some(host) = parsed_url.host_str().map(|h| h.to_ascii_lowercase()) else {
                    extra_errors.push(format!("{}: Browser URL is missing a host", pid));
                    continue;
                };
                let auth_check = {
                    let pm = state.plugin_manager.lock();
                    pm.plugins().into_iter().find(|p| p.id == pid).map(|meta| {
                        if meta.quarantined {
                            Err(format!("Plugin '{}' is quarantined.", meta.name))
                        } else if !meta.enabled {
                            Err(format!("Plugin '{}' is disabled.", meta.name))
                        } else if !meta.permissions.allow_browser {
                            Err(format!(
                                "In-App Browser permission is disabled for '{}'.",
                                meta.name
                            ))
                        } else if !meta.permissions.allow_network
                            || !meta.permissions.is_domain_allowed(&host)
                        {
                            Err(format!(
                                "Domain '{}' is not approved for '{}'.",
                                host, meta.name
                            ))
                        } else {
                            Ok(meta.name)
                        }
                    })
                };
                let plugin_name = match auth_check {
                    Some(Ok(name)) => name,
                    Some(Err(reason)) => {
                        extra_errors.push(format!("{}: {}", pid, reason));
                        continue;
                    }
                    None => {
                        extra_errors.push(format!("{}: Plugin is not installed.", pid));
                        continue;
                    }
                };
                let sid = crate::commands::browser::plugin_session_id(&pid);
                browser_session_opened = Some(sid.clone());
                let app_clone = app.clone();
                let pid_clone = pid.clone();
                tauri::async_runtime::spawn(async move {
                    let st = app_clone.state::<AppState>();
                    if let Err(err) = crate::commands::browser::open_or_focus_plugin_browser(
                        &pid_clone,
                        &plugin_name,
                        &url_str,
                        title_opt,
                        js_opt,
                        dnt_opt,
                        &app_clone,
                        &st,
                    )
                    .await
                    {
                        log::warn!(
                            "Plugin '{}' browser open failed for '{}': {}",
                            pid_clone,
                            url_str,
                            err
                        );
                        crate::commands::browser::record_blocked_navigation(
                            &app_clone,
                            &st,
                            &sid,
                            &err.to_string(),
                        );
                    }
                });
            }
            PluginActionType::BrowserClose => {
                crate::commands::browser::close_plugin_browser_if_open(app, &pid);
            }
        }
    }

    if workspace_modified {
        if let Some((plugin_name, summary)) = auto_snapshot_plugin {
            state.handler.with_project_mut(|proj| {
                proj.commit_post_automation_snapshot(
                    &format!("Plugin ({})", plugin_name),
                    &format!("[Auto · Plugin] {}: {}", plugin_name, summary),
                );
            });
        }
        let _ = app.emit("workspace-updated", ());
    }
    if overlays_updated || diagnostics_updated {
        let _ = app.emit("plugin-editor-state-updated", ());
    }

    let mut errors: Vec<String> = emitted_errors
        .into_iter()
        .map(|(pid, err)| format!("{}: {}", pid, err))
        .collect();
    errors.extend(extra_errors);

    let quarantines = emitted_quarantines
        .into_iter()
        .map(|q| PluginQuarantineDto {
            plugin_id: q.plugin_id,
            plugin_name: q.plugin_name,
            reason: q.reason,
            target_url: q.target_url,
        })
        .collect();

    PluginExecutionResultDto {
        workspace_modified,
        status_message,
        toast_message,
        logs,
        open_window,
        overlays_updated,
        diagnostics_updated,
        browser_session_opened,
        pending_selection_replacement,
        pending_cursor_insert_html,
        quarantines,
        errors,
    }
}

fn parse_browser_open_options(raw: &str) -> (Option<String>, Option<bool>, Option<bool>) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (None, None, None);
    }
    if trimmed.starts_with('{') {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
            let title = val
                .get("title")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let js = val.get("javascriptEnabled").and_then(|v| v.as_bool());
            let dnt = val.get("sendDoNotTrack").and_then(|v| v.as_bool());
            return (title, js, dnt);
        }
    }
    (Some(trimmed.to_string()), None, None)
}

fn sanitize_permissions_against_audit(
    audit: &PluginStaticSecurityAudit,
    requested: PluginPermissionsDto,
) -> PluginPermissions {
    let mut perms = PluginPermissions::from(requested);
    for d in &audit.scan_report.detected_domains {
        perms.allowed_domains.entry(d.clone()).or_insert(false);
    }
    for finding in &audit.scan_report.url_security_findings {
        if finding.violation_summary.is_some() {
            if !finding.parsed_host.is_empty() {
                perms
                    .allowed_domains
                    .insert(finding.parsed_host.to_lowercase(), false);
            }
            if !finding.raw_host.is_empty() {
                perms
                    .allowed_domains
                    .insert(finding.raw_host.to_lowercase(), false);
            }
        }
    }
    perms
}

fn truncate_source_preview(source_code: &str, max_bytes: usize) -> String {
    if source_code.len() <= max_bytes {
        return source_code.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !source_code.is_char_boundary(end) {
        end -= 1;
    }
    format!(
        "{}\n\n... [Source truncated for preview; total size exceeds 64 KB]",
        &source_code[..end]
    )
}

struct SecurityReviewInput<'a> {
    plugin_id: &'a str,
    source_code: &'a str,
    source_kind: &'a str,
    source_label: &'a str,
    source_path: &'a str,
    name_override: Option<&'a str>,
    version_override: Option<&'a str>,
    author_override: Option<&'a str>,
    description_override: Option<&'a str>,
}

fn build_security_review_dto(
    input: SecurityReviewInput<'_>,
    pm: &PluginManager,
) -> PluginSecurityReviewDto {
    let SecurityReviewInput {
        plugin_id,
        source_code,
        source_kind,
        source_label,
        source_path,
        name_override,
        version_override,
        author_override,
        description_override,
    } = input;
    let mut meta = PluginManager::parse_header_metadata(source_code, plugin_id, source_path);
    if let Some(v) = name_override.filter(|s| !s.is_empty()) {
        if meta.name == plugin_id {
            meta.name = v.to_string();
        }
    }
    if let Some(v) = version_override.filter(|s| !s.is_empty()) {
        meta.version = v.to_string();
    }
    if let Some(v) = author_override.filter(|s| !s.is_empty()) {
        if meta.author == "Local Author" {
            meta.author = v.to_string();
        }
    }
    if let Some(v) = description_override.filter(|s| !s.is_empty()) {
        if meta.description.is_empty() {
            meta.description = v.to_string();
        }
    }

    let audit = PluginScanner::audit_script(source_code);
    let (trust_status, trust_source_label) =
        resolve_plugin_provenance(&audit.sha256_hex, input.source_kind);
    let installed_list = pm.plugins();
    let existing = installed_list.iter().find(|p| p.id == plugin_id);
    let already_installed = existing.is_some();
    let existing_version = existing.map(|p| p.version.clone());
    let current_permissions = existing.map(|p| PluginPermissionsDto::from(p.permissions.clone()));

    let mut capabilities = Vec::new();
    let mut unused_capabilities = Vec::new();

    let editor_read_apis: Vec<String> = audit
        .detected_apis
        .iter()
        .filter(|api| api.starts_with("editor.get_") && api.as_str() != "editor.get_clipboard")
        .cloned()
        .collect();
    if audit.scan_report.uses_editor_read || !editor_read_apis.is_empty() {
        capabilities.push(PluginCapabilityItemDto {
            id: "editor_read".to_string(),
            title: "Read chapter and project text".to_string(),
            detail: if audit.uses_multi_chapter_read {
                "Reads across chapters in your open project, including titles, chapter count, text, or Work Skin CSS.".to_string()
            } else {
                "Reads the active chapter, including selected text, plain text, HTML, word count, or Work Skin CSS.".to_string()
            },
            icon: "visibility".to_string(),
            severity: if audit.uses_multi_chapter_read || audit.uses_http_post {
                "elevated".to_string()
            } else {
                "standard".to_string()
            },
            permission_key: Some("allowEditorRead".to_string()),
            apis: editor_read_apis,
        });
    } else {
        unused_capabilities.push("Read chapter text".to_string());
    }

    let editor_write_apis: Vec<String> = audit
        .detected_apis
        .iter()
        .filter(|api| {
            api.starts_with("editor.set_")
                || api.starts_with("editor.insert_")
                || api.as_str() == "editor.replace_selection"
        })
        .cloned()
        .collect();
    if audit.scan_report.uses_editor_write || !editor_write_apis.is_empty() {
        capabilities.push(PluginCapabilityItemDto {
            id: "editor_write".to_string(),
            title: if audit.uses_work_skin_write {
                "Modify chapter HTML and Work Skin CSS".to_string()
            } else {
                "Modify chapter HTML or titles".to_string()
            },
            detail: if audit.uses_work_skin_write {
                "Can insert or replace text in the active chapter and update your project's #workskin CSS.".to_string()
            } else {
                "Can insert, replace, or rewrite HTML content or the title of your active chapter.".to_string()
            },
            icon: "edit_note".to_string(),
            severity: "elevated".to_string(),
            permission_key: Some("allowEditorWrite".to_string()),
            apis: editor_write_apis,
        });
    } else {
        unused_capabilities.push("Modify chapter or Work Skin".to_string());
    }

    let storage_apis: Vec<String> = audit
        .detected_apis
        .iter()
        .filter(|api| api.starts_with("storage."))
        .cloned()
        .collect();
    if audit.scan_report.uses_storage || !storage_apis.is_empty() {
        capabilities.push(PluginCapabilityItemDto {
            id: "storage".to_string(),
            title: "Save plugin data locally".to_string(),
            detail: "Stores key-value settings inside an isolated folder scoped only to this plugin.".to_string(),
            icon: "database".to_string(),
            severity: "standard".to_string(),
            permission_key: Some("allowStorage".to_string()),
            apis: storage_apis,
        });
    } else {
        unused_capabilities.push("Local plugin storage".to_string());
    }

    let ui_apis: Vec<String> = audit
        .detected_apis
        .iter()
        .filter(|api| api.starts_with("ui.") || api.starts_with("status."))
        .cloned()
        .collect();
    if audit.scan_report.uses_ui
        || !ui_apis.is_empty()
        || !audit.toolbar_hooks.is_empty()
        || !audit.context_menu_hooks.is_empty()
    {
        capabilities.push(PluginCapabilityItemDto {
            id: "ui".to_string(),
            title: "Show plugin UI and toolbar actions".to_string(),
            detail: "Creates floating sandbox windows, toolbar buttons, right-click Plugins menu entries, notifications, or status badges.".to_string(),
            icon: "web_asset".to_string(),
            severity: "standard".to_string(),
            permission_key: Some("allowUi".to_string()),
            apis: ui_apis,
        });
    } else {
        unused_capabilities.push("Custom UI windows".to_string());
    }

    let http_net_apis: Vec<String> = audit
        .detected_apis
        .iter()
        .filter(|api| api.as_str() == "http.get" || api.as_str() == "http.post")
        .cloned()
        .collect();
    let requests_outbound_http = audit.uses_http_get || audit.uses_http_post;
    if requests_outbound_http {
        capabilities.push(PluginCapabilityItemDto {
            id: "network".to_string(),
            title: "Send network requests".to_string(),
            detail: "Network access starts off. Approve each host separately. Only localhost and 127.0.0.1 can use HTTP by default.".to_string(),
            icon: "public".to_string(),
            severity: if audit.uses_http_post && audit.scan_report.uses_editor_read {
                "alert".to_string()
            } else {
                "elevated".to_string()
            },
            permission_key: Some("allowNetwork".to_string()),
            apis: http_net_apis,
        });
    } else {
        unused_capabilities.push("Outbound network".to_string());
    }

    if audit.uses_http_inspect {
        capabilities.push(PluginCapabilityItemDto {
            id: "http_inspect".to_string(),
            title: "Inspect URL strings locally".to_string(),
            detail: "Checks URLs for non-HTTPS schemes and deceptive Unicode lookalike characters locally without opening a connection.".to_string(),
            icon: "link".to_string(),
            severity: "standard".to_string(),
            permission_key: None,
            apis: vec!["http.inspect_link".to_string()],
        });
    }

    let ipc_apis: Vec<String> = audit
        .detected_apis
        .iter()
        .filter(|api| api.starts_with("plugins."))
        .cloned()
        .collect();
    if audit.uses_plugin_ipc || !ipc_apis.is_empty() {
        capabilities.push(PluginCapabilityItemDto {
            id: "plugin_ipc".to_string(),
            title: "Communicate with other plugins".to_string(),
            detail: "Sends or receives messages with other enabled plugins through the sandbox message router.".to_string(),
            icon: "hub".to_string(),
            severity: "elevated".to_string(),
            permission_key: None,
            apis: ipc_apis,
        });
    }

    let overlay_apis: Vec<String> = audit
        .detected_apis
        .iter()
        .filter(|api| {
            matches!(
                api.as_str(),
                "editor.add_overlay" | "editor.remove_overlay" | "editor.clear_overlays"
            )
        })
        .cloned()
        .collect();
    if audit.uses_editor_overlays || audit.scan_report.uses_editor_overlays || !overlay_apis.is_empty()
    {
        capabilities.push(PluginCapabilityItemDto {
            id: "editor_overlays".to_string(),
            title: "Show non-destructive editor overlays".to_string(),
            detail: "Draws highlight badges and callout annotations over chapter text without changing saved HTML.".to_string(),
            icon: "highlight".to_string(),
            severity: "standard".to_string(),
            permission_key: Some("allowEditorOverlays".to_string()),
            apis: overlay_apis,
        });
    } else {
        unused_capabilities.push("Rich Text overlays".to_string());
    }

    let linter_apis: Vec<String> = audit
        .detected_apis
        .iter()
        .filter(|api| api.starts_with("linter."))
        .cloned()
        .collect();
    if audit.uses_linter_diagnostics
        || audit.scan_report.uses_linter_diagnostics
        || !linter_apis.is_empty()
    {
        capabilities.push(PluginCapabilityItemDto {
            id: "linter_diagnostics".to_string(),
            title: "Report linter diagnostics".to_string(),
            detail: "Publishes custom error and warning rows into the Diagnostics panel with line jump links.".to_string(),
            icon: "rule".to_string(),
            severity: "standard".to_string(),
            permission_key: Some("allowLinterDiagnostics".to_string()),
            apis: linter_apis,
        });
    } else {
        unused_capabilities.push("Linter diagnostics".to_string());
    }

    let browser_apis: Vec<String> = audit
        .detected_apis
        .iter()
        .filter(|api| api.starts_with("browser."))
        .cloned()
        .collect();
    if audit.uses_browser || audit.scan_report.uses_browser || !browser_apis.is_empty() {
        capabilities.push(PluginCapabilityItemDto {
            id: "browser".to_string(),
            title: "Open isolated in-app browser sessions".to_string(),
            detail: "Requests opening approved HTTPS hosts in a zero-redirect, origin-locked browser window.".to_string(),
            icon: "open_in_browser".to_string(),
            severity: "elevated".to_string(),
            permission_key: Some("allowBrowser".to_string()),
            apis: browser_apis,
        });
    } else {
        unused_capabilities.push("In-app browser".to_string());
    }

    let clipboard_apis: Vec<String> = audit
        .detected_apis
        .iter()
        .filter(|api| api.starts_with("clipboard.") || api.as_str() == "editor.get_clipboard")
        .cloned()
        .collect();
    if audit.uses_clipboard_read || audit.scan_report.uses_clipboard_read {
        capabilities.push(PluginCapabilityItemDto {
            id: "clipboard_read".to_string(),
            title: "Clipboard reading blocked by sandbox".to_string(),
            detail: "This script references clipboard reading APIs. Ensemble blocks ambient clipboard access for plugins.".to_string(),
            icon: "content_paste".to_string(),
            severity: "alert".to_string(),
            permission_key: None,
            apis: clipboard_apis,
        });
    }

    let file_apis: Vec<String> = audit
        .detected_apis
        .iter()
        .filter(|api| api.starts_with("files.") || api.as_str() == "ui.add_file_picker")
        .cloned()
        .collect();
    if audit.uses_external_files || audit.scan_report.uses_external_files || audit.uses_vfs {
        capabilities.push(PluginCapabilityItemDto {
            id: "external_files".to_string(),
            title: "Pick external files into sandboxed pseudo-FS".to_string(),
            detail: "When enabled, you can choose files from your computer to copy into this plugin's isolated virtual filesystem (/picked/, /storage/, or /project/). Host directory paths are never exposed.".to_string(),
            icon: "folder_managed".to_string(),
            severity: if audit.uses_http_post {
                "alert".to_string()
            } else {
                "elevated".to_string()
            },
            permission_key: Some("allowExternalFiles".to_string()),
            apis: file_apis,
        });
    } else {
        unused_capabilities.push("External file picker (pseudo-FS)".to_string());
    }

    let mut hooks = Vec::new();
    for label in &audit.toolbar_hooks {
        hooks.push(format!("Toolbar action: {}", label));
    }
    for label in &audit.context_menu_hooks {
        hooks.push(format!("Right-click Plugins menu: {}", label));
    }
    if audit.runs_on_chapter_change {
        hooks.push("Automatic trigger: runs when switching chapters (@on_chapter_change)".to_string());
    }
    if audit.runs_top_level_code {
        hooks.push("Startup script: executes top-level statements when loaded".to_string());
    }

    let url_findings = audit
        .scan_report
        .url_security_findings
        .iter()
        .map(|f| PluginUrlFindingDto {
            raw_url: f.raw_url.clone(),
            scheme: f.scheme.clone(),
            is_https: f.is_https,
            host: if !f.raw_host.is_empty() {
                f.raw_host.clone()
            } else {
                f.parsed_host.clone()
            },
            has_homograph_or_non_ascii: f.has_homograph_or_non_ascii,
            is_punycode_idn: f.is_punycode_idn,
            character_id_representation: f.character_id_representation.clone(),
            violation_summary: f.violation_summary.clone(),
        })
        .collect();

    PluginSecurityReviewDto {
        plugin_id: plugin_id.to_string(),
        name: meta.name,
        version: meta.version,
        author: meta.author,
        description: meta.description,
        source_kind: source_kind.to_string(),
        source_label: source_label.to_string(),
        source_path: source_path.to_string(),
        already_installed,
        existing_version,
        sha256_hex: audit.sha256_hex,
        trust_status,
        trust_source_label,
        byte_size: audit.byte_size,
        line_count: audit.line_count,
        syntax_valid: audit.syntax_valid,
        syntax_error: audit.syntax_error,
        risk_level: audit.risk_level,
        risk_reasons: audit.risk_reasons,
        capabilities,
        unused_capabilities,
        hooks,
        uses_network: requests_outbound_http || audit.scan_report.uses_network,
        uses_http_get: audit.uses_http_get,
        uses_http_post: audit.uses_http_post,
        uses_http_inspect: audit.uses_http_inspect,
        uses_dynamic_urls: audit.uses_dynamic_urls,
        uses_editor_overlays: audit.uses_editor_overlays || audit.scan_report.uses_editor_overlays,
        uses_linter_diagnostics: audit.uses_linter_diagnostics
            || audit.scan_report.uses_linter_diagnostics,
        uses_browser: audit.uses_browser || audit.scan_report.uses_browser,
        uses_clipboard_read: audit.uses_clipboard_read || audit.scan_report.uses_clipboard_read,
        uses_external_files: audit.uses_external_files || audit.scan_report.uses_external_files,
        uses_vfs: audit.uses_vfs || audit.scan_report.uses_vfs,
        detected_domains: audit.scan_report.detected_domains,
        url_findings,
        recommended_permissions: PluginPermissionsDto::from(audit.recommended_permissions),
        current_permissions,
        source_preview: truncate_source_preview(source_code, 65_536),
    }
}

#[tauri::command]
pub fn list_installed_plugins(state: State<'_, AppState>) -> AppResult<Vec<PluginInfoDto>> {
    let pm = state.plugin_manager.lock();
    Ok(collect_installed_plugins(&pm))
}

#[tauri::command]
pub async fn pick_plugin_file(
    app_handle: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<Option<String>> {
    let (tx, rx) = tokio::sync::oneshot::channel::<Option<FilePath>>();
    app_handle
        .dialog()
        .file()
        .add_filter("Ensemble Plugin (.er)", &["er"])
        .pick_file(move |picked| {
            let _ = tx.send(picked);
        });

    let selected = rx.await.unwrap_or(None);
    let path_buf = match selected {
        Some(FilePath::Path(p)) => p,
        Some(FilePath::Url(u)) => match u.to_file_path() {
            Ok(p) => p,
            Err(_) => return Ok(None),
        },
        None => return Ok(None),
    };
    state.approved_paths.lock().approve_plugin_file(&path_buf);
    Ok(Some(path_buf.to_string_lossy().to_string()))
}

#[tauri::command]
pub fn inspect_local_plugin(
    path: String,
    state: State<'_, AppState>,
) -> AppResult<PluginSecurityReviewDto> {
    let file_path = {
        let approved = state.approved_paths.lock();
        validate_plugin_file_path(&path, &approved)?
    };
    let source = fs::read_to_string(&file_path)?;
    let canonical_str = file_path.to_string_lossy().to_string();
    let plugin_id = file_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("plugin");
    let source_label = file_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("local.er");

    let pm = state.plugin_manager.lock();
    Ok(build_security_review_dto(
        SecurityReviewInput {
            plugin_id,
            source_code: &source,
            source_kind: "local",
            source_label,
            source_path: &canonical_str,
            name_override: None,
            version_override: None,
            author_override: None,
            description_override: None,
        },
        &pm,
    ))
}

#[tauri::command]
pub fn inspect_sample_plugin(
    plugin_id: String,
    state: State<'_, AppState>,
) -> AppResult<PluginSecurityReviewDto> {
    let sample = BUILTIN_SAMPLE_PLUGINS
        .iter()
        .find(|item| item.id == plugin_id)
        .ok_or_else(|| AppError::Plugin(format!("Sample plugin '{}' not found", plugin_id)))?;

    let pm = state.plugin_manager.lock();
    Ok(build_security_review_dto(
        SecurityReviewInput {
            plugin_id: sample.id,
            source_code: sample.source,
            source_kind: "sample",
            source_label: sample.filename,
            source_path: sample.filename,
            name_override: Some(sample.name),
            version_override: Some(sample.version),
            author_override: Some(sample.author),
            description_override: Some(sample.description),
        },
        &pm,
    ))
}

#[tauri::command]
pub fn inspect_installed_plugin(
    plugin_id: String,
    state: State<'_, AppState>,
) -> AppResult<PluginSecurityReviewDto> {
    let pm = state.plugin_manager.lock();
    let meta = pm
        .plugins()
        .into_iter()
        .find(|p| p.id == plugin_id)
        .ok_or_else(|| AppError::Plugin(format!("Plugin '{}' is not installed", plugin_id)))?;

    let file_path = Path::new(&meta.file_path);
    let source = if !meta.file_path.is_empty() && file_path.is_file() {
        fs::read_to_string(file_path)?
    } else if let Some(sample) = BUILTIN_SAMPLE_PLUGINS.iter().find(|s| s.id == plugin_id) {
        sample.source.to_string()
    } else {
        return Err(AppError::Plugin(format!(
            "Source script file not found on disk for '{}'",
            meta.name
        )));
    };

    let source_label = file_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(&meta.id);

    Ok(build_security_review_dto(
        SecurityReviewInput {
            plugin_id: &meta.id,
            source_code: &source,
            source_kind: "installed",
            source_label,
            source_path: &meta.file_path,
            name_override: Some(&meta.name),
            version_override: Some(&meta.version),
            author_override: Some(&meta.author),
            description_override: Some(&meta.description),
        },
        &pm,
    ))
}

#[tauri::command]
pub fn update_plugin_permissions(
    plugin_id: String,
    permissions: PluginPermissionsDto,
    state: State<'_, AppState>,
) -> AppResult<Vec<PluginInfoDto>> {
    let mut pm = state.plugin_manager.lock();
    let meta = pm
        .plugins()
        .into_iter()
        .find(|p| p.id == plugin_id)
        .ok_or_else(|| AppError::Plugin(format!("Plugin '{}' is not installed", plugin_id)))?;

    let file_path = Path::new(&meta.file_path);
    let audit = if !meta.file_path.is_empty() && file_path.is_file() {
        fs::read_to_string(file_path)
            .ok()
            .map(|src| PluginScanner::audit_script(&src))
    } else {
        None
    };

    let sanitized = match audit {
        Some(ref a) => sanitize_permissions_against_audit(a, permissions),
        None => PluginPermissions::from(permissions),
    };
    pm.update_plugin_permissions(&plugin_id, sanitized);
    Ok(collect_installed_plugins(&pm))
}

#[tauri::command]
pub fn list_sample_plugin_catalog(
    state: State<'_, AppState>,
) -> AppResult<Vec<SamplePluginCatalogItemDto>> {
    let pm = state.plugin_manager.lock();
    let installed_ids: Vec<String> = pm.plugins().into_iter().map(|p| p.id).collect();
    drop(pm);

    let catalog = BUILTIN_SAMPLE_PLUGINS
        .iter()
        .map(|item| SamplePluginCatalogItemDto {
            id: item.id.to_string(),
            filename: item.filename.to_string(),
            name: item.name.to_string(),
            version: item.version.to_string(),
            author: item.author.to_string(),
            description: item.description.to_string(),
            category: item.category.to_string(),
            scopes: item
                .scopes
                .iter()
                .map(|(label, kind)| PluginPermissionScopeDto {
                    label: (*label).to_string(),
                    kind: (*kind).to_string(),
                })
                .collect(),
            installed: installed_ids.iter().any(|id| id == item.id),
        })
        .collect();

    Ok(catalog)
}

#[tauri::command]
pub fn install_sample_plugin(
    plugin_id: String,
    permissions: Option<PluginPermissionsDto>,
    on_progress: Channel<PluginInstallProgressEvent>,
    state: State<'_, AppState>,
) -> AppResult<Vec<PluginInfoDto>> {
    let sample = BUILTIN_SAMPLE_PLUGINS
        .iter()
        .find(|item| item.id == plugin_id)
        .ok_or_else(|| AppError::Plugin(format!("Sample plugin '{}' not found", plugin_id)))?;

    let _ = on_progress.send(PluginInstallProgressEvent::Started {
        plugin_id: sample.id.to_string(),
        name: sample.name.to_string(),
    });

    let _ = on_progress.send(PluginInstallProgressEvent::Progress {
        plugin_id: sample.id.to_string(),
        percent: 35,
        stage: "Writing .er script to plugins directory...".to_string(),
    });

    let dest_path = PluginManager::plugins_dir().join(sample.filename);
    fs::write(&dest_path, sample.source.as_bytes())?;

    let _ = on_progress.send(PluginInstallProgressEvent::Progress {
        plugin_id: sample.id.to_string(),
        percent: 75,
        stage: "Validating AST and sandbox permissions...".to_string(),
    });

    let perms_override = permissions.map(|p| {
        let audit = PluginScanner::audit_script(sample.source);
        sanitize_permissions_against_audit(&audit, p)
    });

    let mut pm = state.plugin_manager.lock();
    if let Err(err) = pm.load_plugin_from_file_with_permissions(&dest_path, perms_override) {
        let _ = on_progress.send(PluginInstallProgressEvent::Completed {
            plugin_id: sample.id.to_string(),
            success: false,
            message: err.clone(),
        });
        return Err(AppError::Plugin(err));
    }

    let _ = on_progress.send(PluginInstallProgressEvent::Completed {
        plugin_id: sample.id.to_string(),
        success: true,
        message: format!("Installed {}", sample.name),
    });

    Ok(collect_installed_plugins(&pm))
}

#[tauri::command]
pub fn install_local_plugin(
    path: String,
    permissions: Option<PluginPermissionsDto>,
    state: State<'_, AppState>,
) -> AppResult<Vec<PluginInfoDto>> {
    let file_path = {
        let approved = state.approved_paths.lock();
        validate_plugin_file_path(&path, &approved)?
    };

    let source = fs::read_to_string(&file_path)?;
    let perms_override = permissions.map(|p| {
        let audit = PluginScanner::audit_script(&source);
        sanitize_permissions_against_audit(&audit, p)
    });

    let mut pm = state.plugin_manager.lock();
    pm.load_plugin_from_file_with_permissions(&file_path, perms_override)
        .map_err(AppError::Plugin)?;
    Ok(collect_installed_plugins(&pm))
}

#[tauri::command]
pub fn toggle_plugin_enabled(
    plugin_id: String,
    enabled: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<Vec<PluginInfoDto>> {
    let mut pm = state.plugin_manager.lock();
    pm.set_plugin_enabled(&plugin_id, enabled);
    let list = collect_installed_plugins(&pm);
    drop(pm);

    if !enabled {
        let changed = clear_plugin_editor_state(&state, &plugin_id);
        if changed {
            let _ = app.emit("plugin-editor-state-updated", ());
        }
        crate::commands::browser::close_plugin_browser_if_open(&app, &plugin_id);
    }
    Ok(list)
}

#[tauri::command]
pub fn uninstall_plugin(
    plugin_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<Vec<PluginInfoDto>> {
    let mut pm = state.plugin_manager.lock();
    pm.uninstall_plugin(&plugin_id).map_err(AppError::Plugin)?;
    let list = collect_installed_plugins(&pm);
    drop(pm);

    state.plugin_windows.lock().remove(&plugin_id);
    let changed = clear_plugin_editor_state(&state, &plugin_id);
    if changed {
        let _ = app.emit("plugin-editor-state-updated", ());
    }
    crate::commands::browser::close_plugin_browser_if_open(&app, &plugin_id);
    Ok(list)
}

fn clear_plugin_editor_state(state: &AppState, plugin_id: &str) -> bool {
    let mut changed = false;
    {
        let mut overlays = state.plugin_overlays.lock();
        let before = overlays.len();
        overlays.retain(|o| o.plugin_id != plugin_id);
        if overlays.len() != before {
            changed = true;
        }
    }
    {
        let mut diags = state.plugin_diagnostics.lock();
        let before = diags.len();
        diags.retain(|d| d.plugin_id != plugin_id);
        if diags.len() != before {
            changed = true;
        }
    }
    changed
}

#[tauri::command]
pub async fn run_plugin_action(
    plugin_id: String,
    func_name: String,
    selected_text: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<PluginExecutionResultDto> {
    let sel = selected_text.unwrap_or_default();
    let has_active_selection = !sel.is_empty();
    let ctx = build_host_context(&state, BTreeMap::new(), sel, Some(&plugin_id));
    let pm_arc = std::sync::Arc::clone(&state.plugin_manager);
    let pid = plugin_id.clone();
    let fname = func_name.clone();

    let (actions, errors, quarantines) = tokio::task::spawn_blocking(move || -> AppResult<_> {
        let mut pm = pm_arc.lock();
        let plugin_meta = pm
            .plugins()
            .into_iter()
            .find(|p| p.id == pid)
            .ok_or_else(|| AppError::Plugin(format!("Plugin '{}' is not installed", pid)))?;
        if plugin_meta.quarantined {
            return Err(AppError::Plugin(format!(
                "Plugin '{}' is quarantined: {}",
                plugin_meta.name, plugin_meta.quarantine_reason
            )));
        }
        if !plugin_meta.enabled {
            return Err(AppError::Plugin(format!(
                "Plugin '{}' is disabled. Enable it before running actions.",
                plugin_meta.name
            )));
        }

        pm.trigger_plugin_action(&pid, &fname, &ctx);
        Ok((
            pm.take_emitted_actions(),
            pm.take_emitted_errors(),
            pm.take_emitted_quarantines(),
        ))
    })
    .await
    .map_err(|e| AppError::Plugin(format!("Plugin worker task failed: {}", e)))??;

    Ok(apply_pending_actions(
        &app,
        &state,
        actions,
        errors,
        quarantines,
        Some(format!("Executed {} on {}", func_name, plugin_id)),
        has_active_selection,
    ))
}

#[tauri::command]
pub async fn trigger_plugin_widget_callback(
    plugin_id: String,
    widget_id: String,
    callback: String,
    widget_values: BTreeMap<String, String>,
    selected_text: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<PluginExecutionResultDto> {
    {
        let mut wins = state.plugin_windows.lock();
        if let Some(win) = wins.get_mut(&plugin_id) {
            for w in &mut win.widgets {
                if let Some(val) = widget_values.get(&w.id) {
                    w.value = val.clone();
                }
            }
        }
    }

    let sel = selected_text.unwrap_or_default();
    let has_active_selection = !sel.is_empty();
    let ctx = build_host_context(&state, widget_values, sel, Some(&plugin_id));
    let pm_arc = std::sync::Arc::clone(&state.plugin_manager);
    let pid = plugin_id.clone();
    let wid = widget_id.clone();
    let cb = callback.clone();

    let (actions, errors, quarantines) = tokio::task::spawn_blocking(move || {
        let mut pm = pm_arc.lock();
        pm.trigger_ui_widget_callback(&pid, &cb, &wid, &ctx);
        (
            pm.take_emitted_actions(),
            pm.take_emitted_errors(),
            pm.take_emitted_quarantines(),
        )
    })
    .await
    .map_err(|e| AppError::Plugin(format!("Plugin worker task failed: {}", e)))?;

    let mut result = apply_pending_actions(
        &app,
        &state,
        actions,
        errors,
        quarantines,
        Some(format!("Triggered {} ({})", callback, widget_id)),
        has_active_selection,
    );

    if result.open_window.is_none() {
        let wins = state.plugin_windows.lock();
        if let Some(win) = wins.get(&plugin_id) {
            if win.visible {
                result.open_window = Some(win.clone());
            }
        }
    }

    Ok(result)
}

#[tauri::command]
pub fn get_plugin_window(
    plugin_id: String,
    state: State<'_, AppState>,
) -> AppResult<Option<PluginWindowDescriptor>> {
    let wins = state.plugin_windows.lock();
    Ok(wins.get(&plugin_id).cloned())
}

#[tauri::command]
pub fn get_plugin_overlays(
    state: State<'_, AppState>,
) -> AppResult<Vec<PluginOverlayDescriptor>> {
    Ok(state.plugin_overlays.lock().clone())
}

#[tauri::command]
pub fn clear_plugin_overlays(
    plugin_id: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<Vec<PluginOverlayDescriptor>> {
    let remaining = {
        let mut overlays = state.plugin_overlays.lock();
        if let Some(pid) = plugin_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            overlays.retain(|o| o.plugin_id != pid);
        } else {
            overlays.clear();
        }
        overlays.clone()
    };
    let _ = app.emit("plugin-editor-state-updated", ());
    Ok(remaining)
}

#[tauri::command]
pub fn get_plugin_diagnostics(
    state: State<'_, AppState>,
) -> AppResult<Vec<PluginDiagnosticDescriptor>> {
    Ok(state.plugin_diagnostics.lock().clone())
}

#[tauri::command]
pub fn clear_plugin_diagnostics(
    plugin_id: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<Vec<PluginDiagnosticDescriptor>> {
    let remaining = {
        let mut diags = state.plugin_diagnostics.lock();
        if let Some(pid) = plugin_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            diags.retain(|d| d.plugin_id != pid);
        } else {
            diags.clear();
        }
        diags.clone()
    };
    let _ = app.emit("plugin-editor-state-updated", ());
    Ok(remaining)
}

fn trusted_plugin_hashes_path() -> PathBuf {
    AppPaths::app_config_dir().join("trusted_plugin_hashes.json")
}

fn load_trusted_plugin_hashes() -> BTreeMap<String, String> {
    let path = trusted_plugin_hashes_path();
    let Ok(bytes) = fs::read(path) else {
        return BTreeMap::new();
    };
    serde_json::from_slice::<BTreeMap<String, String>>(&bytes).unwrap_or_default()
}

fn resolve_plugin_provenance(sha256_hex: &str, source_kind: &str) -> (String, String) {
    let norm = sha256_hex.trim().to_ascii_lowercase();
    for sample in BUILTIN_SAMPLE_PLUGINS {
        let sample_audit = PluginScanner::audit_script(sample.source);
        if sample_audit.sha256_hex.eq_ignore_ascii_case(&norm) {
            return (
                "bundled_verified".to_string(),
                format!("Ensemble Bundled Sample ({})", sample.name),
            );
        }
    }
    if source_kind == "sample" {
        return (
            "bundled_verified".to_string(),
            "Ensemble Bundled Sample".to_string(),
        );
    }
    if let Some(label) = load_trusted_plugin_hashes().get(&norm) {
        return (
            "user_trusted".to_string(),
            format!("Local Trusted Hash ({})", label),
        );
    }
    (
        "unverified".to_string(),
        "Unverified Script (No Signature or Local Trust Entry)".to_string(),
    )
}

#[tauri::command]
pub fn trust_plugin_hash(sha256_hex: String, label: String) -> AppResult<()> {
    let clean = sha256_hex.trim().to_ascii_lowercase();
    if clean.len() != 64 || !clean.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(AppError::Validation(
            "Expected a 64-character hexadecimal SHA-256 hash.".to_string(),
        ));
    }
    let clean_label: String = label
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(80)
        .collect();
    let display_label = if clean_label.is_empty() {
        "Verified Publisher Hash".to_string()
    } else {
        clean_label
    };
    let mut map = load_trusted_plugin_hashes();
    map.insert(clean, display_label);
    let json = serde_json::to_vec_pretty(&map)?;
    ensemble_core::fs_secure::write_private_file(&trusted_plugin_hashes_path(), &json)?;
    Ok(())
}

#[tauri::command]
pub fn get_marketplace_repo_url() -> AppResult<String> {
    if let Ok(text) = fs::read_to_string(marketplace_repo_config_path()) {
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            return Ok(trimmed.to_string());
        }
    }
    Ok(DEFAULT_MARKETPLACE_REPO_URL.to_string())
}

#[tauri::command]
pub fn set_marketplace_repo_url(url: String) -> AppResult<String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation(
            "Marketplace repository URL cannot be empty".to_string(),
        ));
    }
    let parsed = url::Url::parse(trimmed)
        .map_err(|_| AppError::Validation("Enter a valid repository URL".to_string()))?;
    if parsed.scheme() != "https" {
        return Err(AppError::Validation(
            "Marketplace repository URL must use https://".to_string(),
        ));
    }

    ensemble_core::fs_secure::write_private_file(&marketplace_repo_config_path(), trimmed.as_bytes())?;
    Ok(trimmed.to_string())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginVfsListDto {
    pub entries: Vec<PluginVfsEntry>,
    pub allow_external_files: bool,
    pub has_active_project: bool,
    pub total_disk_bytes: usize,
    pub max_disk_bytes: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginVfsPickResultDto {
    pub entry: PluginVfsEntry,
    pub execution: Option<PluginExecutionResultDto>,
}

fn require_plugin_vfs_context(
    state: &AppState,
    plugin_id: &str,
) -> AppResult<(PluginMetadata, PluginVfsStore)> {
    let pm = state.plugin_manager.lock();
    let meta = pm
        .plugins()
        .into_iter()
        .find(|p| p.id == plugin_id)
        .ok_or_else(|| AppError::Plugin(format!("Plugin '{}' is not installed.", plugin_id)))?;
    let secret = pm
        .plugin_secret_uidp(plugin_id)
        .ok_or_else(|| AppError::Plugin(format!("Sandbox store unavailable for '{}'.", plugin_id)))?;
    Ok((meta, PluginVfsStore::for_secret(&secret)))
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginVfsPickRequestDto {
    pub plugin_id: String,
    pub accept_extensions: Option<Vec<String>>,
    pub destination: Option<String>,
    pub widget_id: Option<String>,
    pub callback: Option<String>,
    pub widget_values: Option<BTreeMap<String, String>>,
}

#[tauri::command]
pub async fn pick_plugin_sandbox_files(
    request: PluginVfsPickRequestDto,
    app_handle: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<Option<PluginVfsPickResultDto>> {
    let PluginVfsPickRequestDto {
        plugin_id,
        accept_extensions,
        destination,
        widget_id,
        callback,
        widget_values,
    } = request;
    let (meta, store) = require_plugin_vfs_context(&state, &plugin_id)?;
    if meta.quarantined {
        return Err(AppError::Plugin(format!(
            "Plugin '{}' is quarantined and cannot receive files.",
            meta.name
        )));
    }
    if !meta.enabled {
        return Err(AppError::Plugin(format!(
            "Plugin '{}' is disabled. Enable it before attaching files.",
            meta.name
        )));
    }
    if !meta.permissions.allow_external_files {
        return Err(AppError::Validation(
            "External file picking is disabled for this plugin. Enable 'Allow grabbing files outside Ensemble's boundary' in Plugins > Permissions first.".to_string(),
        ));
    }

    let (tx, rx) = tokio::sync::oneshot::channel::<Option<FilePath>>();
    let mut dialog = app_handle.dialog().file();
    if let Some(exts) = accept_extensions {
        let clean_exts: Vec<String> = exts
            .into_iter()
            .map(|e| e.trim().trim_start_matches('.').to_ascii_lowercase())
            .filter(|e| !e.is_empty() && e.chars().all(|c| c.is_ascii_alphanumeric()))
            .take(24)
            .collect();
        if !clean_exts.is_empty() {
            let refs: Vec<&str> = clean_exts.iter().map(String::as_str).collect();
            dialog = dialog.add_filter("Allowed Plugin Files", &refs);
        }
    }
    dialog.pick_file(move |picked| {
        let _ = tx.send(picked);
    });

    let selected = rx.await.unwrap_or(None);
    let host_path = match selected {
        Some(FilePath::Path(p)) => p,
        Some(FilePath::Url(u)) => match u.to_file_path() {
            Ok(p) => p,
            Err(_) => return Ok(None),
        },
        None => return Ok(None),
    };

    let mut entry = store
        .import_host_file_into_picked(&host_path)
        .map_err(AppError::Plugin)?;

    if destination
        .as_deref()
        .is_some_and(|d| d.trim().eq_ignore_ascii_case("project"))
    {
        let bytes = store
            .read_disk_bytes(VfsMount::Picked, &entry.name)
            .map_err(AppError::Plugin)?;
        let saved = state.handler.with_project_mut(|proj| {
            proj.put_plugin_asset(&plugin_id, &entry.name, bytes.clone())?;
            proj.mark_dirty_by(&format!("plugin-file:{}", plugin_id));
            PluginVfsStore::project_entry(&entry.name, &bytes)
        });
        match saved {
            Some(Ok(proj_entry)) => {
                entry = proj_entry;
                let _ = app_handle.emit("workspace-updated", ());
            }
            Some(Err(err)) => return Err(AppError::Plugin(err)),
            None => {
                return Err(AppError::Validation(
                    "No project is currently open to save this file into.".to_string(),
                ));
            }
        }
    }

    let mut execution: Option<PluginExecutionResultDto> = None;
    let mut merged_values = widget_values.unwrap_or_default();
    if let Some(wid) = widget_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        merged_values.insert(wid.to_string(), entry.virtual_path.clone());
        let mut wins = state.plugin_windows.lock();
        if let Some(win) = wins.get_mut(&plugin_id) {
            for w in &mut win.widgets {
                if w.id == wid {
                    w.value = entry.virtual_path.clone();
                } else if let Some(val) = merged_values.get(&w.id) {
                    w.value = val.clone();
                }
            }
        }
    }

    if let Some(cb) = callback.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let cb_widget_id = widget_id.as_deref().unwrap_or("file_picker").to_string();
        let ctx = build_host_context(&state, merged_values, String::new(), Some(&plugin_id));
        let (actions, errors, quarantines) = {
            let mut pm = state.plugin_manager.lock();
            pm.trigger_ui_widget_callback(&plugin_id, cb, &cb_widget_id, &ctx);
            (
                pm.take_emitted_actions(),
                pm.take_emitted_errors(),
                pm.take_emitted_quarantines(),
            )
        };
        let mut exec = apply_pending_actions(
            &app_handle,
            &state,
            actions,
            errors,
            quarantines,
            Some(format!("Attached {} into sandbox", entry.virtual_path)),
            false,
        );
        if exec.open_window.is_none() {
            let wins = state.plugin_windows.lock();
            if let Some(win) = wins.get(&plugin_id) {
                if win.visible {
                    exec.open_window = Some(win.clone());
                }
            }
        }
        execution = Some(exec);
    }

    Ok(Some(PluginVfsPickResultDto { entry, execution }))
}

#[tauri::command]
pub fn list_plugin_vfs_files(
    plugin_id: String,
    state: State<'_, AppState>,
) -> AppResult<PluginVfsListDto> {
    let (meta, store) = require_plugin_vfs_context(&state, &plugin_id)?;
    let mut entries = store.list_disk_entries(None);
    let (total_disk_bytes, _) = store.disk_usage();

    let (has_active_project, project_entries) = {
        let ws_arc = state.handler.workspace();
        let ws = ws_arc.lock();
        if let Some(proj) = ws.project.as_ref() {
            let mut list = Vec::new();
            for (name, bytes) in proj.plugin_assets_for(&plugin_id) {
                if let Ok(entry) = PluginVfsStore::project_entry(&name, &bytes) {
                    list.push(entry);
                }
            }
            (true, list)
        } else {
            (false, Vec::new())
        }
    };
    entries.extend(project_entries);
    entries.sort_by(|a, b| a.virtual_path.cmp(&b.virtual_path));

    Ok(PluginVfsListDto {
        entries,
        allow_external_files: meta.permissions.allow_external_files,
        has_active_project,
        total_disk_bytes,
        max_disk_bytes: MAX_VFS_TOTAL_BYTES,
    })
}

#[tauri::command]
pub fn copy_plugin_vfs_file(
    plugin_id: String,
    source_virtual_path: String,
    destination_mount: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<PluginVfsEntry> {
    let (_meta, store) = require_plugin_vfs_context(&state, &plugin_id)?;
    let (src_mount, src_name) =
        parse_virtual_path(&source_virtual_path).map_err(AppError::Validation)?;
    let dst_mount = VfsMount::parse_name(&destination_mount).map_err(AppError::Validation)?;
    if dst_mount == VfsMount::Picked {
        return Err(AppError::Validation(
            "Destination mount must be 'storage' or 'project'.".to_string(),
        ));
    }

    let bytes = match src_mount {
        VfsMount::Picked | VfsMount::Storage => store
            .read_disk_bytes(src_mount, &src_name)
            .map_err(AppError::Plugin)?,
        VfsMount::Project => {
            let safe = sanitize_vfs_filename(&src_name).map_err(AppError::Validation)?;
            let found = state.handler.with_project_mut(|proj| {
                proj.plugin_assets_for(&plugin_id).get(&safe).cloned()
            });
            match found.flatten() {
                Some(data) => data,
                None => {
                    return Err(AppError::Plugin(format!(
                        "Project asset '{}' not found.",
                        source_virtual_path
                    )));
                }
            }
        }
    };

    if bytes.len() > MAX_VFS_FILE_BYTES {
        return Err(AppError::Plugin(format!(
            "File exceeds maximum size ({} bytes).",
            MAX_VFS_FILE_BYTES
        )));
    }

    match dst_mount {
        VfsMount::Storage => store
            .write_storage_bytes(&src_name, &bytes)
            .map_err(AppError::Plugin),
        VfsMount::Project => {
            let res = state.handler.with_project_mut(|proj| {
                proj.put_plugin_asset(&plugin_id, &src_name, bytes.clone())?;
                proj.mark_dirty_by(&format!("plugin-file:{}", plugin_id));
                PluginVfsStore::project_entry(&src_name, &bytes)
            });
            match res {
                Some(Ok(entry)) => {
                    let _ = app.emit("workspace-updated", ());
                    Ok(entry)
                }
                Some(Err(err)) => Err(AppError::Plugin(err)),
                None => Err(AppError::Validation(
                    "Open or create a project before saving plugin files into the project archive."
                        .to_string(),
                )),
            }
        }
        VfsMount::Picked => unreachable!(),
    }
}

#[tauri::command]
pub fn delete_plugin_vfs_file(
    plugin_id: String,
    virtual_path: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<bool> {
    let (_meta, store) = require_plugin_vfs_context(&state, &plugin_id)?;
    let (mount, name) = parse_virtual_path(&virtual_path).map_err(AppError::Validation)?;
    match mount {
        VfsMount::Picked | VfsMount::Storage => store
            .delete_disk_file(mount, &name)
            .map_err(AppError::Plugin),
        VfsMount::Project => {
            let removed = state.handler.with_project_mut(|proj| {
                let ok = proj.remove_plugin_asset(&plugin_id, &name);
                if ok {
                    proj.mark_dirty_by(&format!("plugin-file:{}", plugin_id));
                }
                ok
            });
            if removed == Some(true) {
                let _ = app.emit("workspace-updated", ());
                Ok(true)
            } else {
                Ok(false)
            }
        }
    }
}
