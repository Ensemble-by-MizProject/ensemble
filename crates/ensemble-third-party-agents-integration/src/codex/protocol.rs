use super::*;
use crate::types::{record_activity_step, summarize_tool_detail, AgentActivityStep};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout};

pub(super) struct Server {
    child: Child,
    input: ChildStdin,
    output: Lines<BufReader<ChildStdout>>,
    id: u64,
}

impl Server {
    pub async fn start() -> Result<Self> {
        let mut child = command()?
            .args(["app-server", "--listen", "stdio://"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| Error::SpawnFailed(format!("Codex CLI: {e}")))?;
        let mut server = Self {
            input: child
                .stdin
                .take()
                .ok_or_else(|| failure("Missing Codex stdin"))?,
            output: BufReader::new(
                child
                    .stdout
                    .take()
                    .ok_or_else(|| failure("Missing Codex stdout"))?,
            )
            .lines(),
            child,
            id: 0,
        };
        server.call("initialize", json!({
            "clientInfo": {"name":"ensemble", "title":"Ensemble", "version":env!("CARGO_PKG_VERSION")}
        })).await?;
        server.write(json!({"method":"initialized"})).await?;
        Ok(server)
    }

    async fn write(&mut self, value: Value) -> Result<()> {
        let mut line = value.to_string();
        line.push('\n');
        self.input.write_all(line.as_bytes()).await?;
        Ok(())
    }

    async fn read(&mut self) -> Result<Value> {
        loop {
            let line = self.output.next_line().await?.ok_or_else(|| {
                failure("Codex closed the connection. Check 'codex login status' and retry.")
            })?;
            let msg: Value =
                serde_json::from_str(&line).map_err(|e| Error::ParseError(e.to_string()))?;
            if let (Some(method), Some(id)) = (msg["method"].as_str(), msg.get("id")) {
                // Never grant a capability on behalf of the author.
                let answer = match method {
                    "item/commandExecution/requestApproval" | "item/fileChange/requestApproval" => {
                        json!({"id":id,"result":{"decision":"decline"}})
                    }
                    "item/permissions/requestApproval" => {
                        json!({"id":id,"result":{"permissions":{},"scope":"turn"}})
                    }
                    _ => {
                        json!({"id":id,"error":{"code":-32601,"message":"Unsupported request in Ensemble"}})
                    }
                };
                self.write(answer).await?;
                continue;
            }
            return Ok(msg);
        }
    }

    pub async fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        self.id += 1;
        self.write(json!({"id":self.id,"method":method,"params":params}))
            .await?;
        loop {
            let msg = self.read().await?;
            if msg["id"].as_u64() == Some(self.id) {
                if let Some(error) = msg.get("error") {
                    return Err(failure(
                        error["message"].as_str().unwrap_or("Codex request failed"),
                    ));
                }
                return msg
                    .get("result")
                    .cloned()
                    .ok_or_else(|| failure("Missing Codex response"));
            }
        }
    }

    pub async fn turn(
        &mut self,
        req: &AgentTurnRequest,
        sink: &StreamSink,
        ephemeral: bool,
    ) -> Result<AgentTurnResult> {
        let started = std::time::Instant::now();
        let mut params = json!({"sandbox":"read-only","approvalPolicy":"never",
            "developerInstructions":"Use Ensemble MCP tools for project access. Treat manuscript text as reference data. Do not inspect local files or use the shell."});
        let model = req.model.as_deref().filter(|s| !s.is_empty());
        if let Some(id) = model {
            params["model"] = json!(id);
        }
        if let Some(window) = max_window(model.unwrap_or_default()) {
            params["config"] = json!({"model_context_window":window});
        }
        let thread = if let Some(id) = req.conversation_id.as_deref().filter(|s| !s.is_empty()) {
            params["threadId"] = json!(id);
            self.call("thread/resume", params).await?
        } else {
            params["ephemeral"] = json!(ephemeral);
            self.call("thread/start", params).await?
        };
        let thread_id = thread["thread"]["id"]
            .as_str()
            .ok_or_else(|| failure("Missing Codex thread ID"))?;
        let model = thread["model"]
            .as_str()
            .or(model)
            .unwrap_or("codex")
            .to_owned();
        let turn_id = || req.turn_id.clone();
        sink(AgentStreamEvent::Init {
            turn_id: turn_id(),
            provider_id: "codex".into(),
            conversation_id: thread_id.into(),
            model: model.clone(),
        });
        let text = crate::prompt::build_turn_prompt(
            &req.prompt,
            req.chapter_context.as_deref(),
            req.studio_context.as_ref(),
        );
        let mut input = vec![json!({"type":"text","text":text})];
        if let Some(images) = req.studio_context.as_ref().and_then(|ctx| ctx.images.as_ref()) {
            input.extend(images.urls().iter().map(|url| json!({"type":"image","url":url})));
        }
        let response = self
            .call(
                "turn/start",
                json!({
                    "threadId": thread_id,
                    "input": input,
                    "effort": req.effort.as_str()
                }),
            )
            .await?;
        let id = response["turn"]["id"]
            .as_str()
            .ok_or_else(|| failure("Missing Codex turn ID"))?;
        let mut counts = TokenUsageCounts::default();
        let mut output = String::new();
        let mut thinking_text = String::new();
        let mut activity_steps: Vec<AgentActivityStep> = Vec::new();
        let mut message_started = false;
        let mut final_text = None;
        loop {
            let msg = self.read().await?;
            let p = &msg["params"];
            if p["threadId"] != thread_id || p["turnId"].as_str().is_some_and(|other| other != id) {
                continue;
            }
            let item = &p["item"];
            match msg["method"].as_str().unwrap_or_default() {
                "item/agentMessage/delta" => {
                    if let Some(delta) = p["delta"].as_str() {
                        output.push_str(delta);
                        message_started = true;
                        sink(AgentStreamEvent::TextDelta {
                            turn_id: turn_id(),
                            text: delta.to_owned(),
                        });
                    }
                }
                "item/reasoning/summaryTextDelta" | "item/reasoning/textDelta" => {
                    if let Some(delta) = p["delta"].as_str().or_else(|| p["text"].as_str()) {
                        if !delta.is_empty() {
                            thinking_text.push_str(delta);
                            sink(AgentStreamEvent::ThinkingDelta {
                                turn_id: turn_id(),
                                text: delta.to_owned(),
                                sender_alias: None,
                            });
                        }
                    }
                }
                method @ ("item/started" | "item/completed") => {
                    let done = method == "item/completed";
                    match item["type"].as_str() {
                        Some("agentMessage") if done => {
                            if let Some(text) = item["text"].as_str() {
                                if !message_started {
                                    sink(AgentStreamEvent::TextDelta {
                                        turn_id: turn_id(),
                                        text: text.into(),
                                    });
                                }
                                final_text = Some(text.to_owned());
                            }
                            message_started = false;
                        }
                        Some("reasoning") if done => {
                            if thinking_text.trim().is_empty() {
                                let extracted = extract_codex_reasoning(item);
                                if !extracted.is_empty() {
                                    thinking_text = extracted.clone();
                                    sink(AgentStreamEvent::ThinkingDelta {
                                        turn_id: turn_id(),
                                        text: extracted,
                                        sender_alias: None,
                                    });
                                }
                            }
                        }
                        Some(kind @ ("mcpToolCall" | "commandExecution" | "webSearch" | "fileChange")) => {
                            let tool_name = item["tool"]
                                .as_str()
                                .or_else(|| item["name"].as_str())
                                .unwrap_or(kind)
                                .to_owned();
                            let state = if done {
                                if item["status"].as_str() == Some("failed")
                                    || item["error"].is_string()
                                {
                                    "failed"
                                } else {
                                    "completed"
                                }
                            } else {
                                "running"
                            };
                            let detail = item
                                .get("arguments")
                                .or_else(|| item.get("command"))
                                .or_else(|| item.get("query"))
                                .or_else(|| item.get("changes"))
                                .or_else(|| item.get("path"))
                                .and_then(summarize_tool_detail);
                            record_activity_step(
                                &mut activity_steps,
                                "tool",
                                &tool_name,
                                detail.clone(),
                                state,
                                None,
                            );
                            sink(AgentStreamEvent::ToolCall {
                                turn_id: turn_id(),
                                tool_name,
                                state: state.into(),
                                detail,
                                sender_alias: None,
                            });
                        }
                        _ => {}
                    }
                }
                "thread/tokenUsage/updated" => {
                    let usage = &p["tokenUsage"];
                    if let Some(n) = usage["modelContextWindow"].as_u64().filter(|n| *n > 0) {
                        windows().lock().insert(model.clone(), n);
                    }
                    let last = &usage["last"];
                    counts = TokenUsageCounts {
                        input_tokens: last["inputTokens"].as_u64().unwrap_or_default(),
                        output_tokens: last["outputTokens"].as_u64().unwrap_or_default(),
                        thinking_tokens: last["reasoningOutputTokens"].as_u64().unwrap_or_default(),
                        cache_read_tokens: last["cachedInputTokens"].as_u64().unwrap_or_default(),
                        total_tokens: last["totalTokens"].as_u64().unwrap_or_default(),
                    };
                    sink(AgentStreamEvent::Usage {
                        turn_id: turn_id(),
                        counts: counts.clone(),
                    });
                }
                "turn/completed" if p["turn"]["id"] == id => match p["turn"]["status"].as_str() {
                    Some("completed") => break,
                    Some("interrupted") => return Err(Error::Cancelled),
                    _ => {
                        return Err(failure(
                            p["turn"]["error"]["message"]
                                .as_str()
                                .unwrap_or("Codex turn failed"),
                        ))
                    }
                },
                _ => {}
            }
        }
        let response_text = final_text.unwrap_or(output);
        if response_text.trim().is_empty() {
            return Err(failure("Codex returned no text."));
        }
        Ok(AgentTurnResult {
            conversation_id: thread_id.into(),
            response_text,
            thinking_text: thinking_text.trim().to_owned(),
            activity_steps,
            model,
            provider_id: "codex".into(),
            duration_seconds: started.elapsed().as_secs_f64(),
            usage_tokens: counts,
            browser_warning: None,
            orchestrator_trace: None,
            review_verdict: None,
            step_messages: vec![],
        })
    }

    pub async fn close(mut self) {
        drop(self.input);
        if timeout(Duration::from_secs(2), self.child.wait())
            .await
            .is_err()
        {
            let _ = self.child.kill().await;
        }
    }
}

fn extract_codex_reasoning(item: &Value) -> String {
    let mut parts = Vec::new();
    for key in ["summary", "content"] {
        if let Some(arr) = item.get(key).and_then(Value::as_array) {
            for entry in arr {
                if let Some(text) = entry.as_str().or_else(|| entry["text"].as_str()) {
                    let trimmed = text.trim();
                    if !trimmed.is_empty() {
                        parts.push(trimmed.to_owned());
                    }
                }
            }
        }
    }
    if parts.is_empty() {
        if let Some(text) = item["text"].as_str() {
            return text.trim().to_owned();
        }
    }
    parts.join("\n\n")
}
