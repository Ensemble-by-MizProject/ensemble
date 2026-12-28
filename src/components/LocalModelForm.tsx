import { useEffect, useId, useState, type FormEvent } from "react";
import { useI18n } from "../i18n";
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
  const { t } = useI18n();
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
      setError(t("localAi.form.validationError"));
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
        <div className="local-model__disclaimer" role="note" aria-label={t("localAi.form.disclaimerAria")}>
          <div className="local-model__disclaimer-head">
            <Icon name="warning" size={18} />
            <strong>{t("localAi.form.disclaimerTitle")}</strong>
          </div>
          <p className="local-model__disclaimer-text">
            {t("localAi.form.disclaimerBefore")} <code>llama.cpp</code>{" "}
            {t("localAi.form.disclaimerAfter")}
          </p>
          <label htmlFor={ackCheckboxId} className="local-model__ack">
            <input
              id={ackCheckboxId}
              type="checkbox"
              checked={ackChecked}
              onChange={(e) => setAckChecked(e.target.checked)}
            />
            <span>{t("localAi.form.disclaimerAck")}</span>
          </label>
          <div className="settings-actions-row">
            <Button
              type="button"
              variant="primary"
              icon="check"
              disabled={!ackChecked}
              onClick={handleAcceptDisclaimer}
            >
              {t("localAi.form.enableBtn")}
            </Button>
          </div>
        </div>
      ) : (
        <>
          {readiness && readiness.score > 0 && readiness.score < 45 && (
            <div className="local-model__low-score-banner" role="note">
              <Icon name="warning" size={16} />
              <span>
                {t("localAi.form.lowScoreWarning", { score: readiness.score })}
              </span>
            </div>
          )}

          <div>
            <h2 className="settings-card__title" id="local-model-heading">
              {t("localAi.form.heading")}
            </h2>
            <p className="settings-card__subtitle">
              {t("localAi.form.subtitle")}
            </p>
          </div>

          <div className="local-model__connection">
            <label htmlFor="llama-url">
              {t("localAi.form.serverUrlLabel")}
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
              {t("localAi.form.modelIdLabel")}
              <input
                id="llama-model"
                type="text"
                maxLength={256}
                spellCheck={false}
                autoComplete="off"
                disabled={waiting}
                value={model}
                placeholder={t("localAi.form.modelIdPlaceholder")}
                onChange={(e) => {
                  setModel(e.target.value);
                  setShare(false);
                }}
              />
            </label>
          </div>

          <label htmlFor="llama-prompt">
            {t("localAi.form.promptLabel")}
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
            label={t("localAi.form.shareLabel")}
            description={
              canShare
                ? t("localAi.form.shareDescEnabled")
                : t("localAi.form.shareDescDisabled")
            }
            disabled={!canShare || waiting}
            checked={canShare && share}
            onChange={setShare}
          />

          <div className="settings-actions-row">
            <Button type="submit" variant="primary" icon="send" disabled={waiting}>
              {error ? t("localAi.form.retryPrompt") : t("localAi.form.sendPrompt")}
            </Button>
            <div role="status">
              {waiting &&
                (longWait ? (
                  t("localAi.form.waitingLong")
                ) : (
                  <M3LoadingIndicator size="md" label={t("localAi.form.waitingShort")} />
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
                    {copiedReply ? t("localAi.form.copied") : t("localAi.form.copyReply")}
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
                    {t("localAi.form.clear")}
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
