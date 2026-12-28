import { useEffect, useState } from "react";
import { useI18n } from "../../i18n";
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
  const { t } = useI18n();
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
      protectedModal
      icon="warning"
      title={t("mcpWarn.modalTitle")}
      subtitle={t("mcpWarn.modalSubtitle")}
      className="mcp-warning-modal"
      footer={
        <div className="mcp-warning-modal__footer">
          <Button
            variant="outlined"
            className="m3-btn--elevated-outline"
            disabled={submitting}
            onClick={onCancel}
          >
            {t("mcpWarn.keepOff")}
          </Button>
          <Button
            variant="primary"
            icon="check"
            disabled={!acknowledged || submitting}
            onClick={onConfirmEnable}
          >
            {submitting ? t("mcpWarn.enabling") : t("mcpWarn.enable")}
          </Button>
        </div>
      }
    >
      <div className="mcp-warning-modal__body">
        <div className="modal-alert is-warning" role="note">
          <Icon name="warning" size={18} />
          <div className="modal-alert__body">
            <p className="modal-alert__title">{t("mcpWarn.alertTitle")}</p>
            <p className="modal-alert__desc">
              {t("mcpWarn.alertDesc")}
            </p>
          </div>
        </div>

        <ul className="mcp-warning-modal__list">
          <li>
            <strong>{t("mcpWarn.point1Title")}</strong> {t("mcpWarn.point1Body")}
          </li>
          <li>
            <strong>{t("mcpWarn.point2Title")}</strong> {t("mcpWarn.point2Body")}
          </li>
          <li>
            <strong>{t("mcpWarn.point3Title")}</strong> {t("mcpWarn.point3BodyBefore")}
            <strong>{t("mcpWarn.point3BodyStrong")}</strong>
            {t("mcpWarn.point3BodyAfter")}
          </li>
          <li>
            <strong>{t("mcpWarn.point4Title")}</strong> {t("mcpWarn.point4Body")}
          </li>
          <li>
            <strong>{t("mcpWarn.point5Title")}</strong> {t("mcpWarn.point5Body")}
          </li>
          <li>
            <strong>{t("mcpWarn.point6Title")}</strong> {t("mcpWarn.point6Body")}
          </li>
          <li>
            <strong>{t("mcpWarn.point7Title")}</strong> {t("mcpWarn.point7BodyBefore")}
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
            </a>
            {t("mcpWarn.point7BodyAfter")}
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
            {t("mcpWarn.ackLabel")}
          </span>
        </label>
      </div>
    </ModalDialog>
  );
}
