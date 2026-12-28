<img src="resources/icon.png" width="100" height="100" align="left" alt="Ensemble logo">

# Ensemble

<p align="left">
  <strong>Next-Gen Desktop AO3 Writing Studio, Work Skin Composer & Narrative Workspace</strong>
</p>

>[!NOTE]
>A rust implementation of this software is in the works, check [here](https://github.com/Mizumo-prjkt/ensemble/tree/rust-impl).

<p align="left">
  Ensemble is a desktop creative writing studio built for Archive of Our Own (AO3) authors using <strong>Tauri v2</strong>, <strong>React 19</strong>, <strong>TypeScript</strong>, and a 10-crate <strong>Rust</strong> backend workspace. It combines a TipTap/ProseMirror rich text editor, CodeMirror 6 Raw HTML and Work Skin CSS editors, an isolated Shadow DOM live <code>#workskin</code> preview, AO3 HTML sanitization and inline diagnostics, visual lore mapping (<code>.grph</code>), revision snapshots, sandboxed <code>.er</code> plugins, an embedded Model Context Protocol (MCP) server, native cloud agent integrations (Google Antigravity <code>agy</code> and OpenAI Codex), and optional local <code>llama.cpp</code> tooling inside portable <code>.ao3proj</code> archives (PKZIP by default, with opt-in Beta native Zstandard compression and an experimental <code>.eff</code> preview format).
</p>

<br clear="left"/>

> [!NOTE]
> Ensemble v1.3.0 has transitioned from its legacy GTK4/Libadwaita and Qt 6 shells to **Tauri v2 + React 19 + TypeScript**, keeping UI-agnostic Rust domain crates while delivering an Editorial Material 3 desktop interface across Linux and Windows.

---

## Key Features

- **Editorial Material 3 Desktop Shell & Customizer:** Custom 40px frameless Tauri titlebar with edge resize handles, `AO3 Reversi` dark mode, `Paper Light`, `OLED Darker`, `Follow System`, and optional `Material You` wallpaper accent extraction, paired with bundled offline fonts (`Plus Jakarta Sans`, `Literata`, `IBM Plex Mono`, and `Material Symbols Rounded`). Customize accent hex, surface tint, texture, corner style, density, and button feel with live preview. All dropdowns use a unified portaled Material 3 Expressive `SelectField` component with size/width variants (`sm`/`md`, `compact`/`md`/`auto`) and zero raw `<select>` controls. Localized in **English** and **Filipino / Taglish (`fil-PH`)** with a starter `_template` for additional languages.
- **Three-Mode Synchronized Editor (Zero State Loss):** Switch freely between **Rich Text** (TipTap/ProseMirror configured with an AO3-safe HTML schema and `span`/`div` Work Skin class support), **Raw HTML** (CodeMirror 6), and **Work Skin CSS** (CodeMirror 6) while preserving scroll position, cursor selection, and undo history.
- **Material 3 Context Menu (No Native `Inspect Element`):** Custom right-click menu across Rich Text, Raw HTML, Work Skin CSS, **Live Preview**, and text inputs with a quick formatting strip, `Work Skin Style` apply/remove submenu, `Plugins` submenu for launching or managing `.er` scripts, clipboard actions, and three switchable menu styles (`Material 3 Expressive`, `Material 3 Compact`, and `Material 3 Tonal`) persisted in Settings.
- **Chapter Management & Undo Recovery:** Collapsible sidebar rail and accordion chapter list with zero-dead-space rows, hover/focus fade-overlay actions (`Rename`, `Move Up`, `Move Down`, `Duplicate`, `Delete`), `Alt+Up`/`Alt+Down` keyboard reordering, memory offloading for large multi-chapter works, and non-blocking Undo toasts on chapter deletion.
- **Isolated Shadow DOM Live AO3 `#workskin` Preview & Diagnostics:** Side-by-side resizable preview rendered inside an isolated open **Shadow DOM** (`:host { all: initial; }`) instead of a script-disabled `<iframe>`, so custom Material 3 right-click menus work identically across native Tauri (WebKitGTK, WebView2, WKWebView) and browsers. Includes `Default` and `Reversi` toggles, synchronized editor/preview scroll alignment, `Ctrl+F` search with highlights, real-time `ensemble-html` AO3 HTML/CSS linting, inline squiggles, a popup Diagnostics viewer with `Jump to line`, and one-click sanitized `Copy AO3 HTML`. `DOMParser` HTML whitelisting and escape-decoded CSS sanitization block scripts, remote images, and external `url(...)` references by default, with an explicit per-session opt-in toggle.
- **Three-Mode AO3 Import & Auto-Formatting:** Import works, drafts, and Work Skins using three modes:
  - **File & Browser:** Load downloaded AO3 `.html` exports and optional `.css` or Work Skin HTML offline with zero network requests.
  - **Isolated In-App AO3 Browser:** Restricted to `https://*.archiveofourown.org`, auto-captures `Download -> HTML` exports, warns when viewing a single chapter instead of Entire Work, and extracts Work Skin CSS.
  - **Legacy Cookie (Deprecating soon in Q1 2027):** Marked for removal in Q1 2027 due to AO3's post-incident traffic restrictions and throttling.
  All imported chapters are automatically multi-line formatted (while retaining the manual **Format HTML** button for older saves), with unsaved-work overwrite protection before replacing an open project.
- **AO3 Direct Upload (`ensemble-to-ao3`, Beta Flag):** Behind **Settings > Flags > Allow Upload of Fanworks to Archive of Our Own Directly (Beta)**. Uses an isolated encrypted cookie vault unlocked on background `spawn_blocking` workers (keeping the UI responsive), verifies exact author, work ID, and chapter-structure parity to prevent overwriting the wrong work, separates Cloudflare challenges from genuine failures, and supports `draft`, `ask`, and `publish` modes.
- **Public Wrangling Cache & AO3-Style Autocomplete:** Syncs release-tagged JSON metadata shards for fandoms, characters, relationships, and freeforms with local caching and relationship-pair suggestions, alongside an opt-in guided step-by-step **New Project Wizard** under Flags.
- **Visual Lore & Narrative Studio (`.grph`):** Manage story entities, chronological timeline events, canon conflicts, and an interactive SVG Lore Graph backed by Ensemble's `.grph` DSL (`\x89GRPH\x01\r\n`).
- **Built-in Revision Snapshots (`history.cmt`):** Record named checkpoints (including automatic snapshots before MCP/plugin edits) and inspect line-by-line unified diffs directly inside your `.ao3proj` archive without needing Git installed.
- **Embedded MCP Server & Offline Writing Skills:**
  - **Local OS IPC by default:** Zero open TCP ports; uses a `0600` Unix domain socket (verified via `SO_PEERCRED` / `getpeereid` same-UID checks) or a Windows named pipe with an owner-only DACL, accessed through the auto-reconnecting `ensemble --mcp-bridge` stdio bridge.
  - **Opt-in Streamable HTTP:** Disabled by default; enables `http://127.0.0.1:26303/mcp` with a rotatable 256-bit Bearer token and strict `Origin` header validation to block cross-site/DNS-rebinding requests.
  - **Granular security modes & chapter guards:** `Read-only`, `Ask before write` (default, with a live approval bar and `Review` modal offering Deny, Allow once, Allow for 10 min, or Always allow this session), and `Always allow`. Reading beyond the configured chapter allowance (`mcpChapterReadLimit`, default `3` chapters per session) prompts for a **read-only** session grant unless **Allow full chapter read access** is enabled; read grants never unlock writes, and an RAII `ChapterWriteGuard` enforces strictly **one chapter change at a time** (blocking parallel or bulk chapter writes).
  - **39 MCP tools & 14 bundled offline writing skills:** Exposes project, chapter, lore, agentic, media, skills, and peer-chat tools (`list_agent_chats`, `read_agent_chat`, `set_agent_chat_title`) alongside 14 bundled offline Markdown writing skills (`resources/agent-kit/skills/`), local `.tar.gz`/`.zip`/`.md` skill package import with frontmatter validation, and security-validated community skills (`ensemble://skills/community/<author>/<skill-name>`).
- **Cloud Agent Studio & Local AI Readiness:** Native integrations for **Google Antigravity (`agy`)** and **OpenAI Codex** inside the in-editor Agent drawer, featuring multi-conversation `chat-*` history (inline rename, one-time agent auto-title, fork, cross-chat references), safe Markdown rendering, collapsible **Agent thoughts** (toggleable in Settings), a **`CTX` Context Diagnostics** popup (4-segment usage bar, cache telemetry, tool breakdown, recorded token totals, and Peer Cloud Quota Board), `/plan`, `/follow-up`, `/compact`, `/yeah-side-question` slash commands, configurable auto-compaction near context limits, 3-stage verified **Orchestrate** (Agent A plans, Agent B executes, Agent A reviews), and **HAA2A** group chat rooms (`In Order` / `All at Once` and `@alias` mentions). Standalone local `llama.cpp` support includes a **Local AI Hardware Readiness** estimator scoring RAM, GPU/VRAM, and CPU capabilities.
- **Sandboxed Scripting Plugins (`.er`):** Pure-Rust (`#![forbid(unsafe_code)]`) AST interpreter enforcing resource limits, declarative UI windows, HTTPS-only mediated networking, anti-redirect/homograph quarantine, and a sandboxed pseudo-FS file picker that never leaks host filesystem paths. Supports multi-window floating plugin sessions (custom frameless chrome, titlebar-only compact minimize, close-protection pin, sidebar `Active Plugins` sessions, toolbar pinning, and right-click `Plugins` submenu), a pre-install static security review modal with SHA-256 provenance badges (`Bundled & Verified`, `Trusted Local Hash`, `Unverified Script`), bundled **Samples**, and the online **Marketplace**.
- **MizProject Account (`ensemble-account`):** PKCE OAuth desktop sign-in with short-lived tokens, refresh token rotation, connected device listing, sign out of all devices, and RFC 7009 server token revocation that always clears local credentials and warns honestly if revocation cannot be confirmed.
- **Cross-Platform Task Manager & Single Instance:** Inspect live OS/RAM/chapter memory telemetry via `sysinfo` and open `.ao3proj` files cleanly from your file manager without spawning duplicate instances.

---

## Architecture

Ensemble separates domain logic into nine pure Rust crates, linked into a dedicated Tauri v2 shell crate and a React 19 + TypeScript web frontend:

| Component | Responsibility |
|---|---|
| [`crates/ensemble-core`](crates/ensemble-core) | `.ao3proj`/`.eff` Zstandard/ZIP archive container, bounded archive validation, PBKDF2-HMAC-SHA256 v2 encryption, `fs_secure` private permissions, prompt-injection guard, `agent_chats` multi-conversation store with compaction & telemetry, `local_ai_readiness` hardware scoring, `ProjectSerializer`, chapter offloading, Lore Graph (`.grph`), and diff engine |
| [`crates/ensemble-html`](crates/ensemble-html) | AO3 tag whitelist, `Ao3HtmlSanitizer`, `HtmlLinter`, `CssLinter`, `HtmlFormatter`, and `SpellChecker` |
| [`crates/ensemble-theme`](crates/ensemble-theme) | `ThemeManager`, `AppTheme` (`Light`, `Dark`, `Darker`, `Ao3Reversi`), `SkinFlavor`, appearance customizer tokens, Antigravity/Codex & MCP settings, and Material You wallpaper color extraction |
| [`crates/ensemble-plugin-engine`](crates/ensemble-plugin-engine) | `#![forbid(unsafe_code)]` `.er` lexer, parser, AST evaluator, `ResourceGuard`, static security review, behavioral checks, sandboxed pseudo-FS helpers, and HTTPS domain quarantine |
| [`crates/ensemble-net`](crates/ensemble-net) | AO3 HTML/Work Skin parser, offline download import helpers, legacy cookie client, and update checker |
| [`crates/ensemble-account`](crates/ensemble-account) | MizProject Account PKCE OAuth client, RFC 7009 token revocation, refresh rotation, and private session persistence |
| [`crates/ensemble-to-ao3`](crates/ensemble-to-ao3) | Beta AO3 Direct Upload client, encrypted cookie vault, URL validator, Cloudflare classifier, and strict author/work/chapter-structure verifier |
| [`crates/ensemble-mcp`](crates/ensemble-mcp) | Local OS IPC and opt-in Streamable HTTP (`127.0.0.1:26303`) MCP server, 39 tools, chapter read allowance gating, `ChapterWriteGuard` single-chapter write lock, 14 bundled offline skills, `.tar.gz`/`.zip`/`.md` skill package validator, `skill-scanner`, auto-reconnecting stdio bridge, and client config installer |
| [`crates/ensemble-third-party-agents-integration`](crates/ensemble-third-party-agents-integration) | `#![forbid(unsafe_code)]` native cloud agent integrations (Google Antigravity `agy` and OpenAI Codex), `CloudAgentRegistry`, Peer Cloud Quota Board, 3-stage verified Orchestrator, and HAA2A group chat runner |
| [`crates/ensemble-tauri`](crates/ensemble-tauri) | Tauri v2 desktop entrypoint, IPC commands, server-side `path_guard` path authorization, scoped ACL capabilities, `ensemble plugin` / `skill` / `agent` CLI subcommands, single-instance lock, and `sysinfo` telemetry |
| [`src/`](src) | React 19 + TypeScript + Vite Editorial Material 3 UI, unified `SelectField` dropdowns, TipTap rich text editor, CodeMirror 6 code editors, isolated Shadow DOM Live `#workskin` preview, Agent Chat drawer & Context Diagnostics modal, i18n (`en`, `fil-PH`, `_template`), and bundled offline fonts/icons |

---

## Security & CI Automation

- **Hardened `.ao3proj` Archive Limits:** Archive loading enforces bounded Zstandard/ZIP stream reading (`128 MB` compressed, `256 MB` decompressed, `64 MB` per entry, `4,096` max entries, `100x` max decompression ratio) and rejects absolute paths, drive prefixes, control characters, and `..` traversal segments.
- **Private File Permissions:** Sensitive config, MCP discovery (`mcp.json`), and IPC socket/pipe paths are written with `0600` permissions on Unix and owner-only DACLs on Windows.
- **PBKDF2-HMAC-SHA256 v2 Encryption:** Encrypted project/agentic envelopes use authenticated AES-256-CBC + HMAC-SHA256 with `600,000` PBKDF2-HMAC-SHA256 iterations for user passphrases (retaining v1 read compatibility).
- **Server-Side Path Guards:** Tauri IPC commands verify approved read/write/plugin/skill paths on the backend (`crates/ensemble-tauri/src/path_guard.rs`) and block access to sensitive system directories.
- **Prompt-Injection & Skill Validation:** Untrusted imported chapters and Work Skins are scanned for instruction-override directives and hidden Unicode bidirectional-override controls (`crates/ensemble-core/src/prompt_guard.rs`). Bundled and user-imported `.md` skills are statically validated (`crates/ensemble-mcp/src/skill_security.rs`) to block external URLs, shell/interpreter code blocks, hidden Unicode tags, and Trojan Source characters.
- **CI Hardening & Skills Security Scan:** Release workflows in [`.github/workflows/build.yaml`](.github/workflows/build.yaml) use SHA-pinned GitHub Actions, paired with weekly Cargo, npm, and GitHub Actions updates in [`.github/dependabot.yml`](.github/dependabot.yml). The automated **Skills Security Scan** workflow ([`.github/workflows/skills-security-scan.yaml`](.github/workflows/skills-security-scan.yaml)) scans modified entries under `resources/agent-kit/` for malicious instructions, hidden Unicode, external URLs, or CLI execution commands.

---

## Sandboxed Scripting Plugins (`.er`)

Ensemble runs third-party `.er` scripts inside a pure-Rust sandbox (`#![forbid(unsafe_code)]`):

- **No Native Shared Libraries:** Pure Rust lexer, parser, and tree-walking AST interpreter with zero native `.dll`/`.so` loading.
- **Resource Quotas (`ResourceGuard`):** Enforces memory caps, AST step/execution watchdogs, and call-stack depth limits so scripts cannot freeze the editor.
- **Multi-Window Floating Sessions:** Plugins define declarative UI windows rendered in custom frameless floating windows supporting titlebar-only compact minimize, close-protection pins, sidebar `Active Plugins` session management, toolbar pinning, and the editor right-click `Plugins` submenu.
- **Static Security Review & Provenance:** Installing or inspecting `.er` scripts opens a pre-install security review showing declared capability scopes, publisher SHA-256 verification, and provenance badges (`Bundled & Verified`, `Trusted Local Hash`, or `Unverified Script`).
- **Strict HTTPS & Quarantine:** Network requests require `https://` on explicitly allowed domains. Insecure `http://`, redirects, or Unicode homograph spoofing attempts immediately quarantine and disable the plugin.

---

## Model Context Protocol (MCP) & Cloud Agent Integration

Ensemble embeds an `rmcp` MCP server over Local OS IPC by default (zero open TCP ports), with an auto-reconnecting stdio bridge (`ensemble --mcp-bridge`) and optional loopback Streamable HTTP (`http://127.0.0.1:26303/mcp`, Bearer-authenticated with `Origin` validation) configurable in Settings. See [ENSEMBLE_MCP_MANUAL.md](ENSEMBLE_MCP_MANUAL.md) for the full transport, security policy, and tool reference, and [`crates/ensemble-third-party-agents-integration/README.md`](crates/ensemble-third-party-agents-integration/README.md) for **Google Antigravity (`agy`)** and **OpenAI Codex** setup.

```bash
# Export MCP server configuration and manual into supported local agent directories
ensemble --send-mcp-manual-to-agents

# Check embedded MCP server IPC / HTTP reachability
ensemble --mcp-status

# Run as an auto-reconnecting stdio JSON-RPC bridge connected to the active Ensemble window
ensemble --mcp-bridge

# Inspect cloud agent CLIs, quotas, and register native plugin/MCP integration
ensemble agent status
ensemble agent usage
ensemble agent install antigravity
ensemble agent ask --provider antigravity "Suggest a title for Chapter 1."
ensemble agent orchestrate "Outline Chapter 2 and verify pacing."
ensemble agent haa2a --order in-order "Review the opening scene beat by beat."

# Install plugins or skills from the marketplace, GitHub (-gh), or local directories
ensemble plugin --help
ensemble skill --help
```

---

## Keyboard Shortcuts

| Shortcut | Action | Scope |
|---|---|---|
| `Ctrl+N` | New Project | Global |
| `Ctrl+O` | Open Project (`.ao3proj`) | Global |
| `Ctrl+S` | Save Project | Global |
| `Ctrl+Shift+S` | Save Project As | Global |
| `Ctrl+P` | Toggle Side-by-Side AO3 Live Preview | Editor |
| `Ctrl+1` / `Ctrl+2` / `Ctrl+3` | Switch to Rich Text / Raw HTML / Work Skin CSS | Editor |
| `Ctrl+F` | Find in Chapter | Editor |
| `Ctrl+F` | Find in Live Preview | Live Preview |
| `Ctrl+R` | Find and Replace | Editor |
| `Ctrl+B` / `Ctrl+I` / `Ctrl+U` | Bold / Italic / Underline | Rich Text |
| `Alt+Up` / `Alt+Down` | Move Focused Chapter Up / Down | Chapter Sidebar |
| `Ctrl+,` | Open Settings & Preferences | Global |
| `F1` | Open Help Guide | Global |
| `Esc` | Close Active Menu, Popover, or Dialog | Global |

---

## Do I Need to Know Git?

No. You do not need Git installed, a GitHub account, or terminal commands to use Ensemble's revision history.

Every `.ao3proj` archive stores its own internal snapshot ledger (`history.cmt`) and unified diffs (`history/`). Open **Snapshots** from the workspace sidebar or application menu at any time to save a checkpoint with a note and inspect line-by-line additions and removals. If you already use Git, `.ao3proj` files and the MCP history tools (`get_project_history`, `add_history_commit`) work cleanly alongside external workflows.

---

## Project File Format (`.ao3proj` & `.eff` Beta Preview)

By default, Ensemble stores stories in a portable standard PKZIP-compressed `.ao3proj` archive. Native Rust Zstandard (`.ao3proj` ZSTD) compression and the 3-letter `.eff` (**Ensemble Fanfic File**) format are available under **Settings > Flags**.

> [!IMPORTANT]
> **ZSTD Compression History & Beta Notice:** Earlier Qt/C++ versions of Ensemble may have advertised ZSTD compression in the hope that C++ integration would work reliably. In practice, the output format proved overly complicated and surfaced security and stability issues, so ZSTD had to be silently pulled or left non-functional in those Qt builds. Ensemble `1.3.x` (Rust) introduces genuine native ZSTD compression via the `zstd` crate behind an opt-in **Beta** flag (**Settings > Flags > Native ZSTD Archive Compression**). Because this feature is still very new, **keep backups of non-compressed `.ao3proj` files** while testing. We plan to make ZSTD the default format in `1.5.x` or earlier.

### Format Flags (Settings > Flags)
- **Native ZSTD Archive Compression (Beta):** Off by default in `1.3.x`. Writes native ZSTD-compressed TAR frames (`0x28B52FFD`) instead of standard PKZIP for `.ao3proj` and `.eff` saves. Planned to become the default in `1.5.x` or earlier.
- **Legacy JSON `.ao3proj` Support (Legacy):** Disabled by default. Allows opening older v1 JSON-formatted `.ao3proj` and `.json` files so you can migrate them to modern archives. Planned to be phased out in `1.5.x`.
- **Ensemble Fanfic File (`.eff`) Format & MIME Scheme (Beta Preview):** Off by default. Previews the shorter 3-letter `.eff` container (`EFF\x01TAKO03\r\n` magic header, MIME type `application/vnd.ensemble.takoluka+eff`) to avoid long-extension constraints on Windows and pivot away from AO3 branding.
- **Appearance Customization (Built-in):** Customize accent color hex, surface tint, UI texture, corner style, density, and button feel directly in **Settings > Appearance & Theme** with a live preview (replacing the retired user-generated themes flag).

### Archive Contents
- `mimetype`: Embedded in `.eff` archives (`application/vnd.ensemble.takoluka+eff`).
- `metadata.xml`: Project schema (`<ao3project>` for `.ao3proj`, `<ensembleproject>` for `.eff`), AO3 rating, archive warnings, categories, fandoms, relationships, characters, and freeform tags.
- `chapters/`: Individual chapter HTML files (1-based indexing with memory offloading for inactive chapters).
- `stylesheet/workskin.css`: Custom AO3 Work Skin stylesheet.
- `history.cmt` & `history/`: Snapshot commit log and unified diffs.
- `lore/`: Narrative graph (`.grph`), entities, timeline events, conflicts, and story plans.
- `agentic-datas/`: Shared and per-agent AI workspace memory.

---

## Platform Support Matrix

| Platform | Target / Artifacts | Status | Notes |
| :--- | :--- | :--- | :--- |
| **Linux (x86_64)** | AppImage, portable `.tar.gz` | Supported | Actively developed and tested on desktop Linux (WebKitGTK 4.1). |
| **Windows (x86_64)** | Inno Setup `.exe`, portable `.zip` | Supported | Built on `windows-2022` CI with Edge WebView2 Runtime. |
| **macOS** | None | **Not released (Source only)** | Prebuilt macOS releases are discontinued due to limited GitHub Actions macOS compute and no maintainer Mac hardware. |

> [!NOTE]
> **No Prebuilt macOS Releases:** Ensemble does not publish prebuilt macOS releases. GitHub Actions macOS compute is limited, and the original developer does not own a Mac to test macOS builds directly. macOS users would need to compile from source on their own hardware (unsupported).

---

## System Requirements & Building from Source

### Prerequisites
- **Rust:** Stable toolchain (`rustup.rs`, Rust 1.80+)
- **Node.js & pnpm:** Node.js 20+ and `pnpm`
- **Linux system libraries:**
  - **Arch Linux:** `sudo pacman -S rust cargo pkgconf webkit2gtk-4.1 gtk3 librsvg openssl`
  - **Debian / Ubuntu (22.04 / 24.04+):** `sudo apt install cargo rustc pkg-config libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libssl-dev`
  - **Fedora:** `sudo dnf install cargo rust pkgconfig webkit2gtk4.1-devel gtk3-devel librsvg2-devel openssl-devel`
- **Windows:** MSVC Build Tools (`x86_64-pc-windows-msvc`) and Microsoft Edge WebView2 Runtime (preinstalled on Windows 10/11).

### Development & Build Commands

```bash
# 1. Clone the repository
git clone https://github.com/Ensemble-by-MizProject/ensemble.git
cd ensemble

# 2. Install frontend dependencies (includes @tauri-apps/cli)
pnpm install

# 3. Launch Ensemble in Tauri v2 dev mode (hot-reloading Vite + Rust backend)
(cd crates/ensemble-tauri && pnpm exec tauri dev)

# 4. Build a debug binary without OS installers
(cd crates/ensemble-tauri && pnpm exec tauri build --debug --no-bundle)

# 5. Build a production release with native installers
(cd crates/ensemble-tauri && pnpm exec tauri build)

# 6. Build and package a standalone Linux AppImage (builds dist/ + embeds assets via custom-protocol)
./build.sh appimage release --cli

# 7. Run typechecks, Rust Clippy, skill security scan, and all workspace tests
pnpm typecheck && pnpm build
cargo clippy --workspace --all-targets -- -D warnings
cargo run -p ensemble-mcp --bin skill-scanner -- resources/agent-kit/skills resources/agent-kit/agy-plugin/rules
cargo test --workspace
```

---

## Repository, License & Legal Notice

- **Repository:** [https://github.com/Ensemble-by-MizProject/ensemble](https://github.com/Ensemble-by-MizProject/ensemble)
- **License:** MIT License ([LICENSE](LICENSE))
- **Code of Conduct:** [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md)
- **Security Policy:** [SECURITY.md](SECURITY.md)

Ensemble is an independent open-source project and is not affiliated with, endorsed by, or associated with Archive of Our Own (AO3) or the Organization for Transformative Works (OTW). AO3 and OTW are registered trademarks of the Organization for Transformative Works.

This software is part of MizProject's Family of Open Source Software. The organization's region is located at Zamboanga Peninsula, Region IX, of the Philippines.
