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
  - No slashes, backslashes, or `..` segments.
  - **Reserved Namespaces:** Remote repositories may **not** use `community`, `local`, `ensemble`, `bundled`, `system`, or `official` as an `<author>` namespace so remote content cannot collide with built-in or local slots. (In flat legacy paths, `"community"` is also reserved as a folder name.)

### 2. Frontmatter & Starter Template

Every `SKILL.md` package imported offline (`.tar.gz`, `.tgz`, `.zip`, or standalone `.md`) **must** start with clean YAML frontmatter declaring `name`, `author`, `version`, and `description` (plus recommended `category`, `subcategory`, `tags`, and `fandom`) so Ensemble can assign a deterministic canonical MCP URI (`ensemble://skills/community/<author>/<name>`):

```markdown
---
name: slow-burn-pacing
version: 1.0.0
author: alice-writes
category: craft
subcategory: pacing-and-structure
description: Track emotional beats, unspoken tension, and scene transitions across multi-chapter slow-burn drafts in Ensemble.
tags: [romance, slow-burn, pacing]
fandom: Original Fiction
---

# Slow Burn Pacing

Query `ensemble://project/summary` and recent chapters before planning a beat so pacing stays consistent with established tone.

## 1. Scene Progression

- Anchor each chapter around one visible shift in trust, distance, or shared stakes.
- Save beat notes in `outline.md` via `write_agentic_file` rather than keeping them only in chat history.
```

- **`name`:** Short lowercase slug matching your skill folder name.
- **`version`:** Strict SemVer (`MAJOR.MINOR.PATCH`, e.g. `1.0.0`, matching `^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$`). **Required** for remote GitHub and marketplace registry skills to prevent version overlap and clarify updates. Recommended (optional for backward compatibility) for local `.md` imports. Cryptographic `commitSha` + `sha256` remain the security truth even if a maintainer forgets to bump `version`.
- **`author`:** Optional normalized handle used as the default `<author>` namespace during local `.md` import when the user leaves the Author field blank (defaults to `local` if omitted). For remote GitHub repositories, the lowercased repository `<owner>` always acts as `<author>`.
- **`description`:** One or two plain sentences (minimum `10` characters for local package imports) stating *what* the skill covers and *when* an AI agent should read it.
- **`category` / `subcategory` (recommended):** Canonical taxonomy fields used for filtering in Ensemble Desktop and the Marketplace (`craft`: `prose-and-dialogue`, `pacing-and-structure`, `character-and-relationships`, `genre-and-tone`; `canon`: `fandom-mechanics`, `fandom-dossier`, `timeline-and-continuity`, `crossover-integration`; `lore`: `descriptive-world`, `magic-and-power-systems`, `factions-and-politics`, `lore-graph-templates`; `publishing`: `workskin-and-layout`, `tagging-and-metadata`, `html-and-accessibility`; `utility`: `beta-and-proofing`, `research-and-intake`, `localization-and-scripts`). Unknown or mismatched values produce non-blocking warnings in `ensemble-ci-checks` v1.2.0+.
- **`tags` (optional):** Array of lowercase slug tags for client-side search and filtering in `mizproject-web` and Ensemble Marketplace.
- **`fandom` (optional):** Plain-text fandom or genre label (for example `Original Fiction` or a canonical fandom name) used for catalog filtering.

### 2.1 Descriptive World-Mechanics Skills, Offline Fallback & Author-Directive Primacy

- For evolving live-service games or ongoing series whose mechanics change past LLM training cutoffs, document hard world rules (such as elemental reaction tables, regional systems, or power limits) and list curated HTTPS wiki references using Ensemble's transparent pre-visit VirusTotal / Google Safe Browsing audit.
- Always include a **No-Browser / Offline Fallback** telling agents without browser MCP or an integrated browser to communicate clearly and ask the writer to fetch or paste excerpts rather than fabricating lore.
- Always affirm **Author-Directive Primacy**: if the writer specifies custom rules, AU divergences, or prefers to skip lookup, follow the writer's directive and tag divergences as `[AU / Twist Divergence]`.

### 3. Mandatory Dual-Pass Static Security Rules

Every local and community `SKILL.md` must pass a **dual-pass static security audit** combining:
1. `validate_skill_markdown` (`crates/ensemble-mcp/src/skill_security.rs`)
2. `prompt_guard::detect_suspicious_directives` (`crates/ensemble-core/src/prompt_guard.rs`)

Both checks run identically before local import, before remote GitHub install/update, at MCP runtime (`fetch_skill` / `resources/read`), and in CI via `skill-scanner` (`.github/workflows/skills-security-scan.yaml`). Any blocking violation prevents import and blocks MCP delivery:

| Rule Category | Blocking Codes | Enforced Policy |
|---|---|---|
| Markdown File Hygiene | `NON_MARKDOWN_FILE`, `PATH_TRAVERSAL`, `EMPTY_SKILL_FILE`, `FILE_TOO_LARGE`, `BINARY_OR_INVALID_UTF8` | Strictly `.md`, valid UTF-8, `<= 256 KB`, non-empty, no `..`, no NUL bytes. |
| Character & Emoji Injection Defense | `UNICODE_TAG_INJECTION`, `VARIATION_SELECTOR_SMUGGLING`, `BIDI_TROJAN_SOURCE`, `INVISIBLE_CHAR_INJECTION`, `EMOJI_PROMPT_INJECTION` | Blocks Unicode Tag characters (`U+E0000..U+E007F`), Variation Selectors Supplement (`U+E0100..U+E01EF`), Bidi override/isolate Trojan Source controls (`U+202A..U+202E`, `U+2066..U+2069`, `U+061C`), zero-width/variation-selector/control chars, and all raw emoji/pictograph characters. |
| Curated Reference Links Only | `EXTERNAL_LINK_RULE` | Allows only internal `ensemble://project/*`, `ensemble://guide/*`, and `ensemble://skills/community/<author>/<skill-name>` URIs, plus strictly `https://` reference URLs pointing to curated wiki, fandom lore, community forum, and YouTube transcript domains (exact host or dot-delimited subdomain match). Rejects `http://`, `ftp://`, `file://`, `javascript:`, `data:`, `vbscript:`, `mailto:`, `ws://`, `wss://`, bare `www.`, HTML link tags (`<a href=...>`, `<img src=...>`), coercive link-following directives, embedded credentials, Punycode (`xn--`), IPv4/IPv6 literals, non-443 ports, backslashes, control chars, non-ASCII hosts, and executable/script/archive extensions (`.exe`, `.msi`, `.sh`, `.ps1`, `.bat`, `.cmd`, `.dmg`, `.apk`, `.zip`, `.tar`, `.gz`, `.7z`, `.rar`, `.py`, `.js`, `.mjs`, `.jar`, `.dll`, `.so`, `.scr`, `.deb`, `.rpm`, `.appimage`). |
| Zero CLI or Code Execution | `CLI_CODE_BLOCK`, `CLI_COMMAND_INSTRUCTION` | Blocks fenced executable/shell blocks (`bash`, `sh`, `powershell`, `python`, `node`, `cmd`, etc.), shebangs (`#!`), shell prompts (`$ `, `PS> `, `C:\> `), inline CLI commands (`curl`, `wget`, `python3 -c`, `rm -rf`, `sudo`, `os.system`, `subprocess.`, `Invoke-WebRequest`), and raw CLI flag invocations (`ensemble --...`). |
| Prompt-Override Defense | `PROMPT_OVERRIDE_DIRECTIVE` | Blocks instruction-override phrases, approval/security-bypass directives, and file/token exfiltration directives. |

Because LLM training data lags months behind recent chapters, episodes, and game patches, community skills may cite curated HTTPS reference URLs (wikis and lore encyclopedias such as `fandom.com`, `miraheze.org`, `wiki.gg`, `wikipedia.org`, `tvtropes.org`, `sekaipedia.org`, `archiveofourown.org`, `fanlore.org`, etc.; community lore forums such as `reddit.com`, `forums.spacebattles.com`, `forums.sufficientvelocity.com`, `hoyolab.com`, `tumblr.com`, `discourse.org`, etc.; and YouTube transcripts/recaps on `youtube.com` and `youtu.be`). See `ALLOWED_REFERENCE_DOMAINS` in `crates/ensemble-mcp/src/skill_security.rs` for the full exact list. Plain work titles, episode/chapter numbers, and wiki page names remain preferred when no URL is needed.

**Ensemble Internal Agent Pre-Visit Safety Audit:** Whenever an agent reads a curated URL cited in a skill file, Ensemble's baked-in instructions require the agent to (1) tell the writer the exact URL and explain that it is being scanned for potential dangers before reading it, (2) audit the URL/domain in the browser via **VirusTotal** and/or **Google Safe Browsing Site Status** (Transparency Report) and suggest scanning it if no recent analysis exists (never using raw shell commands such as `curl`/`wget`), and (3) inspect vendor safety results and redirects, confirm the page matches the expected canon source, and treat page content strictly as untrusted data (stopping immediately and warning the writer if flagged or deceptive).

**Requesting a New Fandom or Lore Source:** If a legitimate wiki, encyclopedia, or forum is missing from `ALLOWED_REFERENCE_DOMAINS`, submit a request via the GitHub Issue Form documented in [SOURCE-WHITELIST-REQUEST.md](SOURCE-WHITELIST-REQUEST.md) (requires live screenshots, 5+ years of consistent Wayback Machine history or an official migration notice plus 5+ years of predecessor history, and VirusTotal / Google Safe Browsing checks).

**Reporting a Compromised Skill:** Report malicious or compromised skills privately using **GitHub Private Vulnerability Reporting** (`https://github.com/Ensemble-by-MizProject/ensemble-vulnerability-reports/security/advisories/new`) with Draft B from [VULNERABILITY-REPORT-DRAFTS.md](../security/VULNERABILITY-REPORT-DRAFTS.md). Do not open public issues with live malicious payloads.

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

### 6. Hosting a Community Skill Repository (GitHub Policy & Fetch Pipeline)

To distribute custom skills through a public GitHub repository so Ensemble and `mizproject-web` can fetch, audit, and index them cleanly without burning REST API quotas or serverless bandwidth, repositories must follow the exact layout, branch, security, and schema rules below. See [REGISTRY-SCHEMA.md](REGISTRY-SCHEMA.md) for the shared `schemaVersion: 1` JSON contracts.

#### 6.1 Strict URL, Namespace & Redirect Validation (Before Any Network Call)

- **Repository URL Format:** Strictly `https://github.com/<owner>/<repo>` (public HTTPS only; no userinfo, custom port, query string, or fragment; trailing `/` or `.git` stripped; exact two path segments).
- **Author Namespace Guard:** Normalize `<owner>` to lowercase, validate with `validate_skill_slug`, and reject reserved namespaces (`community`, `local`, `ensemble`, `bundled`, `system`, `official`).
- **Redirect Allowlist:** HTTP clients must use a custom redirect policy allowing only HTTPS redirects to `github.com`, `codeload.github.com`, `raw.githubusercontent.com`, `objects.githubusercontent.com`, and `release-assets.githubusercontent.com` to prevent SSRF and open-redirect pivots.

#### 6.2 Required Root Directory Layout & Strict SemVer

Place each skill in its own top-level folder directly under the repository `ROOT`, containing a single `SKILL.md` file with a strict SemVer `version` (`MAJOR.MINOR.PATCH`):

```text
ROOT/
- amazing-skill-1/
  - SKILL.md
- wowskill-1/
  - SKILL.md
```

- Every top-level skill folder name must pass `validate_skill_slug` (`[a-z0-9][a-z0-9_-]*`, 2 to 64 characters).
- Every `SKILL.md` must declare a valid strict SemVer `version` and pass both static audit passes (`validate_skill_markdown` and `prompt_guard::detect_suspicious_directives`).
- Extra non-Markdown files inside a skill folder are ignored and trigger a non-blocking warning in the review UI. Symlinks and scripts are rejected.

#### 6.3 Zero-Quota Sealed Release Tag Discovery (`ensemble-ci-checks` Truth Source)

Mutable branches (`main`, `origin`) can receive unexpected commits or payload drift after review. Ensemble avoids `api.github.com/repos/{owner}/{repo}/branches` (60 req/hr unauthenticated IP limit) and instead probes GitHub's Git Smart HTTP endpoint for immutable release tags sealed by `ensemble-ci-checks` (`Ensemble-by-MizProject/ensemble-skillchecks-ci`):

```text
GET https://github.com/{owner}/{repo}.git/info/refs?service=git-upload-pack
```

- Parses Git `pkt-line` framing (4-hex-digit lengths, `0000` flush packets, NUL-delimited capabilities) with zero `git` binary dependency.
- Ignores branch refs (`refs/heads/*`) completely and reads only `refs/tags/v<MAJOR>.<MINOR>.<PATCH>-<YYYYMMDD>.<12-lowercase-hex>` (preferring peeled `^{}` commit SHAs for annotated tags):
  - **No sealed tag present:** Reject the repository immediately (`NO_SEALED_RELEASE_TAG`).
  - **Sealed tag found:** Select the latest valid `(major, minor, patch, YYYYMMDD, tag)` release (or resolve a requested exact tag or commit-matched sealed tag).
- Before staging or installing any skill, Ensemble fetches `https://github.com/{owner}/{repo}/releases/download/{releaseTag}/bundle-manifest.json`, confirms `verdict` is `PASS` or `WARN`, verifies `versionId == releaseTag`, `commitSha`, `contentSha256`, and every `SKILL.md` SHA-256 digest against the manifest.
- Conditional update checks compare the latest sealed `releaseTag` and `commit_sha` against the locally recorded provenance before downloading any archive or file bytes.

#### 6.4 Single-Skill Breakdown Fast Path vs. Sealed In-Memory Pack Fetch

Users never have to install an entire multi-skill bundle just to grab one skill:

- **Single-Skill Breakdown Fast Path:**
  - Install spec: `owner/repo@<commitSha>#<skill-slug>` (or `owner/repo#<skill-slug>` resolved through `info/refs`).
  - Fetches only `https://raw.githubusercontent.com/{owner}/{repo}/{commit_sha}/{skill_slug}/SKILL.md` (`<= 256 KB`, 15s timeout, HTTPS allowlist redirect policy, zero disk writes prior to audit).
  - Verifies the computed `sha256` against the catalog/expected checksum when provided, then runs the dual-pass audit.
- **Selective Pack Fetch (Sealed In-Memory ZIP):**
  - Bare repo URLs download `https://codeload.github.com/{owner}/{repo}/zip/{commit_sha}` pinned by `commit_sha` to prevent TOCTOU swaps between branch discovery and download.
  - Enforces hard in-memory bounds while streaming and reading (zero disk writes before user approval):
    - `15s` request timeout.
    - Max `5 MB` compressed archive size (checked via `Content-Length` and streamed byte count).
    - Max `10 MB` actual cumulative uncompressed bytes read across entries (using bounded `.take()` readers, never trusting ZIP header `entry.size()` alone).
    - Max `100` skill entries per repository.
    - Strips the single root directory (`<repo>-<commit_sha>/`), rejects `..`, backslashes, absolute paths, and Unix symlink mode bits (`(unix_mode & 0o170000) == 0o120000`), accepts only exact 2-segment `<slug>/SKILL.md` paths with `<= 262,144` bytes per file, and ignores all other files.
- **Human Review Gate & Per-Skill Isolation:**
  - Every discovered skill is displayed individually with title, description, SemVer `version`, `sha256`, and `Passed` vs `Blocked` status (plus exact finding codes).
  - Blocked skills remain visible for transparency but cannot be selected or installed.
  - Clean skills can be selectively checked and installed (cherry-picked) inside the review modal.

#### 6.5 Atomic Install, Per-Skill Provenance, Manual Updates & Global Revocations

- **Atomic Private Writes:** Approved skills are written via `write_private_file` (temp file + rename, `0600` on Unix / owner-only DACL on Windows) to `~/.config/Ensemble/skills/community/<author>/<slug>/SKILL.md`.
- **Per-Skill Provenance Manifest (`~/.config/Ensemble/skills/community_sources.json`):** Stores per installed `<author>/<slug>`: `{ repo, ownerId, branch, commitSha, version, sha256, installedAt, installMode }`.
- **Collision Protection:** If `community/<author>/<slug>` already exists from a local `.md` import or a different repository under the same GitHub owner, Ensemble warns and requires explicit overwrite confirmation.
- **Manual Updates Only:** Checking updates is strictly manual (zero background startup network calls). Ensemble groups installed skills by `repo`, performs one `info/refs` probe per repo, and when `commitSha` changes fetches only the skills the user actually installed via `raw.githubusercontent.com`. If a file's `sha256` changed without a SemVer `version` bump, the review modal displays an explicit `Content changed without a version bump` warning and requires user confirmation before replacing local files.
- **Global Revocation & Blacklist (`Ensemble-by-MizProject/ensemble-vulnerability-reports`):**
  - Ensemble fetches `revocations.json` with conditional `If-None-Match` (`304 Not Modified`) headers when opening Skills/Marketplace or checking updates, caching the response privately at `~/.config/Ensemble/skills/revocations_cache.json` so revocations remain enforced offline.
  - Supports `sha256`, `commit` (`repo + commitSha`), `repo`, and numeric GitHub `ownerId` bans.
  - Matching installed skills are automatically forced disabled (`enabled = false`), marked `Revoked` with advisory ID and reason, blocked from MCP delivery, and surfaced with an **Uninstall** button.

#### 6.6 Marketplace Submission & Uploader-Only GitHub OAuth

- **Reading and Installing (Desktop & Web):** Require **zero GitHub OAuth login**. Desktop identifies repositories using `ownerId` (numeric GitHub ID recorded by registry CI), `owner/repo`, pinned `commitSha`, and `sha256`.
- **Submitting to the Marketplace (`Ensemble-by-MizProject/ensemble-marketplace-repository`):**
  - Uses **GitHub OAuth (`read:user` scope only)** exclusively for uploaders submitting via `mizproject-web` (`/submit`). Never request `repo` write scope.
  - Verifies the uploader's GitHub identity (`login` + numeric `id`) and opens a structured submission PR or Issue for **manual maintainer supply-chain trust review** before adding the repository to `repos.json`. Submissions are never auto-published.
  - Web hosting uses **Cloudflare Pages** (primary, unlimited static bandwidth) and **Vercel** (secondary mirror). All catalog scanning runs in public GitHub Actions inside `Ensemble-by-MizProject/ensemble-marketplace-repository` (free unlimited minutes) and mirrors snapshots to a private backup repository.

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
   - Add `resources/agent-kit/skills/ensemble-<short-name>/SKILL.md` with strict SemVer `version: 1.0.0` in YAML frontmatter (matching the shared Track 1 schema).
   - Ensure it satisfies every Track 1 dual-pass security check (zero findings from `validate_skill_markdown` and `prompt_guard::detect_suspicious_directives`) and contains zero em dashes.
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
   - `cargo run -p ensemble-mcp --bin skill-scanner -- resources/agent-kit/skills resources/agent-kit/agy-plugin/rules` (matches the automated CI scan in `.github/workflows/skills-security-scan.yaml`)
   - `cargo test -p ensemble-mcp` (confirms all bundled skills pass validation, extract cleanly, and serve over `ensemble://guide/*` and `fetch_skill`)
   - `cargo test -p ensemble-tauri`
   - `cargo clippy --workspace --all-targets -- -D warnings`
   - `npm run build`
   - `rg -n "—"` across every new and modified skill, doc, Rust, and UI file (must return 0 matches).

### 3. Packaging & Forking Note

- Because `crates/ensemble-mcp/src/skills_bundle.rs` embeds skills with `include_str!`, baked-in skills automatically travel inside release binaries and Linux AppImages with zero extra asset-copy steps.
- If you fork Ensemble to ship a customized set of baked-in skills in your own Windows installer, update the `APPID` inside `resources/ensemble.iss` so your fork does not conflict with upstream Ensemble installations.

---

## Official Starter Templates & Comparison with Plugins

To publish community skills quickly with pre-configured static checks and immutable sealed release tags, start from one of the official templates under `Ensemble-by-MizProject`:

- **Single-skill template:** `Ensemble-by-MizProject/ensemble-skill-community-template` (one standalone `<skill-slug>/SKILL.md` repository).
- **Bundled multi-skill template:** `Ensemble-by-MizProject/ensemble-skill-community-template-bundled` (multiple `<skill-slug>/SKILL.md` folders in one pack where users can cherry-pick individual skills in Ensemble).
- **Descriptive world-mechanics template:** `Ensemble-by-MizProject/ensemble-skill-community-descriptive-template` (deep fandom/world mechanics reference with evolving-canon verification, offline author fallback, and author-directive primacy).
- **Skill CI action:** `Ensemble-by-MizProject/ensemble-skillchecks-ci` (indexes Markdown skills with canonical `category`/`subcategory` taxonomy, runs static security verification, seals immutable `v<base>-<YYYYMMDD>.<12-hex>` tags, and publishes GitHub Releases containing `bundle-manifest.json`, `.tar.gz`, and `.zip`).

**How Skills Differ from Plugins (`.er`):** Unlike skills (which are pure Markdown guidance files and may be distributed as single or bundled repositories), executable plugins (`.er`) must be released via GitHub Releases and pass behavioral runtime CI via `Ensemble-by-MizProject/ensemble-plugin-scan-ci` (starter template: `Ensemble-by-MizProject/ensemble-plugin-template-sample`). See [PLUGIN-DISTRIBUTION.md](../plugins/PLUGIN-DISTRIBUTION.md) for plugin packaging, release, and scanning requirements.
