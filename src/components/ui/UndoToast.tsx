import { useI18n } from "../../i18n";
import { Button } from "./Button";
import { Icon } from "./Icon";

export interface UndoToastProps {
  visible: boolean;
  message: string;
  icon?: string;
  tone?: "info" | "success" | "warning" | "danger";
  undoLabel?: string;
  onUndo?: () => void;
  onDismiss: () => void;
  className?: string;
}

const DEFAULT_ICON_BY_TONE: Record<NonNullable<UndoToastProps["tone"]>, string> = {
  info: "info",
  success: "check_circle",
  warning: "warning",
  danger: "error",
};

export function UndoToast({
  visible,
  message,
  icon,
  tone = "info",
  undoLabel,
  onUndo,
  onDismiss,
  className = "",
}: UndoToastProps) {
  const { t } = useI18n();
  if (!visible) return null;

  return (
    <div
      className={`undo-toast undo-toast--${tone}${className ? ` ${className}` : ""}`}
      role="status"
      aria-live="polite"
    >
      <Icon
        name={icon ?? DEFAULT_ICON_BY_TONE[tone]}
        size={18}
        className={`undo-toast__icon is-${tone}`}
      />
      <span className="undo-toast__message">{message}</span>
      <div className="undo-toast__actions">
        {onUndo && (
          <Button variant="tonal" size="sm" onClick={onUndo}>
            {undoLabel ?? t("ui.undo")}
          </Button>
        )}
        <Button
          variant="icon"
          size="sm"
          icon="close"
          aria-label={t("ui.dismissNotification")}
          onClick={onDismiss}
        />
      </div>
    </div>
  );
}
