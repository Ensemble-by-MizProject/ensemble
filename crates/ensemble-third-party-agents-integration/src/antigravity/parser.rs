use crate::types::{
    AgentModelInfo, AgentUsageReport, QuotaBucket, QuotaGroup, TokenUsageCounts,
};
use chrono::Utc;
use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub enum ParsedAgyLine {
    Init {
        conversation_id: String,
        model: String,
    },
    ThinkingDelta {
        text: String,
    },
    TextDelta {
        text: String,
    },
    ToolCall {
        tool_name: String,
        state: String,
        detail: Option<String>,
    },
    Usage {
        counts: TokenUsageCounts,
    },
    Result {
        conversation_id: String,
        status: String,
        response: String,
        thinking: String,
        error: String,
        denied_actions: Vec<String>,
        duration_seconds: f64,
        usage: TokenUsageCounts,
    },
}

fn parse_usage_obj(val: Option<&Value>) -> TokenUsageCounts {
    let Some(obj) = val.and_then(Value::as_object) else {
        return TokenUsageCounts::default();
    };
    let get_u64 = |k: &str| obj.get(k).and_then(Value::as_u64).unwrap_or(0);
    TokenUsageCounts {
        input_tokens: get_u64("input_tokens"),
        output_tokens: get_u64("output_tokens"),
        thinking_tokens: get_u64("thinking_tokens"),
        cache_read_tokens: get_u64("cache_read_tokens"),
        total_tokens: get_u64("total_tokens"),
    }
}

/// Parses `agy models` stdout lines (`<id>\t<Display Name>`).
pub fn parse_agy_models_output(raw: &str) -> Vec<AgentModelInfo> {
    let mut models = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.to_ascii_lowercase().starts_with("fetching ")
            || !trimmed.contains('\t')
        {
            continue;
        }
        let Some((id_raw, name_raw)) = trimmed.split_once('\t') else {
            continue;
        };
        let id = id_raw.trim();
        let display_name = name_raw.trim();
        if id.is_empty() || display_name.is_empty() {
            continue;
        }
        let lower = id.to_ascii_lowercase();
        let group = if lower.contains("claude") {
            Some("Claude".to_string())
        } else if lower.contains("orchestrator") {
            Some("Orchestrator".to_string())
        } else if lower.contains("gemini") {
            Some("Gemini".to_string())
        } else {
            None
        };
        let is_orchestrator = lower.contains("orchestrator");
        models.push(AgentModelInfo {
            id: id.to_string(),
            display_name: display_name.to_string(),
            provider_id: "antigravity".to_string(),
            group,
            is_orchestrator,
        });
    }
    models
}

/// Parses `agy usage --json` output into a normalized `AgentUsageReport`.
pub fn parse_agy_usage_json(raw: &str) -> Result<AgentUsageReport, String> {
    let parsed: Value =
        serde_json::from_str(raw).map_err(|e| format!("Invalid agy usage JSON: {}", e))?;
    let status = parsed.get("status").and_then(Value::as_str).unwrap_or("");
    let raw_summary = parsed
        .get("response")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();

    let data = parsed
        .pointer("/command/data")
        .and_then(Value::as_object);
    let description = data
        .and_then(|d| d.get("description"))
        .and_then(Value::as_str)
        .map(str::to_string);

    let mut groups = Vec::new();
    let mut min_pct: Option<u8> = None;

    if let Some(arr) = data
        .and_then(|d| d.get("groups"))
        .and_then(Value::as_array)
    {
        for g in arr {
            let name = g.get("name").and_then(Value::as_str).unwrap_or("Models").to_string();
            let g_desc = g.get("description").and_then(Value::as_str).map(str::to_string);
            let mut buckets = Vec::new();
            if let Some(b_arr) = g.get("buckets").and_then(Value::as_array) {
                for b in b_arr {
                    let frac = b
                        .get("remaining_fraction")
                        .and_then(Value::as_f64)
                        .unwrap_or(0.0)
                        .clamp(0.0, 1.0);
                    let pct = (frac * 100.0).round() as u8;
                    min_pct = Some(min_pct.map_or(pct, |cur| cur.min(pct)));
                    buckets.push(QuotaBucket {
                        id: b.get("id").and_then(Value::as_str).unwrap_or("").to_string(),
                        name: b.get("name").and_then(Value::as_str).unwrap_or("Limit").to_string(),
                        window: b.get("window").and_then(Value::as_str).unwrap_or("").to_string(),
                        remaining_fraction: frac,
                        remaining_percent: pct,
                        reset_time: b
                            .get("reset_time")
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                            .map(str::to_string),
                        description: b
                            .get("description")
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                            .map(str::to_string),
                    });
                }
            }
            groups.push(QuotaGroup {
                name,
                description: g_desc,
                buckets,
            });
        }
    }

    let ok = status.eq_ignore_ascii_case("SUCCESS");
    Ok(AgentUsageReport {
        provider_id: "antigravity".to_string(),
        display_name: "Antigravity".to_string(),
        available: ok,
        fetched_at: Utc::now().to_rfc3339(),
        description,
        groups,
        min_remaining_percent: min_pct,
        raw_summary,
        error: if ok {
            None
        } else {
            Some(format!("agy usage returned status '{}'. Sign in with 'agy login'.", status))
        },
    })
}

/// Parses one NDJSON line emitted by `agy --output-format=stream-json`.
pub fn parse_agy_stream_line(line: &str) -> Option<ParsedAgyLine> {
    let trimmed = line.trim();
    if trimmed.is_empty() || !trimmed.starts_with('{') {
        return None;
    }
    let val: Value = serde_json::from_str(trimmed).ok()?;
    let event = val.get("event").and_then(Value::as_str)?;

    match event {
        "init" => {
            let conversation_id = val
                .get("conversation_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let model = val
                .pointer("/init/model")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            Some(ParsedAgyLine::Init {
                conversation_id,
                model,
            })
        }
        "step_update" => {
            let su = val.get("step_update")?;
            let step_type = su.get("step_type").and_then(Value::as_str).unwrap_or("");
            let state = su.get("state").and_then(Value::as_str).unwrap_or("").to_string();
            if let Some(delta) = su
                .get("thinking_delta")
                .or_else(|| su.get("thought_delta"))
                .or_else(|| su.get("reasoning_delta"))
                .and_then(Value::as_str)
            {
                if !delta.is_empty() {
                    return Some(ParsedAgyLine::ThinkingDelta {
                        text: delta.to_string(),
                    });
                }
            }
            if step_type == "agent_response" {
                if let Some(delta) = su.get("text_delta").and_then(Value::as_str) {
                    if !delta.is_empty() {
                        return Some(ParsedAgyLine::TextDelta {
                            text: delta.to_string(),
                        });
                    }
                }
                if su.get("usage").is_some() {
                    return Some(ParsedAgyLine::Usage {
                        counts: parse_usage_obj(su.get("usage")),
                    });
                }
            } else if matches!(step_type, "thinking" | "thought" | "reasoning") {
                if let Some(delta) = su
                    .get("text_delta")
                    .or_else(|| su.get("text"))
                    .and_then(Value::as_str)
                {
                    if !delta.is_empty() {
                        return Some(ParsedAgyLine::ThinkingDelta {
                            text: delta.to_string(),
                        });
                    }
                }
            } else if step_type.contains("tool") {
                let tool_name = su
                    .get("tool_name")
                    .or_else(|| su.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or("tool")
                    .to_string();
                let detail = su
                    .get("summary")
                    .or_else(|| su.get("tool_input"))
                    .or_else(|| su.get("arguments"))
                    .or_else(|| su.get("args"))
                    .or_else(|| su.get("input"))
                    .or_else(|| su.get("target"))
                    .and_then(crate::types::summarize_tool_detail);
                return Some(ParsedAgyLine::ToolCall {
                    tool_name,
                    state,
                    detail,
                });
            }
            None
        }
        "result" => {
            let res = val.get("result")?;
            Some(ParsedAgyLine::Result {
                conversation_id: res
                    .get("conversation_id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                status: res
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                response: res
                    .get("response")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                thinking: res
                    .get("thinking")
                    .or_else(|| res.get("thought"))
                    .or_else(|| res.get("reasoning"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                error: res
                    .get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                denied_actions: res
                    .get("denied_actions")
                    .and_then(Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(|item| {
                                let action = item
                                    .get("action")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .trim();
                                let display = item
                                    .get("display_name")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .trim();
                                match (action.is_empty(), display.is_empty()) {
                                    (false, false) => Some(format!("{} ({})", display, action)),
                                    (true, false) => Some(display.to_string()),
                                    (false, true) => Some(action.to_string()),
                                    (true, true) => None,
                                }
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                duration_seconds: res
                    .get("duration_seconds")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0),
                usage: parse_usage_obj(res.get("usage")),
            })
        }
        _ => None,
    }
}
