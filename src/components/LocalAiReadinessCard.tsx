import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "../lib/tauri";
import type { LocalAiReadinessReportDto, LocalAiReadinessTier } from "../types/ipc";
import { Button } from "./ui/Button";
import { Icon } from "./ui/Icon";
import { M3LoadingIndicator } from "./ui/M3LoadingIndicator";

export interface LocalAiReadinessCardProps {
  active: boolean;
  onReportChange?: (report: LocalAiReadinessReportDto | null) => void;
}

function formatGiB(bytes: number | null | undefined): string {
  if (!bytes || bytes <= 0) return "0.0 GB";
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(1)} GB`;
}

function graphicsMemoryLabel({ hardware }: LocalAiReadinessReportDto): string {
  if (hardware.unifiedMemory) return "Shares system RAM";
  if (hardware.vramBytes && hardware.vramBytes > 0) {
    return `${formatGiB(hardware.vramBytes)} VRAM${hardware.vramEstimated ? " (est.)" : ""}`;
  }
  return hardware.gpuName ? "VRAM unknown" : "GPU not detected";
}

function tierToneClass(tier: LocalAiReadinessTier): string {
  switch (tier) {
    case "not_recommended":
      return "is-danger";
    case "limited":
      return "is-warning";
    case "moderate":
      return "is-moderate";
    case "strong":
    case "enthusiast":
      return "is-success";
    default:
      return "is-warning";
  }
}

export function LocalAiReadinessCard({
  active,
  onReportChange,
}: LocalAiReadinessCardProps) {
  const [report, setReport] = useState<LocalAiReadinessReportDto | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const loadedOnceRef = useRef(false);

  const checkHardware = useCallback(async () => {
    setLoading(true);
    setError("");
    try {
      const next = await api.getLocalAiReadiness();
      setReport(next);
      onReportChange?.(next);
    } catch (err) {
      const msg =
        err instanceof Error ? err.message : String(err || "Could not inspect system hardware.");
      setError(msg);
      onReportChange?.(null);
    } finally {
      setLoading(false);
    }
  }, [onReportChange]);

  useEffect(() => {
    if (!active || loadedOnceRef.current) return;
    loadedOnceRef.current = true;
    void checkHardware();
  }, [active, checkHardware]);

  const toneClass = report ? tierToneClass(report.tier) : "";

  return (
    <section className="ai-readiness" aria-label="Local AI hardware readiness estimator">
      <div className="ai-readiness__header">
        <div className="ai-readiness__title-group">
          <Icon name="memory" size={18} className="ai-readiness__icon" />
          <h3 className="ai-readiness__title">Local AI Hardware Readiness</h3>
        </div>
        <Button
          type="button"
          variant="outlined"
          size="sm"
          icon="refresh"
          disabled={loading}
          onClick={() => void checkHardware()}
        >
          {loading ? "Checking..." : "Re-check"}
        </Button>
      </div>

      {loading && !report ? (
        <div className="ai-readiness__loading" role="status" aria-live="polite">
          <M3LoadingIndicator
            size="compact"
            layout="row"
            label="Checking CPU, RAM, and GPU capability..."
          />
        </div>
      ) : error ? (
        <div className="ai-readiness__alert" role="alert">
          <div className="ai-readiness__alert-head">
            <Icon name="error" size={16} />
            <span>Hardware check failed</span>
          </div>
          <p className="ai-readiness__alert-desc">{error}</p>
          <Button
            type="button"
            variant="outlined"
            size="sm"
            icon="refresh"
            onClick={() => void checkHardware()}
          >
            Retry
          </Button>
        </div>
      ) : report ? (
        <>
          <div className="ai-readiness__score-row">
            <div className="ai-readiness__score-value">
              <strong>{report.score}</strong>
              <span>/ 100</span>
            </div>
            <span className={`ai-readiness__tier-pill ${toneClass}`}>{report.tierLabel}</span>
            <span className="ai-readiness__breakdown">
              RAM {report.breakdown.ramPoints}/35 · GPU{" "}
              {report.hardware.unifiedMemory && report.breakdown.gpuPoints === 0
                ? "shares RAM"
                : `${report.breakdown.gpuPoints}/45`} · CPU{" "}
              {report.breakdown.cpuPoints}/20
              {report.breakdown.freeRamPenalty > 0
                ? ` · Free RAM -${report.breakdown.freeRamPenalty}`
                : ""}
            </span>
          </div>

          <div
            className="ai-readiness__meter"
            role="meter"
            aria-label="Local AI hardware readiness score"
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={report.score}
          >
            <div
              className={`ai-readiness__meter-fill ${toneClass}`}
              style={{ width: `${Math.max(0, Math.min(100, report.score))}%` }}
            />
          </div>

          <p className="ai-readiness__summary">{report.summary}</p>

          <div className="ai-readiness__hw-grid">
            <div className="ai-readiness__hw-tile">
              <span className="ai-readiness__hw-label">Memory (RAM)</span>
              <span className="ai-readiness__hw-value">
                {report.hardware.totalRamBytes > 0
                  ? `${formatGiB(report.hardware.totalRamBytes)} total`
                  : "Unavailable"}
              </span>
              {report.hardware.availableRamBytes > 0 && (
                <span className="ai-readiness__hw-sub">
                  {formatGiB(report.hardware.availableRamBytes)} free now
                </span>
              )}
            </div>

            <div className="ai-readiness__hw-tile">
              <span className="ai-readiness__hw-label">Processor</span>
              <span className="ai-readiness__hw-value">{report.hardware.cpuBrand}</span>
              <span className="ai-readiness__hw-sub">
                {report.hardware.logicalThreads > 0
                  ? `${report.hardware.logicalThreads} threads · ${report.hardware.simdSupport}`
                  : report.hardware.simdSupport}
              </span>
            </div>

            <div className="ai-readiness__hw-tile">
              <span className="ai-readiness__hw-label">Graphics (GPU)</span>
              <span className="ai-readiness__hw-value">
                {report.hardware.gpuName || report.hardware.gpuVendor}
              </span>
              <span className="ai-readiness__hw-sub">{graphicsMemoryLabel(report)}</span>
            </div>
          </div>

          <div className="ai-readiness__guidance">
            <div className="ai-readiness__guidance-row">
              <span className="ai-readiness__hw-label">Recommended Models</span>
              <span className="ai-readiness__guidance-text">{report.recommendedModels}</span>
            </div>
            <div className="ai-readiness__guidance-row">
              <span className="ai-readiness__hw-label">Expected Speed</span>
              <span className="ai-readiness__guidance-text">{report.expectedSpeed}</span>
            </div>
          </div>

          {report.advisories.length > 0 && (
            <ul className="ai-readiness__advisories">
              {report.advisories.map((tip, idx) => (
                <li key={idx}>{tip}</li>
              ))}
            </ul>
          )}

          <div className="ai-readiness__footer">
            <span className="ai-readiness__footer-note">
              Estimate based on detected RAM, CPU, and VRAM. Actual speed depends on quantization, context length, and GPU drivers.
            </span>
            <Button
              type="button"
              variant="text"
              size="sm"
              icon="open_in_new"
              onClick={() => void api.openExternalReferenceUrl("https://canirun.ai/")}
            >
              Check on canirun.ai
            </Button>
          </div>
        </>
      ) : (
        <p className="ai-readiness__summary">
          Open this panel to estimate whether your hardware can run local GGUF models comfortably.
        </p>
      )}
    </section>
  );
}
