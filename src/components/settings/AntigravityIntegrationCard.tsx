import { useCallback, useEffect, useId, useState } from "react";
import { useI18n } from "../../i18n";
import { api, copyToClipboard } from "../../lib/tauri";
import type {
  AgentExecutionMode,
  AgentModelInfoDto,
  AgentProviderStatusDto,
  AgentUsageReportDto,
  AppSettingsDto,
  IntegrationInstallReportDto,
  ThemeStateDto,
} from "../../types/ipc";
import { AgentModelPicker } from "../editor/AgentModelPicker";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { M3LoadingIndicator } from "../ui/M3LoadingIndicator";
import { SelectField } from "../ui/SelectField";
import { SwitchControl } from "../ui/SwitchControl";

export interface AntigravityIntegrationCardProps {
  themeState: ThemeStateDto;
  onUpdateSettings: (next: AppSettingsDto) => void;
  onThemeStateChange: (next: ThemeStateDto) => void;
}

export function AntigravityIntegrationCard({
  themeState,
  onUpdateSettings,
  onThemeStateChange,
}: AntigravityIntegrationCardProps) {
  const { t } = useI18n();
  const chromeInputId = useId();
  const s = themeState.settings;
  const masterEnabled = s.allowMcpAccess;

  const [expanded, setExpanded] = useState(false);
  const [status, setStatus] = useState<AgentProviderStatusDto | null>(null);
  const [models, setModels] = useState<AgentModelInfoDto[]>([]);
  const [usage, setUsage] = useState<AgentUsageReportDto | null>(null);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState<"toggle" | "install" | "usage" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [installReport, setInstallReport] = useState<IntegrationInstallReportDto | null>(null);
  const [copiedLogin, setCopiedLogin] = useState(false);
  const [chromiumDraft, setChromiumDraft] = useState(s.antigravityChromiumPath ?? "");

  useEffect(() => {
    setChromiumDraft(s.antigravityChromiumPath ?? "");
  }, [s.antigravityChromiumPath]);

  const refreshAll = useCallback(async (force = false) => {
    if (!masterEnabled) return;
    setLoading(true);
    setError(null);
    try {
      const list = await api.agentsGetStatus("antigravity", force);
      const agy = list.find((item) => item.providerId === "antigravity") ?? null;
      setStatus(agy);
      if (agy?.cliInstalled) {
        const [mList, uReport] = await Promise.all([
          api.agentsListModels("antigravity", force).catch(() => []),
          api.agentsGetUsage("antigravity", force).catch(() => null),
        ]);
        setModels(mList);
        setUsage(uReport);
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, [masterEnabled]);

  useEffect(() => {
    void refreshAll(false);
  }, [refreshAll]);

  const handleToggleEnabled = async (nextEnabled: boolean) => {
    setBusy("toggle");
    setError(null);
    try {
      const updated = await api.agentsSetAntigravityEnabled(nextEnabled);
      onThemeStateChange(updated);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(null);
    }
  };

  const handleConnect = async (force = false) => {
    setBusy("install");
    setError(null);
    setInstallReport(null);
    try {
      const report = await api.agentsInstallIntegration("antigravity", force);
      setInstallReport(report);
      await refreshAll(true);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(null);
    }
  };

  const handleRefreshUsage = async () => {
    setBusy("usage");
    try {
      const report = await api.agentsGetUsage("antigravity", true);
      setUsage(report);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(null);
    }
  };

  const handleCopyLogin = async () => {
    try {
      await copyToClipboard("agy login");
      setCopiedLogin(true);
      window.setTimeout(() => setCopiedLogin(false), 1800);
    } catch {
      // Non-blocking clipboard notice
    }
  };

  if (!masterEnabled) {
    return null;
  }

  const cliReady = Boolean(status?.cliInstalled);
  const fullPowerActive = s.antigravityExecutionMode === "full-power";
  const chromiumMissing = status ? !status.chromiumStatus.configured : false;
  const minQuota = usage?.available ? usage.minRemainingPercent : null;

  return (
    <details
      className="agent-provider-accordion"
      open={expanded}
      onToggle={({ currentTarget }) => setExpanded(currentTarget.open)}
    >
      <summary className="agent-provider-accordion__summary">
        <div className="agent-provider-accordion__title-wrap">
          <Icon name="hub" size={18} />
          <span className="agent-provider-accordion__title">
            {t("settings.antigravity.heading")}
          </span>
        </div>
        <div className="agent-provider-accordion__badges">
          <span
            className={`agent-provider-badge${s.antigravityEnabled ? " is-ok" : ""}`}
          >
            {s.antigravityEnabled
              ? t("settings.antigravity.badgeOn")
              : t("settings.antigravity.badgeOff")}
          </span>
          {status?.cliInstalled && (
            <span className="agent-provider-badge">
              {`agy ${status.cliVersion || "ok"}`}
            </span>
          )}
          {status && (
            <span className={`agent-provider-badge${status.signedIn ? " is-ok" : " is-warn"}`}>
              {status.signedIn
                ? t("settings.antigravity.authSignedInShort")
                : t("settings.antigravity.authSignedOutShort")}
            </span>
          )}
          {minQuota !== null && minQuota !== undefined && (
            <span className="agent-provider-badge">{`${minQuota}%`}</span>
          )}
          <Icon name="expand_more" size={20} className="agent-provider-accordion__chev" />
        </div>
      </summary>

      <div className="agent-provider-accordion__body">
        <div className="settings-card__header">
          <p className="settings-card__subtitle">
            {t("settings.antigravity.subtitle")}
          </p>
          <Button
            variant="outlined"
            size="sm"
            icon="refresh"
            disabled={loading || busy !== null}
            onClick={() => void refreshAll(true)}
          >
            {t("settings.antigravity.refresh")}
          </Button>
        </div>

        {loading && !status ? (
          <div className="settings-inline-loading" role="status">
            <M3LoadingIndicator size="compact" label={t("settings.antigravity.loading")} />
            <span>{t("settings.antigravity.loading")}</span>
          </div>
        ) : (
          <>
            <div className="modal-meta-strip">
              <span className="modal-meta-chip">
                <Icon name={cliReady ? "check_circle" : "error"} size={14} />
                <span>
                  {cliReady
                    ? t("settings.antigravity.cliFound", {
                        version: status?.cliVersion || "detected",
                      })
                    : t("settings.antigravity.cliMissing")}
                </span>
              </span>
              <span className="modal-meta-chip">
                <Icon name={status?.signedIn ? "verified_user" : "person_off"} size={14} />
                <span>
                  {status?.signedIn
                    ? t("settings.antigravity.authSignedIn")
                    : t("settings.antigravity.authSignedOut")}
                </span>
              </span>
              <span className="modal-meta-chip">
                <Icon name={status?.integrationInstalled ? "extension" : "extension_off"} size={14} />
                <span>
                  {status?.integrationInstalled
                    ? t("settings.antigravity.pluginConnected", {
                        count: status.syncedSkillCount,
                      })
                    : t("settings.antigravity.pluginNotConnected")}
                </span>
              </span>
            </div>

            <div className="settings-switch-list">
              <SwitchControl
                label={t("settings.antigravity.enableLabel")}
                description={
                  cliReady
                    ? t("settings.antigravity.enableDesc")
                    : t("settings.antigravity.enableRequiresCli")
                }
                checked={s.antigravityEnabled}
                disabled={!cliReady || busy !== null}
                onChange={(checked) => void handleToggleEnabled(checked)}
              />
              <SwitchControl
                label={t("settings.antigravity.showThoughtsLabel")}
                description={t("settings.antigravity.showThoughtsDesc")}
                checked={Boolean(s.antigravityShowThoughts)}
                disabled={busy !== null}
                onChange={(checked) =>
                  onUpdateSettings({
                    ...s,
                    antigravityShowThoughts: checked,
                  })
                }
              />
              <SwitchControl
                label={t("settings.antigravity.autoCompactLabel")}
                description={t("settings.antigravity.autoCompactDesc")}
                checked={s.antigravityAutoCompact ?? true}
                disabled={busy !== null}
                onChange={(checked) =>
                  onUpdateSettings({
                    ...s,
                    antigravityAutoCompact: checked,
                  })
                }
              />
            </div>

            {(s.antigravityAutoCompact ?? true) && (
              <div className="settings-inline-select-row">
                <span className="settings-inline-select-row__label">
                  {t("settings.antigravity.autoCompactThresholdLabel")}
                </span>
                <SelectField
                  label={t("settings.antigravity.autoCompactThresholdLabel")}
                  hideLabel
                  width="compact"
                  menuMinWidth={112}
                  value={String(s.antigravityAutoCompactThreshold ?? 85)}
                  options={[75, 80, 85, 90].map((n) => ({
                    value: String(n),
                    label: `${n}%`,
                  }))}
                  onChange={(val) =>
                    onUpdateSettings({
                      ...s,
                      antigravityAutoCompactThreshold: Number(val),
                    })
                  }
                />
              </div>
            )}

            {!status?.signedIn && cliReady && (
              <div className="settings-note-banner" role="note">
                <Icon name="terminal" size={16} />
                <span>
                  {t("settings.antigravity.signInInstruction")}{" "}
                  <code>agy login</code>
                </span>
                <Button
                  variant="outlined"
                  size="sm"
                  icon={copiedLogin ? "check" : "content_copy"}
                  onClick={() => void handleCopyLogin()}
                >
                  {copiedLogin ? t("settings.mcp.copied") : t("settings.antigravity.copyCmd")}
                </Button>
              </div>
            )}

            {error && (
              <div className="flags-danger-banner" role="alert">
                <Icon name="error" size={16} />
                <span>{error}</span>
              </div>
            )}

            <div className="settings-actions-row">
              <Button
                variant="primary"
                size="sm"
                icon="hub"
                disabled={!cliReady || busy !== null}
                onClick={() => void handleConnect(false)}
              >
                {busy === "install"
                  ? t("settings.antigravity.connecting")
                  : t("settings.antigravity.connectBtn")}
              </Button>
              {(status?.integrationInstalled || status?.pluginInstalled || status?.mcpRegistered) && (
                <Button
                  variant="outlined"
                  size="sm"
                  icon="restart_alt"
                  disabled={!cliReady || busy !== null}
                  onClick={() => void handleConnect(true)}
                >
                  {t("settings.agents.forceReinstall")}
                </Button>
              )}
              <Button
                variant="outlined"
                size="sm"
                icon="data_usage"
                disabled={!cliReady || busy !== null}
                onClick={() => void handleRefreshUsage()}
              >
                {t("settings.antigravity.refreshUsage")}
              </Button>
            </div>

            {installReport && (
              <div
                className={installReport.success ? "settings-note-banner" : "flags-danger-banner"}
                role={installReport.success ? "status" : "alert"}
              >
                <Icon name={installReport.success ? "check_circle" : "error"} size={16} />
                <span>
                  {installReport.success
                    ? t("settings.antigravity.installSuccess", {
                        bundled: installReport.bundledSkillsSynced,
                        community: installReport.communitySkillsSynced,
                      })
                    : installReport.errors.join(" ")}
                </span>
              </div>
            )}

            {usage && (
              <div className="agent-quota-box" role="region" aria-label={t("settings.antigravity.usageHeading")}>
                <div className="agent-quota-box__head">
                  <strong>{t("settings.antigravity.usageHeading")}</strong>
                  <span className="settings-card__subtitle">
                    {t("settings.antigravity.cloudOnlyNote")}
                  </span>
                </div>
                {usage.available && usage.groups.length > 0 ? (
                  <div className="agent-quota-groups">
                    {usage.groups.map((grp) => (
                      <div key={grp.name} className="agent-quota-group">
                        <span className="agent-quota-group__name">{grp.name}</span>
                        {grp.buckets.map((bucket) => (
                          <div key={bucket.id || bucket.name} className="agent-quota-row">
                            <div className="agent-quota-row__meta">
                              <span>{bucket.name}</span>
                              <strong>{bucket.remainingPercent}%</strong>
                            </div>
                            <div className="agent-quota-bar" aria-hidden="true">
                              <span
                                className="agent-quota-bar__fill"
                                style={{ width: `${Math.min(100, Math.max(0, bucket.remainingPercent))}%` }}
                              />
                            </div>
                          </div>
                        ))}
                      </div>
                    ))}
                  </div>
                ) : (
                  <p className="settings-card__subtitle">
                    {usage.error || t("settings.antigravity.usageUnavailable")}
                  </p>
                )}
              </div>
            )}

            <fieldset
              className="settings-radio-group"
              role="radiogroup"
              aria-label={t("settings.antigravity.modeHeading")}
            >
              <legend className="settings-radio-group__legend">
                {t("settings.antigravity.modeHeading")}
              </legend>
              {(
                [
                  {
                    value: "safe-mode" as AgentExecutionMode,
                    title: t("settings.antigravity.modeSafeTitle"),
                    desc: t("settings.antigravity.modeSafeDesc"),
                  },
                  {
                    value: "full-power" as AgentExecutionMode,
                    title: t("settings.antigravity.modeFullTitle"),
                    desc: t("settings.antigravity.modeFullDesc"),
                  },
                ] as const
              ).map((opt) => {
                const selected =
                  s.antigravityExecutionMode === opt.value ||
                  (opt.value === "safe-mode" &&
                    (s.antigravityExecutionMode as string) === "safe-studio");
                return (
                  <label
                    key={opt.value}
                    className={`settings-radio-option${selected ? " is-selected" : ""}`}
                  >
                    <input
                      type="radio"
                      name="antigravity-exec-mode"
                      value={opt.value}
                      checked={selected}
                      onChange={() =>
                        onUpdateSettings({
                          ...s,
                          antigravityExecutionMode: opt.value,
                        })
                      }
                    />
                    <span className="settings-radio-option__text">
                      <span className="settings-radio-option__title">{opt.title}</span>
                      <span className="settings-radio-option__desc">{opt.desc}</span>
                    </span>
                  </label>
                );
              })}
            </fieldset>

            {fullPowerActive && chromiumMissing && (
              <div className="flags-warning-banner" role="alert">
                <Icon name="warning" size={18} />
                <span>{status?.chromiumStatus.setupGuidance}</span>
              </div>
            )}

            <AgentModelPicker
              label={t("settings.antigravity.defaultModelLabel")}
              value={s.antigravityDefaultModel || ""}
              models={models}
              align="left"
              onRefresh={() => void refreshAll(true)}
              onViewUsage={() => void handleRefreshUsage()}
              onChange={(val) =>
                onUpdateSettings({ ...s, antigravityDefaultModel: val })
              }
            />

            <div className="form-field">
              <label htmlFor={chromeInputId} className="form-field__label">
                {t("settings.antigravity.chromiumPathLabel")}
              </label>
              <div className="settings-size-row">
                <input
                  id={chromeInputId}
                  type="text"
                  className="form-input"
                  style={{ flex: 1, minWidth: 200 }}
                  placeholder={t("settings.antigravity.chromiumPathPlaceholder")}
                  value={chromiumDraft}
                  onChange={(e) => setChromiumDraft(e.target.value)}
                />
                <Button
                  variant="outlined"
                  size="sm"
                  onClick={() => {
                    onUpdateSettings({
                      ...s,
                      antigravityChromiumPath: chromiumDraft.trim(),
                    });
                    void refreshAll(true);
                  }}
                >
                  {t("settings.antigravity.saveChromiumPath")}
                </Button>
              </div>
              <p className="form-field__helper">
                {status?.chromiumStatus.configured
                  ? t("settings.antigravity.chromiumDetected", {
                      source:
                        status.chromiumStatus.detectedBinary ||
                        status.chromiumStatus.configuredSource ||
                        "configured",
                    })
                  : t("settings.antigravity.chromiumMissingHint")}
              </p>
            </div>
          </>
        )}
      </div>
    </details>
  );
}
