# Ensemble Plugin Distribution & Security Standard

This specification defines how Ensemble `.er` plugins are packaged, scanned, released, and verified across GitHub and the Ensemble Desktop Marketplace.

---

## 1. Skills vs. Plugins Distribution Matrix

Ensemble separates AI writing guides (`SKILL.md`) from executable sandbox plugins (`.er`) because their trust boundaries differ.

| Axis | Community Skills (`SKILL.md`) | Sandbox Plugins (`.er`) |
|---|---|---|
| File Format | Plain Markdown (`.md`), max 256 KB | Python-like `.er` script, max 256 KB |
| Runtime | Read as context by MCP-connected AI agents | Executed inside `#![forbid(unsafe_code)]` Rust AST sandbox |
| CI Action | `Ensemble-by-MizProject/ensemble-skillchecks-ci` | `Ensemble-by-MizProject/ensemble-plugin-scan-ci` |
| Hosting Model | Single or bundled GitHub repositories with sealed release tags | **GitHub Releases only** (one versioned release per tag `v<MAJOR>.<MINOR>.<PATCH>`) |
| Required Release Assets | `bundle-manifest.json`, `skills-index.json`, `verdict-summary.md`, checksums, archives | `<plugin-id>.er`, `plugin-manifest.json`, `behavioral-audit-report.json`, `SHA256SUMS.txt` |
| Required Checks | Static Markdown, Unicode, external-link, CLI, and prompt-override audit | Static hygiene + Unicode/homograph/injection audit + sandboxed behavioral runtime probes |
| Starter Template | Community skills repo layout | `Ensemble-by-MizProject/ensemble-plugin-template-sample` |

Plugins **MUST NOT** be installed from mutable branches such as `main` or `master`. Every published plugin version MUST be tied to an immutable Git tag matching `v<MAJOR>.<MINOR>.<PATCH>` (strict SemVer, no leading zeros) with a GitHub Release created only after `Ensemble-by-MizProject/ensemble-plugin-scan-ci` finishes with a passing verdict.

---

## 2. Required GitHub Release Assets

Each release tag `v<MAJOR>.<MINOR>.<PATCH>` MUST attach exactly these four core artifacts:

1. `<plugin-id>.er`: The single-file plugin source matching `entryFile` in the manifest.
2. `plugin-manifest.json`: Schema v1 declaration of identity, version, and minimal required permissions.
3. `behavioral-audit-report.json`: Machine-readable report produced by `Ensemble-by-MizProject/ensemble-plugin-scan-ci`, containing the static audit summary, 6 behavioral check results, and SHA-256 digest of the scanned `.er` file.
4. `SHA256SUMS.txt`: Standard `sha256sum -c` compatible digest file covering `<plugin-id>.er`, `plugin-manifest.json`, and `behavioral-audit-report.json`.

A release missing any asset, carrying a mismatched SHA-256 digest, or showing a `BLOCK` verdict is rejected by Ensemble Desktop.

---

## 3. `.er` Header Metadata Requirements

Every `.er` plugin MUST declare metadata comments at the top of the file using `# @<key>: <value>`:

```text
# @name: AO3 Pacing Coach
# @version: 1.0.0
# @author: Ensemble-by-MizProject
# @description: Flags long paragraphs and monologue streaks with non-destructive editor overlays and linter hints.
```

Rules:
- `@name`: Human-readable plugin title (non-empty).
- `@version`: Strict SemVer `MAJOR.MINOR.PATCH` matching `^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$`. Must match `version` in `plugin-manifest.json` and the Git release tag (without the leading `v`).
- `@author`: Maintainer or organization name.
- `@description`: Concise plain-text summary of what the plugin does.

---

## 4. `plugin-manifest.json` Specification (`schemaVersion: 1`)

```json
{
  "schemaVersion": 1,
  "id": "ao3_pacing_coach",
  "name": "AO3 Pacing Coach",
  "version": "1.0.0",
  "author": "Ensemble-by-MizProject",
  "description": "Flags long paragraphs and monologue streaks with non-destructive editor overlays and linter hints.",
  "entryFile": "plugins/ao3_pacing_coach.er",
  "homepage": "https://github.com/Ensemble-by-MizProject/ensemble-plugin-template-sample",
  "license": "MIT",
  "permissions": {
    "allowEditorRead": true,
    "allowEditorWrite": false,
    "allowEditorOverlays": true,
    "allowLinterDiagnostics": true,
    "allowStorage": false,
    "allowUi": true,
    "allowNetwork": false,
    "allowBrowser": false,
    "allowedDomains": []
  }
}
```

### Permission Keys

Plugins operate on a least-privilege deny-by-default model. Declare only the permissions the plugin genuinely invokes.

| Key | Type | Default | Grants Access To |
|---|---|---|---|
| `allowEditorRead` | boolean | `false` | `editor.get_html`, `editor.get_plain_text`, `editor.get_selection`, `editor.get_chapter_title`, `editor.get_chapter_count`, `editor.get_chapter_info`, `editor.get_work_skin_css`, `editor.get_word_count` |
| `allowEditorWrite` | boolean | `false` | `editor.set_html`, `editor.replace_selection`, `editor.insert_html`, `editor.set_chapter_title`, `editor.set_work_skin_css` |
| `allowEditorOverlays` | boolean | `false` | `editor.add_overlay`, `editor.remove_overlay`, `editor.clear_overlays` |
| `allowLinterDiagnostics` | boolean | `false` | `linter.report_warning`, `linter.report_info`, `linter.report_error`, `linter.clear` |
| `allowStorage` | boolean | `false` | `storage.get`, `storage.set`, `storage.remove`, `storage.list_keys` (isolated per-plugin sandbox store) |
| `allowUi` | boolean | `false` | `ui.create_window`, `ui.add_label`, `ui.add_button`, `ui.add_input`, `ui.add_text_area`, `ui.get_text`, `ui.set_text`, `ui.show_window`, `ui.close_window`, `ui.clear_window`, `ui.message_box`, `ui.register_context_menu` |
| `allowNetwork` | boolean | `false` | `http.get`, `http.post` (restricted strictly to hosts listed in `allowedDomains`) |
| `allowBrowser` | boolean | `false` | `browser.open` (HTTPS-only, homograph-free, domain-checked URL handoff) |
| `allowedDomains` | string[] | `[]` | Explicit lowercase hostnames (or `*.example.org` subdomains) permitted when `allowNetwork` or `allowBrowser` is `true` |

Note on `http.inspect_link`: This utility inspects a URL string locally for HTTPS scheme, Punycode, and homograph lookalikes without opening any socket. It does not require `allowNetwork: true`.

Note on `status.*` and `plugins.get_self_id`: Status badges, non-blocking notifications, and self-ID queries remain available without extra permission flags, while `plugins.send_message` is logged and scoped by the runtime.

---

## 5. Core Security Invariants

1. **Clipboard Null Guarantee:** Plugins cannot read the system clipboard. Any call to `clipboard.read`, `clipboard.get_text`, or `editor.get_clipboard` returns `null` (`None`) unless the user explicitly pastes or types text into a plugin input field or editor prompt. Plugins must handle `null` gracefully without crashing.
2. **HTTPS by default.** The only default HTTP exception covers `http.get` and `http.post` to literal `localhost` or `127.0.0.1`. Enable network access and approve the exact host separately. Wildcards cannot approve either host. For example, `http.get("http://127.0.0.1:8080/v1/models")` can list llama.cpp models. Keep the experimental HTTP flags off. The exception excludes `browser.open`. Host approval covers every port, so verify the plugin and the listening program first. A local proxy can forward data without returning a redirect.
3. **Homograph & Punycode Protection:** Hostnames containing Cyrillic/Greek lookalike characters, non-ASCII characters, or Punycode labels (`xn--`) are rejected.
4. **Zero-Redirect Enforcement:** HTTP clients inside the sandbox do not follow `3xx` redirects (`301`, `302`, `303`, `307`, `308`). Redirect responses are blocked and surfaced as errors so a declared allowlisted domain cannot silently bounce requests to an untrusted host or downgrade to HTTP.
5. **Memory & Execution Bounds:** Plugin execution is capped at a **64 MB memory ceiling** maximum across host configurations (Ensemble Desktop's default Rust `ResourceLimits` enforces a stricter **8 MB per-plugin RAM cap**, 150,000 AST steps, 250 ms timeout per invocation, recursion depth 64, and 5 MB persistent disk storage cap).
6. **Memory-Safe Interpreter (`#![forbid(unsafe_code)]`):** `crates/ensemble-plugin-engine` forbids `unsafe` Rust code at compile time and executes `.er` source via a bounded AST interpreter with zero shell access, zero native binary loading, and zero FFI.
7. **Overlay & Diagnostic Hygiene:** Payloads passed to `editor.add_overlay` and `linter.*` must contain plain text only: no `<script>` tags, no HTML angle-bracket markup, and bounded length/count limits.
8. **Unicode & Prompt-Override Defense:** Source files are scanned for Unicode Tag smuggling (`U+E0000..U+E007F`), Variation Selectors Supplement (`U+E0100..U+E01EF`), BiDi Trojan Source controls (`U+202A..U+202E`, `U+2066..U+2069`, `U+061C`), invisible zero-width characters, and prompt-override directives.

---

## 6. Mandatory CI Pipeline (`ensemble-plugin-scan-ci`)

Before publishing a GitHub Release, every plugin repository must run `Ensemble-by-MizProject/ensemble-plugin-scan-ci@v1`:

1. **Static Audit (`static_audit.py`):**
   - File hygiene: `.er` extension, `<= 256 KB`, valid UTF-8, no NUL bytes, non-empty, no symlinks.
   - Header metadata and strict SemVer validation.
   - Unicode smuggling, BiDi Trojan Source, and invisible character checks.
   - URL security (homograph, Punycode, non-HTTPS).
   - Hijack and injection checks (`<script`, `onerror=`, `onload=`, `eval(`, `exec(`, `__import__`, `os.system`, `subprocess.`, prompt overrides).
   - Capability and API detection mapped against `plugin-manifest.json`.
2. **Sandboxed Behavioral Probes (`behavioral_sandbox.py`):**
   - Safe mini-AST evaluator (never uses Python `eval` or `exec`) executing top-level code, `@on_chapter_change`, `@on_toolbar_click`, `@on_context_menu`, and registered `ui.add_button` callbacks against synthetic AO3 chapter and Work Skin CSS fixtures.
   - `load_and_resource_bounds`: confirms clean parse, bounded steps, recursion depth, and memory ceiling.
   - `hook_execution_declared_perms`: runs discovered lifecycle and UI hooks cleanly.
   - `permission_boundary_isolation`: fails if any capability exercised at runtime is absent from `plugin-manifest.json`.
   - `clipboard_null_guarantee`: injects a mock clipboard returning `None`, warns if called, and confirms crash-free handling.
   - `network_https_and_no_redirect_probe`: checks all literal URLs against HTTPS, homograph, and `allowedDomains` rules, and verifies simulated 302 redirect and HTTP downgrade traps are blocked.
   - `overlay_and_linter_hygiene`: validates emitted overlays and linter diagnostics contain no HTML markup or script injection and stay within size/count limits.

---

## 7. Official Repositories & Starter Workflow

- **Starter Template:** `Ensemble-by-MizProject/ensemble-plugin-template-sample`
- **Plugin CI Action:** `Ensemble-by-MizProject/ensemble-plugin-scan-ci`
- **Skill CI Action (for comparison):** `Ensemble-by-MizProject/ensemble-skillchecks-ci`

To publish a new version from a repository based on the starter template:

1. Update `# @version:` in `plugins/<plugin-id>.er` and `"version"` in `plugin-manifest.json`.
2. Open a pull request so `.github/workflows/plugin-release.yml` runs `ensemble-plugin-scan-ci` and verifies a passing verdict.
3. Merge and push a matching annotated Git tag (`git tag -a v1.0.0 -m "Release v1.0.0" && git push origin v1.0.0`).
4. GitHub Actions runs the scan on the tagged commit and publishes the four required release assets only when `verdict` is passing.

### Local Verification

```bash
python3 /path/to/ensemble-plugin-scan-ci/scripts/run_action.py \
  --plugin-file plugins/<plugin-id>.er \
  --manifest-file plugin-manifest.json \
  --output-dir dist/plugin-release
```

Review `dist/plugin-release/verdict-summary.md`, `dist/plugin-release/behavioral-audit-report.json`, and `dist/plugin-release/SHA256SUMS.txt` before tagging a release.

---

## 8. Reporting Malicious Plugins or Sandbox Vulnerabilities

Submit reports privately using **GitHub Private Vulnerability Reporting** (do not open public issues with live malicious payloads or exploit PoCs):

- **Malicious `.er` plugin or compromised release:** `https://github.com/Ensemble-by-MizProject/ensemble-vulnerability-reports/security/advisories/new` (Draft B in `guidelines/security/VULNERABILITY-REPORT-DRAFTS.md`).
- **Sandbox bypass or Ensemble Desktop flaw:** `https://github.com/Ensemble-by-MizProject/ensemble/security/advisories/new` (Draft A in `guidelines/security/VULNERABILITY-REPORT-DRAFTS.md`).
