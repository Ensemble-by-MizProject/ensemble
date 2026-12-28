import { useId, useState } from "react";
import { useI18n } from "../../i18n";
import type { ContextDiagnosticsDto, PeerQuotaBoardDto } from "../../types/ipc";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { M3LoadingIndicator } from "../ui/M3LoadingIndicator";
import { ModalDialog } from "../ui/ModalDialog";

export interface AgentContextModalProps {
  open: boolean;
  diagnostics: ContextDiagnosticsDto | null;
  quotaBoard: PeerQuotaBoardDto | null;
  loading?: boolean;
  compacting?: boolean;
  error?: string | null;
  onClose: () => void;
  onRefresh: () => void;
  onCompact: (focus?: string) => void;
  onOpenSettings: () => void;
}

export function formatCompactTokens(n: number): string {
  if (!Number.isFinite(n) || n <= 0) return "0";
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
  if (n >= 10_000) return `${(n / 1_000).toFixed(1)}k`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(1)}k`;
  return String(Math.round(n));
}

function formatFullTokens(n: number): string {
  return Math.max(0, Math.round(n)).toLocaleString();
}

export function AgentContextModal({
  open,
  diagnostics,
  quotaBoard,
  loading = false,
  compacting = false,
  error = null,
  onClose,
  onRefresh,
  onCompact,
  onOpenSettings,
}: AgentContextModalProps) {
  const { t } = useI18n();
  const focusInputId = useId();
  const [focusDraft, setFocusDraft] = useState("");
  const [detailsOpen, setDetailsOpen] = useState(true);
  const [usageDetailsOpen, setUsageDetailsOpen] = useState(true);

  if (!open) return null;

  const limit = Math.max(1, diagnostics?.contextLimitTokens ?? 512_000);
  const segMsgs = diagnostics ? (diagnostics.conversationMessagesTokens / limit) * 100 : 0;
  const segReplies = diagnostics ? (diagnostics.agentRepliesTokens / limit) * 100 : 0;
  const segTools = diagnostics ? (diagnostics.toolCallsTokens / limit) * 100 : 0;
  const segSys = diagnostics ? (diagnostics.systemAndExtensionsTokens / limit) * 100 : 0;

  return (
    <ModalDialog
      open={open}
      onClose={onClose}
      size="md"
      icon="donut_large"
      title={t("agentDrawer.contextDiagTitle")}
      subtitle={t("agentDrawer.contextDiagSubtitle")}
      className="ctx-diag-modal"
      footer={
        <div className="ctx-diag-modal__footer">
          <Button variant="text" size="sm" icon="tune" onClick={onOpenSettings}>
            {t("agentDrawer.openSettings")}
          </Button>
          <div className="ctx-diag-modal__footer-right">
            <Button
              variant="outlined"
              size="sm"
              icon="refresh"
              disabled={loading || compacting}
              onClick={onRefresh}
            >
              {t("settings.antigravity.refresh")}
            </Button>
            <Button variant="primary" size="sm" onClick={onClose}>
              {t("common.close")}
            </Button>
          </div>
        </div>
      }
    >
      <div className="ctx-diag-stack">
        {error && (
          <div className="agent-drawer__notice is-error" role="alert">
            <Icon name="error" size={15} />
            <span>{error}</span>
          </div>
        )}

        {loading && !diagnostics ? (
          <div className="ctx-diag-loading" role="status">
            <M3LoadingIndicator size="compact" label={t("agentDrawer.contextLoading")} />
            <span>{t("agentDrawer.contextLoading")}</span>
          </div>
        ) : diagnostics ? (
          <>
            <section
              className="ctx-diag-card"
              aria-label={t("agentDrawer.contextWindowHeading")}
            >
              <div className="ctx-diag-card__head">
                <div className="ctx-diag-card__title-row">
                  <h3 className="ctx-diag-card__title">
                    {t("agentDrawer.contextWindowHeading")}
                  </h3>
                  <span className="ctx-diag-pill">{diagnostics.modelDisplayName}</span>
                </div>
                <span
                  className={`ctx-diag-chip${diagnostics.nearAutoCompact ? " is-warn" : ""}`}
                  title={
                    diagnostics.autoCompactEnabled
                      ? t("agentDrawer.autoCompactBadgeOn", {
                          pct: diagnostics.autoCompactThresholdPercent,
                        })
                      : t("agentDrawer.autoCompactBadgeOff")
                  }
                >
                  <Icon name="memory" size={13} />
                  <span>CTX</span>
                </span>
              </div>

              <div className="ctx-diag-hero">
                <strong
                  className={`ctx-diag-hero__pct${
                    diagnostics.percentUsed >= diagnostics.autoCompactThresholdPercent
                      ? " is-danger"
                      : diagnostics.nearAutoCompact
                        ? " is-warn"
                        : ""
                  }`}
                >
                  {`${diagnostics.percentUsed.toFixed(1)}%`}
                </strong>
                <span className="ctx-diag-hero__ratio">
                  {`${formatCompactTokens(diagnostics.usedTokens)} / ${formatCompactTokens(diagnostics.contextLimitTokens)}`}
                </span>
              </div>

              <div
                className="ctx-diag-bar"
                role="meter"
                aria-label={t("agentDrawer.contextMeterAria")}
                aria-valuemin={0}
                aria-valuemax={diagnostics.contextLimitTokens}
                aria-valuenow={diagnostics.usedTokens}
              >
                {segMsgs > 0 && (
                  <span
                    className="ctx-diag-bar__seg is-messages"
                    style={{ width: `${Math.min(100, Math.max(0.6, segMsgs))}%` }}
                  />
                )}
                {segReplies > 0 && (
                  <span
                    className="ctx-diag-bar__seg is-replies"
                    style={{ width: `${Math.min(100, Math.max(0.6, segReplies))}%` }}
                  />
                )}
                {segTools > 0 && (
                  <span
                    className="ctx-diag-bar__seg is-tools"
                    style={{ width: `${Math.min(100, Math.max(0.6, segTools))}%` }}
                  />
                )}
                {segSys > 0 && (
                  <span
                    className="ctx-diag-bar__seg is-system"
                    style={{ width: `${Math.min(100, Math.max(0.6, segSys))}%` }}
                  />
                )}
                {diagnostics.autoCompactEnabled && (
                  <span
                    className="ctx-diag-bar__threshold"
                    style={{ left: `${diagnostics.autoCompactThresholdPercent}%` }}
                    title={t("agentDrawer.autoCompactBadgeOn", {
                      pct: diagnostics.autoCompactThresholdPercent,
                    })}
                  />
                )}
              </div>

              <div className="ctx-diag-meta-row">
                <span>
                  {diagnostics.lastCallCacheHitPercent !== null
                    ? t("agentDrawer.lastCacheHit", {
                        pct: diagnostics.lastCallCacheHitPercent.toFixed(0),
                        tokens: formatCompactTokens(diagnostics.lastCallCacheReadTokens),
                      })
                    : t("agentDrawer.noCacheTelemetry")}
                </span>
                <span>
                  {diagnostics.compactionCount > 0
                    ? t("agentDrawer.compactedSummaryMeta", {
                        count: diagnostics.compactionCount,
                        saved: formatCompactTokens(diagnostics.compactedTokensSaved),
                      })
                    : t("agentDrawer.notCompactedYet")}
                </span>
              </div>

              <div className="ctx-diag-legend">
                <div className="ctx-diag-legend__item">
                  <span className="ctx-diag-dot is-messages" aria-hidden="true" />
                  <span className="ctx-diag-legend__label">
                    {t("agentDrawer.ctxMessagesLabel")}
                  </span>
                  <strong className="ctx-diag-legend__val">
                    {formatCompactTokens(diagnostics.conversationMessagesTokens)}
                  </strong>
                </div>
                <div className="ctx-diag-legend__item">
                  <span className="ctx-diag-dot is-replies" aria-hidden="true" />
                  <span className="ctx-diag-legend__label">
                    {t("agentDrawer.ctxRepliesLabel")}
                  </span>
                  <strong className="ctx-diag-legend__val">
                    {formatCompactTokens(diagnostics.agentRepliesTokens)}
                  </strong>
                </div>
                <div className="ctx-diag-legend__item">
                  <span className="ctx-diag-dot is-tools" aria-hidden="true" />
                  <span className="ctx-diag-legend__label">
                    {t("agentDrawer.ctxToolsLabel")}
                  </span>
                  <strong className="ctx-diag-legend__val">
                    {formatCompactTokens(diagnostics.toolCallsTokens)}
                  </strong>
                </div>
                <div className="ctx-diag-legend__item">
                  <span className="ctx-diag-dot is-system" aria-hidden="true" />
                  <span className="ctx-diag-legend__label">
                    {t("agentDrawer.ctxSystemLabel")}
                  </span>
                  <strong className="ctx-diag-legend__val">
                    {formatCompactTokens(diagnostics.systemAndExtensionsTokens)}
                  </strong>
                </div>
              </div>

              <details
                className="ctx-diag-details"
                open={detailsOpen}
                onToggle={(e) => setDetailsOpen(e.currentTarget.open)}
              >
                <summary className="ctx-diag-details__summary">
                  <Icon name={detailsOpen ? "arrow_drop_down" : "arrow_right"} size={16} />
                  <span>{t("agentDrawer.detailsLabel")}</span>
                </summary>
                <div className="ctx-diag-details__body">
                  <p className="ctx-diag-details__sub">
                    {t("agentDrawer.skillsAndMcpCounts", {
                      skills: diagnostics.enabledSkillsCount,
                      mcp: diagnostics.mcpToolsCount,
                    })}
                  </p>
                  {diagnostics.toolBreakdown.length === 0 ? (
                    <p className="ctx-diag-details__empty">
                      {t("agentDrawer.noToolBreakdown")}
                    </p>
                  ) : (
                    <div className="ctx-diag-kv-list">
                      {diagnostics.toolBreakdown.map((item) => (
                        <div key={item.name} className="ctx-diag-kv-row">
                          <code>{item.name}</code>
                          <span>
                            {`${formatCompactTokens(item.estimatedTokens)} (${item.calls}x)`}
                          </span>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              </details>

              <div className="ctx-diag-compact-row">
                <label htmlFor={focusInputId} className="sr-only">
                  {t("agentDrawer.compactFocusLabel")}
                </label>
                <input
                  id={focusInputId}
                  type="text"
                  className="ctx-diag-compact-input"
                  placeholder={t("agentDrawer.compactFocusPlaceholder")}
                  value={focusDraft}
                  disabled={compacting}
                  onChange={(e) => setFocusDraft(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && !compacting) {
                      e.preventDefault();
                      onCompact(focusDraft.trim() || undefined);
                      setFocusDraft("");
                    }
                  }}
                />
                <Button
                  variant="tonal"
                  size="sm"
                  icon="compress"
                  disabled={compacting}
                  onClick={() => {
                    onCompact(focusDraft.trim() || undefined);
                    setFocusDraft("");
                  }}
                >
                  {compacting
                    ? t("agentDrawer.compactingBtn")
                    : t("agentDrawer.compactNowBtn")}
                </Button>
              </div>
            </section>

            <section
              className="ctx-diag-card"
              aria-label={t("agentDrawer.usageSectionHeading")}
            >
              <div className="ctx-diag-card__head">
                <div className="ctx-diag-card__title-row">
                  <h3 className="ctx-diag-card__title">
                    {t("agentDrawer.usageSectionHeading")}
                  </h3>
                  <span className="ctx-diag-pill">
                    {t("agentDrawer.statTurns", { count: diagnostics.turnsCompleted })}
                  </span>
                </div>
                <span className="ctx-diag-card__sub">
                  {diagnostics.autoCompactEnabled
                    ? t("agentDrawer.autoCompactBadgeOn", {
                        pct: diagnostics.autoCompactThresholdPercent,
                      })
                    : t("agentDrawer.autoCompactBadgeOff")}
                </span>
              </div>

              <details
                className="ctx-diag-details"
                open={usageDetailsOpen}
                onToggle={(e) => setUsageDetailsOpen(e.currentTarget.open)}
              >
                <summary className="ctx-diag-details__summary">
                  <Icon
                    name={usageDetailsOpen ? "arrow_drop_down" : "arrow_right"}
                    size={16}
                  />
                  <span>{t("agentDrawer.recordedTokensLabel")}</span>
                </summary>
                <div className="ctx-diag-details__body">
                  <div className="ctx-diag-kv-list">
                    <div className="ctx-diag-kv-row">
                      <span>{t("agentDrawer.uncachedInputLabel")}</span>
                      <strong>{formatFullTokens(diagnostics.totalUncachedInputTokens)}</strong>
                    </div>
                    <div className="ctx-diag-kv-row">
                      <span>{t("agentDrawer.cacheHitsLabel")}</span>
                      <strong>
                        {diagnostics.totalCacheHitPercent !== null
                          ? `${formatFullTokens(diagnostics.totalCacheReadTokens)} · ${diagnostics.totalCacheHitPercent.toFixed(1)}%`
                          : formatFullTokens(diagnostics.totalCacheReadTokens)}
                      </strong>
                    </div>
                    <div className="ctx-diag-kv-row">
                      <span>{t("agentDrawer.outputTokensLabel")}</span>
                      <strong>{formatFullTokens(diagnostics.totalOutputTokens)}</strong>
                    </div>
                    <div className="ctx-diag-kv-row">
                      <span>{t("agentDrawer.thoughtTokensLabel")}</span>
                      <strong>{formatFullTokens(diagnostics.totalThinkingTokens)}</strong>
                    </div>
                    <div className="ctx-diag-kv-row is-total">
                      <span>{t("agentDrawer.totalTokensLabel")}</span>
                      <strong>{formatFullTokens(diagnostics.totalTokens)}</strong>
                    </div>
                  </div>
                </div>
              </details>
            </section>

            {quotaBoard && (
              <section
                className="ctx-diag-card"
                aria-label={t("agentDrawer.quotaHeading")}
              >
                <div className="ctx-diag-card__head">
                  <h3 className="ctx-diag-card__title">{t("agentDrawer.quotaHeading")}</h3>
                  <Button
                    variant="icon"
                    size="sm"
                    icon="refresh"
                    aria-label={t("settings.antigravity.refreshUsage")}
                    title={t("settings.antigravity.refreshUsage")}
                    disabled={loading}
                    onClick={onRefresh}
                  />
                </div>
                <p className="ctx-diag-details__sub">{quotaBoard.cloudOnlyNotice}</p>
                <div className="ctx-diag-kv-list">
                  {quotaBoard.entries.map((entry) => (
                    <div key={entry.providerId} className="ctx-diag-kv-row">
                      <span>{entry.displayName}</span>
                      <strong>{entry.statusSummary}</strong>
                    </div>
                  ))}
                </div>
              </section>
            )}
          </>
        ) : (
          <p className="agent-drawer__hint">{t("agentDrawer.contextEmpty")}</p>
        )}
      </div>
    </ModalDialog>
  );
}
