# ensemble-third-party-agents-integration

Pure Rust (`#![forbid(unsafe_code)]`) crate housing native integrations for external cloud coding/writing agents that connect to Ensemble's local MCP server.

## Use Google Antigravity (`agy`)

1. Install the Antigravity CLI (`agy`) on your `PATH` (or at `~/.gemini/antigravity/bin/agy` / `~/.local/bin/agy`) and run `agy login`.
2. In **Settings > AI & MCP Server**, enable MCP access, expand **Google Antigravity Integration**, then turn on **Enable Antigravity Inside Ensemble**.
3. Choose **Connect & Sync Plugin**. This writes the native plugin bundle at `~/.gemini/config/plugins/ensemble/` (`plugin.json`, plugin-scoped `mcp_config.json` pointing to `ensemble --mcp-bridge` under `ensemble-ao3-typewriter`, `rules/AGENTS.md`, and bundled + enabled community skills under `skills/`), prunes duplicate global Ensemble entries from `~/.gemini/antigravity/mcp_config.json` and `~/.gemini/config/mcp_config.json`, then runs `agy plugin validate` and `agy plugin enable ensemble`.
4. Open a project and click **Agent** in the editor titlebar. Direct chats persist per-project `chat-*` threads and separate `agy` conversation IDs. Side questions (`/yeah-side-question` or `/side`) run without attaching to a main thread.

Ensemble runs `agy --output-format=stream-json` for each turn (adding `--sandbox` in **Safe Mode (Default)**, or allowing browser verification in **Full Power (Browser Access)** when a Chromium browser is detected or configured via **Chromium Browser Path**). The `--effort` flag is skipped automatically when the chosen model ID already embeds `-low`, `-medium`, `-high`, or `-xhigh`. Authentication stays strictly inside `agy`'s own config; Ensemble only checks whether auth state files exist and never reads OAuth token contents.

**Show agent thoughts in chat** is off by default and reveals collapsible reasoning blocks when `agy` emits them. The Context Diagnostics popup (`CTX` pill in the Agent drawer header) estimates 512,000 tokens for Gemini/Neon/Carbon/Helium/Hydrogen/Orchestrator models (200,000 otherwise), tracks recorded tool calls and cache telemetry, supports manual `/compact [focus]`, and auto-compacts older turns at the selected threshold (default 85%).

### CLI checks (`agy`)

```sh
ensemble agent status
ensemble agent usage
ensemble agent models antigravity
ensemble agent install antigravity
ensemble agent ask --provider antigravity "Suggest a title for a story about a lighthouse."
ensemble agent ask --provider antigravity --conversation THREAD_ID "Suggest a shorter version."
ensemble agent ask --provider antigravity --side-question "What is an epigraph?"
ensemble agent orchestrate "Outline Chapter 2 and verify pacing."
ensemble agent haa2a --order in-order "Review the opening scene beat by beat."
ensemble agent chats
```

Replace `THREAD_ID` with the conversation ID returned after the first reply. Add `--full-power` to `ask`, `orchestrate`, or `haa2a` to skip `--sandbox` when Chromium is configured.

## Use Codex

1. Install the Codex CLI on your PATH and run `codex login`. Verify the account with `codex login status`.
2. In **Settings > AI & MCP Server**, enable MCP access, expand **OpenAI Codex**, then turn on **Use Codex in the editor**.
3. For tool access, choose **Register MCP bridge**. This adds `ensemble --mcp-bridge` using the current executable path in your Codex profile. Other Codex sessions can also use the bridge. Check the project access policy in Ensemble before sharing work. Use `codex mcp remove ensemble` to unregister it.
4. Open a project and the Agent drawer. Select Codex if both providers are enabled. Direct chats keep separate provider thread IDs. Side questions use ephemeral threads.

Ensemble starts `codex app-server --listen stdio://` for each turn. Prompts, referenced chats, summaries and MCP results can reach the model provider configured in Codex. The CLI manages authentication and keeps its own local thread history. Codex runs with a read-only filesystem sandbox. Ensemble's MCP policy separately governs project edits.

**Auto** uses the CLI configuration. Selecting a model requests its maximum window from the CLI model catalog when available. The meter uses the reported active window once Codex sends usage data. Without model metadata or live usage it estimates 200,000 tokens. Ensemble can summarize older messages at the selected threshold, initially 85%.

### CLI checks

```sh
ensemble agent models codex
ensemble agent ask --provider codex "Suggest a title for a story about a lighthouse."
ensemble agent ask --provider codex --conversation THREAD_ID "Suggest a shorter version."
ensemble agent ask --provider codex --side-question "What is an epigraph?"
```

Replace `THREAD_ID` with the conversation ID printed after the first reply. Use `ensemble agent install codex` to register MCP from the terminal. If the entry conflicts, inspect `codex mcp get ensemble` before changing it.

## Check the integration on Linux

Build the debug binary with `cargo build -p ensemble-tauri --bin ensemble`. From the workspace root run `python3 crates/ensemble-third-party-agents-integration/tests/codex_smoke.py` with Codex on your PATH. The test provides a temporary CLI profile and a loopback model fixture. It exercises streamed responses, thread resumption, side questions, planning, group chat, MCP discovery and registration conflicts without requiring an account or a draft.

## Layout

```text
src/
  lib.rs            Public crate exports
  error.rs          Typed errors (thiserror)
  types.rs          Shared DTOs, quota models, streaming events, and modes
  traits.rs         CloudAgentProvider trait contract
  browser_check.rs  Chromium browser detection & setup guidance for Full Power mode
  registry.rs       CloudAgentRegistry & read-only Peer Cloud Quota Board
  orchestrator.rs   Quota-aware Planner -> Worker cloud orchestrator
  haa2a.rs          HAA2A (Human and Agent to Agent) group chat & plan/execute runner
  prompt.rs         Shared manuscript and MCP context
  codex/            Codex CLI discovery, MCP registration and app-server protocol
  antigravity/      Google Antigravity (agy CLI) native integration
    mod.rs
    cli.rs
    parser.rs
    installer.rs
```

## Adding a New Cloud Agent Provider

1. Create `src/<provider>/mod.rs` implementing `CloudAgentProvider`.
2. Report `is_cloud_agent() -> true` (multi-agent peer orchestration currently targets cloud agents only; local `llama.cpp` remains standalone).
3. Implement `detect_status`, `list_models`, `fetch_usage`, `install_integration`, `run_turn`, `ask_side_question`, and `cancel_turn`.
4. Register `Arc::new(YourProvider::new())` inside `CloudAgentRegistry::with_defaults()` in `src/registry.rs`.
5. Keep all secret credentials inside the external CLI's own keychain or config files. Never copy or persist external OAuth tokens inside Ensemble.
