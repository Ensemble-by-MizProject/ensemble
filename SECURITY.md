# Security Policy

## Supported Versions

These versions are actively maintained with security patches, dependency audits, and stability fixes:

| Versions | Status | Runtime Stack |
|---|---|---|
| 1.3.x | Active | Tauri v2 + Rust 2021 (`crates/*`) |
| 1.2.x | Legacy maintenance | Older release branch |

---

## Reporting a Vulnerability (GitHub Private Vulnerability Reporting)

Ensemble uses **GitHub's internal Private Vulnerability Reporting** so unpatched flaws, sandbox bypasses, screenshots, and proof-of-concept references stay confidential until maintainers review and ship a fix.

**Do not open public GitHub issues for unpatched vulnerabilities, exploit PoCs, or live malicious payloads.**

Choose the appropriate private submission portal:

1. **Ensemble Desktop, Rust Core, Plugin Sandbox, In-App Browser, or MCP Server:**
   - Open a private advisory at: `https://github.com/Ensemble-by-MizProject/ensemble/security/advisories/new`
   - Paste **Draft A** from [guidelines/security/VULNERABILITY-REPORT-DRAFTS.md](guidelines/security/VULNERABILITY-REPORT-DRAFTS.md) to structure affected versions, severity, reproduction steps, drag-and-drop screenshots/recordings, redacted `plugin_activity.log` excerpts, and references.
2. **Compromised Community Skills (`SKILL.md`), Malicious Plugins (`.er`), or Publisher Compromise (`revocations.json`):**
   - Open a private advisory at: `https://github.com/Ensemble-by-MizProject/ensemble-vulnerability-reports/security/advisories/new`
   - Paste **Draft B** from [guidelines/security/VULNERABILITY-REPORT-DRAFTS.md](guidelines/security/VULNERABILITY-REPORT-DRAFTS.md) (or `VULNERABILITY-REPORT-DRAFT.md` in `ensemble-vulnerability-reports`) with exact coordinates (`repo`, `ownerId`, `commitSha`, `sha256`, `pluginId`/slug), VirusTotal / Google Safe Browsing screenshots, and recommended revocation scope.

GitHub's Private Vulnerability Reporting editor accepts drag-and-drop image attachments directly in the description box and threaded comments. While Ensemble is open source with no paid bug bounty program, security disclosures are reviewed with high priority.

---

## Security Architecture (Tauri v2 & Rust Core)

### 1. Memory-Safe Sandboxed `.er` Plugin Engine (`crates/ensemble-plugin-engine`)
- **Zero Unsafe Code:** Compiled with `#![forbid(unsafe_code)]`.
- **Zero Native Execution:** Plugins are Python-like `.er` scripts evaluated by an in-house bounded AST interpreter. No dynamic libraries (`.dll`, `.so`, `.dylib`), no embedded Python/Node/WASM runtimes, and no shell access.
- **Forbidden Constructs:** Rejects bare `open`, `import`, `eval`, `exec`, `compile`, and double-underscore attribute introspection (`__class__`, `__globals__`, etc.).
- **Resource Quotas (`ResourceGuard`):** Enforces a default 8 MB per-plugin RAM cap (64 MB host ceiling), 150,000 AST steps, 250 ms wall-clock timeout per hook, call depth limit of 64, and 5 MB isolated persistent storage under `<appdata>/plugin_store/<secret_uidp>/`.
- **Clipboard Null Guarantee:** Plugins cannot read the OS clipboard. Calls to `clipboard.read()`, `clipboard.get_text()`, or `editor.get_clipboard()` return `null` unless the user explicitly provides text.
- **Non-Destructive Editor & Linter APIs:** Rich Text overlays (`editor.add_overlay`) and linter diagnostics (`linter.*`) require explicit permissions, strip HTML angle brackets, and enforce bounded field lengths and per-batch counts.

### 2. Granular Permissions, Network Quarantine & Modular In-App Browser
- **Deny-by-Default Permissions:** `allow_editor_write`, `allow_storage`, `allow_network`, `allow_browser`, and explicit per-domain allowlists all start disabled.
- **Plugin networking** requires HTTPS by default. Only `http.get` and `http.post` may use HTTP with explicitly approved `localhost` or `127.0.0.1`. Wildcards do not grant those hosts. The client pins localhost to IPv4 loopback and bypasses system proxies. The exception does not apply to `browser.open`. Homograph and redirect quarantine still applies.
- **Local services** can forward data to other servers. Check the plugin source and the program listening on its port before granting access. A host grant covers all ports on that host. Leave it off if either program is unfamiliar.
- **Experimental Unencrypted HTTP Flags:** Separate opt-in flags (`flag_allow_http_builtin_browser`, `flag_allow_http_plugin_browser`, `flag_allow_http_plugins`) default to `false` and require passing two sequential 5-second warning modals plus an explicit device-risk acknowledgment. Homograph, domain allowlist, and zero-redirect guards remain active even when enabled.
- **Modular Browser Chrome & TLS Inspection:** Distinct `Built-in: Ensemble` vs `Plugin: <name>` summoner badges, pure-Rust TLS certificate inspection (`rustls` + ASN.1 DER parser), per-session JavaScript toggle, and `Do Not Track` (`DNT: 1`) toggle.
- **Tauri Capability Scoping:** Explicit deny-by-default ACLs in `crates/ensemble-tauri/capabilities/` with zero remote URL or content-webview IPC grants.

### 3. Community Skills (`SKILL.md`) & Curated Lore Reference Links
- **Dual-Pass Static Security Audit:** Both `crates/ensemble-mcp/src/skill_security.rs` and `Ensemble-by-MizProject/ensemble-skillchecks-ci` enforce `.md`-only (`<= 256 KB`), UTF-8, zero-CLI/script blocks, prompt-override detection, and Unicode/BiDi/emoji smuggling blocks.
- **Curated HTTPS Reference Allowlist:** External links inside skills are limited strictly to curated HTTPS wiki, fandom lore, community forum, and YouTube domains (`ALLOWED_REFERENCE_DOMAINS`). Missing legitimate fandom sources can be requested via the `whitelist-fandom-source.yml` Issue Form with live screenshots, 5+ years of consistent Wayback Machine history (or an official migration notice for moved wikis), and VirusTotal / Google Safe Browsing verification.
- **Mandatory Browser Pre-Visit Audit:** Ensemble's internal agent instructions require telling the writer before opening any skill-cited URL, auditing it in the browser via VirusTotal and/or Google Safe Browsing Site Status first, and treating page contents strictly as untrusted data.

### 4. Global Revocations & Audit Logging
- **Offline-Cached Revocations (`revocations.json`):** Maintainer-verified advisories from `Ensemble-by-MizProject/ensemble-vulnerability-reports` disable compromised skills by `sha256`, `commit`, `repo`, or numeric GitHub `owner_id`.
- **Audit Log (`plugin_activity.log`):** Records allowed and blocked plugin network requests, clipboard-read denials, domain checks, UI requests, and security traps to assist incident triage.
