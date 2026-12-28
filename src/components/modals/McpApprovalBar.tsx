import { useI18n } from "../../i18n";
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
  const { t } = useI18n();
  const current = pendingApprovals[0];
  if (!current) {
    return null;
  }

  const actorLabel =
    current.agentModel && current.agentModel !== "unknown" && current.agentModel !== current.agentName
      ? `${current.agentName} (${current.agentModel})`
      : current.agentName || t("mcpBar.defaultAgent");

  const isDestructive = current.riskLevel === "destructive";

  return (
    <div
      className={`mcp-approval-bar${isDestructive ? " is-destructive" : ""}`}
      role="region"
      aria-label={t("mcpBar.regionAria")}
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
            <strong className="mcp-approval-bar__actor">
              {t("mcpBar.clientReported", { actor: actorLabel })}
            </strong>
            <span>{t("mcpBar.isTryingTo")}</span>
            <span className="mcp-approval-bar__action">{current.plainActionSummary}</span>
          </div>
          <div className="mcp-approval-bar__meta">
            <span
              className="mcp-approval-bar__chip"
              title={t("mcpBar.sessionTitle", { id: current.sessionId })}
            >
              {t("mcpBar.sessionChip", { id: current.sessionId.slice(0, 8) })}
            </span>
            {current.targetLabel && <span className="mcp-approval-bar__chip">{current.targetLabel}</span>}
            {current.hasUnsavedEdits && (
              <span className="mcp-approval-bar__chip is-warning">{t("mcpBar.unsavedChip")}</span>
            )}
            {pendingApprovals.length > 1 && (
              <span className="mcp-approval-bar__chip">
                {t("mcpBar.pendingCount", { total: pendingApprovals.length })}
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
          {t("mcpBar.deny")}
        </Button>
        <Button
          variant="primary"
          size="sm"
          icon="fact_check"
          disabled={submitting}
          onClick={() => onReview(current.requestId)}
        >
          {t("mcpBar.review")}
        </Button>
      </div>
    </div>
  );
}
