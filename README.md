<img src="resources/icon.png" width="100" height="100" align="left" alt="Ensemble logo">

# Ensemble

<p align="left">
  <strong>Local-First AO3 Writing Studio, Work Skin Composer & Narrative Workspace</strong>
</p>

<p align="left">
  Ensemble is a desktop creative writing studio built for Archive of Our Own (AO3) authors using <strong>Tauri v2</strong>, <strong>React 19</strong>, <strong>TypeScript</strong>, and a 7-crate <strong>Rust</strong> backend workspace. It combines a TipTap/ProseMirror rich text editor, CodeMirror 6 Raw HTML and Work Skin CSS editors, live <code>#workskin</code> preview, AO3 HTML sanitization and inline diagnostics, visual lore mapping (<code>.grph</code>), revision snapshots, sandboxed <code>.er</code> plugins, and an embedded Model Context Protocol (MCP) server inside portable <code>.ao3proj</code> archives (PKZIP by default, with opt-in Beta native Zstandard compression and an experimental <code>.eff</code> preview format).
</p>

<br clear="left"/>

> [!NOTE]
> Ensemble v1.3.0 has transitioned from its legacy GTK4/Libadwaita and Qt 6 shells to **Tauri v2 + React 19 + TypeScript**, retaining the six UI-agnostic Rust core crates while delivering an Editorial Material 3 desktop interface across Linux, Windows, and macOS.

---

## Key Features

- **Editorial Material 3 Desktop Shell:** Custom 40px frameless Tauri titlebar with edge resize handles, `AO3 Reversi` dark mode, `Paper Light`, `OLED Darker`, `Follow System`, and optional `Material You` wallpaper accent extraction, paired with bundled offline fonts (`Plus Jakarta Sans`, `Literata`, `IBM Plex Mono`, and `Material Symbols Rounded`).
- **Three-Mode Synchronized Editor (Zero State Loss):** Switch freely between **Rich Text** (TipTap/ProseMirror configured with an AO3-safe HTML schema and `span`/`div` Work Skin class support), **Raw HTML** (CodeMirror 6), and **Work Skin CSS** (CodeMirror 6) while preserving scroll position, cursor selection, and undo history.
- **Material 3 Context Menu (No Native `Inspect Element`):** Custom right-click menu across Rich Text, Raw HTML, Work Skin CSS, and text inputs with a quick formatting strip, `Work Skin Style` apply/remove submenu, `Plugins` submenu for launching or managing `.er` scripts, clipboard actions, and three switchable menu styles (`Material 3 Expressive`, `Material 3 Compact`, and `Material 3 Tonal`) persisted in Settings.
- **Chapter Management & Undo Recovery:** Collapsible sidebar rail and accordion chapter list with zero-dead-space rows, hover/focus fade-overlay actions (`Rename`, `Move Up`, `Move Down`, `Duplicate`, `Delete`), `Alt+Up`/`Alt+Down` keyboard reordering, memory offloading for large multi-chapter works, and non-blocking Undo toasts on chapter deletion.
- **Live AO3 `#workskin` Preview & Diagnostics:** Side-by-side resizable preview with `Default` and `Reversi` toggles, synchronized editor/preview scroll alignment toggle, `Ctrl+F` search in Live Preview, real-time `ensemble-html` AO3 HTML/CSS linting, inline squiggles, a popup Diagnostics viewer with `Jump to line`, compact window-aware format hover tooltips, and one-click sanitized `Copy AO3 HTML`. Remote images and external Work Skin `url(...)` references are blocked by default in Live Preview to prevent outbound requests, with an explicit per-session opt-in toggle.
- **Three-Mode AO3 Import & Auto-Formatting:** Import works, drafts, and Work Skins using three modes:
  - **File & Browser:** Load downloaded AO3 `.html` exports and optional `.css` or Work Skin HTML offline with zero network requests.
  - **Isolated In-App AO3 Browser:** Restricted to `https://*.archiveofourown.org`, auto-captures `Download -> HTML` exports, and extracts Work Skin CSS.
  - **Legacy Cookie (Deprecating soon in Q1 2027):** Marked for removal in Q1 2027 due to AO3's post-incident traffic restrictions and throttling.
  All imported chapters are automatically multi-line formatted (while retaining the manual **Format HTML** button for older saves), with unsaved-work overwrite protection before replacing an open project.
- **Visual Lore & Narrative Studio (`.grph`):** Manage story entities, chronological timeline events, canon conflicts, and an interactive SVG Lore Graph backed by Ensemble's `.grph` DSL (`\x89GRPH\x01\r\n`).
- **Built-in Revision Snapshots (`history.cmt`):** Record named checkpoints and inspect line-by-line unified diffs directly inside your `.ao3proj` archive without needing Git installed.
- **Embedded MCP Server & Offline Writing Skills:**
  - **Local OS IPC by default:** Zero open TCP ports; uses a `0600` Unix domain socket (verified via `SO_PEERCRED` / `getpeereid` same-UID checks) or a Windows named pipe with an owner-only DACL, accessed through the auto-reconnecting `ensemble --mcp-bridge` stdio bridge.
  - **Opt-in Streamable HTTP:** Disabled by default; enables `http://127.0.0.1:26303/mcp` with a rotatable 256-bit Bearer token and strict `Origin` header validation to block cross-site/DNS-rebinding requests.
  - **Granular security modes:** `Read-only`, `Ask before write` (default, with a live approval bar and `Review` modal offering Deny, Allow once, Allow for 10 min, or Always allow this session), and `Always allow`.
  - **36 MCP tools & 12 bundled offline writing skills:** Exposes project and guide resources alongside 12 bundled offline Markdown writing skills (`resources/agent-kit/skills/`) and security-validated community `SKILL.md` imports (`ensemble://skills/community/<author>/<skill-name>`).
- **Sandboxed Scripting Plugins (`.er`):** Pure-Rust (`#![forbid(unsafe_code)]`) AST interpreter enforcing resource limits, declarative UI windows, HTTPS-only mediated networking, and anti-redirect/homograph quarantine. Supports multi-window floating plugin sessions (custom frameless chrome, titlebar-only compact minimize, close-protection pin, sidebar `Active Plugins` sessions, toolbar pinning, and right-click `Plugins` submenu), a pre-install static security review modal with SHA-256 provenance badges (`Bundled & Verified`, `Trusted Local Hash`, `Unverified Script`) and publisher hash verification, bundled **Samples**, and the online **Marketplace**.
- **Cross-Platform Task Manager & Single Instance:** Inspect live OS/RAM/chapter memory telemetry via `sysinfo` and open `.ao3proj` files cleanly from your file manager without spawning duplicate instances.

---

## Architecture

Ensemble separates domain logic into six pure Rust crates, linked into a dedicated Tauri v2 shell crate and a React 19 + TypeScript web frontend:

| Component | Responsibility |
|---|---|
| [`crates/ensemble-core`](crates/ensemble-core) | `.ao3proj` Zstandard/ZIP archive container, bounded archive validation, PBKDF2-HMAC-SHA256 v2 encryption, `fs_secure` private permissions, prompt-injection guard, `ProjectSerializer`, chapter offloading, Lore Graph (`.grph`), and diff engine |
| [`crates/ensemble-html`](crates/ensemble-html) | AO3 tag whitelist, `Ao3HtmlSanitizer`, `HtmlLinter`, `CssLinter`, `HtmlFormatter`, and `SpellChecker` |
| [`crates/ensemble-theme`](crates/ensemble-theme) | `ThemeManager`, `AppTheme` (`Light`, `Dark`, `Darker`, `Ao3Reversi`), `SkinFlavor`, and Material You wallpaper color extraction |
| [`crates/ensemble-plugin-engine`](crates/ensemble-plugin-engine) | `#![forbid(unsafe_code)]` `.er` lexer, parser, AST evaluator, `ResourceGuard`, static security review, and HTTPS domain quarantine |
| [`crates/ensemble-net`](crates/ensemble-net) | AO3 HTML/Work Skin parser, offline download import helpers, legacy cookie client, and update checker |
| [`crates/ensemble-mcp`](crates/ensemble-mcp) | Local OS IPC and opt-in Streamable HTTP (`127.0.0.1:26303`) MCP server, 36 tools, project/guide resources, 12 bundled offline skills, `skill-scanner` static validator, auto-reconnecting stdio bridge, and client config installer |
| [`crates/ensemble-tauri`](crates/ensemble-tauri) | Tauri v2 desktop entrypoint, IPC commands, server-side `path_guard` path authorization, scoped ACL capabilities, CLI flags, single-instance lock, and `sysinfo` telemetry |
| [`src/`](src) | React 19 + TypeScript + Vite Editorial Material 3 UI, TipTap rich text editor, CodeMirror 6 code editors, Live `#workskin` preview, and bundled offline fonts/icons |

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

## Model Context Protocol (MCP) Integration

Ensemble embeds an `rmcp` MCP server over Local OS IPC by default (zero open TCP ports), with an auto-reconnecting stdio bridge (`ensemble --mcp-bridge`) and optional loopback Streamable HTTP (`http://127.0.0.1:26303/mcp`, Bearer-authenticated with `Origin` validation) configurable in Settings. See [ENSEMBLE_MCP_MANUAL.md](ENSEMBLE_MCP_MANUAL.md) for the full transport, security policy, and tool reference.

```bash
# Export MCP server configuration and manual into supported local agent directories
ensemble --send-mcp-manual-to-agents

# Check embedded MCP server IPC / HTTP reachability
ensemble --mcp-status

# Run as an auto-reconnecting stdio JSON-RPC bridge connected to the active Ensemble window
ensemble --mcp-bridge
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
- **User-Generated Themes for Ensemble (Internal Testing):** Visible in Flags but currently greyed out and locked for internal testing.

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
| **macOS (Apple Silicon `arm64`)** | `.dmg`, `.tar.gz` (`Ensemble.app`) | **Experimental (Very New)** | Compiled in GitHub Actions (`macos-14`); not locally tested on real Mac hardware. |

> [!WARNING]
> **Experimental macOS Support Notice:** macOS support is very new and experimental. The original developer does not own a Mac and cannot run or test macOS builds directly. macOS artifacts are compiled automatically via GitHub Actions CI (`macos-14`), may be unsigned (Gatekeeper warnings apply), and rely on community testers for bug reports and verification.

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
- **macOS (Experimental):** Xcode Command Line Tools (`xcode-select --install`). No local Mac hardware is available to the maintainer, so please report any build or runtime issues you encounter.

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
