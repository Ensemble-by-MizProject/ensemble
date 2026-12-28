# ensemble-third-party-agents-integration

Pure Rust (`#![forbid(unsafe_code)]`) crate housing native integrations for external cloud coding/writing agents that connect to Ensemble's local MCP server.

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
  antigravity/      Google Antigravity (agy CLI) native integration
    mod.rs
    cli.rs
    parser.rs
    installer.rs
```

## Adding a New Cloud Agent Provider (for example, `src/astra/`)

1. Create `src/<provider>/mod.rs` implementing `CloudAgentProvider`.
2. Report `is_cloud_agent() -> true` (multi-agent peer orchestration currently targets cloud agents only; local `llama.cpp` remains standalone).
3. Implement `detect_status`, `list_models`, `fetch_usage`, `install_integration`, `run_turn`, `ask_side_question`, and `cancel_turn`.
4. Register `Arc::new(YourProvider::new())` inside `CloudAgentRegistry::with_defaults()` in `src/registry.rs`.
5. Keep all secret credentials inside the external CLI's own keychain or config files. Never copy or persist external OAuth tokens inside Ensemble.
