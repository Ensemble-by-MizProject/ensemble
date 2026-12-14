import { useMemo } from "react";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { ModalDialog } from "../ui/ModalDialog";
import type { ApprovalDecision, PendingApprovalRequestDto } from "../../types/ipc";

export interface McpApprovalReviewModalProps {
  request: PendingApprovalRequestDto | null;
  submitting?: boolean;
  onClose: () => void;
  onDecision: (requestId: string, decision: ApprovalDecision) => void;
}

export function McpApprovalReviewModal({
  request,
  submitting = false,
  onClose,
  onDecision,
}: McpApprovalReviewModalProps) {
  const diffLines = useMemo(() => {
    if (!request?.diffPreview) return [];
    return request.diffPreview.split("\n");
  }, [request?.diffPreview]);

  if (!request) {
    return null;
  }

  const actorLabel =
    request.agentModel && request.agentModel !== "unknown" && request.agentModel !== request.agentName
      ? `${request.agentName} (${request.agentModel})`
      : request.agentName || "MCP Agent";

  const isDestructive = request.riskLevel === "destructive";

  return (
    <ModalDialog
      open={Boolean(request)}
      onClose={onClose}
      size="lg"
      icon={isDestructive ? "warning" : "shield_person"}
      title="Review Agent Action"
      subtitle={`${actorLabel} via ${request.transport === "streamable-http" ? "Local Streamable HTTP" : "Local OS IPC"}`}
      className="mcp-review-modal"
      footer={
        <div className="mcp-review-modal__footer">
          <Button
            variant="outlined"
            icon="close"
            className="m3-btn--elevated-outline"
            disabled={submitting}
            onClick={() => onDecision(request.requestId, "deny")}
          >
            Deny
          </Button>
          <div className="mcp-review-modal__allow-group">
            <Button
              variant="outlined"
              className="m3-btn--elevated-outline"
              disabled={submitting}
              onClick={() => onDecision(request.requestId, "allow-session")}
            >
              Always allow this session
            </Button>
            <Button
              variant="tonal"
              icon="schedule"
              disabled={submitting}
              onClick={() => onDecision(request.requestId, "allow-tool-10m")}
            >
              Allow this action for 10 min
            </Button>
            <Button
              variant="primary"
              icon="check"
              disabled={submitting}
              onClick={() => onDecision(request.requestId, "allow-once")}
            >
              Allow once
            </Button>
          </div>
        </div>
      }
    >
      <div className="mcp-review-modal__body">
        <div className="modal-meta-strip">
          <span className="modal-meta-chip">
            <Icon name="smart_toy" size={14} />
            <span>Client-reported agent: {actorLabel}</span>
          </span>
          <span className="modal-meta-chip" title="Server-assigned MCP session identifier">
            <Icon name="badge" size={14} />
            <span>Session: <code>{request.sessionId}</code></span>
          </span>
          <span className="modal-meta-chip">
            <Icon name="build" size={14} />
            <code>{request.toolName}</code>
          </span>
          {request.targetLabel && (
            <span className="modal-meta-chip">
              <Icon name="description" size={14} />
              <span className="modal-meta-chip__path">{request.targetLabel}</span>
            </span>
          )}
        </div>

        <div className="mcp-review-summary">
          <h3 className="mcp-review-summary__heading">{request.plainActionSummary}</h3>
          <p className="mcp-review-summary__impact">{request.impactSummary}</p>
        </div>

        {(request.hasUnsavedEdits || isDestructive) && (
          <div className="modal-alert is-warning" role="status">
            <Icon name="warning" size={18} />
            <div className="modal-alert__body">
              <p className="modal-alert__title">
                {isDestructive
                  ? "This action removes or overwrites existing project content"
                  : "Target chapter has unsaved edits in memory"}
              </p>
              <p className="modal-alert__desc">
                {isDestructive
                  ? "Ensemble saves a chapter snapshot or undo checkpoint before applying changes, so you can undo if needed."
                  : "Review the diff below to make sure it does not replace prose you have not saved yet."}
              </p>
            </div>
          </div>
        )}

        <div className="mcp-review-diff">
          <div className="mcp-review-diff__header">
            <span>Proposed change preview</span>
            <span className="mcp-review-diff__hint">10-minute allowance is fixed per tool in this session</span>
          </div>
          {diffLines.length > 0 ? (
            <pre className="mcp-review-diff__code" aria-label="Proposed change diff">
              {diffLines.map((line, i) => {
                const cls = line.startsWith("+")
                  ? "is-add"
                  : line.startsWith("-")
                    ? "is-del"
                    : line.startsWith("@@")
                      ? "is-hunk"
                      : "";
                return (
                  <span key={i} className={`mcp-review-diff__line ${cls}`}>
                    {line}
                    {"\n"}
                  </span>
                );
              })}
            </pre>
          ) : (
            <p className="mcp-review-diff__empty">No text diff available for this operation.</p>
          )}
        </div>

        <details className="mcp-review-details">
          <summary className="mcp-review-details__summary">
            <Icon name="code" size={15} />
            <span>Technical payload (JSON)</span>
          </summary>
          <pre className="mcp-review-details__json">
            <code>{request.rawParamsJson}</code>
          </pre>
        </details>
      </div>
    </ModalDialog>
  );
}
