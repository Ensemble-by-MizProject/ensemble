import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import type { ApprovalDecision, PendingApprovalRequestDto } from "../../types/ipc";

export interface McpApprovalBarProps {
  pendingApprovals: PendingApprovalRequestDto[];
  submitting?: boolean;
  onReview: (requestId: string) => void;
  onDecision: (requestId: string, decision: ApprovalDecision) => void;
}

export function McpApprovalBar({
  pendingApprovals,
  submitting = false,
  onReview,
  onDecision,
}: McpApprovalBarProps) {
  const current = pendingApprovals[0];
  if (!current) {
    return null;
  }

  const actorLabel =
    current.agentModel && current.agentModel !== "unknown" && current.agentModel !== current.agentName
      ? `${current.agentName} (${current.agentModel})`
      : current.agentName || "MCP Agent";

  const isDestructive = current.riskLevel === "destructive";

  return (
    <div
      className={`mcp-approval-bar${isDestructive ? " is-destructive" : ""}`}
      role="region"
      aria-label="Pending AI agent action"
      aria-live="polite"
    >
      <div className="mcp-approval-bar__lead">
        <Icon
          name={isDestructive ? "warning" : "shield_person"}
          size={18}
          className="mcp-approval-bar__icon"
        />
        <div className="mcp-approval-bar__copy">
          <div className="mcp-approval-bar__headline">
            <strong className="mcp-approval-bar__actor">Client-reported: {actorLabel}</strong>
            <span> is trying to </span>
            <span className="mcp-approval-bar__action">{current.plainActionSummary}</span>
          </div>
          <div className="mcp-approval-bar__meta">
            <span
              className="mcp-approval-bar__chip"
              title={`Server-assigned session ID: ${current.sessionId}`}
            >
              Session {current.sessionId.slice(0, 8)}
            </span>
            {current.targetLabel && <span className="mcp-approval-bar__chip">{current.targetLabel}</span>}
            {current.hasUnsavedEdits && (
              <span className="mcp-approval-bar__chip is-warning">Unsaved chapter edits in RAM</span>
            )}
            {pendingApprovals.length > 1 && (
              <span className="mcp-approval-bar__chip">
                1 of {pendingApprovals.length} pending
              </span>
            )}
          </div>
        </div>
      </div>

      <div className="mcp-approval-bar__actions">
        <Button
          variant="outlined"
          size="sm"
          icon="close"
          className="m3-btn--elevated-outline"
          disabled={submitting}
          onClick={() => onDecision(current.requestId, "deny")}
        >
          Deny
        </Button>
        <Button
          variant="primary"
          size="sm"
          icon="fact_check"
          disabled={submitting}
          onClick={() => onReview(current.requestId)}
        >
          Review
        </Button>
      </div>
    </div>
  );
}
