import { useCallback, useEffect, useRef, useState } from "react";
import { useI18n, type TranslationKey } from "../i18n";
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

function graphicsMemoryLabel(
  { hardware }: LocalAiReadinessReportDto,
  t: (key: TranslationKey, vars?: Record<string, string | number>) => string,
): string {
  if (hardware.unifiedMemory) return t("localAi.readiness.sharesRam");
  if (hardware.vramBytes && hardware.vramBytes > 0) {
    const size = formatGiB(hardware.vramBytes);
    return hardware.vramEstimated
      ? t("localAi.readiness.vramEst", { size })
      : t("localAi.readiness.vramExact", { size });
  }
  return hardware.gpuName
    ? t("localAi.readiness.vramUnknown")
    : t("localAi.readiness.gpuNotDetected");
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
  const { t } = useI18n();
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
        err instanceof Error
          ? err.message
          : String(err || t("localAi.readiness.errorFallback"));
      setError(msg);
      onReportChange?.(null);
    } finally {
      setLoading(false);
    }
  }, [onReportChange, t]);

  useEffect(() => {
    if (!active || loadedOnceRef.current) return;
    loadedOnceRef.current = true;
    void checkHardware();
  }, [active, checkHardware]);

  const toneClass = report ? tierToneClass(report.tier) : "";

  return (
    <section className="ai-readiness" aria-label={t("localAi.readiness.aria")}>
      <div className="ai-readiness__header">
        <div className="ai-readiness__title-group">
          <Icon name="memory" size={18} className="ai-readiness__icon" />
          <h3 className="ai-readiness__title">{t("localAi.readiness.title")}</h3>
        </div>
        <Button
          type="button"
          variant="outlined"
          size="sm"
          icon="refresh"
          disabled={loading}
          onClick={() => void checkHardware()}
        >
          {loading ? t("localAi.readiness.checking") : t("localAi.readiness.recheck")}
        </Button>
      </div>

      {loading && !report ? (
        <div className="ai-readiness__loading" role="status" aria-live="polite">
          <M3LoadingIndicator
            size="compact"
            layout="row"
            label={t("localAi.readiness.loadingLabel")}
          />
        </div>
      ) : error ? (
        <div className="ai-readiness__alert" role="alert">
          <div className="ai-readiness__alert-head">
            <Icon name="error" size={16} />
            <span>{t("localAi.readiness.failedTitle")}</span>
          </div>
          <p className="ai-readiness__alert-desc">{error}</p>
          <Button
            type="button"
            variant="outlined"
            size="sm"
            icon="refresh"
            onClick={() => void checkHardware()}
          >
            {t("localAi.readiness.retry")}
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
              {t("localAi.readiness.breakdownPrefix", {
                ram: report.breakdown.ramPoints,
                gpu:
                  report.hardware.unifiedMemory && report.breakdown.gpuPoints === 0
                    ? t("localAi.readiness.sharesRamShort")
                    : `${report.breakdown.gpuPoints}/45`,
                cpu: report.breakdown.cpuPoints,
              })}
              {report.breakdown.freeRamPenalty > 0
                ? ` · ${t("localAi.readiness.breakdownPenalty", { penalty: report.breakdown.freeRamPenalty })}`
                : ""}
            </span>
          </div>

          <div
            className="ai-readiness__meter"
            role="meter"
            aria-label={t("localAi.readiness.meterAria")}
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
              <span className="ai-readiness__hw-label">{t("localAi.readiness.ramLabel")}</span>
              <span className="ai-readiness__hw-value">
                {report.hardware.totalRamBytes > 0
                  ? t("localAi.readiness.ramTotal", { size: formatGiB(report.hardware.totalRamBytes) })
                  : t("localAi.readiness.unavailable")}
              </span>
              {report.hardware.availableRamBytes > 0 && (
                <span className="ai-readiness__hw-sub">
                  {t("localAi.readiness.ramFree", { size: formatGiB(report.hardware.availableRamBytes) })}
                </span>
              )}
            </div>

            <div className="ai-readiness__hw-tile">
              <span className="ai-readiness__hw-label">{t("localAi.readiness.cpuLabel")}</span>
              <span className="ai-readiness__hw-value">{report.hardware.cpuBrand}</span>
              <span className="ai-readiness__hw-sub">
                {report.hardware.logicalThreads > 0
                  ? t("localAi.readiness.cpuThreads", {
                      threads: report.hardware.logicalThreads,
                      simd: report.hardware.simdSupport,
                    })
                  : report.hardware.simdSupport}
              </span>
            </div>

            <div className="ai-readiness__hw-tile">
              <span className="ai-readiness__hw-label">{t("localAi.readiness.gpuLabel")}</span>
              <span className="ai-readiness__hw-value">
                {report.hardware.gpuName || report.hardware.gpuVendor}
              </span>
              <span className="ai-readiness__hw-sub">{graphicsMemoryLabel(report, t)}</span>
            </div>
          </div>

          <div className="ai-readiness__guidance">
            <div className="ai-readiness__guidance-row">
              <span className="ai-readiness__hw-label">{t("localAi.readiness.recommendedLabel")}</span>
              <span className="ai-readiness__guidance-text">{report.recommendedModels}</span>
            </div>
            <div className="ai-readiness__guidance-row">
              <span className="ai-readiness__hw-label">{t("localAi.readiness.expectedSpeedLabel")}</span>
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
              {t("localAi.readiness.footerNote")}
            </span>
            <Button
              type="button"
              variant="text"
              size="sm"
              icon="open_in_new"
              onClick={() => void api.openExternalReferenceUrl("https://canirun.ai/")}
            >
              {t("localAi.readiness.checkCanIRun")}
            </Button>
          </div>
        </>
      ) : (
        <p className="ai-readiness__summary">
          {t("localAi.readiness.idlePrompt")}
        </p>
      )}
    </section>
  );
}
