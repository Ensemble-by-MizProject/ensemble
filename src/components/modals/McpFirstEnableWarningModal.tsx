import { useEffect, useState } from "react";
import { api } from "../../lib/tauri";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { ModalDialog } from "../ui/ModalDialog";

export interface McpFirstEnableWarningModalProps {
  open: boolean;
  submitting?: boolean;
  onCancel: () => void;
  onConfirmEnable: () => void;
}

export function McpFirstEnableWarningModal({
  open,
  submitting = false,
  onCancel,
  onConfirmEnable,
}: McpFirstEnableWarningModalProps) {
  const [acknowledged, setAcknowledged] = useState(false);

  useEffect(() => {
    if (!open) {
      setAcknowledged(false);
    }
  }, [open]);

  return (
    <ModalDialog
      open={open}
      onClose={onCancel}
      size="md"
      icon="warning"
      title="Before Enabling AI & MCP Access"
      subtitle="Review these safety cautions before connecting external AI tools to your stories"
      className="mcp-warning-modal"
      footer={
        <div className="mcp-warning-modal__footer">
          <Button
            variant="outlined"
            className="m3-btn--elevated-outline"
            disabled={submitting}
            onClick={onCancel}
          >
            Keep MCP Off
          </Button>
          <Button
            variant="primary"
            icon="check"
            disabled={!acknowledged || submitting}
            onClick={onConfirmEnable}
          >
            {submitting ? "Enabling..." : "Enable MCP Access"}
          </Button>
        </div>
      }
    >
      <div className="mcp-warning-modal__body">
        <div className="modal-alert is-warning" role="note">
          <Icon name="warning" size={18} />
          <div className="modal-alert__body">
            <p className="modal-alert__title">Important cautions for AI-assisted fanfiction</p>
            <p className="modal-alert__desc">
              MCP lets local or cloud AI assistants inspect and propose edits to your open Ensemble workspace. Review these points before turning it on:
            </p>
          </div>
        </div>

        <ul className="mcp-warning-modal__list">
          <li>
            <strong>Fandom &amp; reader reception:</strong> Some readers dislike AI-assisted fanfiction. Be mindful of community norms and tag honestly where expected.
          </li>
          <li>
            <strong>Your discretion &amp; provider ToS:</strong> Ensemble connects via documented local MCP rules, so any bans, strikes, or ToS enforcement by external AI providers are your own responsibility and not Ensemble&apos;s fault.
          </li>
          <li>
            <strong>Avoid sending extreme material to cloud models:</strong> Do not submit dark, explicit, or restricted content to hosted cloud providers; connect an <strong>offline local AI model</strong> instead.
          </li>
          <li>
            <strong>Avoid &ldquo;free&rdquo; hosted AI models:</strong> Do not rely on free cloud tiers for your drafts, as providers may collect and train on your stories and Ensemble cannot prevent or recover that data.
          </li>
          <li>
            <strong>Run abliterated models locally only:</strong> Abliterated local models (via Ollama, LM Studio, or llama.cpp) follow direction with fewer refusals. Never connect to cloud &ldquo;abliterated&rdquo; providers, which can be scams or remote hijack attempts, and verify model files come from trusted sources to avoid malicious agents stealing keys or private data.
          </li>
          <li>
            <strong>No liability for data loss or breaches:</strong> Ensemble only exposes a local MCP controller for your chosen model. You are solely responsible for securing your LLM and protecting any data processed through MCP.
          </li>
          <li>
            <strong>Check your hardware first for Local AI:</strong> Please make sure that your computer hardware can run a Local AI model before enabling MCP access, as it may cause your computer to crash or freeze. We recommend{" "}
            <a
              href="https://canirun.ai/"
              target="_blank"
              rel="noopener noreferrer"
              onClick={(event) => {
                event.preventDefault();
                void api.openExternalReferenceUrl("https://canirun.ai/");
              }}
            >
              canirun.ai
            </a>{" "}
            to check if your hardware can run a Local AI model.
          </li>
        </ul>

        <label className="mcp-warning-modal__ack">
          <input
            type="checkbox"
            checked={acknowledged}
            disabled={submitting}
            onChange={(event) => setAcknowledged(event.target.checked)}
          />
          <span>
            I understand these risks and agree to enable MCP access at my own discretion.
          </span>
        </label>
      </div>
    </ModalDialog>
  );
}
