import { useEffect, useId, useState } from "react";
import { useI18n } from "../../i18n";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { ModalDialog } from "../ui/ModalDialog";

export interface InsecureHttpWarningModalProps {
  open: boolean;
  flagLabel: string;
  flagScopeDescription: string;
  onCancel: () => void;
  onConfirm: () => void;
}

const COUNTDOWN_SECONDS = 5;

export function InsecureHttpWarningModal({
  open,
  flagLabel,
  flagScopeDescription,
  onCancel,
  onConfirm,
}: InsecureHttpWarningModalProps) {
  const { t } = useI18n();
  const ackCheckboxId = useId();
  const [step, setStep] = useState<1 | 2>(1);
  const [secondsLeft, setSecondsLeft] = useState(COUNTDOWN_SECONDS);
  const [riskAccepted, setRiskAccepted] = useState(false);

  // Reset confirmation flow every time the modal opens
  useEffect(() => {
    if (!open) return;
    setStep(1);
    setSecondsLeft(COUNTDOWN_SECONDS);
    setRiskAccepted(false);
  }, [open]);

  // Run a fresh 5-second countdown for each warning step
  useEffect(() => {
    if (!open) return;
    setSecondsLeft(COUNTDOWN_SECONDS);
    const timer = window.setInterval(() => {
      setSecondsLeft((prev) => {
        if (prev <= 1) {
          window.clearInterval(timer);
          return 0;
        }
        return prev - 1;
      });
    }, 1000);
    return () => window.clearInterval(timer);
  }, [open, step]);

  const elapsedSeconds = COUNTDOWN_SECONDS - secondsLeft;
  const progressPercent = Math.min(100, Math.max(0, (elapsedSeconds / COUNTDOWN_SECONDS) * 100));

  const handleContinueToFinal = () => {
    if (secondsLeft > 0) return;
    setRiskAccepted(false);
    setStep(2);
  };

  const handleFinalConfirm = () => {
    if (secondsLeft > 0 || !riskAccepted) return;
    onConfirm();
  };

  return (
    <ModalDialog
      open={open}
      onClose={onCancel}
      closeOnBackdrop={false}
      size="md"
      protectedModal
      icon="gpp_bad"
      title={step === 1 ? t("httpWarn.step1Title") : t("httpWarn.step2Title")}
      subtitle={t("httpWarn.subtitle", { step, flagLabel })}
      className="http-warning-modal"
      footer={
        <div className="http-warning-modal__footer">
          <Button variant="outlined" className="m3-btn--elevated-outline" onClick={onCancel}>
            {t("httpWarn.cancelKeepOff")}
          </Button>
          {step === 1 ? (
            <Button
              variant="primary"
              className="m3-btn--danger"
              icon="arrow_forward"
              iconPosition="right"
              disabled={secondsLeft > 0}
              onClick={handleContinueToFinal}
            >
              {secondsLeft > 0
                ? t("httpWarn.continueCountdown", { seconds: secondsLeft })
                : t("httpWarn.continueBtn")}
            </Button>
          ) : (
            <Button
              variant="primary"
              className="m3-btn--danger"
              icon="warning"
              disabled={secondsLeft > 0 || !riskAccepted}
              onClick={handleFinalConfirm}
            >
              {secondsLeft > 0
                ? t("httpWarn.enableCountdown", { seconds: secondsLeft })
                : t("httpWarn.enableBtn")}
            </Button>
          )}
        </div>
      }
    >
      <div className="http-warning-modal__body">
        <div className="http-warning-modal__step-banner" role="alert">
          <Icon name={step === 1 ? "warning" : "dangerous"} size={20} filled />
          <div className="http-warning-modal__step-copy">
            <p className="http-warning-modal__step-title">
              {step === 1
                ? t("httpWarn.banner1Title")
                : t("httpWarn.banner2Title")}
            </p>
            <p className="http-warning-modal__step-desc">
              {step === 1
                ? t("httpWarn.banner1Desc")
                : t("httpWarn.banner2Desc")}
            </p>
          </div>
        </div>

        <div className="http-warning-modal__scope">
          <span className="http-warning-modal__scope-label">{t("httpWarn.targetOverride")}</span>
          <strong className="http-warning-modal__scope-title">{flagLabel}</strong>
          <p className="http-warning-modal__scope-desc">{flagScopeDescription}</p>
        </div>

        <div className="http-warning-modal__timer" aria-live="polite">
          <div className="http-warning-modal__timer-head">
            <span className="http-warning-modal__timer-label">
              {secondsLeft > 0
                ? t("httpWarn.timerRunning", { seconds: secondsLeft })
                : t("httpWarn.timerDone")}
            </span>
            <span className="http-warning-modal__timer-step">
              {t("httpWarn.stepBadge", { step })}
            </span>
          </div>
          <div
            className="http-warning-modal__progress-track"
            role="progressbar"
            aria-valuemin={0}
            aria-valuemax={COUNTDOWN_SECONDS}
            aria-valuenow={elapsedSeconds}
            aria-label={t("httpWarn.timerAria", { step })}
          >
            <div
              className="http-warning-modal__progress-fill"
              style={{ width: `${progressPercent}%` }}
            />
          </div>
        </div>

        {step === 2 && (
          <label htmlFor={ackCheckboxId} className="http-warning-modal__ack">
            <input
              id={ackCheckboxId}
              type="checkbox"
              checked={riskAccepted}
              onChange={(event) => setRiskAccepted(event.target.checked)}
            />
            <span>
              {t("httpWarn.ackLabel")}
            </span>
          </label>
        )}
      </div>
    </ModalDialog>
  );
}
