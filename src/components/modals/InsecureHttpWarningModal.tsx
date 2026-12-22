import { useEffect, useId, useState } from "react";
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
      icon="gpp_bad"
      title={step === 1 ? "Warning: Unencrypted HTTP Traffic" : "Final Warning: Unsafe Network Override"}
      subtitle={`Step ${step} of 2: ${flagLabel}`}
      className="http-warning-modal"
      footer={
        <div className="http-warning-modal__footer">
          <Button variant="outlined" className="m3-btn--elevated-outline" onClick={onCancel}>
            Cancel (Keep OFF)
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
                ? `Continue to Final Warning (${secondsLeft}s)`
                : "Continue to Final Warning"}
            </Button>
          ) : (
            <Button
              variant="primary"
              className="m3-btn--danger"
              icon="warning"
              disabled={secondsLeft > 0 || !riskAccepted}
              onClick={handleFinalConfirm}
            >
              {secondsLeft > 0 ? `Enable Unencrypted HTTP (${secondsLeft}s)` : "Enable Unencrypted HTTP"}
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
                ? "Enabling unencrypted http:// traffic is a bad idea"
                : "Second and final warning: only enable this if you understand exactly what you are doing"}
            </p>
            <p className="http-warning-modal__step-desc">
              {step === 1
                ? "Requests and pages sent over plain HTTP travel in plaintext with no TLS encryption or server identity verification. Anyone on the same Wi-Fi network, router, or ISP path can read or modify the traffic, which can risk your accounts, drafts, and device."
                : "Allowing unencrypted HTTP can expose your traffic and put your device and data at risk. Proceed only for a trusted local test server or known legacy endpoint."}
            </p>
          </div>
        </div>

        <div className="http-warning-modal__scope">
          <span className="http-warning-modal__scope-label">Target override</span>
          <strong className="http-warning-modal__scope-title">{flagLabel}</strong>
          <p className="http-warning-modal__scope-desc">{flagScopeDescription}</p>
        </div>

        <div className="http-warning-modal__timer" aria-live="polite">
          <div className="http-warning-modal__timer-head">
            <span className="http-warning-modal__timer-label">
              {secondsLeft > 0
                ? `Review warning (${secondsLeft}s remaining)`
                : "Countdown complete"}
            </span>
            <span className="http-warning-modal__timer-step">Step {step} of 2</span>
          </div>
          <div
            className="http-warning-modal__progress-track"
            role="progressbar"
            aria-valuemin={0}
            aria-valuemax={COUNTDOWN_SECONDS}
            aria-valuenow={elapsedSeconds}
            aria-label={`Warning review countdown, step ${step} of 2`}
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
              I understand this is a bad idea, I know what I am doing, and I accept the risk to my device.
            </span>
          </label>
        )}
      </div>
    </ModalDialog>
  );
}
