import { useState } from "react";
import { useI18n } from "../../i18n";
import { api } from "../../lib/tauri";
import type { AgentEffortLevel, AgentModelInfoDto, AgentProviderStatusDto } from "../../types/ipc";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { M3LoadingIndicator } from "../ui/M3LoadingIndicator";
import { SelectField } from "../ui/SelectField";
import { SwitchControl } from "../ui/SwitchControl";
import type { AntigravityIntegrationCardProps } from "./AntigravityIntegrationCard";

export function CodexIntegrationCard({
  themeState, onUpdateSettings, onThemeStateChange,
}: AntigravityIntegrationCardProps) {
  const { t } = useI18n();
  const s = themeState.settings;
  const [status, setStatus] = useState<AgentProviderStatusDto>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [models, setModels] = useState<AgentModelInfoDto[]>([]);

  const refresh = async (
    action?: "install" | "reinstall" | "toggle",
    force = false,
  ) => {
    if (busy) return;
    setBusy(true);
    setError("");
    const forceProbe = force || action !== undefined;
    try {
      if (action === "install" || action === "reinstall") {
        const report = await api.agentsInstallIntegration("codex", action === "reinstall");
        if (!report.success) throw new Error(report.errors.join(" ") || t("settings.codex.failed"));
      }
      let enabled = s.codexEnabled;
      if (action === "toggle") {
        const next = await api.agentsSetCodexEnabled(!enabled);
        onThemeStateChange(next);
        enabled = next.settings.codexEnabled;
      }
      const [current] = await api.agentsGetStatus("codex", forceProbe);
      setStatus(current);
      setModels(
        enabled && current?.signedIn
          ? await api.agentsListModels("codex", forceProbe)
          : [],
      );
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  if (!s.allowMcpAccess) return null;
  return (
    <details className="agent-provider-accordion" onToggle={(e) => {
      if (e.currentTarget.open) void refresh();
    }}>
      <summary className="agent-provider-accordion__summary">
        <span className="agent-provider-accordion__title-wrap">
          <Icon name="terminal" size={18} />
          <span className="agent-provider-accordion__title">OpenAI Codex</span>
        </span>
        <span className="agent-provider-accordion__badges">
          <span className={`agent-provider-badge${s.codexEnabled ? " is-ok" : ""}`}>
            {t(s.codexEnabled ? "settings.antigravity.badgeOn" : "settings.antigravity.badgeOff")}
          </span>
          <Icon name="expand_more" className="agent-provider-accordion__chev" size={18} />
        </span>
      </summary>
      <div className="agent-provider-accordion__body">
        <div className="settings-actions-row">
          {busy ? <M3LoadingIndicator size="compact" label={t("settings.codex.checking")} /> :
            <span role="status">
              {status?.cliInstalled ? status.cliVersion : t("settings.codex.missing")}
              {status?.cliInstalled && (status.signedIn
                ? ` · ${t("settings.antigravity.authSignedIn")}`
                : <> · {t("settings.antigravity.signInInstruction")} <code>codex login</code></>)}
            </span>}
          <Button variant="outlined" size="sm" icon="refresh" disabled={busy} onClick={() => void refresh(undefined, true)}>
            {t("settings.antigravity.refresh")}
          </Button>
        </div>
        {error && <div role="alert" className="flags-danger-banner">{error}</div>}
        <SwitchControl label={t("settings.codex.enable")} description={t("settings.codex.privacy")}
          checked={s.codexEnabled} disabled={busy || (!s.codexEnabled && !status?.signedIn)}
          onChange={() => void refresh("toggle")} />
        {status?.cliInstalled && <>
          <p className="settings-card__subtitle">{t("settings.codex.bridge")}</p>
          {status.notes.map((note) => <span key={note} role="status">{note}</span>)}
          <div className="settings-actions-row">
            {status.mcpRegistered ? (
              <>
                <span role="status">{t("settings.codex.connected")}</span>
                <Button
                  variant="outlined"
                  size="sm"
                  icon="restart_alt"
                  disabled={busy}
                  onClick={() => void refresh("reinstall")}
                >
                  {t("settings.agents.forceReinstall")}
                </Button>
              </>
            ) : (
              <>
                <Button
                  variant="outlined"
                  size="sm"
                  icon="hub"
                  disabled={busy}
                  onClick={() => void refresh("install")}
                >
                  {t("settings.codex.connect")}
                </Button>
                <Button
                  variant="outlined"
                  size="sm"
                  icon="restart_alt"
                  disabled={busy}
                  onClick={() => void refresh("reinstall")}
                >
                  {t("settings.agents.forceReinstall")}
                </Button>
              </>
            )}
          </div>
        </>}
        {s.codexEnabled && <>
          <div className="codex-settings-fields">
            <SelectField
              label={t("settings.codex.model")}
              value={s.codexDefaultModel}
              disabled={busy}
              options={[
                { value: "", label: t("settings.antigravity.modelAuto") },
                ...(s.codexDefaultModel && !models.some((m) => m.id === s.codexDefaultModel)
                  ? [{ value: s.codexDefaultModel, label: s.codexDefaultModel }]
                  : []),
                ...models.map((m) => ({ value: m.id, label: m.displayName })),
              ]}
              onChange={(codexDefaultModel) => onUpdateSettings({ ...s, codexDefaultModel })}
            />
            <SelectField
              label={t("settings.antigravity.defaultEffortLabel")}
              value={s.codexDefaultEffort}
              disabled={busy}
              options={[
                { value: "low", label: t("settings.antigravity.effortLow") },
                { value: "medium", label: t("settings.antigravity.effortMedium") },
                { value: "high", label: t("settings.antigravity.effortHigh") },
                { value: "xhigh", label: t("settings.antigravity.effortXHigh") },
              ]}
              onChange={(val) =>
                onUpdateSettings({ ...s, codexDefaultEffort: val as AgentEffortLevel })
              }
            />
          </div>
          <p className="settings-card__subtitle">{t("settings.codex.context")}</p>
          <SwitchControl label={t("settings.antigravity.autoCompactLabel")}
            description={t("settings.antigravity.autoCompactDesc")} checked={s.codexAutoCompact}
            onChange={(codexAutoCompact) => onUpdateSettings({ ...s, codexAutoCompact })} />
          {s.codexAutoCompact && (
            <div className="settings-inline-select-row">
              <span className="settings-inline-select-row__label">
                {t("settings.antigravity.autoCompactThresholdLabel")}
              </span>
              <SelectField
                label={t("settings.antigravity.autoCompactThresholdLabel")}
                hideLabel
                width="compact"
                menuMinWidth={112}
                value={String(s.codexAutoCompactThreshold)}
                options={[75, 80, 85, 90].map((n) => ({
                  value: String(n),
                  label: `${n}%`,
                }))}
                onChange={(val) =>
                  onUpdateSettings({ ...s, codexAutoCompactThreshold: Number(val) })
                }
              />
            </div>
          )}
        </>}
      </div>
    </details>
  );
}
