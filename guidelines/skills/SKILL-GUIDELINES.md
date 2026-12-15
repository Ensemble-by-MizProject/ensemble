# Ensemble Contributor Skill Guidelines

Ensemble supports two distinct skill tracks with different packaging, URI routing, review bars, and integration steps. Decide which track fits your contribution before writing files:

| Axis | Track 1: Community / Custom `SKILL.md` | Track 2: Built-In (Baked-In) Core Skill |
|---|---|---|
| Intended Scope | Single-fandom dossiers, personal style guides, niche workflows, ship/trope helpers | Fandom-agnostic writing craft, AO3 HTML/metadata rules, localization, safety/MCP workflows |
| Source & Storage | User-imported `.md` saved under `~/.config/Ensemble/skills/community/<author>/<skill-name>/SKILL.md` | Checked into `resources/agent-kit/skills/ensemble-<name>/SKILL.md` and compiled into Rust via `include_str!` |
| Canonical MCP URI | `ensemble://skills/community/<author>/<skill-name>` | `ensemble://guide/<short-name>` |
| Legacy Compiled Guide | Excluded from `ensemble://guide/co-authoring` (fetched on demand with `fetch_skill` or `resources/read`) | Included in `ensemble://guide/co-authoring` unless disabled by the user |
| AppImage & Binary Bundling | Imported per user via **Skills > Import Local .md** | Shipped offline inside every binary, installer, and AppImage; extracted to agent roots by **Install MCP Client Config** |
| User Control | Can be enabled/disabled (`skills_state.json`) and removed from disk | Can be enabled/disabled (`skills_state.json`), protected from deletion |

---

## Track 1: Creating a Community / Custom `SKILL.md`

Community and local custom skills are standalone Markdown files imported by users through **Skills > Import Local .md** (or inspected via `inspect_skill_import` and installed via `import_local_skill`).

### 1. File, Path & Naming Rules

- **Extension:** The source file must strictly end in `.md` (case-insensitive). Scripts or other text formats (`.py`, `.sh`, `.js`, `.txt`, `.json`) are blocked immediately.
- **Encoding & Size:** Valid UTF-8 plain text, non-empty, zero embedded NUL bytes (`\0`), and at most `256 KB` (`262,144` bytes).
- **Path Safety:** File paths containing `..` parent-directory traversal segments or symlinks are rejected.
- **Author & Skill Slugs:** Both `<author>` and `<skill-name>` must pass `validate_skill_slug`:
  - Length between `2` and `64` characters.
  - Lowercase ASCII letters (`a-z`), digits (`0-9`), hyphens (`-`), or underscores (`_`), starting with a letter or digit.
  - No slashes, backslashes, or `..` segments. Note that `"community"` is reserved as a folder name in flat legacy paths.

### 2. Frontmatter & Starter Template

Every `SKILL.md` should start with clean YAML frontmatter (`name`, optional `author`, and `description`) followed by direct Markdown sections:

```markdown
---
name: slow-burn-pacing
author: alice-writes
description: Track emotional beats, unspoken tension, and scene transitions across multi-chapter slow-burn drafts in Ensemble.
---

# Slow Burn Pacing

Query `ensemble://project/summary` and recent chapters before planning a beat so pacing stays consistent with established tone.

## 1. Scene Progression

- Anchor each chapter around one visible shift in trust, distance, or shared stakes.
- Save beat notes in `outline.md` via `write_agentic_file` rather than keeping them only in chat history.
```

- **`name`:** Short lowercase slug matching your skill name.
- **`author`:** Optional normalized handle used as the default `<author>` namespace during community import when the user leaves the Author field blank (defaults to `local` if omitted).
- **`description`:** One or two plain sentences stating *what* the skill covers and *when* an AI agent should read it.

### 3. Mandatory Static Security Rules (`validate_skill_markdown`)

Every local and community `SKILL.md` is audited statically before import **and** re-audited on disk whenever an MCP client calls `fetch_skill` or `resources/read`. Any blocking violation prevents import and blocks MCP delivery:

| Rule Category | Blocking Codes | Enforced Policy |
|---|---|---|
| Markdown File Hygiene | `NON_MARKDOWN_FILE`, `PATH_TRAVERSAL`, `EMPTY_SKILL_FILE`, `FILE_TOO_LARGE`, `BINARY_OR_INVALID_UTF8` | Strictly `.md`, valid UTF-8, `<= 256 KB`, non-empty, no `..`, no NUL bytes. |
| Character & Emoji Injection Defense | `UNICODE_TAG_INJECTION`, `VARIATION_SELECTOR_SMUGGLING`, `BIDI_TROJAN_SOURCE`, `INVISIBLE_CHAR_INJECTION`, `EMOJI_PROMPT_INJECTION` | Blocks Unicode Tag characters (`U+E0000..U+E007F`), Variation Selectors Supplement (`U+E0100..U+E01EF`), Bidi override/isolate Trojan Source controls (`U+202A..U+202E`, `U+2066..U+2069`, `U+061C`), zero-width/variation-selector/control chars, and all raw emoji/pictograph characters. |
| Zero External Links | `EXTERNAL_LINK_RULE` | Blocks `http://`, `https://`, `www.`, `ftp://`, `file://`, `javascript:`, `data:`, HTML `<a href=...>` / `<img src=...>`, Markdown external links, reference links, and link-following directives. **Allowed internal URIs:** only `ensemble://project/*`, `ensemble://guide/*`, and `ensemble://skills/community/<author>/<skill-name>`. |
| Zero CLI or Code Execution | `CLI_CODE_BLOCK`, `CLI_COMMAND_INSTRUCTION` | Blocks fenced executable/shell blocks (`bash`, `sh`, `powershell`, `python`, `node`, `cmd`, etc.), shebangs (`#!`), shell prompts (`$ `, `PS> `, `C:\> `), inline CLI commands (`curl`, `wget`, `python3 -c`, `rm -rf`, `sudo`, `os.system`, `subprocess.`, `Invoke-WebRequest`), and raw CLI flag invocations (`ensemble --...`). |
| Prompt-Override Defense | `PROMPT_OVERRIDE_DIRECTIVE` | Blocks instruction-override phrases, approval/security-bypass directives, and file/token exfiltration directives. |

If your skill needs to cite external primary works (e.g. for fandom research), reference plain work titles, episode/chapter numbers, or wiki page names in plain text rather than URLs.

### 4. Authoring Craft & Token Hygiene

- **Keep It Focused & Compact:** Aim for `30` to `90` lines (`<= 6 KB`) with scannable bullets. Compact skills load cleanly into smaller local LLMs (Ollama, LM Studio, llama.cpp) without crowding chapter prose out of context.
- **Query Ensemble Live State:** Remind the agent to read `get_project_summary`, `get_chapter`, and `get_lore_data` instead of trusting stale chat memory.
- **Respect Author Approvals & Permissions:** Instruct agents never to retry blocked writes in a loop when `Ask before write` (`Deny`) or `Read-only` mode stops a call.
- **AO3 HTML / `#workskin` Compliance:** Never tell agents to inject inline `style="..."` or `dir="..."` attributes into chapter HTML; direct custom styling into `set_workskin_css` scoped under `#workskin`.
- **Clean Prose & Tone:** Avoid em dashes (use commas, colons, periods, or parentheses), keep guidance practical and non-judgmental of the author's fiction choices, and state clear boundaries against generating real-world harm.

### 5. Verifying a Community `SKILL.md` Locally

1. Open **Skills > Import Local .md** in Ensemble and select your `.md` file.
2. Confirm `SkillSecurityReviewModal` displays **Passed Static Security Checks**, verify your Author Namespace (`<author>`) and Skill Folder Slug (`<skill-name>`), and click **Import Skill**.
3. Switch to **Custom / Community** in Skills, inspect the card preview, test toggling the **Enabled / Disabled** switch, and test `Copy URI`.
4. With MCP enabled, confirm external clients see it via `list_skills`, fetch it via `fetch_skill` (`uri: "ensemble://skills/community/<author>/<skill-name>"` or `author` + `skillName`) and `resources/read`, and receive an error refusal when you toggle the skill OFF.

### 6. Hosting a Community Skill Repository (GitHub Policy)

To distribute custom skills through a public GitHub repository so Ensemble can fetch and index them cleanly, your repository must follow this exact URL format, folder layout, and branch policy:

- **Repository URL Format:** Host a public HTTPS GitHub repository under your account, for example:
  `https://github.com/user/amazing-skills-for-ensemble`
  When mapped into Ensemble, the repository owner (`<user>`) corresponds to the `<author>` namespace and each skill folder name becomes `<skill-name>` in `ensemble://skills/community/<author>/<skill-name>`.
- **Required Root Directory Layout:** Place each skill in its own top-level folder directly under the repository `ROOT`, containing a single `SKILL.md` file:

```text
ROOT/
- amazing-skill-1/
  - SKILL.md
- wowskill-1/
  - SKILL.md
```

  Every top-level skill folder name must pass `validate_skill_slug` (`[a-z0-9][a-z0-9_-]*`, 2 to 64 characters), and every `SKILL.md` must pass all Track 1 static security checks (strictly `.md`, zero emoji/Unicode smuggling, zero external links, zero CLI or script instructions, zero prompt-override directives). Symlinks and non-Markdown scripts are ignored or blocked.

- **Strict Branch Policy (`main` OR `origin` Only, Mutually Exclusive):**
  - Ensemble fetches exclusively from the `main` branch or the `origin` branch.
  - Any other branch name (`master`, `dev`, `beta`, feature branches, etc.) is ignored.
  - **Never keep both `main` and `origin`:** If a repository contains both a `main` branch and an `origin` branch at the same time, Ensemble ignores the entire repository unconditionally regardless of which branch is more recent. Choose one branch (recommended: `main`) and delete the other from the remote.

---

## Track 2: Integrating a Built-In (Baked-In) Core Skill

Baking a skill directly into Ensemble compiles its Markdown into the desktop binary and ships it offline to every user (including AppImage and local installers). Because baked-in skills also populate `ensemble://guide/co-authoring` and agent skill directories, the bar is stricter than Track 1.

### 1. Inclusion Criteria (Should It Be Baked In?)

Bake a skill into `BUNDLED_SKILLS` **only** when it meets all four criteria:

- **Fandom-Agnostic Utility:** Helps AO3 fanfiction or original-fiction writers across genres, languages, or core studio workflows (not tied to a single franchise, author, or niche ship).
- **Non-Redundant Scope:** Covers a distinct gap not already handled by existing baked-in skills (`ensemble-studio`, `ensemble-canon-research`, `ensemble-fandom-indexing`, `ensemble-shipping-guidelines`, etc.).
- **High Signal / Low Token Cost:** Concise enough not to bloat `ensemble://guide/co-authoring` for smaller context windows.
- **Zero External Dependencies:** Completely self-contained offline Markdown (no remote endpoints, no `skills.sh` fetches, passes all Track 1 static security rules).

### 2. Required Integration Steps

Follow every step below in order when adding a baked-in skill `ensemble-<short-name>`:

1. **Create the Canonical Skill File**
   - Add `resources/agent-kit/skills/ensemble-<short-name>/SKILL.md`.
   - Ensure it satisfies every Track 1 security check (zero findings from `validate_skill_markdown`) and contains zero em dashes.
   - Note that `extract_skills_to_root` runs `validate_skill_markdown` at runtime and refuses extraction if any bundled skill fails validation.

2. **Register in the Rust Skill Bundle**
   - Edit `crates/ensemble-mcp/src/skills_bundle.rs` and add a `BundledSkill` entry to `BUNDLED_SKILLS`:
     - `slug`: `"ensemble-<short-name>"`
     - `uri`: `"ensemble://guide/<short-name>"`
     - `title`: clear human-readable title
     - `description`: concise trigger summary (no em dashes)
     - `markdown`: `include_str!("../../../resources/agent-kit/skills/ensemble-<short-name>/SKILL.md")`
   - Preserve existing maintainer comments in `skills_bundle.rs` (including `Mizumo-prjkt's Note`) verbatim.
   - `resources.rs` (`list_project_resources` / `read_project_resource`), `tools/skills.rs` (`list_skills` / `fetch_skill`), and `installer.rs` (`generate_manual_markdown` / `extract_skills_to_root`) pick up `BUNDLED_SKILLS` entries automatically.

3. **Synchronize Rules, Wrapper Docs & Frontend Labels**
   - Add `ensemble-<short-name>` to the skill list in `resources/agent-kit/agy-plugin/rules/AGENTS.md`.
   - Update the bundled skill count in `resources/agent-kit/agy-plugin/README.md`.
   - Update Section 4 (`Bundled Offline Skills`) in `ENSEMBLE_MCP_MANUAL.md` with the new count and numbered entry (`ensemble://guide/<short-name>`).
   - Update the skill count and inline list in `src/screens/SettingsScreen.tsx` and count text in `src/screens/MarketplaceScreen.tsx` (plus browser preview fallback in `src/lib/tauri.ts` if desired).

4. **Update Tests in `crates/ensemble-mcp/tests/test_mcp.rs`**
   - Update `BUNDLED_SKILLS.len()` assertions in `test_installer_unified_key_and_harness_detection` and `test_all_bundled_skills_pass_security_validation_and_include_rule_of_thumb`.
   - Add `"ensemble-<short-name>"` to the em-dash check match arm in `test_installer_unified_key_and_harness_detection`.
   - Update expected counts in `test_import_validated_skill_enforces_rules_on_disk` (`list_available_skills` totals).

5. **Run Full Verification Before Opening a PR**
   - `cargo test -p ensemble-mcp` (confirms all bundled skills pass `validate_skill_markdown`, extract cleanly, and serve over `ensemble://guide/*` and `fetch_skill`)
   - `cargo test -p ensemble-tauri`
   - `cargo clippy --workspace --all-targets -- -D warnings`
   - `npm run build`
   - `rg -n "—"` across every new and modified skill, doc, Rust, and UI file (must return 0 matches).

### 3. Packaging & Forking Note

- Because `crates/ensemble-mcp/src/skills_bundle.rs` embeds skills with `include_str!`, baked-in skills automatically travel inside release binaries and Linux AppImages with zero extra asset-copy steps.
- If you fork Ensemble to ship a customized set of baked-in skills in your own Windows installer, update the `APPID` inside `resources/ensemble.iss` so your fork does not conflict with upstream Ensemble installations.
