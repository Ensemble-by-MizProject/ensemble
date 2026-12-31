use crate::error::AgentIntegrationError;
use crate::registry::CloudAgentRegistry;
use crate::traits::StreamSink;
use crate::types::{
    record_activity_step, AgentActivityStep, AgentExecutionMode, AgentStreamEvent,
    AgentTurnRequest, AgentTurnResult, OrchestratorRequest, OrchestratorStepOutput, PeerQuotaBoard,
    ReviewVerdict, TokenUsageCounts,
};
use parking_lot::Mutex;
use std::sync::Arc;

pub(crate) fn make_step_sink(
    outer_turn_id: String,
    sender_alias: String,
    forward_thinking: bool,
    forward_text: bool,
    on_event: StreamSink,
) -> (StreamSink, Arc<Mutex<Vec<AgentActivityStep>>>) {
    let steps = Arc::new(Mutex::new(Vec::new()));
    let steps_sink = Arc::clone(&steps);
    let sink: StreamSink = Arc::new(move |event| match event {
        AgentStreamEvent::ToolCall {
            tool_name,
            state,
            detail,
            ..
        } => {
            record_activity_step(
                &mut steps_sink.lock(),
                "tool",
                &tool_name,
                detail.clone(),
                &state,
                Some(&sender_alias),
            );
            on_event(AgentStreamEvent::ToolCall {
                turn_id: outer_turn_id.clone(),
                tool_name,
                state,
                detail,
                sender_alias: Some(sender_alias.clone()),
            });
        }
        AgentStreamEvent::ThinkingDelta { text, .. } if forward_thinking => {
            on_event(AgentStreamEvent::ThinkingDelta {
                turn_id: outer_turn_id.clone(),
                text,
                sender_alias: Some(sender_alias.clone()),
            });
        }
        AgentStreamEvent::TextDelta { text, .. } if forward_text => {
            on_event(AgentStreamEvent::TextDelta {
                turn_id: outer_turn_id.clone(),
                text,
            });
        }
        _ => {}
    });
    (sink, steps)
}

pub(crate) fn merge_step_activity(
    result_steps: Vec<AgentActivityStep>,
    collected: Vec<AgentActivityStep>,
    sender_alias: &str,
) -> Vec<AgentActivityStep> {
    if !collected.is_empty() {
        collected
    } else {
        result_steps
            .into_iter()
            .map(|mut s| {
                if s.sender_alias.is_none() {
                    s.sender_alias = Some(sender_alias.to_string());
                }
                s
            })
            .collect()
    }
}

pub(crate) fn add_usage(acc: &mut TokenUsageCounts, add: &TokenUsageCounts) {
    acc.input_tokens = acc.input_tokens.saturating_add(add.input_tokens);
    acc.output_tokens = acc.output_tokens.saturating_add(add.output_tokens);
    acc.thinking_tokens = acc.thinking_tokens.saturating_add(add.thinking_tokens);
    acc.cache_read_tokens = acc.cache_read_tokens.saturating_add(add.cache_read_tokens);
    acc.total_tokens = acc.total_tokens.saturating_add(add.total_tokens);
}

pub fn parse_review_verdict(text: &str) -> ReviewVerdict {
    for line in text.lines().take(5) {
        let upper = line.trim().to_ascii_uppercase();
        if upper.contains("VERDICT: APPROVED")
            || upper.starts_with("VERDICT:APPROVED")
            || upper.starts_with("APPROVED:")
            || upper == "APPROVED"
        {
            return ReviewVerdict::Approved;
        }
        if upper.contains("VERDICT: REVISE")
            || upper.starts_with("VERDICT:REVISE")
            || upper.contains("NEEDS REVISION")
            || upper.starts_with("REVISE:")
        {
            return ReviewVerdict::Revise;
        }
    }
    let head = text.trim().to_ascii_uppercase();
    if head.contains("APPROVED") && !head.contains("NOT APPROVED") && !head.contains("REVISE") {
        ReviewVerdict::Approved
    } else {
        ReviewVerdict::Revise
    }
}

fn choose_worker_provider(
    registry: &CloudAgentRegistry,
    board: &PeerQuotaBoard,
    preferred: &str,
) -> Option<(String, Option<String>)> {
    let pref_entry = board.entries.iter().find(|e| e.provider_id == preferred);
    if pref_entry.is_some_and(|e| e.cli_installed && e.signed_in && e.min_remaining_percent != Some(0)) {
        return Some((preferred.to_string(), None));
    }
    if let Some(alt) = board.entries.iter().find(|e| {
        e.provider_id != preferred
            && e.cli_installed
            && e.signed_in
            && e.min_remaining_percent.unwrap_or(1) > 0
    }) {
        return Some((
            alt.provider_id.clone(),
            Some(format!(
                "Switched executor from '{}' to '{}' because '{}' had no remaining quota.",
                preferred, alt.provider_id, preferred
            )),
        ));
    }
    registry.get(preferred).map(|_| (preferred.to_string(), None))
}

/// Runs a verified 3-stage cloud orchestration turn:
/// 1. Agent A (Planner) writes a concrete plan and acceptance criteria.
/// 2. Agent B (Executor) produces the work.
/// 3. Agent A (Verifier) checks Agent B's output and returns APPROVED or REVISE,
///    looping up to `max_review_rounds` (clamped 1..=3) until approved or escalated.
pub async fn run_orchestrated_turn(
    registry: &CloudAgentRegistry,
    req: OrchestratorRequest,
    on_event: StreamSink,
) -> Result<AgentTurnResult, AgentIntegrationError> {
    run_with_worker_policy(registry, req, on_event, true).await
}

pub(crate) async fn run_with_worker_policy(
    registry: &CloudAgentRegistry,
    req: OrchestratorRequest,
    on_event: StreamSink,
    allow_worker_fallback: bool,
) -> Result<AgentTurnResult, AgentIntegrationError> {
    let mut trace = Vec::new();
    let mut step_messages = Vec::new();
    let mut total_usage = TokenUsageCounts::default();
    let mut total_duration = 0.0;

    let planner_alias = req
        .planner_alias
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Agent A".to_string());
    let worker_alias = req
        .worker_alias
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Agent B".to_string());
    let max_rounds = req.max_review_rounds.clamp(1, 3);

    on_event(AgentStreamEvent::Phase {
        turn_id: req.turn_id.clone(),
        phase: "quota_check".to_string(),
        label: "Checking peer cloud agent quota...".to_string(),
    });
    let board = registry
        .build_peer_quota_board(req.chromium_override.as_deref())
        .await;
    let quota_summary = CloudAgentRegistry::format_peer_quota_summary(&board);
    trace.push(format!(
        "Quota check complete across {} cloud provider(s).",
        board.entries.len()
    ));

    let planner = registry
        .get(&req.planner_provider)
        .ok_or_else(|| AgentIntegrationError::UnknownProvider(req.planner_provider.clone()))?;

    let (chosen_worker_id, fallback_note) = if allow_worker_fallback {
        choose_worker_provider(registry, &board, &req.worker_provider)
            .ok_or_else(|| AgentIntegrationError::UnknownProvider(req.worker_provider.clone()))?
    } else {
        (req.worker_provider.clone(), None)
    };
    if let Some(note) = fallback_note {
        trace.push(note);
    }
    let worker = registry
        .get(&chosen_worker_id)
        .ok_or_else(|| AgentIntegrationError::UnknownProvider(chosen_worker_id.clone()))?;

    // Stage 1: Agent A plans with explicit acceptance criteria.
    on_event(AgentStreamEvent::Phase {
        turn_id: req.turn_id.clone(),
        phase: "planning".to_string(),
        label: format!("{} is planning...", planner_alias),
    });

    let planner_prompt = format!(
        "You are {} (Planner & Verifier) in Ensemble's verified multi-agent orchestrator.\n\
         Create a concise, concrete execution plan (3 to 6 numbered steps) followed by a short 'Acceptance Criteria' checklist for {} (Executor).\n\
         Do not write the full final deliverable yet.\n\n\
         {}\n\n\
         User request:\n{}",
        planner_alias,
        worker_alias,
        quota_summary,
        req.prompt.trim()
    );
    let plan_alias = format!("{} (Planner)", planner_alias);
    let (plan_sink, plan_steps_buf) = make_step_sink(
        req.turn_id.clone(),
        plan_alias.clone(),
        true,
        false,
        on_event.clone(),
    );
    let plan_result = planner
        .run_turn(
            AgentTurnRequest {
                turn_id: format!("{}-plan", req.turn_id),
                provider_id: planner.id().to_string(),
                prompt: planner_prompt,
                model: req.planner_model.clone(),
                effort: req.effort,
                execution_mode: AgentExecutionMode::SafeMode,
                conversation_id: None,
                chapter_context: req.chapter_context.clone(),
                working_dir: req.working_dir.clone(),
                chromium_override: req.chromium_override.clone(),
                studio_context: req.studio_context.clone(),
            },
            plan_sink,
        )
        .await?;

    add_usage(&mut total_usage, &plan_result.usage_tokens);
    total_duration += plan_result.duration_seconds;
    let plan_model = if plan_result.model.is_empty() {
        req.planner_model.clone().unwrap_or_default()
    } else {
        plan_result.model.clone()
    };
    trace.push(format!(
        "{} planned via {} ({}) in {:.1}s.",
        planner_alias,
        planner.display_name(),
        if plan_model.is_empty() { "auto" } else { &plan_model },
        plan_result.duration_seconds
    ));
    let plan_thinking = (!plan_result.thinking_text.trim().is_empty())
        .then(|| plan_result.thinking_text.clone());
    let plan_activity = merge_step_activity(
        plan_result.activity_steps,
        plan_steps_buf.lock().drain(..).collect(),
        &plan_alias,
    );
    on_event(AgentStreamEvent::StepMessage {
        turn_id: req.turn_id.clone(),
        sender_alias: plan_alias.clone(),
        provider_id: planner.id().to_string(),
        model: plan_model.clone(),
        turn_kind: "plan".to_string(),
        text: plan_result.response_text.clone(),
        thinking_text: plan_thinking.clone(),
        activity_steps: plan_activity.clone(),
        review_verdict: None,
        duration_seconds: plan_result.duration_seconds,
        usage_tokens: plan_result.usage_tokens.clone(),
    });
    step_messages.push(OrchestratorStepOutput {
        stage: "plan".to_string(),
        sender_alias: plan_alias,
        provider_id: planner.id().to_string(),
        model: plan_model,
        text: plan_result.response_text.clone(),
        thinking_text: plan_thinking,
        activity_steps: plan_activity,
        duration_seconds: plan_result.duration_seconds,
        usage_tokens: plan_result.usage_tokens.clone(),
        review_verdict: None,
        is_error: false,
    });

    let mut revision_feedback: Option<String> = None;
    let mut final_worker_result: Option<AgentTurnResult> = None;
    let mut final_verdict: Option<ReviewVerdict> = None;

    for round in 1..=max_rounds {
        on_event(AgentStreamEvent::Phase {
            turn_id: req.turn_id.clone(),
            phase: "executing".to_string(),
            label: if round == 1 {
                format!("{} is executing plan...", worker_alias)
            } else {
                format!("{} is revising (round {}/{})...", worker_alias, round, max_rounds)
            },
        });

        let revision_block = revision_feedback
            .as_deref()
            .map(|fb| {
                format!(
                    "\n\n[{} Review Feedback to Fix]\n{}\nApply every requested fix accurately.",
                    planner_alias, fb
                )
            })
            .unwrap_or_default();

        let worker_prompt = format!(
            "You are {} (Executor) in Ensemble's verified multi-agent orchestrator (round {}/{}).\n\
             Follow {}'s plan and satisfy every acceptance criterion. Return a complete, ready-to-use result.\n\n\
             {}\n\n\
             [{} Plan]\n{}\n\n\
             [Original Request]\n{}{}",
            worker_alias,
            round,
            max_rounds,
            planner_alias,
            quota_summary,
            planner_alias,
            plan_result.response_text,
            req.prompt.trim(),
            revision_block
        );

        let exec_alias = if !allow_worker_fallback {
            worker_alias.clone()
        } else if max_rounds > 1 && round > 1 {
            format!("{} (Executor r{})", worker_alias, round)
        } else {
            format!("{} (Executor)", worker_alias)
        };
        let (exec_sink, exec_steps_buf) = make_step_sink(
            req.turn_id.clone(),
            exec_alias.clone(),
            true,
            true,
            on_event.clone(),
        );
        let worker_result = worker
            .run_turn(
                AgentTurnRequest {
                    turn_id: format!("{}-exec-{}", req.turn_id, round),
                    provider_id: worker.id().to_string(),
                    prompt: worker_prompt,
                    model: if chosen_worker_id == req.worker_provider { req.worker_model.clone() } else { None },
                    effort: req.effort,
                    execution_mode: req.execution_mode,
                    conversation_id: if round == 1 && chosen_worker_id == req.worker_provider {
                        req.conversation_id.clone()
                    } else {
                        None
                    },
                    chapter_context: req.chapter_context.clone(),
                    working_dir: req.working_dir.clone(),
                    chromium_override: req.chromium_override.clone(),
                    studio_context: req.studio_context.clone(),
                },
                exec_sink,
            )
            .await?;

        add_usage(&mut total_usage, &worker_result.usage_tokens);
        total_duration += worker_result.duration_seconds;
        let exec_model = if worker_result.model.is_empty() {
            req.worker_model.clone().unwrap_or_default()
        } else {
            worker_result.model.clone()
        };
        trace.push(format!(
            "{} executed round {} via {} ({}) in {:.1}s.",
            worker_alias,
            round,
            worker.display_name(),
            if exec_model.is_empty() { "auto" } else { &exec_model },
            worker_result.duration_seconds
        ));
        let exec_thinking = (!worker_result.thinking_text.trim().is_empty())
            .then(|| worker_result.thinking_text.clone());
        let exec_activity = merge_step_activity(
            worker_result.activity_steps.clone(),
            exec_steps_buf.lock().drain(..).collect(),
            &exec_alias,
        );
        on_event(AgentStreamEvent::StepMessage {
            turn_id: req.turn_id.clone(),
            sender_alias: exec_alias.clone(),
            provider_id: worker.id().to_string(),
            model: exec_model.clone(),
            turn_kind: "execute".to_string(),
            text: worker_result.response_text.clone(),
            thinking_text: exec_thinking.clone(),
            activity_steps: exec_activity.clone(),
            review_verdict: None,
            duration_seconds: worker_result.duration_seconds,
            usage_tokens: worker_result.usage_tokens.clone(),
        });
        step_messages.push(OrchestratorStepOutput {
            stage: "execute".to_string(),
            sender_alias: exec_alias,
            provider_id: worker.id().to_string(),
            model: exec_model,
            text: worker_result.response_text.clone(),
            thinking_text: exec_thinking,
            activity_steps: exec_activity,
            duration_seconds: worker_result.duration_seconds,
            usage_tokens: worker_result.usage_tokens.clone(),
            review_verdict: None,
            is_error: false,
        });
        final_worker_result = Some(worker_result.clone());

        if !req.require_planner_review {
            final_verdict = Some(ReviewVerdict::Approved);
            break;
        }

        // Stage 3: Agent A checks Agent B's output against the plan.
        on_event(AgentStreamEvent::Phase {
            turn_id: req.turn_id.clone(),
            phase: "reviewing".to_string(),
            label: format!("{} is checking {}'s output...", planner_alias, worker_alias),
        });

        let review_prompt = format!(
            "You are {} (Verifier). Check {}'s output against the original request and your plan/acceptance criteria.\n\
             Start your very first line with EXACTLY one of:\n\
             VERDICT: APPROVED\n\
             VERDICT: REVISE\n\
             Then provide 2 to 4 concise bullet points explaining what passed or exactly what {} must fix.\n\n\
             [Original Request]\n{}\n\n\
             [Your Plan & Criteria]\n{}\n\n\
             [{} Output (Round {}/{})]\n{}",
            planner_alias,
            worker_alias,
            worker_alias,
            req.prompt.trim(),
            plan_result.response_text,
            worker_alias,
            round,
            max_rounds,
            worker_result.response_text
        );

        let rev_alias = format!("{} (Verifier r{})", planner_alias, round);
        let (rev_sink, rev_steps_buf) = make_step_sink(
            req.turn_id.clone(),
            rev_alias.clone(),
            true,
            false,
            on_event.clone(),
        );
        let review_result = planner
            .run_turn(
                AgentTurnRequest {
                    turn_id: format!("{}-review-{}", req.turn_id, round),
                    provider_id: planner.id().to_string(),
                    prompt: review_prompt,
                    model: req.planner_model.clone(),
                    effort: req.effort,
                    execution_mode: AgentExecutionMode::SafeMode,
                    conversation_id: None,
                    chapter_context: req.chapter_context.clone(),
                    working_dir: req.working_dir.clone(),
                    chromium_override: req.chromium_override.clone(),
                    studio_context: req.studio_context.clone(),
                },
                rev_sink,
            )
            .await?;

        add_usage(&mut total_usage, &review_result.usage_tokens);
        total_duration += review_result.duration_seconds;
        let parsed_verdict = parse_review_verdict(&review_result.response_text);
        let stored_verdict = if parsed_verdict == ReviewVerdict::Revise && round == max_rounds {
            ReviewVerdict::NeedsHumanReview
        } else {
            parsed_verdict
        };
        let rev_model = if review_result.model.is_empty() {
            req.planner_model.clone().unwrap_or_default()
        } else {
            review_result.model.clone()
        };
        trace.push(format!(
            "{} reviewed round {}: {} ({:.1}s).",
            planner_alias,
            round,
            stored_verdict.as_str(),
            review_result.duration_seconds
        ));
        let rev_thinking = (!review_result.thinking_text.trim().is_empty())
            .then(|| review_result.thinking_text.clone());
        let rev_activity = merge_step_activity(
            review_result.activity_steps,
            rev_steps_buf.lock().drain(..).collect(),
            &rev_alias,
        );
        on_event(AgentStreamEvent::StepMessage {
            turn_id: req.turn_id.clone(),
            sender_alias: rev_alias.clone(),
            provider_id: planner.id().to_string(),
            model: rev_model.clone(),
            turn_kind: "review".to_string(),
            text: review_result.response_text.clone(),
            thinking_text: rev_thinking.clone(),
            activity_steps: rev_activity.clone(),
            review_verdict: Some(stored_verdict),
            duration_seconds: review_result.duration_seconds,
            usage_tokens: review_result.usage_tokens.clone(),
        });
        step_messages.push(OrchestratorStepOutput {
            stage: "review".to_string(),
            sender_alias: rev_alias,
            provider_id: planner.id().to_string(),
            model: rev_model,
            text: review_result.response_text.clone(),
            thinking_text: rev_thinking,
            activity_steps: rev_activity,
            duration_seconds: review_result.duration_seconds,
            usage_tokens: review_result.usage_tokens.clone(),
            review_verdict: Some(stored_verdict),
            is_error: false,
        });

        final_verdict = Some(stored_verdict);
        if parsed_verdict == ReviewVerdict::Approved {
            break;
        }
        revision_feedback = Some(review_result.response_text);
    }

    on_event(AgentStreamEvent::Phase {
        turn_id: req.turn_id.clone(),
        phase: "complete".to_string(),
        label: match final_verdict {
            Some(ReviewVerdict::Approved) => "Verified and approved".to_string(),
            Some(ReviewVerdict::NeedsHumanReview) => "Needs human review".to_string(),
            _ => "Complete".to_string(),
        },
    });

    let mut out = final_worker_result.ok_or_else(|| {
        AgentIntegrationError::ProviderError("Orchestrator produced no executor result.".to_string())
    })?;
    out.usage_tokens = total_usage;
    out.duration_seconds = total_duration;
    out.orchestrator_trace = Some(trace);
    out.review_verdict = final_verdict;
    out.step_messages = step_messages;
    Ok(out)
}
