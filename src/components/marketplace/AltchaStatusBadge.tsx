import { Icon } from "../ui/Icon";

export type AltchaBadgeStatus = "ready" | "solving" | "verified" | "error";

export interface AltchaStatusBadgeProps {
  status: AltchaBadgeStatus;
  errorMessage?: string | null;
}

export function AltchaStatusBadge({ status, errorMessage }: AltchaStatusBadgeProps) {
  const icon =
    status === "solving"
      ? "hourglass_top"
      : status === "verified"
        ? "verified_user"
        : status === "error"
          ? "error"
          : "shield";

  const label =
    status === "solving"
      ? "Verifying..."
      : status === "verified"
        ? "Verified"
        : status === "error"
          ? errorMessage || "Verification failed"
          : "Bot protection active";

  return (
    <span
      className={`altcha-status-badge is-${status}`}
      role="status"
      aria-live="polite"
    >
      <Icon name={icon} size={14} />
      <span>{label}</span>
    </span>
  );
}
