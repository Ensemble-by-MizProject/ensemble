import { useI18n } from "../../i18n";
import { Button } from "./Button";
import { Icon } from "./Icon";
import { M3LoadingIndicator } from "./M3LoadingIndicator";

export interface EmptyStateCardProps {
  icon?: string;
  title: string;
  description: string;
  actionLabel?: string;
  actionIcon?: string;
  onAction?: () => void;
  secondaryLabel?: string;
  onSecondary?: () => void;
  compact?: boolean;
  className?: string;
}

export function EmptyStateCard({
  icon = "inbox",
  title,
  description,
  actionLabel,
  actionIcon,
  onAction,
  secondaryLabel,
  onSecondary,
  compact = false,
  className = "",
}: EmptyStateCardProps) {
  return (
    <div className={`state-card state-card--empty${compact ? " is-compact" : ""}${className ? ` ${className}` : ""}`}>
      <div className="state-card__icon-wrap">
        <Icon name={icon} size={compact ? 22 : 28} className="state-card__icon" />
      </div>
      <div className="state-card__content">
        <h3 className="state-card__title">{title}</h3>
        <p className="state-card__description">{description}</p>
      </div>
      {(actionLabel || secondaryLabel) && (
        <div className="state-card__actions">
          {actionLabel && onAction && (
            <Button variant="primary" size={compact ? "sm" : "md"} icon={actionIcon} onClick={onAction}>
              {actionLabel}
            </Button>
          )}
          {secondaryLabel && onSecondary && (
            <Button variant="outlined" size={compact ? "sm" : "md"} onClick={onSecondary}>
              {secondaryLabel}
            </Button>
          )}
        </div>
      )}
    </div>
  );
}

export interface LoadingStateCardProps {
  title: string;
  detail?: string;
  compact?: boolean;
  className?: string;
}

export function LoadingStateCard({
  title,
  detail,
  compact = false,
  className = "",
}: LoadingStateCardProps) {
  return (
    <div
      className={`state-card state-card--loading${compact ? " is-compact" : ""}${className ? ` ${className}` : ""}`}
      role="status"
      aria-live="polite"
    >
      <M3LoadingIndicator size={compact ? "md" : "lg"} contained layout="column" label={title} />
      {detail && <p className="state-card__description">{detail}</p>}
    </div>
  );
}

export interface ErrorStateCardProps {
  title: string;
  cause: string;
  retryLabel?: string;
  onRetry?: () => void;
  secondaryLabel?: string;
  onSecondary?: () => void;
  compact?: boolean;
  className?: string;
}

export function ErrorStateCard({
  title,
  cause,
  retryLabel,
  onRetry,
  secondaryLabel,
  onSecondary,
  compact = false,
  className = "",
}: ErrorStateCardProps) {
  const { t } = useI18n();
  const resolvedRetryLabel = retryLabel ?? t("common.retry");
  return (
    <div
      className={`state-card state-card--error${compact ? " is-compact" : ""}${className ? ` ${className}` : ""}`}
      role="alert"
    >
      <div className="state-card__icon-wrap is-error">
        <Icon name="error" size={compact ? 22 : 28} className="state-card__icon is-error" />
      </div>
      <div className="state-card__content">
        <h3 className="state-card__title">{title}</h3>
        <p className="state-card__description">{cause}</p>
      </div>
      {(onRetry || (secondaryLabel && onSecondary)) && (
        <div className="state-card__actions">
          {onRetry && (
            <Button variant="tonal" size={compact ? "sm" : "md"} icon="refresh" onClick={onRetry}>
              {resolvedRetryLabel}
            </Button>
          )}
          {secondaryLabel && onSecondary && (
            <Button variant="outlined" size={compact ? "sm" : "md"} onClick={onSecondary}>
              {secondaryLabel}
            </Button>
          )}
        </div>
      )}
    </div>
  );
}
