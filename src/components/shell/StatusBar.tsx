import { useEffect, useState } from "react";
import { useI18n, type TranslationKey } from "../../i18n";
import type { McpAccessMode, McpStatusDto } from "../../types/ipc";
import { Button } from "../ui/Button";
import { ContextualPillPopover } from "../ui/ContextualPillPopover";
import { Icon } from "../ui/Icon";

function getAccessModeKey(mode: McpAccessMode): TranslationKey {
  switch (mode) {
    case "ask-before-write":
      return "mcpPopover.modeAsk";
    case "always-allow":
      return "mcpPopover.modeAlways";
    case "read-only":
      return "mcpPopover.modeReadOnly";
  }
}

function formatGrantCountdown(
  seconds: number | null,
  t: (key: TranslationKey, vars?: Record<string, string | number>) => string,
): string {
  if (seconds === null || seconds === undefined) return t("mcpPopover.grantSession");
  const clamped = Math.max(0, Math.floor(seconds));
  const mins = Math.floor(clamped / 60);
  const secs = clamped % 60;
  return t("mcpPopover.grantTimeLeft", {
    time: `${mins}:${secs.toString().padStart(2, "0")}`,
  });
}

export type SaveStatusKind = "saved" | "dirty" | "saving" | "error";

export interface StatusBarProps {
  chapterWords: number;
  totalWords: number;
  saveStatus: SaveStatusKind;
  saveStatusDetail?: string;
  cursorLine: number;
  cursorCol: number;
  activePluginCount: number;
  mcpStatus: McpStatusDto;
  onCopyMcpEndpoint: () => void;
  onToggleMcpServer: (enabled: boolean) => void;
  onRevokeMcpGrant: (grantId?: string) => void;
  onReviewPendingApproval: (requestId: string) => void;
  onOpenMcpSettings: () => void;
  onOpenPlugins?: () => void;
}

export function StatusBar({
  chapterWords,
  totalWords,
  saveStatus,
  saveStatusDetail,
  cursorLine,
  cursorCol,
  activePluginCount,
  mcpStatus,
  onCopyMcpEndpoint,
  onToggleMcpServer,
  onRevokeMcpGrant,
  onReviewPendingApproval,
  onOpenMcpSettings,
  onOpenPlugins,
}: StatusBarProps) {
  const { t } = useI18n();
  const [elapsedSinceStatus, setElapsedSinceStatus] = useState(0);

  useEffect(() => {
    setElapsedSinceStatus(0);
    if (mcpStatus.activeGrants.length === 0) return;
    const timer = window.setInterval(() => {
      setElapsedSinceStatus((prev) => prev + 1);
    }, 1000);
    return () => window.clearInterval(timer);
  }, [mcpStatus]);
  const saveIcon =
    saveStatus === "saved"
      ? "check_circle"
      : saveStatus === "saving"
        ? "sync"
        : saveStatus === "error"
          ? "error"
          : "edit";

  const saveLabel =
    saveStatus === "saved"
      ? t("status.saved")
      : saveStatus === "saving"
        ? t("status.saving")
        : saveStatus === "error"
          ? saveStatusDetail || t("status.saveFailed")
          : t("status.dirty");

  const mcpEnabled = mcpStatus.running && mcpStatus.allowMcpAccess;
  const pendingCount = mcpStatus.pendingApprovals.length;
  const mcpLabel = !mcpEnabled
    ? t("status.mcpOff")
    : pendingCount > 0
      ? t("status.mcpPending", { count: pendingCount })
      : mcpStatus.httpEnabled
        ? t("status.mcpIpcPort", { port: mcpStatus.port })
        : t("status.mcpLocalIpc");
  const mcpStatusText = mcpEnabled
    ? `${t(getAccessModeKey(mcpStatus.accessMode))} · ${mcpStatus.httpEnabled ? mcpStatus.endpoint : mcpStatus.ipcPath || t("mcpPopover.localOsIpc")}`
    : mcpStatus.running
      ? t("mcpPopover.offInSettings")
      : t("mcpPopover.serverStopped");
  const mcpStatusSubtext = mcpEnabled
    ? mcpStatus.connectedClients > 0
      ? t(
          mcpStatus.connectedClients === 1
            ? "mcpPopover.clientSessionSingular"
            : "mcpPopover.clientSessionPlural",
          { count: mcpStatus.connectedClients },
        )
      : t("mcpPopover.noClients")
    : t("mcpPopover.enableHint");

  return (
    <footer className="statusbar">
      <div className="statusbar__left">
        <span className="statusbar__metric">
          {t("status.chapterShort")} {chapterWords.toLocaleString()} {chapterWords === 1 ? t("status.wordSingular") : t("status.wordPlural")}
        </span>
        <span className="statusbar__sep" aria-hidden="true" />
        <span className="statusbar__metric">
          {t("status.totalShort")} {totalWords.toLocaleString()} {totalWords === 1 ? t("status.wordSingular") : t("status.wordPlural")}
        </span>
        <span className="statusbar__sep" aria-hidden="true" />
        <span className={`statusbar__save is-${saveStatus}`}>
          <Icon name={saveIcon} size={14} />
          <span>{saveLabel}</span>
        </span>
      </div>

      <div className="statusbar__right">
        <span className="statusbar__cursor">
          {t("status.cursorPos", { line: cursorLine, col: cursorCol })}
        </span>
        <span className="statusbar__sep" aria-hidden="true" />
        {onOpenPlugins ? (
          <button type="button" className="statusbar__plugin-btn" onClick={onOpenPlugins}>
            <Icon name="extension" size={14} />
            <span>
              {activePluginCount} {activePluginCount === 1 ? t("status.pluginSingular") : t("status.pluginPlural")}
            </span>
          </button>
        ) : (
          <span className="statusbar__metric">
            <Icon name="extension" size={14} />
            <span>
              {activePluginCount} {activePluginCount === 1 ? t("status.pluginSingular") : t("status.pluginPlural")}
            </span>
          </span>
        )}
        <span className="statusbar__sep" aria-hidden="true" />
        <ContextualPillPopover
          compact
          placement="top"
          align="right"
          icon="hub"
          label={mcpLabel}
          statusTone={!mcpEnabled ? "neutral" : pendingCount > 0 ? "warning" : "success"}
          title={t("mcpPopover.title")}
          statusIcon={!mcpEnabled ? "hub" : pendingCount > 0 ? "warning" : "check_circle"}
          statusText={mcpStatusText}
          statusSubtext={mcpStatusSubtext}
          ariaLabel={t("mcpPopover.ariaLabel", { status: mcpLabel })}
          actions={[
            ...(pendingCount > 0
              ? [
                  {
                    id: "review-pending-mcp",
                    label: t("mcpPopover.reviewPending", { count: pendingCount }),
                    icon: "fact_check",
                    onSelect: () => onReviewPendingApproval(mcpStatus.pendingApprovals[0].requestId),
                  },
                ]
              : []),
            {
              id: "copy-mcp-endpoint",
              label: mcpStatus.httpEnabled ? t("mcpPopover.copyHttp") : t("mcpPopover.copyIpc"),
              icon: "content_copy",
              onSelect: onCopyMcpEndpoint,
            },
            {
              id: "toggle-mcp-server",
              label: mcpEnabled ? t("mcpPopover.disableAccess") : t("mcpPopover.enableAccess"),
              icon: mcpEnabled ? "stop_circle" : "play_circle",
              onSelect: () => onToggleMcpServer(!mcpEnabled),
            },
            {
              id: "open-mcp-settings",
              label: t("mcpPopover.aiSettings"),
              icon: "tune",
              onSelect: onOpenMcpSettings,
            },
          ]}
          footer={
            mcpStatus.activeGrants.length > 0 ? (
              <div className="mcp-grants-list">
                <div className="mcp-grants-list__heading">
                  <span>{t("mcpPopover.activeGrants", { count: mcpStatus.activeGrants.length })}</span>
                </div>
                {mcpStatus.activeGrants.map((grant) => {
                  const remaining =
                    grant.remainingSeconds !== null
                      ? Math.max(0, grant.remainingSeconds - elapsedSinceStatus)
                      : null;
                  return (
                    <div key={grant.id} className="mcp-grants-list__item">
                      <div className="mcp-grants-list__info">
                        <span className="mcp-grants-list__label">{grant.plainLabel}</span>
                        <span className="mcp-grants-list__ttl">
                          {grant.agentName} · {formatGrantCountdown(remaining, t)}
                        </span>
                      </div>
                      <Button
                        variant="outlined"
                        size="sm"
                        className="m3-btn--elevated-outline"
                        onClick={() => onRevokeMcpGrant(grant.id)}
                      >
                        {t("common.revoke")}
                      </Button>
                    </div>
                  );
                })}
                {mcpStatus.activeGrants.length > 1 && (
                  <Button
                    variant="outlined"
                    size="sm"
                    icon="block"
                    className="m3-btn--elevated-outline mcp-grants-list__revoke-all"
                    onClick={() => onRevokeMcpGrant()}
                  >
                    {t("mcpPopover.revokeAllGrants")}
                  </Button>
                )}
              </div>
            ) : undefined
          }
        />
      </div>
    </footer>
  );
}
