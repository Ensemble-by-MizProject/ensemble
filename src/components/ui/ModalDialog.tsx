import { useEffect, useId, useRef, type ReactNode } from "react";
import { useI18n } from "../../i18n";
import { Button } from "./Button";
import { Icon } from "./Icon";

export interface ModalDialogProps {
  open: boolean;
  onClose: () => void;
  title: string;
  subtitle?: string;
  icon?: string;
  size?: "sm" | "md" | "lg" | "xl";
  closeOnBackdrop?: boolean;
  headerActions?: ReactNode;
  footer?: ReactNode;
  children: ReactNode;
  className?: string;
  protectedModal?: boolean;
  asPage?: boolean;
}

const FOCUSABLE_SELECTOR = [
  "a[href]",
  "button:not(:disabled)",
  "input:not(:disabled)",
  "select:not(:disabled)",
  "textarea:not(:disabled)",
  '[tabindex]:not([tabindex="-1"])',
].join(", ");

export function ModalDialog({
  open,
  onClose,
  title,
  subtitle,
  icon,
  size = "md",
  closeOnBackdrop = true,
  headerActions,
  footer,
  children,
  className = "",
  protectedModal = false,
  asPage = false,
}: ModalDialogProps) {
  const { t } = useI18n();
  const titleId = useId();
  const subtitleId = useId();
  const dialogRef = useRef<HTMLDivElement>(null);
  const previousFocusRef = useRef<HTMLElement | null>(null);

  useEffect(() => {
    if (!open) return;

    previousFocusRef.current = document.activeElement as HTMLElement | null;

    const frame = requestAnimationFrame(() => {
      const focusables = dialogRef.current?.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR);
      if (focusables && focusables.length > 0) {
        focusables[0].focus();
      } else {
        dialogRef.current?.focus();
      }
    });

    const handleKeyDown = (event: KeyboardEvent) => {
      if (asPage && (event.defaultPrevented || document.querySelector('[aria-modal="true"], [role="menu"]'))) return;
      if (event.key === "Escape") {
        event.preventDefault();
        onClose();
        return;
      }

      if (!asPage && event.key === "Tab" && dialogRef.current) {
        const focusables = Array.from(
          dialogRef.current.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR),
        ).filter((el) => el.offsetParent !== null || el === document.activeElement);

        if (focusables.length === 0) {
          event.preventDefault();
          dialogRef.current.focus();
          return;
        }

        const first = focusables[0];
        const last = focusables[focusables.length - 1];
        if (event.shiftKey && document.activeElement === first) {
          event.preventDefault();
          last.focus();
        } else if (!event.shiftKey && document.activeElement === last) {
          event.preventDefault();
          first.focus();
        }
      }
    };

    document.addEventListener("keydown", handleKeyDown);
    return () => {
      cancelAnimationFrame(frame);
      document.removeEventListener("keydown", handleKeyDown);
      if (previousFocusRef.current && typeof previousFocusRef.current.focus === "function") {
        previousFocusRef.current.focus();
      }
    };
  }, [open, onClose, asPage]);

  if (!open) return null;

  return (
    <div
      className={asPage ? "workspace-page" : "modal-backdrop"}
      onMouseDown={(event) => {
        if (!asPage && closeOnBackdrop && event.target === event.currentTarget) {
          onClose();
        }
      }}
    >
      <div
        ref={dialogRef}
        role={asPage ? "region" : protectedModal ? "alertdialog" : "dialog"}
        aria-modal={asPage ? undefined : true}
        aria-labelledby={titleId}
        aria-describedby={subtitle ? subtitleId : undefined}
        data-protected-modal={protectedModal ? "true" : undefined}
        tabIndex={-1}
        className={`modal-dialog modal-dialog--${size}${className ? ` ${className}` : ""}`}
      >
        <div className="modal-dialog__header">
          <div className="modal-dialog__title-group">
            {icon && <Icon name={icon} size={20} className="modal-dialog__icon" />}
            <div>
              <h2 id={titleId} className="modal-dialog__title">
                {title}
              </h2>
              {subtitle && (
                <p id={subtitleId} className="modal-dialog__subtitle">
                  {subtitle}
                </p>
              )}
            </div>
          </div>
          <div className="modal-dialog__header-actions">
            {headerActions}
            {!asPage && <Button
              variant="icon"
              size="sm"
              icon="close"
              aria-label={t("ui.closeTitle", { title })}
              onClick={onClose}
            />}
          </div>
        </div>

        <div className="modal-dialog__body">{children}</div>

        {footer && <div className="modal-dialog__footer">{footer}</div>}
      </div>
    </div>
  );
}
