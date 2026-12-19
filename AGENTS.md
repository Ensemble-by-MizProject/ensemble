# AGENTS.md: Ensemble (`ao3-typewriter`)

Operational guide for AI coding agents working in `/home/miku/Documents/ao3-typewriter`. Read this file before modifying Rust crates, Tauri shell code, or frontend UI.

---

## 1. Project Identity & Migration Scope

**Ensemble (`ao3-typewriter` v1.3.0, Rust 2021)** is a local-first desktop creative writing studio for Archive of Our Own (AO3) fanfiction authors, supporting `.ao3proj` archives, AO3 HTML sanitization/linting, `#workskin` live preview, `.grph` lore graphs, sandboxed `.er` plugins, and an embedded MCP server (`ws://127.0.0.1:26303`).

### Active Architecture Transition (GTK4 -> Tauri v2)
- **Keep and reuse the 6 decoupled Rust core crates** declared in `Cargo.toml`:
  - `crates/ensemble-core`: `.ao3proj` ZSTD serialization, chapters, snapshots, diffs, lore `.grph`
  - `crates/ensemble-html`: AO3 tag whitelist, `Ao3HtmlSanitizer`, `HtmlLinter`, `CssLinter`, `HtmlFormatter`, `SpellChecker`
  - `crates/ensemble-theme`: `ThemeManager`, `AppTheme`, `SkinFlavor`, `AppSettings`, Material You extraction
  - `crates/ensemble-plugin-engine`: `#![forbid(unsafe_code)]` sandboxed `.er` AST interpreter, `ResourceGuard`, HTTPS domain quarantine
  - `crates/ensemble-net`: AO3 web client/scraper, session, parser, updater
  - `crates/ensemble-mcp`: Embedded WebSocket MCP server (`ws://127.0.0.1:26303`), 36 tools, 8 resources
- **Retire `crates/ensemble-app` (GTK4 / Libadwaita / WebKitGTK):** Do **not** build new UI features in GTK4/Libadwaita. Replace it with a **Tauri v2** workspace crate at `crates/ensemble-tauri/` + modern Web frontend (`src/`). Keep `tauri` strictly inside `crates/ensemble-tauri/` so the 6 core crates remain pure, UI-agnostic Rust.
- **Retire stale legacy artifacts when cleaning up:** Ignore old Qt 6 (`SkinFlavor::StandardQt`, `cmake/`, `build-win/`) and abandoned Slint/Wry references in `README.md` or `debug.rs`.
- **Cross-platform note:** `sysinfo` (`0.32`) is already in `Cargo.toml` workspace dependencies. Use `sysinfo` for Task Manager telemetry instead of Linux-only `/proc` reads.

### Authoritative Design Spec (Read First for Any UI Work)
- **Single Source of Truth:** [`guidelines/design/UI-PLAN.md`](guidelines/design/UI-PLAN.md) holds the complete Editorial Material 3 token system, verified WCAG 2.2 AA contrast table, `Material Symbols Rounded` icon mapping, custom 40px frameless Tauri titlebar spec, Google Workspace-style split pill & contextual popover patterns, collapsible sidebar rail & accordions, Material 3 Expressive morphing & wavy progress specs, Tauri v2 migration notes, and full screen blueprints (Editor Shell Dark & Light, Main Menu, Settings & Preferences, and Plugin Marketplace `3E`).
- **Visual Reference (Figma):** `https://www.figma.com/design/Fn5UBMDQMgp6udP5XWZzvP/Ao3-Ensemble-UI` (9 completed artboards across 3 pages: `1A`, `1B`, `2A`, `2B`, `2C`, `3A`, `3B`, `3C`, `3D`). Do not depend on Figma MCP writes; `guidelines/design/UI-PLAN.md` contains all hex tokens, CSS variables, dimensions, and layouts needed to implement everything, including `3E · Plugin Marketplace & Manager`.

---

## 2. Mandatory Skill Routing

Before starting work in any area below, load the matching `SKILL.md` files from disk.

### 2.1 UI, Design System & Anti-Slop (Mandatory for All Frontend / Copy Work)
For any UI generation, styling, component edit, or user-facing copy: **read `guidelines/design/UI-PLAN.md` for direction first, then load the Anti-Slop filter and UX/Material skills below.**

| Skill | Path | When to Load |
|---|---|---|
| `antislop` (Core) | `/home/miku/.agents/skills/antislop/SKILL.md` | Always on UI, web, copy, or comment tasks (active preference: `during` mode; run 4-block Delivery Gate before finishing) |
| `antislop-ui` | `/home/miku/.gemini/config/plugins/antislop/skills/antislop-ui/SKILL.md` | Every UI component, layout, palette, elevation, and motion change |
| `antislop-human` | `/home/miku/.gemini/config/plugins/antislop/skills/antislop-human/SKILL.md` | Accessibility, keyboard nav, focus rings, and WCAG contrast verification via `contrast-check.py` |
| `antislop-copywriting` | `/home/miku/.gemini/config/plugins/antislop/skills/antislop-copywriting/SKILL.md` | Labels, CTAs, empty/loading/error copy, and headings |
| `antislop-layoutmobile` | `/home/miku/.gemini/config/plugins/antislop/skills/antislop-layoutmobile/SKILL.md` | Responsive reflow, narrow-pane toolbar overflow, tap targets |
| `antislop-code` | `/home/miku/.gemini/config/plugins/antislop/skills/antislop-code/SKILL.md` | Cleaning AI-filler code comments while keeping meaningful why-comments |
| `material` | `/home/miku/.agents/skills/material/SKILL.md` | Material 3 tonal surfaces, component anatomy, state matrices, QA checklists |
| `frontend-design` | `/home/miku/.agents/skills/frontend-design/SKILL.md` | Editorial visual craft, typographic hierarchy, avoiding templated SaaS look |
| `ux-heuristics` | `/home/miku/.agents/skills/ux-heuristics/SKILL.md` | Information architecture, Krug's Trunk Test, Nielsen's 10 Heuristics |
| `ux-heuristics-audit` | `/home/miku/.agents/skills/ux-heuristics-audit/SKILL.md` | Structured post-build usability audit (Critical/Major/Minor + Top 3 priorities) |
| `unslopovich` | `/home/miku/.agents/skills/unslopovich/SKILL.md` | Polishing or auditing screens that feel generic or template-generated |

### 2.2 Tauri v2 Desktop Shell & Migration
| Skill | Path | When to Load |
|---|---|---|
| `tauri` | `/home/miku/.agents/skills/tauri/SKILL.md` | Entry-point router to specialized Tauri v2 sub-skills and plugin templates |
| `tauri-v2` | `/home/miku/.agents/skills/tauri-v2/SKILL.md` | Core Tauri v2 architecture (`lib.rs`, `#[tauri::command]`, `WebviewWindow`, IPC, channels) |
| `tauri-config` | `/home/miku/.agents/skills/tauri-config/SKILL.md` | `crates/ensemble-tauri/tauri.conf.json`, frameless windowing (`decorations: false`), CSP, lifecycle |
| `tauri-ipc` | `/home/miku/.agents/skills/tauri-ipc/SKILL.md` | Type-safe `invoke`, Rust command serde contracts, events, and streaming `Channel<T>` |
| `tauri-security` | `/home/miku/.agents/skills/tauri-security/SKILL.md` | `crates/ensemble-tauri/capabilities/default.json`, scoped ACL permissions, plugin security |
| `tauri-development` | `/home/miku/.agents/skills/tauri-development/SKILL.md` | Cross-platform desktop engineering patterns (TypeScript + Rust) |
| `tauri-app-develop` | `/home/miku/.agents/skills/tauri-app-develop/SKILL.md` | Dev workflow, debugging, bundled resources, sidecars, and testing |
| `tauri-build` | `/home/miku/.agents/skills/tauri-build/SKILL.md` | Production packaging, signing, and multi-OS distribution artifacts |

### 2.3 Rust Core, MCP & Documentation
| Skill | Path | When to Load |
|---|---|---|
| `rust-best-practices` | `/home/miku/.agents/skills/rust-best-practices/SKILL.md` | Writing or reviewing any Rust code across `crates/*` (including `crates/ensemble-tauri/src/*`) |
| `ensemble-mcp` | `/home/miku/.gemini/config/skills/ensemble-mcp/SKILL.md` | Working on `crates/ensemble-mcp`, live project state, AO3 validation, or lore tools |
| `crafting-effective-readmes` | `/home/miku/.agents/skills/crafting-effective-readmes/SKILL.md` | Updating `README.md` once GTK4/Qt/Slint transitional references are retired |

**Explicit Exclusion:** Do **not** load the `qt-qml*` skills in `/home/miku/.agents/skills/` (`qt-qml`, `qt-qml-docs`, `qt-qml-profiler`, `qt-qml-review`, `qt-qml-test`, `qt-qml-test-run`). Qt 6 was retired prior to the Rust rewrite.

---

## 3. UI & Anti-Slop Operating Contract

Every frontend component and screen must follow `guidelines/design/UI-PLAN.md` and pass the Anti-Slop Delivery Gate (`during` mode):

1. **Declared Aesthetic & Dials:** Editorial Material 3 (`AO3 Reversi Dark` default + `Paper Light` full parity), dials **`ENERGY 2 / RHYTHM 2 / MOTION 2`**.
   - `MOTION 2` permits purposeful state transitions and **Material 3 Expressive** morphing loading indicators (`<5s` waits, `48dp`/`38dp` 6-shape sequence) and wavy/squiggly progress bars (`>5s` waits, `4dp` stroke + `4dp` Stop Indicator dot) **strictly during active operations**.
   - Never add idle pulsing status dots (e.g. MCP dot or dirty dot) or decorative loops. Under `@media (prefers-reduced-motion: reduce)`, collapse morphing loaders to a static 7-sided cookie and wavy bars to flat bars.
2. **Tokens & Verified Contrast (R-25, R-34):**
   - Bind `ensemble-theme` (`ThemeManager`) directly to CSS custom properties (`--color-surface-base`, `--color-surface-container`, `--color-accent-primary`, `--color-accent-text`, etc.). Never hardcode colors that bypass theme switching.
   - Never place raw `#990000` directly as small text on dark `#141213` surfaces; use `--color-accent-text` (`#F07A7A`, 6.90:1) for dark text/icons/focus and `#990000` only for filled buttons (`#FFF8F7` text, 8.50:1) or Paper Light accents (`8.36:1`).
   - Verify any new color pairing with:
     ```bash
     python3 /home/miku/.gemini/config/plugins/antislop/skills/antislop-human/contrast-check.py "<bg>" "<fg>"
     ```
3. **Typography & Iconography (R-04, R-06):**
   - Use `Plus Jakarta Sans` (UI chrome), `Literata` (manuscript prose and chapter headings), and `IBM Plex Mono` (Raw HTML, Work Skin CSS, shortcuts, MCP port).
   - Use **`Material Symbols Rounded`** exclusively for UI icons. **Never** use raw Unicode emoji in tabs, toolbars, or chrome, and never use generic AI sparkle/orb/robot icons.
4. **Honest Copy & Strict Punctuation (R-02, R-15, R-16, R-17, R-18, R-23, R-38):**
   - **Zero em dashes** in UI copy, labels, and documentation prose (use commas, colons, periods, or parentheses).
   - **Zero fabricated stats, star ratings, download counts, or fake testimonials** (especially in Plugin Marketplace `3E`: show real `.er` capability scopes, version, and sandbox status).
   - Treat the `[E]` geometric monogram as a placeholder until the user confirms `resources/icon.png` brand adaptation.
5. **Complete States & Keyboard Accessibility (R-26, R-27, R-32, R-39):**
   - Every interactive control must use native semantics (`<button type="button">`, `<a href>`, `<label for>`, ARIA `tablist`/`menu`/`radiogroup`/`dialog`), `cursor: pointer` (`not-allowed` when disabled), distinct hover/active/disabled states, and a visible `2px` `--color-focus-ring` on `:focus-visible`. Never set `outline: none` without a replacement ring.
   - Every async/data view (Chapters, Snapshots, Diagnostics, Plugins, Marketplace) must ship explicit **Empty**, **Loading** (with descriptive text), and **Error** (cause + recovery CTA) states.
   - Destructive chapter deletion must offer a timed non-blocking **Undo** toast rather than relying only on confirmation modals.
6. **Verify Before Declaring Done (R-35):**
   - Run the build/dev server, check console output for errors, click through every interactive control across both `AO3 Reversi Dark` and `Paper Light` themes and narrow (`900x600`) window sizes, and report the recorded click-through list + 4-block Delivery Gate PASS report.

---

## 4. Tauri v2 & Rust Engineering Rules

### Tauri v2 Shell (`crates/ensemble-tauri/` + Frontend)
- **Workspace Crate Layout:** Place the Tauri v2 crate at `crates/ensemble-tauri/` (listed in root `Cargo.toml` `members`), set `"frontendDist": "../../dist"` in `crates/ensemble-tauri/tauri.conf.json`, and run Tauri CLI commands from `crates/ensemble-tauri/` (or via root `package.json` scripts). Never add `tauri` as a dependency to the 6 core crates.
- **Thin `main.rs`, logic in `lib.rs`:** Keep `crates/ensemble-tauri/src/main.rs` as a thin passthrough to `ensemble_tauri::run()` in `crates/ensemble-tauri/src/lib.rs` (`#[cfg_attr(mobile, tauri::mobile_entry_point)]`).
- **Command Hygiene:** Register every `#[tauri::command]` in `tauri::generate_handler![...]`, use owned parameter types (`String`, `Vec<T>`) in `async` commands, return `Result<T, AppError>` where `AppError` derives `thiserror::Error` and implements `serde::Serialize`, and never block the main thread.
- **Explicit Capabilities:** Deny by default. Grant only needed permissions in `crates/ensemble-tauri/capabilities/default.json` (`core:default`, `core:window:allow-start-dragging`, `core:window:allow-minimize`, `core:window:allow-toggle-maximize`, `core:window:allow-close`, `core:window:allow-is-maximized`, plus explicit plugin scopes).
- **Custom Frameless Windowing:** Configure `"decorations": false`, `"minWidth": 900`, `"minHeight": 600`. Exclude clickable buttons from `data-tauri-drag-region`, support double-click maximize, and provide 6px edge resize handles (`startResizeDragging`) so resizing works cleanly on Linux Wayland/X11, Windows, and macOS.
- **Editor Engines (Fixing GTK4/WebKitGTK Debt):**
  - Use **ProseMirror / TipTap** with an explicit AO3-allowed schema for `Rich Text` (no `document.execCommand`, no `document.title` sync hack).
  - Use **CodeMirror 6** for `Raw HTML` and `Work Skin CSS` (syntax highlighting, line gutter, `ensemble-html` inline diagnostics with `Jump to line`, and `Ctrl+F` / `Ctrl+R` Find & Replace).
  - Preserve scroll position, cursor, and undo history when switching between `Rich Text`, `Raw HTML`, and `Work Skin CSS` (never wipe inactive tab buffers).

### Rust Core Hygiene (`rust-best-practices`)
- Prefer borrowing (`&str`, `&[T]`) over `.clone()` unless ownership transfer is genuinely required.
- Never use `.unwrap()` or `.expect()` in production code paths; propagate typed errors with `?` and `thiserror`.
- Preserve `#![forbid(unsafe_code)]` and strict capability/domain quarantine in `crates/ensemble-plugin-engine`.
- Keep `//` comments focused on *why* (safety invariants, AO3 quirks, workarounds); strip redundant narrating comments (`antislop-code`).

---

## 5. Verification Commands

Run these before declaring Rust or Tauri work complete:

```bash
# Rust workspace linting & tests
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Tauri v2 dev & build (once crates/ensemble-tauri/ is initialized)
npm run build
(cd crates/ensemble-tauri && cargo tauri info && cargo tauri build --debug)

# WCAG 2.2 AA contrast verification for any new color token
python3 /home/miku/.gemini/config/plugins/antislop/skills/antislop-human/contrast-check.py "#141213" "#EFEAE6"
```

### Definition of Done
- [ ] Rust workspace compiles cleanly with zero Clippy warnings (`-D warnings`) and passing unit tests.
- [ ] Tauri frontend builds and runs cleanly with zero runtime console errors and verified click-through of all controls (R-35).
- [ ] Both `AO3 Reversi Dark` and `Paper Light` pass WCAG 2.2 AA contrast and keyboard-only navigation (R-25, R-32, R-34, R-39).
- [ ] `ux-heuristics-audit` and the 4-block **Anti-Slop Delivery Gate** pass with zero unaddressed Critical/Major findings.
