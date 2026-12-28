import { useMemo } from "react";
import { useI18n } from "../../i18n";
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
  const { t } = useI18n();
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
      : request.agentName || t("mcpReview.defaultAgent");

  const isDestructive = request.riskLevel === "destructive";
  const transportLabel =
    request.transport === "streamable-http"
      ? t("mcpReview.transportHttp")
      : t("mcpReview.transportIpc");

  return (
    <ModalDialog
      open={Boolean(request)}
      onClose={onClose}
      size="lg"
      protectedModal
      icon={isDestructive ? "warning" : "shield_person"}
      title={t("mcpReview.modalTitle")}
      subtitle={t("mcpReview.subtitle", { actor: actorLabel, transport: transportLabel })}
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
            {t("mcpReview.deny")}
          </Button>
          <div className="mcp-review-modal__allow-group">
            <Button
              variant="outlined"
              className="m3-btn--elevated-outline"
              disabled={submitting}
              onClick={() => onDecision(request.requestId, "allow-session")}
            >
              {t("mcpReview.allowSession")}
            </Button>
            <Button
              variant="tonal"
              icon="schedule"
              disabled={submitting}
              onClick={() => onDecision(request.requestId, "allow-tool-10m")}
            >
              {t("mcpReview.allow10m")}
            </Button>
            <Button
              variant="primary"
              icon="check"
              disabled={submitting}
              onClick={() => onDecision(request.requestId, "allow-once")}
            >
              {t("mcpReview.allowOnce")}
            </Button>
          </div>
        </div>
      }
    >
      <div className="mcp-review-modal__body">
        <div className="modal-meta-strip">
          <span className="modal-meta-chip" title={t("mcpReview.sessionIdTitle")}>
            <Icon name="badge" size={14} />
            <span>{t("mcpReview.sessionIdLabel")} <code>{request.sessionId}</code></span>
          </span>
          <span className="modal-meta-chip">
            <Icon name="smart_toy" size={14} />
            <span>{t("mcpReview.clientReported", { actor: actorLabel })}</span>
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
                  ? t("mcpReview.destructiveTitle")
                  : t("mcpReview.unsavedTitle")}
              </p>
              <p className="modal-alert__desc">
                {isDestructive
                  ? t("mcpReview.destructiveDesc")
                  : t("mcpReview.unsavedDesc")}
              </p>
            </div>
          </div>
        )}

        <div className="mcp-review-diff">
          <div className="mcp-review-diff__header">
            <span>{t("mcpReview.diffHeader")}</span>
            <span className="mcp-review-diff__hint">{t("mcpReview.diffHint")}</span>
          </div>
          {diffLines.length > 0 ? (
            <pre className="mcp-review-diff__code" aria-label={t("mcpReview.diffAria")}>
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
            <p className="mcp-review-diff__empty">{t("mcpReview.diffEmpty")}</p>
          )}
        </div>

        <details className="mcp-review-details">
          <summary className="mcp-review-details__summary">
            <Icon name="code" size={15} />
            <span>{t("mcpReview.jsonSummary")}</span>
          </summary>
          <pre className="mcp-review-details__json">
            <code>{request.rawParamsJson}</code>
          </pre>
        </details>
      </div>
    </ModalDialog>
  );
}
