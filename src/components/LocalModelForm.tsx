import { useEffect, useState, type FormEvent } from "react";
import { api } from "../lib/tauri";
import type { LlamaReplyDto } from "../types/ipc";
import { Button } from "./ui/Button";
import { M3LoadingIndicator } from "./ui/M3LoadingIndicator";
import { SwitchControl } from "./ui/SwitchControl";

export function LocalModelForm({ canShare }: { canShare: boolean }) {
  const [endpoint, setEndpoint] = useState(() => localStorage.getItem("llama.endpoint") || "http://127.0.0.1:8080/v1");
  const [model, setModel] = useState(() => localStorage.getItem("llama.model") || "");
  const [prompt, setPrompt] = useState("");
  const [share, setShare] = useState(false);
  const [waiting, setWaiting] = useState(false);
  const [longWait, setLongWait] = useState(false);
  const [reply, setReply] = useState<LlamaReplyDto | null>(null);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!canShare) setShare(false);
  }, [canShare]);

  useEffect(() => {
    if (!waiting) return;
    const timer = window.setTimeout(() => setLongWait(true), 5000);
    return () => window.clearTimeout(timer);
  }, [waiting]);

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (waiting) return;
    setReply(null);
    if (!endpoint.trim() || !prompt.trim()) {
      setError("Enter a server URL and a prompt, then send again.");
      return;
    }
    setWaiting(true);
    setLongWait(false);
    setError("");
    try {
      const result = await api.askLlama(endpoint.trim(), model.trim(), prompt, canShare && share);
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
    <form className="settings-card local-model" aria-labelledby="local-model-heading" onSubmit={submit}>
      <div>
        <h2 className="settings-card__title" id="local-model-heading">Ask llama.cpp</h2>
        <p className="settings-card__subtitle">
          Start llama-server on localhost or 127.0.0.1. Check the program listening on that port
          before sharing text. A local proxy could forward it elsewhere.
        </p>
      </div>
      <div className="local-model__connection">
        <label htmlFor="llama-url">Server URL
          <input id="llama-url" type="url" required spellCheck={false} autoComplete="off"
            disabled={waiting} value={endpoint} onChange={(e) => {
              setEndpoint(e.target.value);
              setShare(false);
            }} />
        </label>
        <label htmlFor="llama-model">Model ID (optional)
          <input id="llama-model" type="text" maxLength={256} spellCheck={false} autoComplete="off"
            disabled={waiting} value={model} placeholder="Detect a single model"
            onChange={(e) => {
              setModel(e.target.value);
              setShare(false);
            }} />
        </label>
      </div>
      <label htmlFor="llama-prompt">Prompt
        <textarea id="llama-prompt" required rows={3} maxLength={4000} disabled={waiting}
          value={prompt} onChange={(e) => setPrompt(e.target.value)} />
      </label>
      <SwitchControl
        label="Include project details"
        description={canShare
          ? "Share the title, chapter count and word count through MCP. Chapter text stays out of the request."
          : "Open a project and enable MCP access below to share the title, chapter count and word count."}
        disabled={!canShare || waiting}
        checked={canShare && share}
        onChange={setShare}
      />
      <div className="settings-actions-row">
        <Button type="submit" variant="primary" icon="send" disabled={waiting}>
          {error ? "Retry prompt" : "Send prompt"}
        </Button>
        <div role="status">
          {waiting && (longWait
            ? "Still waiting for llama.cpp. A slow model can take up to two minutes."
            : <M3LoadingIndicator size="md" label="Waiting for llama.cpp to reply…" />)}
        </div>
      </div>
      {error && <div role="alert" className="settings-mcp-test-result is-error">{error}</div>}
      {reply && (
        <div role="status" className="local-model__reply settings-mcp-test-result">
          <strong>{reply.model}</strong>
          <p>{reply.text}</p>
        </div>
      )}
    </form>
  );
}
