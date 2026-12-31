use ensemble_core::AgentParticipantConfig;
use ensemble_third_party_agents_integration::antigravity::cli::build_agy_args;
use ensemble_third_party_agents_integration::antigravity::installer::install_antigravity_integration;
use ensemble_third_party_agents_integration::antigravity::parser::{
    parse_agy_models_output, parse_agy_stream_line, parse_agy_usage_json, ParsedAgyLine,
};
use ensemble_third_party_agents_integration::browser_check::detect_chromium_browser;
use ensemble_third_party_agents_integration::error::AgentIntegrationError;
use ensemble_third_party_agents_integration::haa2a::{
    resolve_target_participants, run_haa2a_discussion, run_haa2a_plan_and_execute,
};
use ensemble_third_party_agents_integration::orchestrator::{
    parse_review_verdict, run_orchestrated_turn,
};
use ensemble_third_party_agents_integration::registry::CloudAgentRegistry;
use ensemble_third_party_agents_integration::traits::{BoxFuture, CloudAgentProvider, StreamSink};
use ensemble_third_party_agents_integration::types::{
    AgentEffortLevel, AgentExecutionMode, AgentModelInfo, AgentProviderStatus, AgentTurnRequest,
    AgentTurnResult, AgentUsageReport, Haa2aMessageInput, Haa2aPlanExecuteRequest, Haa2aTurnOrder,
    Haa2aTurnRequest, IntegrationInstallReport, OrchestratorRequest, ReviewVerdict,
    SideQuestionRequest, TokenUsageCounts,
};
use parking_lot::Mutex;
use std::path::Path;
use std::sync::Arc;

#[test]
fn parses_live_agy_models_output() {
    let sample = "Fetching available models...\n\
gemini-4-neon-high\tGemini Neon (High)\n\
gemini-helium-low\tGemini Helium (Low)\n\
gemini-pro-orchestrator-neon\tOrchestrator (Neon)\n\
claude-sonnet-5-5-high\tClaude Sonnet 5.5 (High)\n";
    let models = parse_agy_models_output(sample);
    assert_eq!(models.len(), 4);
    assert_eq!(models[0].id, "gemini-4-neon-high");
    assert_eq!(models[0].group.as_deref(), Some("Gemini"));
    assert!(!models[0].is_orchestrator);
    assert!(models[2].is_orchestrator);
    assert_eq!(models[3].group.as_deref(), Some("Claude"));
}

#[test]
fn parses_live_agy_usage_json() {
    let sample = r#"{
        "conversation_id": "",
        "status": "SUCCESS",
        "response": "Gemini Models\tWeekly Limit Remaining\t23%\t2026-12-28T01:58:43Z\n",
        "command": {
            "name": "usage",
            "data": {
                "description": "Within each group, models share limits.",
                "groups": [
                    {
                        "name": "Gemini Models",
                        "buckets": [
                            {
                                "id": "gemini-weekly",
                                "name": "Weekly Limit Remaining",
                                "window": "weekly",
                                "remaining_fraction": 0.23084,
                                "reset_time": "2026-12-28T01:58:43Z"
                            },
                            {
                                "id": "gemini-5h",
                                "name": "Five Hour Limit Remaining",
                                "window": "5h",
                                "remaining_fraction": 0.34595,
                                "reset_time": "2026-12-28T01:52:13Z"
                            }
                        ]
                    },
                    {
                        "name": "Claude and GPT models",
                        "buckets": [
                            {
                                "id": "3p-weekly",
                                "name": "Weekly Limit Remaining",
                                "window": "weekly",
                                "remaining_fraction": 1
                            }
                        ]
                    }
                ]
            }
        }
    }"#;
    let report = parse_agy_usage_json(sample).expect("usage JSON should parse");
    assert!(report.available);
    assert_eq!(report.groups.len(), 2);
    assert_eq!(report.min_remaining_percent, Some(23));
    assert_eq!(report.groups[0].buckets[0].remaining_percent, 23);
    assert_eq!(report.groups[0].buckets[1].remaining_percent, 35);
    assert_eq!(report.groups[1].buckets[0].remaining_percent, 100);
}

#[test]
fn parses_live_agy_stream_json_events() {
    let init = r#"{"event":"init","conversation_id":"ba648672","init":{"model":"gemini-helium-low"}}"#;
    assert_eq!(
        parse_agy_stream_line(init),
        Some(ParsedAgyLine::Init {
            conversation_id: "ba648672".into(),
            model: "gemini-helium-low".into()
        })
    );
    let delta = r#"{"event":"step_update","step_update":{"step_type":"agent_response","state":"ACTIVE","text_delta":"OK"}}"#;
    assert_eq!(
        parse_agy_stream_line(delta),
        Some(ParsedAgyLine::TextDelta { text: "OK".into() })
    );
    let res = r#"{"event":"result","result":{"conversation_id":"ba648672","status":"SUCCESS","response":"OK\n","duration_seconds":4.3,"usage":{"input_tokens":100,"output_tokens":20,"thinking_tokens":10,"cache_read_tokens":0,"total_tokens":120}}}"#;
    match parse_agy_stream_line(res) {
        Some(ParsedAgyLine::Result { status, usage, .. }) => {
            assert_eq!(status, "SUCCESS");
            assert_eq!(usage.total_tokens, 120);
        }
        other => panic!("unexpected result event: {:?}", other),
    }

    let denied = r#"{"event":"result","result":{"conversation_id":"6600bdae","status":"SUCCESS","response":"","denied_actions":[{"action":"mcp","display_name":"McpTool"}]}}"#;
    match parse_agy_stream_line(denied) {
        Some(ParsedAgyLine::Result {
            status,
            response,
            denied_actions,
            ..
        }) => {
            assert_eq!(status, "SUCCESS");
            assert!(response.is_empty());
            assert_eq!(denied_actions, vec!["McpTool (mcp)".to_string()]);
        }
        other => panic!("unexpected result event: {:?}", other),
    }
}

#[test]
fn build_agy_args_always_attaches_prompt_with_equals_and_honors_sandbox() {
    let safe_args = build_agy_args(
        "hello world",
        Some("gemini-helium-low"),
        "medium",
        AgentExecutionMode::SafeMode,
        Some("conv-123"),
    );
    assert!(safe_args.contains(&"--output-format=stream-json".to_string()));
    assert!(safe_args.contains(&"--sandbox".to_string()));
    assert!(safe_args.contains(&"--conversation=conv-123".to_string()));
    assert!(!safe_args.iter().any(|a| a.starts_with("--effort=")));
    assert!(safe_args.contains(&"-p=hello world".to_string()));
    let settings_arg = safe_args
        .iter()
        .find_map(|a| a.strip_prefix("--settings="))
        .expect("session permission settings arg");
    let settings_json: serde_json::Value =
        serde_json::from_str(settings_arg).expect("valid --settings JSON");
    let allow = settings_json
        .pointer("/permissions/allow")
        .and_then(serde_json::Value::as_array)
        .expect("permissions.allow");
    assert!(allow.iter().any(|v| {
        v.as_str() == Some("mcp(ensemble_ensemble-ao3-typewriter/write_agentic_file)")
    }));
    assert!(allow.iter().any(|v| {
        v.as_str() == Some("mcp(ensemble_ensemble-ao3-typewriter/update_chapter_html)")
    }));
    assert!(!safe_args
        .iter()
        .any(|a| a == "--dangerously-skip-permissions"));

    let full_args = build_agy_args(
        "research",
        None,
        "high",
        AgentExecutionMode::FullPower,
        None,
    );
    assert!(!full_args.contains(&"--sandbox".to_string()));
    assert!(full_args.contains(&"--effort=high".to_string()));
    assert!(full_args.contains(&"-p=research".to_string()));
}

#[test]
fn browser_check_detects_override_binary_and_warns_when_missing() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let fake_chrome = tmp.path().join("chromium-mock");
    std::fs::write(&fake_chrome, b"#!/bin/sh\n").expect("write fake bin");

    let found = detect_chromium_browser(Some(&fake_chrome.to_string_lossy()), Some(tmp.path()));
    assert!(found.configured);
    assert_eq!(found.configured_source.as_deref(), Some("Ensemble Settings override"));

    let agy_cfg_dir = tmp.path().join(".gemini/antigravity-cli");
    std::fs::create_dir_all(&agy_cfg_dir).expect("mkdir");
    std::fs::write(
        agy_cfg_dir.join("settings.json"),
        r#"{"browserSubagentPolicy":{"javascriptExecution":"enabled"}}"#,
    )
    .expect("write agy settings");
    let via_cfg = detect_chromium_browser(None, Some(tmp.path()));
    assert!(via_cfg.configured);
}

#[tokio::test]
async fn installer_creates_valid_plugin_bundle_and_syncs_community_skills() {
    let home = tempfile::tempdir().expect("home tempdir");
    let skills_root = tempfile::tempdir().expect("skills tempdir");

    let comm_dir = skills_root.path().join("community/alice/sample-skill");
    std::fs::create_dir_all(&comm_dir).expect("mkdir comm");
    std::fs::write(
        comm_dir.join("SKILL.md"),
        "---\nname: sample-skill\nauthor: alice\nversion: 1.0.0\ndescription: Test skill.\n---\n\n# Sample\n",
    )
    .expect("write comm skill");

    let global_cfg = home.path().join(".gemini/config/mcp_config.json");
    std::fs::create_dir_all(global_cfg.parent().expect("parent")).expect("mkdir cfg");
    std::fs::write(
        &global_cfg,
        r#"{"mcpServers":{"ensemble":{"command":"/old"},"ensemble-ao3-typewriter":{"command":"/dup"},"other":{"command":"/keep"}}}"#,
    )
    .expect("seed global cfg");
    let agy_cfg = home.path().join(".gemini/antigravity/mcp_config.json");
    std::fs::create_dir_all(agy_cfg.parent().expect("parent")).expect("mkdir agy");
    std::fs::write(
        &agy_cfg,
        r#"{"mcpServers":{"ensemble-ao3-typewriter":{"command":"/dup"},"keepme":{"command":"/ok"}}}"#,
    )
    .expect("seed agy cfg");

    let report = install_antigravity_integration(home.path(), None, "/usr/bin/ensemble", skills_root.path()).await;
    assert!(report.success);
    assert!(report.bundled_skills_synced >= 14);
    assert_eq!(report.community_skills_synced, 1);
    assert!(report.mcp_config_updated);

    let plugin_dir = home.path().join(".gemini/config/plugins/ensemble");
    assert!(plugin_dir.join("plugin.json").is_file());
    assert!(plugin_dir.join("mcp_config.json").is_file());
    assert!(plugin_dir.join("rules/AGENTS.md").is_file());
    assert!(plugin_dir.join("skills/alice--sample-skill/SKILL.md").is_file());

    let global_after: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&global_cfg).expect("read global")).expect("json");
    assert!(global_after["mcpServers"].get("ensemble").is_none());
    assert!(global_after["mcpServers"].get("ensemble-ao3-typewriter").is_none());
    assert!(global_after["mcpServers"].get("other").is_some());

    let agy_after: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&agy_cfg).expect("read agy")).expect("json");
    assert!(agy_after["mcpServers"].get("ensemble-ao3-typewriter").is_none());
    assert!(agy_after["mcpServers"].get("keepme").is_some());
}

struct MockCloudProvider {
    id: &'static str,
    name: &'static str,
    remaining_pct: u8,
    reply_prefix: &'static str,
}

impl CloudAgentProvider for MockCloudProvider {
    fn id(&self) -> &'static str { self.id }
    fn display_name(&self) -> &'static str { self.name }
    fn detect_status<'a>(&'a self, _c: Option<&'a str>) -> BoxFuture<'a, AgentProviderStatus> {
        let id = self.id.to_string();
        let name = self.name.to_string();
        Box::pin(async move {
            AgentProviderStatus {
                provider_id: id,
                display_name: name,
                cloud_only: true,
                cli_installed: true,
                cli_path: Some("/mock/bin".into()),
                cli_version: Some("1.0.0".into()),
                signed_in: true,
                sign_in_command: "mock login".into(),
                integration_installed: true,
                mcp_registered: true,
                plugin_installed: true,
                synced_skill_count: 14,
                chromium_status: ensemble_third_party_agents_integration::types::ChromiumBrowserStatus {
                    configured: true,
                    detected_binary: None,
                    configured_source: None,
                    setup_guidance: String::new(),
                },
                notes: Vec::new(),
            }
        })
    }
    fn list_models(&self) -> BoxFuture<'_, Result<Vec<AgentModelInfo>, AgentIntegrationError>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn fetch_usage(&self) -> BoxFuture<'_, AgentUsageReport> {
        let id = self.id.to_string();
        let name = self.name.to_string();
        let pct = self.remaining_pct;
        Box::pin(async move {
            AgentUsageReport {
                provider_id: id,
                display_name: name,
                available: true,
                fetched_at: "2026-12-28T00:00:00Z".into(),
                description: None,
                groups: Vec::new(),
                min_remaining_percent: Some(pct),
                raw_summary: format!("{}%", pct),
                error: None,
            }
        })
    }
    fn install_integration<'a>(&'a self, _e: &'a str, _s: &'a Path) -> BoxFuture<'a, IntegrationInstallReport> {
        let id = self.id.to_string();
        Box::pin(async move {
            IntegrationInstallReport {
                provider_id: id,
                success: true,
                plugin_dir: None,
                mcp_config_updated: true,
                agy_mcp_registered: true,
                bundled_skills_synced: 0,
                community_skills_synced: 0,
                validation_output: String::new(),
                warnings: Vec::new(),
                errors: Vec::new(),
            }
        })
    }
    fn run_turn(&self, req: AgentTurnRequest, _on_event: StreamSink) -> BoxFuture<'_, Result<AgentTurnResult, AgentIntegrationError>> {
        let id = self.id.to_string();
        let prefix = self.reply_prefix;
        Box::pin(async move {
            let text = if req.prompt.contains("VERDICT: APPROVED") {
                "VERDICT: APPROVED\n- Output matches criteria.".to_string()
            } else {
                format!("{}: {}", prefix, req.prompt)
            };
            Ok(AgentTurnResult {
                conversation_id: "conv-mock".into(),
                response_text: text,
                thinking_text: String::new(),
                activity_steps: Vec::new(),
                model: req.model.unwrap_or_else(|| "mock-model".into()),
                provider_id: id,
                duration_seconds: 0.5,
                usage_tokens: TokenUsageCounts { total_tokens: 42, ..Default::default() },
                browser_warning: None,
                orchestrator_trace: None,
                review_verdict: None,
                step_messages: Vec::new(),
            })
        })
    }
    fn ask_side_question(&self, req: SideQuestionRequest, on_event: StreamSink) -> BoxFuture<'_, Result<AgentTurnResult, AgentIntegrationError>> {
        self.run_turn(
            AgentTurnRequest {
                turn_id: req.turn_id,
                provider_id: req.provider_id,
                prompt: req.question,
                model: req.model,
                effort: req.effort,
                execution_mode: AgentExecutionMode::SafeMode,
                conversation_id: None,
                chapter_context: None,
                working_dir: None,
                chromium_override: None,
                studio_context: None,
            },
            on_event,
        )
    }
    fn cancel_turn(&self, _turn_id: &str) -> bool { false }
}

struct ScriptedProvider {
    id: &'static str,
    name: &'static str,
    prompts_seen: Arc<Mutex<Vec<String>>>,
    review_calls: Arc<Mutex<u32>>,
}

impl CloudAgentProvider for ScriptedProvider {
    fn id(&self) -> &'static str { self.id }
    fn display_name(&self) -> &'static str { self.name }
    fn detect_status<'a>(&'a self, _c: Option<&'a str>) -> BoxFuture<'a, AgentProviderStatus> {
        let id = self.id.to_string();
        let name = self.name.to_string();
        Box::pin(async move {
            AgentProviderStatus {
                provider_id: id,
                display_name: name,
                cloud_only: true,
                cli_installed: true,
                cli_path: Some("/mock/bin".into()),
                cli_version: Some("1.0.0".into()),
                signed_in: true,
                sign_in_command: "mock login".into(),
                integration_installed: true,
                mcp_registered: true,
                plugin_installed: true,
                synced_skill_count: 14,
                chromium_status: ensemble_third_party_agents_integration::types::ChromiumBrowserStatus {
                    configured: true,
                    detected_binary: None,
                    configured_source: None,
                    setup_guidance: String::new(),
                },
                notes: Vec::new(),
            }
        })
    }
    fn list_models(&self) -> BoxFuture<'_, Result<Vec<AgentModelInfo>, AgentIntegrationError>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn fetch_usage(&self) -> BoxFuture<'_, AgentUsageReport> {
        let id = self.id.to_string();
        let name = self.name.to_string();
        Box::pin(async move {
            AgentUsageReport {
                provider_id: id,
                display_name: name,
                available: true,
                fetched_at: "2026-12-28T00:00:00Z".into(),
                description: None,
                groups: Vec::new(),
                min_remaining_percent: Some(90),
                raw_summary: "90%".into(),
                error: None,
            }
        })
    }
    fn install_integration<'a>(&'a self, _e: &'a str, _s: &'a Path) -> BoxFuture<'a, IntegrationInstallReport> {
        let id = self.id.to_string();
        Box::pin(async move {
            IntegrationInstallReport {
                provider_id: id,
                success: true,
                plugin_dir: None,
                mcp_config_updated: true,
                agy_mcp_registered: true,
                bundled_skills_synced: 0,
                community_skills_synced: 0,
                validation_output: String::new(),
                warnings: Vec::new(),
                errors: Vec::new(),
            }
        })
    }
    fn run_turn(&self, req: AgentTurnRequest, _on_event: StreamSink) -> BoxFuture<'_, Result<AgentTurnResult, AgentIntegrationError>> {
        let id = self.id.to_string();
        let seen = Arc::clone(&self.prompts_seen);
        let reviews = Arc::clone(&self.review_calls);
        Box::pin(async move {
            seen.lock().push(req.prompt.clone());
            let response_text = if req.turn_id == "peers-call-0" {
                "Check both aspects.\nHAA2A_CALLS: [{\"alias\":\"Critic\",\"task\":\"Check voice\"},{\"alias\":\"Drafter\",\"task\":\"Write ending\"}]".into()
            } else if req.turn_id.starts_with("auto-") {
                let calls = if req.prompt.starts_with("You are Lead ") {
                    r#"[{"alias":"Lead","task":"self"},{"alias":"Drafter","task":"disabled"},{"alias":"Unknown","task":"unknown"},{"alias":"Critic","task":"timeline"},{"alias":"Critic","task":"voice"}]"#
                } else {
                    r#"[{"alias":"Lead","task":"review"}]"#
                };
                format!("REPLY_BY_{}\nHAA2A_CALLS: {calls}", req.turn_id)
            } else if req.prompt.contains("VERDICT: APPROVED") {
                let mut count = reviews.lock();
                *count += 1;
                if *count == 1 {
                    "VERDICT: REVISE\n- Tighten the opening beat.".to_string()
                } else {
                    "VERDICT: APPROVED\n- All criteria satisfied.".to_string()
                }
            } else if req.prompt.contains("Planner & Verifier") {
                "1. Draft scene opening.\nAcceptance Criteria: keep tension tight.".to_string()
            } else {
                format!("REPLY_BY_{}", req.turn_id)
            };
            Ok(AgentTurnResult {
                conversation_id: "conv-script".into(),
                response_text,
                thinking_text: String::new(),
                activity_steps: Vec::new(),
                model: req.model.unwrap_or_else(|| "script-model".into()),
                provider_id: id,
                duration_seconds: 0.2,
                usage_tokens: TokenUsageCounts { total_tokens: 100, ..Default::default() },
                browser_warning: None,
                orchestrator_trace: None,
                review_verdict: None,
                step_messages: Vec::new(),
            })
        })
    }
    fn ask_side_question(&self, req: SideQuestionRequest, on_event: StreamSink) -> BoxFuture<'_, Result<AgentTurnResult, AgentIntegrationError>> {
        self.run_turn(
            AgentTurnRequest {
                turn_id: req.turn_id,
                provider_id: req.provider_id,
                prompt: req.question,
                model: req.model,
                effort: req.effort,
                execution_mode: AgentExecutionMode::SafeMode,
                conversation_id: None,
                chapter_context: None,
                working_dir: None,
                chromium_override: None,
                studio_context: None,
            },
            on_event,
        )
    }
    fn cancel_turn(&self, _turn_id: &str) -> bool { false }
}

#[tokio::test]
async fn orchestrator_checks_peer_quota_and_falls_back_when_worker_has_zero_quota() {
    let mut reg = CloudAgentRegistry::empty();
    reg.register(Arc::new(MockCloudProvider {
        id: "antigravity",
        name: "Antigravity",
        remaining_pct: 0,
        reply_prefix: "AGY_PLAN",
    }));
    reg.register(Arc::new(MockCloudProvider {
        id: "astra",
        name: "Astra",
        remaining_pct: 80,
        reply_prefix: "ASTRA_WORK",
    }));

    let result = run_orchestrated_turn(
        &reg,
        OrchestratorRequest {
            turn_id: "t1".into(),
            prompt: "Polish dialogue".into(),
            planner_provider: "antigravity".into(),
            planner_model: None,
            planner_alias: Some("Agent A".into()),
            worker_provider: "antigravity".into(),
            worker_model: None,
            worker_alias: Some("Agent B".into()),
            effort: AgentEffortLevel::Medium,
            execution_mode: AgentExecutionMode::SafeMode,
            conversation_id: None,
            chapter_context: None,
            working_dir: None,
            chromium_override: None,
            max_review_rounds: 2,
            require_planner_review: true,
            studio_context: None,
        },
        Arc::new(|_| {}),
    )
    .await
    .expect("orchestration should succeed");

    assert_eq!(result.provider_id, "astra");
    assert!(result.response_text.starts_with("ASTRA_WORK:"));
    assert_eq!(result.review_verdict, Some(ReviewVerdict::Approved));
    assert_eq!(result.step_messages.len(), 3);
    assert_eq!(result.usage_tokens.total_tokens, 126);
    let trace = result.orchestrator_trace.expect("trace present");
    assert!(trace.iter().any(|l| l.contains("Switched executor from 'antigravity' to 'astra'")));
}

#[tokio::test]
async fn orchestrator_loops_revision_until_agent_a_approves() {
    let prompts_seen = Arc::new(Mutex::new(Vec::new()));
    let review_calls = Arc::new(Mutex::new(0u32));
    let mut reg = CloudAgentRegistry::empty();
    reg.register(Arc::new(ScriptedProvider {
        id: "antigravity",
        name: "Antigravity",
        prompts_seen: Arc::clone(&prompts_seen),
        review_calls: Arc::clone(&review_calls),
    }));

    let res = run_orchestrated_turn(
        &reg,
        OrchestratorRequest {
            turn_id: "rev-test".into(),
            prompt: "Rewrite the harbor scene opening.".into(),
            planner_provider: "antigravity".into(),
            planner_model: Some("gemini-4-neon-high".into()),
            planner_alias: Some("Agent A".into()),
            worker_provider: "antigravity".into(),
            worker_model: Some("gemini-helium-low".into()),
            worker_alias: Some("Agent B".into()),
            effort: AgentEffortLevel::Medium,
            execution_mode: AgentExecutionMode::SafeMode,
            conversation_id: None,
            chapter_context: None,
            working_dir: None,
            chromium_override: None,
            max_review_rounds: 2,
            require_planner_review: true,
            studio_context: None,
        },
        Arc::new(|_| {}),
    )
    .await
    .expect("verified orchestration should succeed");

    assert_eq!(parse_review_verdict("VERDICT: REVISE\nFix beat"), ReviewVerdict::Revise);
    assert_eq!(res.review_verdict, Some(ReviewVerdict::Approved));
    // Plan + Exec r1 + Review r1 (REVISE) + Exec r2 + Review r2 (APPROVED)
    assert_eq!(res.step_messages.len(), 5);
    assert_eq!(res.usage_tokens.total_tokens, 500);
    assert!(prompts_seen.lock()[3].contains("Tighten the opening beat."));
}

#[tokio::test]
async fn autonomous_calls_share_one_budget_and_only_reach_enabled_peers() {
    for (order, limit, expected) in [
        (Haa2aTurnOrder::InOrder, None, 6),
        (Haa2aTurnOrder::AllAtOnce, Some(200), 8),
        (Haa2aTurnOrder::AllAtOnce, Some(2), 2),
    ] {
        let prompts = Arc::new(Mutex::new(Vec::new()));
        let mut registry = CloudAgentRegistry::empty();
        registry.register(Arc::new(ScriptedProvider {
            id: "antigravity", name: "Antigravity",
            prompts_seen: prompts.clone(), review_calls: Default::default(),
        }));
        let mut participants = ensemble_core::default_haa2a_participants();
        participants[2].enabled = false;
        let mut req = Haa2aTurnRequest {
            turn_id: "auto".into(), prompt: "/agents-only-until-done Check chapter 1".into(),
            max_autonomous_calls: limit, order, participants,
            history: vec![], stats_summary: String::new(), effort: AgentEffortLevel::Medium,
            execution_mode: AgentExecutionMode::SafeMode, working_dir: None,
            chromium_override: None, studio_context: None,
        };
        let result = run_haa2a_discussion(&registry, req.clone(), Arc::new(|_| {})).await.unwrap();
        let steps = result.step_messages;
        assert_eq!(steps.len(), 1 + expected);
        assert_eq!(result.total_usage.total_tokens, (1 + expected as u64) * 100);
        assert_eq!(steps[1].sender_alias, "Critic");
        assert_eq!(steps[2].sender_alias, "Critic");
        assert_ne!(steps[1].text, steps[2].text);
        assert!(steps.iter().all(|s| s.sender_alias != "Drafter" && !s.text.contains("HAA2A_CALLS:")));
        let saw_previous_peer = prompts.lock()[2].contains("REPLY_BY_auto-call-1");
        assert_eq!(saw_previous_peer, order == Haa2aTurnOrder::InOrder);
        req.prompt = "@Lead check chapter 1".into();
        let normal = run_haa2a_discussion(&registry, req, Arc::new(|_| {})).await.unwrap();
        assert_eq!(normal.step_messages.len(), 1);
    }
}

#[tokio::test]
async fn haa2a_in_order_all_at_once_mentions_and_plan_execute() {
    let prompts_seen = Arc::new(Mutex::new(Vec::new()));
    let review_calls = Arc::new(Mutex::new(0u32));
    let mut reg = CloudAgentRegistry::empty();
    reg.register(Arc::new(ScriptedProvider {
        id: "antigravity",
        name: "Antigravity",
        prompts_seen: Arc::clone(&prompts_seen),
        review_calls: Arc::clone(&review_calls),
    }));

    let participants = vec![
        AgentParticipantConfig {
            alias: "Lead".into(),
            provider_id: "antigravity".into(),
            model: Some("gemini-4-neon-high".into()),
            role: "Planner".into(),
            enabled: true,
        },
        AgentParticipantConfig {
            alias: "Critic".into(),
            provider_id: "antigravity".into(),
            model: Some("claude-sonnet-5-5-medium".into()),
            role: "Critic".into(),
            enabled: true,
        },
        AgentParticipantConfig {
            alias: "Drafter".into(),
            provider_id: "antigravity".into(),
            model: Some("gemini-helium-low".into()),
            role: "Cheap executor".into(),
            enabled: true,
        },
    ];

    assert_eq!(resolve_target_participants("@Critic check continuity", &participants), vec![1]);
    assert_eq!(resolve_target_participants("Everyone weigh in", &participants), vec![0, 1, 2]);

    let seq = run_haa2a_discussion(
        &reg,
        Haa2aTurnRequest {
            turn_id: "seq".into(),
            max_autonomous_calls: None,
            prompt: "Brainstorm chapter 3 ending".into(),
            order: Haa2aTurnOrder::InOrder,
            participants: participants.clone(),
            history: vec![Haa2aMessageInput {
                sender_alias: "You".into(),
                role: "user".into(),
                turn_kind: "haa2a".into(),
                text: "Let's wrap Act 1".into(),
            }],
            stats_summary: "Lead: 0 turns".into(),
            effort: AgentEffortLevel::Medium,
            execution_mode: AgentExecutionMode::SafeMode,
            working_dir: None,
            chromium_override: None,
            studio_context: None,
        },
        Arc::new(|_| {}),
    )
    .await
    .expect("in-order haa2a");
    assert_eq!(seq.step_messages.len(), 3);
    // Second speaker prompt includes first speaker reply.
    assert!(prompts_seen.lock()[1].contains("REPLY_BY_seq-haa2a-0"));

    let peers = run_haa2a_discussion(
        &reg,
        Haa2aTurnRequest {
            turn_id: "peers".into(),
            max_autonomous_calls: Some(6),
            prompt: "/agents-only-until-done @Lead Finish chapter 3".into(),
            order: Haa2aTurnOrder::AllAtOnce,
            participants: participants.clone(),
            history: Vec::new(),
            stats_summary: String::new(),
            effort: AgentEffortLevel::Medium,
            execution_mode: AgentExecutionMode::SafeMode,
            working_dir: None,
            chromium_override: None,
            studio_context: None,
        },
        Arc::new(|_| {}),
    ).await.unwrap();
    assert_eq!(peers.step_messages.iter().map(|s| s.sender_alias.as_str()).collect::<Vec<_>>(),
        ["Lead", "Critic", "Drafter"]);
    assert_eq!(peers.total_duration_seconds, 0.4);

    let par = run_haa2a_discussion(
        &reg,
        Haa2aTurnRequest {
            turn_id: "par".into(),
            max_autonomous_calls: None,
            prompt: "Give parallel takes".into(),
            order: Haa2aTurnOrder::AllAtOnce,
            participants,
            history: Vec::new(),
            stats_summary: String::new(),
            effort: AgentEffortLevel::Medium,
            execution_mode: AgentExecutionMode::SafeMode,
            working_dir: None,
            chromium_override: None,
            studio_context: None,
        },
        Arc::new(|_| {}),
    )
    .await
    .expect("all-at-once haa2a");
    assert_eq!(par.step_messages.len(), 3);
    assert_eq!(par.step_messages[0].sender_alias, "Lead");
    assert_eq!(par.step_messages[2].sender_alias, "Drafter");

    let pe = run_haa2a_plan_and_execute(
        &reg,
        Haa2aPlanExecuteRequest {
            turn_id: "pe".into(),
            prompt: "Apply the agreed beat outline".into(),
            lead_provider: "antigravity".into(),
            lead_model: Some("gemini-4-neon-high".into()),
            lead_alias: "Lead".into(),
            executor_provider: "antigravity".into(),
            executor_model: Some("gemini-helium-low".into()),
            executor_alias: "Drafter".into(),
            history: Vec::new(),
            effort: AgentEffortLevel::Medium,
            execution_mode: AgentExecutionMode::SafeMode,
            max_review_rounds: 2,
            working_dir: None,
            chromium_override: None,
            studio_context: None,
        },
        Arc::new(|_| {}),
    )
    .await
    .expect("haa2a plan and execute");
    assert_eq!(pe.review_verdict, Some(ReviewVerdict::Approved));
    assert!(pe.step_messages.iter().all(|s| s.stage.starts_with("haa2a-")));
}
