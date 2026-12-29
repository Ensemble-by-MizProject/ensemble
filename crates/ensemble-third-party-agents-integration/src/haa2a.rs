use crate::error::AgentIntegrationError;
use crate::orchestrator::{add_usage, make_step_sink, merge_step_activity, run_orchestrated_turn};
use crate::registry::CloudAgentRegistry;
use crate::traits::StreamSink;
use crate::types::{
    AgentStreamEvent, AgentTurnRequest, Haa2aMessageInput, Haa2aPlanExecuteRequest,
    Haa2aTurnOrder, Haa2aTurnRequest, Haa2aTurnResult, OrchestratorRequest,
    OrchestratorStepOutput, TokenUsageCounts,
};
use ensemble_core::AgentParticipantConfig;
use tokio::task::JoinSet;

/// Resolves which enabled participant indices should respond to `prompt`.
/// If the prompt contains `@alias` mentions matching enabled participants
/// (case-insensitive, spaces normalized to hyphens), only mentioned participants respond.
/// Otherwise all enabled participants respond.
pub fn resolve_target_participants(
    prompt: &str,
    participants: &[AgentParticipantConfig],
) -> Vec<usize> {
    let enabled: Vec<usize> = participants
        .iter()
        .enumerate()
        .filter(|(_, p)| p.enabled)
        .map(|(i, _)| i)
        .collect();
    if enabled.is_empty() {
        return Vec::new();
    }

    let lower_prompt = prompt.to_ascii_lowercase();
    let mentioned: Vec<usize> = enabled
        .iter()
        .copied()
        .filter(|&i| {
            let alias = participants[i].alias.trim().to_ascii_lowercase();
            if alias.is_empty() {
                return false;
            }
            let hyphen = alias.replace(' ', "-");
            let needle_raw = format!("@{}", alias);
            let needle_hyphen = format!("@{}", hyphen);
            lower_prompt.contains(&needle_raw) || lower_prompt.contains(&needle_hyphen)
        })
        .collect();

    if mentioned.is_empty() {
        enabled
    } else {
        mentioned
    }
}

fn format_haa2a_history(history: &[Haa2aMessageInput], extra: &[OrchestratorStepOutput]) -> String {
    let mut lines = Vec::new();
    let cap = 24usize;
    let recent: Vec<&Haa2aMessageInput> = history
        .iter()
        .filter(|m| m.role != "system" && m.turn_kind != "compaction")
        .rev()
        .take(cap)
        .collect();
    for m in recent.into_iter().rev() {
        let who = if m.sender_alias.trim().is_empty() {
            m.role.as_str()
        } else {
            m.sender_alias.as_str()
        };
        let snippet: String = m.text.chars().take(1200).collect();
        lines.push(format!("{}: {}", who, snippet));
    }
    for s in extra {
        let snippet: String = s.text.chars().take(1200).collect();
        lines.push(format!("{}: {}", s.sender_alias, snippet));
    }
    if lines.is_empty() {
        "(No prior messages in this room.)".to_string()
    } else {
        lines.join("\n\n")
    }
}

fn format_roster(participants: &[AgentParticipantConfig]) -> String {
    participants
        .iter()
        .filter(|p| p.enabled)
        .map(|p| {
            format!(
                "- {} ({}, model: {}, role: {})",
                p.alias,
                p.provider_id,
                p.model.as_deref().filter(|s| !s.trim().is_empty()).unwrap_or("auto"),
                if p.role.trim().is_empty() {
                    "Participant"
                } else {
                    p.role.trim()
                }
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Runs a HAA2A (Human and Agent to Agent) group chat turn.
/// - `InOrder`: invokes each agent sequentially, feeding earlier replies to later speakers.
/// - `AllAtOnce`: invokes targeted agents concurrently via `JoinSet` and returns all replies.
pub async fn run_haa2a_discussion(
    registry: &CloudAgentRegistry,
    req: Haa2aTurnRequest,
    on_event: StreamSink,
) -> Result<Haa2aTurnResult, AgentIntegrationError> {
    let target_indices = resolve_target_participants(&req.prompt, &req.participants);
    if target_indices.is_empty() {
        return Err(AgentIntegrationError::ProviderError(
            "Enable at least one agent participant in the HAA2A room.".to_string(),
        ));
    }

    let roster_text = format_roster(&req.participants);
    let mut step_messages: Vec<OrchestratorStepOutput> = Vec::new();
    let mut total_usage = TokenUsageCounts::default();
    let mut total_duration = 0.0;
    let mut trace = vec![format!(
        "HAA2A room turn ({}) with {} active speaker(s).",
        req.order.as_str(),
        target_indices.len()
    )];

    match req.order {
        Haa2aTurnOrder::InOrder => {
            for idx in target_indices {
                let participant = &req.participants[idx];
                let provider = registry.get(&participant.provider_id).ok_or_else(|| {
                    AgentIntegrationError::UnknownProvider(participant.provider_id.clone())
                })?;

                on_event(AgentStreamEvent::Phase {
                    turn_id: req.turn_id.clone(),
                    phase: "haa2a".to_string(),
                    label: format!("{} is speaking...", participant.alias),
                });

                let transcript = format_haa2a_history(&req.history, &step_messages);
                let agent_prompt = format!(
                    "You are {} in an Ensemble HAA2A (Human and Agent to Agent) group chat.\n\
                     Your role: {}.\n\
                     Respond concisely (1 to 3 short paragraphs or crisp bullets), directly addressing the human and building on earlier agents in the room.\n\n\
                     [Room Participants]\n{}\n\n\
                     [Agent Stats]\n{}\n\n\
                     [Group Transcript]\n{}\n\n\
                     [Latest Human Message]\n{}",
                    participant.alias,
                    if participant.role.trim().is_empty() {
                        "Collaborator"
                    } else {
                        participant.role.trim()
                    },
                    roster_text,
                    if req.stats_summary.trim().is_empty() {
                        "(No turns recorded yet.)"
                    } else {
                        req.stats_summary.trim()
                    },
                    transcript,
                    req.prompt.trim()
                );

                let (step_sink, step_buf) = make_step_sink(
                    req.turn_id.clone(),
                    participant.alias.clone(),
                    true,
                    false,
                    on_event.clone(),
                );
                let turn_res = provider
                    .run_turn(
                        AgentTurnRequest {
                            turn_id: format!("{}-haa2a-{}", req.turn_id, idx),
                            provider_id: provider.id().to_string(),
                            prompt: agent_prompt,
                            model: participant.model.clone(),
                            effort: req.effort,
                            execution_mode: req.execution_mode,
                            conversation_id: None,
                            chapter_context: None,
                            working_dir: req.working_dir.clone(),
                            chromium_override: req.chromium_override.clone(),
                            studio_context: req.studio_context.clone(),
                        },
                        step_sink,
                    )
                    .await;

                match turn_res {
                    Ok(res) => {
                        let used_model = if res.model.is_empty() {
                            participant.model.clone().unwrap_or_default()
                        } else {
                            res.model.clone()
                        };
                        add_usage(&mut total_usage, &res.usage_tokens);
                        total_duration += res.duration_seconds;
                        trace.push(format!(
                            "{} replied ({:.1}s, {} tok).",
                            participant.alias, res.duration_seconds, res.usage_tokens.total_tokens
                        ));
                        let step_thinking = (!res.thinking_text.trim().is_empty())
                            .then(|| res.thinking_text.clone());
                        let step_activity = merge_step_activity(
                            res.activity_steps,
                            step_buf.lock().drain(..).collect(),
                            &participant.alias,
                        );
                        on_event(AgentStreamEvent::StepMessage {
                            turn_id: req.turn_id.clone(),
                            sender_alias: participant.alias.clone(),
                            provider_id: provider.id().to_string(),
                            model: used_model.clone(),
                            turn_kind: "haa2a".to_string(),
                            text: res.response_text.clone(),
                            thinking_text: step_thinking.clone(),
                            activity_steps: step_activity.clone(),
                            review_verdict: None,
                            duration_seconds: res.duration_seconds,
                            usage_tokens: res.usage_tokens.clone(),
                        });
                        step_messages.push(OrchestratorStepOutput {
                            stage: "haa2a".to_string(),
                            sender_alias: participant.alias.clone(),
                            provider_id: provider.id().to_string(),
                            model: used_model,
                            text: res.response_text,
                            thinking_text: step_thinking,
                            activity_steps: step_activity,
                            duration_seconds: res.duration_seconds,
                            usage_tokens: res.usage_tokens,
                            review_verdict: None,
                            is_error: false,
                        });
                    }
                    Err(err) => {
                        trace.push(format!("{} failed: {}", participant.alias, err));
                        let step_activity = step_buf.lock().drain(..).collect();
                        step_messages.push(OrchestratorStepOutput {
                            stage: "haa2a".to_string(),
                            sender_alias: participant.alias.clone(),
                            provider_id: provider.id().to_string(),
                            model: participant.model.clone().unwrap_or_default(),
                            text: format!("Could not respond: {}", err),
                            thinking_text: None,
                            activity_steps: step_activity,
                            duration_seconds: 0.0,
                            usage_tokens: TokenUsageCounts::default(),
                            review_verdict: None,
                            is_error: true,
                        });
                    }
                }
            }
        }
        Haa2aTurnOrder::AllAtOnce => {
            on_event(AgentStreamEvent::Phase {
                turn_id: req.turn_id.clone(),
                phase: "haa2a".to_string(),
                label: format!("Asking {} agents at once...", target_indices.len()),
            });

            let transcript = format_haa2a_history(&req.history, &[]);
            let mut join_set = JoinSet::new();

            for (pos, idx) in target_indices.iter().copied().enumerate() {
                let participant = req.participants[idx].clone();
                let Some(provider) = registry.get(&participant.provider_id) else {
                    step_messages.push(OrchestratorStepOutput {
                        stage: "haa2a".to_string(),
                        sender_alias: participant.alias.clone(),
                        provider_id: participant.provider_id.clone(),
                        model: participant.model.clone().unwrap_or_default(),
                        text: format!("Unknown provider '{}'.", participant.provider_id),
                        thinking_text: None,
                        activity_steps: Vec::new(),
                        duration_seconds: 0.0,
                        usage_tokens: TokenUsageCounts::default(),
                        review_verdict: None,
                        is_error: true,
                    });
                    continue;
                };

                let agent_prompt = format!(
                    "You are {} in an Ensemble HAA2A (Human and Agent to Agent) group chat (parallel round).\n\
                     Your role: {}.\n\
                     Give your independent perspective concisely (1 to 3 short paragraphs or bullets) so the room can synthesize and execute.\n\n\
                     [Room Participants]\n{}\n\n\
                     [Agent Stats]\n{}\n\n\
                     [Group Transcript]\n{}\n\n\
                     [Latest Human Message]\n{}",
                    participant.alias,
                    if participant.role.trim().is_empty() {
                        "Collaborator"
                    } else {
                        participant.role.trim()
                    },
                    roster_text,
                    if req.stats_summary.trim().is_empty() {
                        "(No turns recorded yet.)"
                    } else {
                        req.stats_summary.trim()
                    },
                    transcript,
                    req.prompt.trim()
                );

                let turn_id = req.turn_id.clone();
                let effort = req.effort;
                let exec_mode = req.execution_mode;
                let wd = req.working_dir.clone();
                let chrome = req.chromium_override.clone();
                let studio_ctx = req.studio_context.clone();
                let event_sink = on_event.clone();

                join_set.spawn(async move {
                    let (step_sink, step_buf) = make_step_sink(
                        turn_id.clone(),
                        participant.alias.clone(),
                        false,
                        false,
                        event_sink.clone(),
                    );
                    let res = provider
                        .run_turn(
                            AgentTurnRequest {
                                turn_id: format!("{}-par-{}", turn_id, idx),
                                provider_id: provider.id().to_string(),
                                prompt: agent_prompt,
                                model: participant.model.clone(),
                                effort,
                                execution_mode: exec_mode,
                                conversation_id: None,
                                chapter_context: None,
                                working_dir: wd,
                                chromium_override: chrome,
                                studio_context: studio_ctx,
                            },
                            step_sink,
                        )
                        .await;
                    let step = match res {
                        Ok(ok) => {
                            let used_model = if ok.model.is_empty() {
                                participant.model.clone().unwrap_or_default()
                            } else {
                                ok.model
                            };
                            let step_thinking = (!ok.thinking_text.trim().is_empty())
                                .then(|| ok.thinking_text.clone());
                            let step_activity = merge_step_activity(
                                ok.activity_steps,
                                step_buf.lock().drain(..).collect(),
                                &participant.alias,
                            );
                            event_sink(AgentStreamEvent::StepMessage {
                                turn_id: turn_id.clone(),
                                sender_alias: participant.alias.clone(),
                                provider_id: provider.id().to_string(),
                                model: used_model.clone(),
                                turn_kind: "haa2a".to_string(),
                                text: ok.response_text.clone(),
                                thinking_text: step_thinking.clone(),
                                activity_steps: step_activity.clone(),
                                review_verdict: None,
                                duration_seconds: ok.duration_seconds,
                                usage_tokens: ok.usage_tokens.clone(),
                            });
                            OrchestratorStepOutput {
                                stage: "haa2a".to_string(),
                                sender_alias: participant.alias,
                                provider_id: provider.id().to_string(),
                                model: used_model,
                                text: ok.response_text,
                                thinking_text: step_thinking,
                                activity_steps: step_activity,
                                duration_seconds: ok.duration_seconds,
                                usage_tokens: ok.usage_tokens,
                                review_verdict: None,
                                is_error: false,
                            }
                        }
                        Err(err) => OrchestratorStepOutput {
                            stage: "haa2a".to_string(),
                            sender_alias: participant.alias,
                            provider_id: provider.id().to_string(),
                            model: participant.model.clone().unwrap_or_default(),
                            text: format!("Could not respond: {}", err),
                            thinking_text: None,
                            activity_steps: step_buf.lock().drain(..).collect(),
                            duration_seconds: 0.0,
                            usage_tokens: TokenUsageCounts::default(),
                            review_verdict: None,
                            is_error: true,
                        },
                    };
                    (pos, step)
                });
            }

            let mut ordered = Vec::new();
            while let Some(joined) = join_set.join_next().await {
                if let Ok((pos, step)) = joined {
                    add_usage(&mut total_usage, &step.usage_tokens);
                    total_duration = total_duration.max(step.duration_seconds);
                    trace.push(format!(
                        "{} finished parallel turn ({:.1}s, {} tok).",
                        step.sender_alias, step.duration_seconds, step.usage_tokens.total_tokens
                    ));
                    ordered.push((pos, step));
                }
            }
            ordered.sort_by_key(|(pos, _)| *pos);
            for (_, step) in ordered {
                step_messages.push(step);
            }
        }
    }

    on_event(AgentStreamEvent::Phase {
        turn_id: req.turn_id,
        phase: "complete".to_string(),
        label: "HAA2A round complete".to_string(),
    });

    Ok(Haa2aTurnResult {
        step_messages,
        total_usage,
        total_duration_seconds: total_duration,
        review_verdict: None,
        orchestrator_trace: trace,
    })
}

/// Synthesizes a HAA2A room discussion into a verified plan executed by a cheaper model
/// and checked by the Lead agent before completion.
pub async fn run_haa2a_plan_and_execute(
    registry: &CloudAgentRegistry,
    req: Haa2aPlanExecuteRequest,
    on_event: StreamSink,
) -> Result<Haa2aTurnResult, AgentIntegrationError> {
    let transcript = format_haa2a_history(&req.history, &[]);
    let combined_prompt = format!(
        "Synthesize the HAA2A group discussion below into an execution plan, delegate execution to {}, and verify the output before approving.\n\n\
         [HAA2A Group Discussion]\n{}\n\n\
         [Human Instruction]\n{}",
        req.executor_alias,
        transcript,
        req.prompt.trim()
    );

    let orch = run_orchestrated_turn(
        registry,
        OrchestratorRequest {
            turn_id: req.turn_id,
            prompt: combined_prompt,
            planner_provider: req.lead_provider,
            planner_model: req.lead_model,
            planner_alias: Some(req.lead_alias),
            worker_provider: req.executor_provider,
            worker_model: req.executor_model,
            worker_alias: Some(req.executor_alias),
            effort: req.effort,
            execution_mode: req.execution_mode,
            conversation_id: None,
            chapter_context: None,
            working_dir: req.working_dir,
            chromium_override: req.chromium_override,
            max_review_rounds: req.max_review_rounds,
            require_planner_review: true,
            studio_context: req.studio_context,
        },
        on_event,
    )
    .await?;

    let steps = orch
        .step_messages
        .into_iter()
        .map(|mut s| {
            s.stage = format!("haa2a-{}", s.stage);
            s
        })
        .collect();

    Ok(Haa2aTurnResult {
        step_messages: steps,
        total_usage: orch.usage_tokens,
        total_duration_seconds: orch.duration_seconds,
        review_verdict: orch.review_verdict,
        orchestrator_trace: orch.orchestrator_trace.unwrap_or_default(),
    })
}
