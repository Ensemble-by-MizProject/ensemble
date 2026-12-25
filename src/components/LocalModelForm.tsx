import { useEffect, useId, useState, type FormEvent } from "react";
import { api, copyToClipboard } from "../lib/tauri";
import type { LlamaReplyDto, LocalAiReadinessReportDto } from "../types/ipc";
import { LocalAiReadinessCard } from "./LocalAiReadinessCard";
import { Button } from "./ui/Button";
import { Icon } from "./ui/Icon";
import { M3LoadingIndicator } from "./ui/M3LoadingIndicator";
import { SwitchControl } from "./ui/SwitchControl";

const HARDWARE_ACK_KEY = "llama.hardwareDisclaimerAck";

export interface LocalModelFormProps {
  canShare: boolean;
  isOpen?: boolean;
}

export function LocalModelForm({ canShare, isOpen = true }: LocalModelFormProps) {
  const ackCheckboxId = useId();
  const [endpoint, setEndpoint] = useState(
    () => localStorage.getItem("llama.endpoint") || "http://127.0.0.1:8080/v1",
  );
  const [model, setModel] = useState(() => localStorage.getItem("llama.model") || "");
  const [prompt, setPrompt] = useState("");
  const [share, setShare] = useState(false);
  const [waiting, setWaiting] = useState(false);
  const [longWait, setLongWait] = useState(false);
  const [reply, setReply] = useState<LlamaReplyDto | null>(null);
  const [copiedReply, setCopiedReply] = useState(false);
  const [error, setError] = useState("");
  const [readiness, setReadiness] = useState<LocalAiReadinessReportDto | null>(null);
  const [disclaimerAccepted, setDisclaimerAccepted] = useState(
    () => localStorage.getItem(HARDWARE_ACK_KEY) === "1",
  );
  const [ackChecked, setAckChecked] = useState(false);

  useEffect(() => {
    if (!canShare) setShare(false);
  }, [canShare]);

  useEffect(() => {
    if (!waiting) return;
    const timer = window.setTimeout(() => setLongWait(true), 5000);
    return () => window.clearTimeout(timer);
  }, [waiting]);

  const handleAcceptDisclaimer = () => {
    setDisclaimerAccepted(true);
    localStorage.setItem(HARDWARE_ACK_KEY, "1");
  };

  const handleCopyReply = async () => {
    if (!reply) return;
    try {
      await copyToClipboard(reply.text);
      setCopiedReply(true);
      window.setTimeout(() => setCopiedReply(false), 1800);
    } catch {
      // Clipboard failure stays non-blocking
    }
  };

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (waiting || !disclaimerAccepted) return;
    setReply(null);
    setCopiedReply(false);
    if (!endpoint.trim() || !prompt.trim()) {
      setError("Enter a server URL and a prompt, then send again.");
      return;
    }
    setWaiting(true);
    setLongWait(false);
    setError("");
    try {
      const result = await api.askLlama(
        endpoint.trim(),
        model.trim(),
        prompt,
        canShare && share,
      );
      setReply(result);
      localStorage.setItem("llama.endpoint", endpoint.trim());
      localStorage.setItem("llama.model", model.trim());
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setWaiting(false);
    }
  }

  return (
    <form className="local-model" aria-labelledby="local-model-heading" onSubmit={submit}>
      <LocalAiReadinessCard active={isOpen} onReportChange={setReadiness} />

      {!disclaimerAccepted ? (
        <div className="local-model__disclaimer" role="note" aria-label="Local AI hardware disclaimer">
          <div className="local-model__disclaimer-head">
            <Icon name="warning" size={18} />
            <strong>Hardware Requirement Disclaimer</strong>
          </div>
          <p className="local-model__disclaimer-text">
            Running <code>llama.cpp</code> locally requires sufficient free RAM and ideally a dedicated
            GPU with VRAM. On lower-spec or CPU-only machines, responses can be very sluggish, heat up
            laptops and drain battery quickly, or stall your system if the chosen model is too large.
          </p>
          <label htmlFor={ackCheckboxId} className="local-model__ack">
            <input
              id={ackCheckboxId}
              type="checkbox"
              checked={ackChecked}
              onChange={(e) => setAckChecked(e.target.checked)}
            />
            <span>
              I understand local AI depends on my hardware and may run slowly or stall if a model
              exceeds my RAM/VRAM.
            </span>
          </label>
          <div className="settings-actions-row">
            <Button
              type="button"
              variant="primary"
              icon="check"
              disabled={!ackChecked}
              onClick={handleAcceptDisclaimer}
            >
              Enable llama.cpp Controls
            </Button>
          </div>
        </div>
      ) : (
        <>
          {readiness && readiness.score > 0 && readiness.score < 45 && (
            <div className="local-model__low-score-banner" role="note">
              <Icon name="warning" size={16} />
              <span>
                Hardware score is {readiness.score}/100: expect sluggish replies unless you use a
                small 1.5B to 3B Q4 model with a short context window.
              </span>
            </div>
          )}

          <div>
            <h2 className="settings-card__title" id="local-model-heading">
              Ask llama.cpp
            </h2>
            <p className="settings-card__subtitle">
              Start llama-server on localhost or 127.0.0.1. Check the program listening on that port
              before sharing text. A local proxy could forward it elsewhere.
            </p>
          </div>

          <div className="local-model__connection">
            <label htmlFor="llama-url">
              Server URL
              <input
                id="llama-url"
                type="url"
                required
                spellCheck={false}
                autoComplete="off"
                disabled={waiting}
                value={endpoint}
                onChange={(e) => {
                  setEndpoint(e.target.value);
                  setShare(false);
                }}
              />
            </label>
            <label htmlFor="llama-model">
              Model ID (optional)
              <input
                id="llama-model"
                type="text"
                maxLength={256}
                spellCheck={false}
                autoComplete="off"
                disabled={waiting}
                value={model}
                placeholder="Detect a single model"
                onChange={(e) => {
                  setModel(e.target.value);
                  setShare(false);
                }}
              />
            </label>
          </div>

          <label htmlFor="llama-prompt">
            Prompt
            <textarea
              id="llama-prompt"
              required
              rows={3}
              maxLength={4000}
              disabled={waiting}
              value={prompt}
              onChange={(e) => setPrompt(e.target.value)}
            />
          </label>

          <SwitchControl
            label="Include project details"
            description={
              canShare
                ? "Share the title, chapter count and word count through MCP. Chapter text stays out of the request."
                : "Open a project and enable MCP access to share the title, chapter count and word count."
            }
            disabled={!canShare || waiting}
            checked={canShare && share}
            onChange={setShare}
          />

          <div className="settings-actions-row">
            <Button type="submit" variant="primary" icon="send" disabled={waiting}>
              {error ? "Retry prompt" : "Send prompt"}
            </Button>
            <div role="status">
              {waiting &&
                (longWait ? (
                  "Still waiting for llama.cpp. A slow model can take up to two minutes."
                ) : (
                  <M3LoadingIndicator size="md" label="Waiting for llama.cpp to reply..." />
                ))}
            </div>
          </div>

          {error && (
            <div role="alert" className="settings-mcp-test-result is-error">
              {error}
            </div>
          )}

          {reply && (
            <div role="status" className="local-model__reply settings-mcp-test-result">
              <div className="local-model__reply-head">
                <strong>{reply.model}</strong>
                <div className="local-model__reply-actions">
                  <Button
                    type="button"
                    variant="outlined"
                    size="sm"
                    icon={copiedReply ? "check" : "content_copy"}
                    onClick={() => void handleCopyReply()}
                  >
                    {copiedReply ? "Copied" : "Copy Reply"}
                  </Button>
                  <Button
                    type="button"
                    variant="text"
                    size="sm"
                    icon="close"
                    onClick={() => {
                      setReply(null);
                      setCopiedReply(false);
                    }}
                  >
                    Clear
                  </Button>
                </div>
              </div>
              <p>{reply.text}</p>
            </div>
          )}
        </>
      )}
    </form>
  );
}
