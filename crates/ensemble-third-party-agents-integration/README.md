# ensemble-third-party-agents-integration

Pure Rust (`#![forbid(unsafe_code)]`) crate housing native integrations for external cloud coding/writing agents that connect to Ensemble's local MCP server.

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
