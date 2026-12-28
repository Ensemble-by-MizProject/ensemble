import { useEffect, useId, useState } from "react";
import { useI18n } from "../../i18n";
import { api, copyToClipboard } from "../../lib/tauri";
import type {
  PluginPermissionsDto,
  PluginSecurityReviewDto,
} from "../../types/ipc";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { ModalDialog } from "../ui/ModalDialog";
import { ErrorStateCard, LoadingStateCard } from "../ui/StateCards";
import { SwitchControl } from "../ui/SwitchControl";
import { isLocalHost, LocalServiceWarning } from "./LocalServiceWarning";

export interface PluginSecurityReviewModalProps {
  open: boolean;
  mode: "install" | "edit";
  review: PluginSecurityReviewDto | null;
  loading: boolean;
  error: string | null;
  submitting: boolean;
  onRetry: () => void;
  onClose: () => void;
  onConfirm: (permissions: PluginPermissionsDto) => void;
}

function formatByteSize(bytes: number): string {
  if (!bytes || bytes < 1024) return `${bytes || 0} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

function getInitialPermissions(
  mode: "install" | "edit",
  review: PluginSecurityReviewDto,
): PluginPermissionsDto {
  const base =
    mode === "edit" && review.currentPermissions
      ? review.currentPermissions
      : review.recommendedPermissions;
  const domainMap: Record<string, boolean> = {};
  for (const domain of review.detectedDomains) {
    domainMap[domain] = Boolean(base.allowedDomains[domain]);
  }
  for (const [domain, allowed] of Object.entries(base.allowedDomains)) {
    if (!(domain in domainMap)) {
      domainMap[domain] = Boolean(allowed);
    }
  }
  return {
    allowEditorRead: base.allowEditorRead,
    allowEditorWrite: base.allowEditorWrite,
    allowStorage: base.allowStorage,
    allowUi: base.allowUi,
    allowNetwork: mode === "edit" ? base.allowNetwork : false,
    allowEditorOverlays: base.allowEditorOverlays,
    allowLinterDiagnostics: base.allowLinterDiagnostics,
    allowBrowser: mode === "edit" ? base.allowBrowser : false,
    allowExternalFiles: mode === "edit" ? Boolean(base.allowExternalFiles) : false,
    allowedDomains: domainMap,
  };
}

function getRiskMeta(
  level: PluginSecurityReviewDto["riskLevel"],
  t: ReturnType<typeof useI18n>["t"],
): {
  label: string;
  icon: string;
  className: string;
} {
  switch (level) {
    case "alert":
      return { label: t("pluginModal.risk.alert"), icon: "gpp_maybe", className: "is-alert" };
    case "elevated":
      return { label: t("pluginModal.risk.elevated"), icon: "policy", className: "is-elevated" };
    case "standard":
    default:
      return { label: t("pluginModal.risk.standard"), icon: "verified_user", className: "is-standard" };
  }
}

export function PluginSecurityReviewModal({
  open,
  mode,
  review,
  loading,
  error,
  submitting,
  onRetry,
  onClose,
  onConfirm,
}: PluginSecurityReviewModalProps) {
  const { t } = useI18n();
  const trustCheckId = useId();
  const externalFilesCheckId = useId();
  const verifyHashInputId = useId();
  const [draftPermissions, setDraftPermissions] = useState<PluginPermissionsDto>({
    allowEditorRead: false,
    allowEditorWrite: false,
    allowStorage: false,
    allowUi: false,
    allowNetwork: false,
    allowEditorOverlays: false,
    allowLinterDiagnostics: false,
    allowBrowser: false,
    allowExternalFiles: false,
    allowedDomains: {},
  });
  const [trustConfirmed, setTrustConfirmed] = useState(false);
  const [showSource, setShowSource] = useState(false);
  const [copiedHash, setCopiedHash] = useState(false);
  const [expectedHashInput, setExpectedHashInput] = useState("");
  const [trustingHash, setTrustingHash] = useState(false);
  const [trustedLocally, setTrustedLocally] = useState(false);
  const [trustHashError, setTrustHashError] = useState<string | null>(null);

  useEffect(() => {
    if (!open || !review) return;
    setDraftPermissions(getInitialPermissions(mode, review));
    setTrustConfirmed(false);
    setShowSource(false);
    setCopiedHash(false);
    setExpectedHashInput("");
    setTrustingHash(false);
    setTrustedLocally(review.trustStatus === "user_trusted");
    setTrustHashError(null);
  }, [open, mode, review]);

  const requiresTrustAck =
    mode === "install" &&
    Boolean(review) &&
    (review?.sourceKind === "local" ||
      review?.riskLevel !== "standard" ||
      draftPermissions.allowNetwork ||
      draftPermissions.allowBrowser ||
      draftPermissions.allowExternalFiles);

  const violatingUrlFindings =
    review?.urlFindings.filter((f) => Boolean(f.violationSummary)) ?? [];

  const allDomainKeys = review
    ? Array.from(
        new Set([
          ...review.detectedDomains,
          ...Object.keys(draftPermissions.allowedDomains),
        ]),
      ).sort()
    : [];

  const canConfirm =
    !loading &&
    !error &&
    Boolean(review) &&
    Boolean(review?.syntaxValid) &&
    !submitting &&
    (!requiresTrustAck || trustConfirmed);

  const handlePermissionToggle = (
    key: NonNullable<
      PluginSecurityReviewDto["capabilities"][number]["permissionKey"]
    >,
    checked: boolean,
  ) => {
    setDraftPermissions((prev) => {
      if (key === "allowNetwork" && !checked) {
        return { ...prev, allowNetwork: false, allowBrowser: false };
      }
      if (key === "allowBrowser" && checked) {
        return { ...prev, allowNetwork: true, allowBrowser: true };
      }
      return {
        ...prev,
        [key]: checked,
      };
    });
  };

  const handleDomainToggle = (domain: string, checked: boolean) => {
    setDraftPermissions((prev) => ({
      ...prev,
      allowedDomains: {
        ...prev.allowedDomains,
        [domain]: checked,
      },
    }));
  };

  const handleCopySha = async () => {
    if (!review) return;
    await copyToClipboard(review.sha256Hex);
    setCopiedHash(true);
    window.setTimeout(() => setCopiedHash(false), 1800);
  };

  const handleTrustPluginHash = async () => {
    if (!review) return;
    setTrustingHash(true);
    setTrustHashError(null);
    try {
      await api.trustPluginHash(review.sha256Hex, review.name);
      setTrustedLocally(true);
    } catch (err) {
      setTrustHashError(err instanceof Error ? err.message : String(err));
    } finally {
      setTrustingHash(false);
    }
  };

  const normalizedExpectedHash = expectedHashInput.trim().toLowerCase();
  const hashComparisonState =
    normalizedExpectedHash.length === 0 || !review
      ? "empty"
      : normalizedExpectedHash === review.sha256Hex.toLowerCase()
        ? "match"
        : normalizedExpectedHash.length === 64
          ? "mismatch"
          : "incomplete";

  const effectiveTrustStatus =
    review?.trustStatus === "bundled_verified"
      ? "bundled_verified"
      : trustedLocally || review?.trustStatus === "user_trusted"
        ? "user_trusted"
        : "unverified";

  const riskMeta = review ? getRiskMeta(review.riskLevel, t) : null;
  const dialogTitle =
    mode === "edit"
      ? `${t("pluginModal.titleEdit")}${review ? `: ${review.name}` : ""}`
      : `${t("pluginModal.titleInstall")}${review ? `: ${review.name}` : ""}`;
  const dialogSubtitle =
    mode === "edit"
      ? t("pluginModal.subtitleEdit")
      : t("pluginModal.subtitleInstall");

  return (
    <ModalDialog
      open={open}
      onClose={onClose}
      title={dialogTitle}
      subtitle={dialogSubtitle}
      icon="verified_user"
      size="lg"
      protectedModal
      closeOnBackdrop={false}
      footer={
        <div className="security-review-footer">
          <div className="security-review-footer__meta">
            {review && !review.syntaxValid && (
              <span className="security-review-footer__blocker">
                {t("pluginModal.blockerSyntax")}
              </span>
            )}
            {review && review.syntaxValid && requiresTrustAck && !trustConfirmed && (
              <span className="security-review-footer__hint">
                {t("pluginModal.hintConfirmTrust")}
              </span>
            )}
          </div>
          <div className="security-review-footer__actions">
            <Button
              type="button"
              variant="outlined"
              size="md"
              onClick={onClose}
              disabled={submitting}
            >
              {t("pluginModal.cancel")}
            </Button>
            <Button
              type="button"
              variant="primary"
              size="md"
              icon={mode === "edit" ? "save" : "verified_user"}
              disabled={!canConfirm}
              onClick={() => onConfirm(draftPermissions)}
            >
              {mode === "edit"
                ? submitting
                  ? t("pluginModal.saving")
                  : t("pluginModal.savePermissions")
                : submitting
                  ? t("pluginModal.installing")
                  : review?.alreadyInstalled
                    ? t("pluginModal.replaceInstall")
                    : t("pluginModal.trustInstall")}
            </Button>
          </div>
        </div>
      }
    >
      {loading ? (
        <LoadingStateCard
          title={t("pluginModal.loadingTitle")}
          detail={t("pluginModal.loadingDetail")}
        />
      ) : error || !review ? (
        <ErrorStateCard
          title={t("pluginModal.errorTitle")}
          cause={error || t("pluginModal.errorEmpty")}
          retryLabel={t("pluginModal.retryAnalysis")}
          onRetry={onRetry}
        />
      ) : (
        <div className="security-review">
          <div
            className={`security-review-advisory is-${review.riskLevel}`}
            role="note"
            aria-label={t("pluginModal.advisoryAria")}
          >
            <Icon
              name={review.riskLevel === "alert" ? "gpp_maybe" : "shield_lock"}
              size={20}
              className="security-review-advisory__icon"
            />
            <div className="security-review-advisory__body">
              <div className="security-review-advisory__title">
                {t("pluginModal.advisoryTitle")}
              </div>
              <p className="security-review-advisory__text">
                {review.sourceKind === "sample"
                  ? t("pluginModal.advisorySample")
                  : review.sourceKind === "installed" || mode === "edit"
                    ? t("pluginModal.advisoryInstalled")
                    : t("pluginModal.advisoryLocal")}
              </p>
              <p className="security-review-advisory__sub">
                {t("pluginModal.advisorySub")}
              </p>
            </div>
          </div>

          <div
            className={`security-review-clipboard${
              review.usesClipboardRead ? " is-alert" : ""
            }`}
            role={review.usesClipboardRead ? "alert" : "note"}
            aria-label={t("pluginModal.clipboardAria")}
          >
            <Icon
              name={review.usesClipboardRead ? "gpp_maybe" : "content_paste_off"}
              size={18}
              className="security-review-clipboard__icon"
            />
            <div className="security-review-clipboard__body">
              <strong className="security-review-clipboard__title">
                {review.usesClipboardRead
                  ? t("pluginModal.clipboardBlockedTitle")
                  : t("pluginModal.clipboardActiveTitle")}
              </strong>
              <p className="security-review-clipboard__text">
                {review.usesClipboardRead
                  ? t("pluginModal.clipboardBlockedBody")
                  : t("pluginModal.clipboardActiveBody")}
              </p>
            </div>
          </div>

          <section className="security-review-summary" aria-label={t("pluginModal.summaryAria")}>
            <div className="security-review-summary__top">
              <div className="security-review-summary__identity">
                <span className="security-review-summary__name">{review.name}</span>
                <span className="security-review-summary__meta">
                  v{review.version} · {review.author || t("pluginModal.unknownAuthor")} ·{" "}
                  <code>{review.sourceLabel}</code>
                </span>
              </div>
              {riskMeta && (
                <span className={`security-review-risk-pill ${riskMeta.className}`}>
                  <Icon name={riskMeta.icon} size={14} />
                  <span>{riskMeta.label}</span>
                </span>
              )}
            </div>

            {review.description && (
              <p className="security-review-summary__desc">{review.description}</p>
            )}

            <div className="security-review-summary__fingerprint">
              <span>
                {t("pluginModal.linesSize", {
                  lines: review.lineCount,
                  size: formatByteSize(review.byteSize),
                })}{" "}
                <code>{review.sha256Hex.slice(0, 12)}</code>
              </span>
              <span
                className={`security-review-trust-pill ${
                  effectiveTrustStatus === "bundled_verified" || effectiveTrustStatus === "user_trusted"
                    ? "is-verified"
                    : "is-unverified"
                }`}
                title={review.trustSourceLabel}
              >
                <Icon
                  name={
                    effectiveTrustStatus === "bundled_verified" || effectiveTrustStatus === "user_trusted"
                      ? "verified_user"
                      : "help"
                  }
                  size={13}
                />
                <span>
                  {effectiveTrustStatus === "bundled_verified"
                    ? t("pluginModal.trustBundled")
                    : effectiveTrustStatus === "user_trusted"
                      ? t("pluginModal.trustUser")
                      : t("pluginModal.trustUnverified")}
                </span>
              </span>
              <Button
                type="button"
                variant="text"
                size="sm"
                icon={copiedHash ? "check" : "content_copy"}
                onClick={() => void handleCopySha()}
              >
                {copiedHash ? t("pluginModal.copiedSha") : t("pluginModal.copySha")}
              </Button>
            </div>

            {effectiveTrustStatus !== "bundled_verified" && (
              <div className="security-review-verify-row">
                <label htmlFor={verifyHashInputId} className="sr-only">
                  {t("pluginModal.verifyShaLabel")}
                </label>
                <input
                  id={verifyHashInputId}
                  type="text"
                  className="security-review-verify-row__input"
                  value={expectedHashInput}
                  onChange={(e) => setExpectedHashInput(e.target.value)}
                  placeholder={t("pluginModal.verifyShaPlaceholder")}
                  spellCheck={false}
                />
                {hashComparisonState === "match" && (
                  <span className="security-review-verify-status is-match" role="status">
                    {t("pluginModal.shaMatch")}
                  </span>
                )}
                {hashComparisonState === "mismatch" && (
                  <span className="security-review-verify-status is-mismatch" role="alert">
                    {t("pluginModal.shaMismatch")}
                  </span>
                )}
                {!trustedLocally && (
                  <Button
                    type="button"
                    variant="outlined"
                    size="sm"
                    icon="verified_user"
                    disabled={trustingHash}
                    onClick={() => void handleTrustPluginHash()}
                  >
                    {trustingHash ? t("pluginModal.saving") : t("pluginModal.trustHashBtn")}
                  </Button>
                )}
              </div>
            )}
            {trustHashError && (
              <p className="security-review-verify-status is-mismatch" role="alert">
                {trustHashError}
              </p>
            )}
          </section>

          {mode === "install" && review.alreadyInstalled && (
            <div className="security-review-inline-warn" role="status">
              <Icon name="info" size={16} />
              <span>
                {t("pluginModal.alreadyInstalled", {
                  name: review.name,
                  versionPart: review.existingVersion ? ` (v${review.existingVersion})` : "",
                })}
              </span>
            </div>
          )}

          {(!review.syntaxValid ||
            review.riskReasons.length > 0 ||
            violatingUrlFindings.length > 0) && (
            <section className="security-review-section" aria-label={t("pluginModal.findingsAria")}>
              <h3 className="security-review-section__title">{t("pluginModal.findingsTitle")}</h3>

              {!review.syntaxValid && review.syntaxError && (
                <div className="security-review-finding is-alert" role="alert">
                  <Icon name="error" size={16} />
                  <div>
                    <strong>{t("pluginModal.syntaxErrPrefix")}</strong>{" "}
                    <span>{review.syntaxError}</span>
                  </div>
                </div>
              )}

              {review.riskReasons.length > 0 && (
                <ul className="security-review-reasons">
                  {review.riskReasons.map((reason) => (
                    <li key={reason}>{reason}</li>
                  ))}
                </ul>
              )}

              {violatingUrlFindings.length > 0 && (
                <div className="security-review-url-alerts">
                  {violatingUrlFindings.map((finding) => (
                    <div
                      key={`${finding.rawUrl}-${finding.characterIdRepresentation}`}
                      className="security-review-url-alert"
                    >
                      <div className="security-review-url-alert__head">
                        <span className="plugin-status-pill is-danger">
                          <Icon name="gpp_bad" size={13} />
                          <span>{t("pluginModal.blockedBySandbox")}</span>
                        </span>
                        <code>{finding.characterIdRepresentation}</code>
                      </div>
                      {finding.violationSummary && (
                        <p className="security-review-url-alert__msg">
                          {finding.violationSummary}
                        </p>
                      )}
                    </div>
                  ))}
                </div>
              )}
            </section>
          )}

          <section className="security-review-section" aria-label={t("pluginModal.capsAria")}>
            <div className="security-review-section__header">
              <h3 className="security-review-section__title">{t("pluginModal.capsTitle")}</h3>
              <span className="security-review-section__count">
                {review.capabilities.length === 1
                  ? t("pluginModal.capOne", { count: review.capabilities.length })
                  : t("pluginModal.capMany", { count: review.capabilities.length })}
              </span>
            </div>

            {review.capabilities.length === 0 ? (
              <div className="security-well">
                <Icon name="shield_lock" size={16} />
                <span>{t("pluginModal.capsEmpty")}</span>
              </div>
            ) : (
              <div className="security-review-cap-list">
                {review.capabilities.map((cap) => {
                  const key = cap.permissionKey;
                  const checked = key ? draftPermissions[key] : true;
                  return (
                    <div
                      key={cap.id}
                      className={`security-review-cap-item is-${cap.severity}`}
                    >
                      <div className="security-review-cap-item__icon" aria-hidden="true">
                        <Icon name={cap.icon} size={18} />
                      </div>
                      <div className="security-review-cap-item__body">
                        <div className="security-review-cap-item__title-row">
                          <span className="security-review-cap-item__title">{cap.title}</span>
                          {cap.severity !== "standard" && (
                            <span
                              className={`security-review-severity-chip is-${cap.severity}`}
                            >
                              {cap.severity === "alert"
                                ? t("pluginModal.sevAlert")
                                : t("pluginModal.sevElevated")}
                            </span>
                          )}
                        </div>
                        <p className="security-review-cap-item__detail">{cap.detail}</p>
                        {cap.apis.length > 0 && (
                          <div className="security-review-api-chips">
                            {cap.apis.map((apiName) => (
                              <code key={apiName} className="security-review-api-chip">
                                {apiName}
                              </code>
                            ))}
                          </div>
                        )}
                      </div>
                      {key ? (
                        <SwitchControl
                          label={t("pluginModal.allowCap", { title: cap.title })}
                          checked={checked}
                          onChange={(next) => handlePermissionToggle(key, next)}
                          className="security-review-cap-item__switch"
                        />
                      ) : (
                        <span className="plugin-scope-chip is-sandbox">{t("pluginModal.mediated")}</span>
                      )}
                    </div>
                  );
                })}
              </div>
            )}

            {review.hooks.length > 0 && (
              <div className="security-review-subblock">
                <h4 className="security-review-subblock__title">{t("pluginModal.hooksTitle")}</h4>
                <ul className="security-review-hooks">
                  {review.hooks.map((hook) => (
                    <li key={hook}>{hook}</li>
                  ))}
                </ul>
              </div>
            )}

            {review.unusedCapabilities.length > 0 && (
              <div className="security-review-unused">
                <Icon name="lock" size={14} />
                <span>
                  <strong>{t("pluginModal.unusedPrefix")}</strong>{" "}
                  {review.unusedCapabilities.join(", ")}
                </span>
              </div>
            )}
          </section>

          <section
            className="security-review-section"
            aria-label={t("pluginModal.fsAria")}
          >
            <h3 className="security-review-section__title">
              {t("pluginModal.fsTitle")}
            </h3>
            <label
              className="security-review-confirm-check"
              htmlFor={externalFilesCheckId}
            >
              <input
                id={externalFilesCheckId}
                type="checkbox"
                checked={Boolean(draftPermissions.allowExternalFiles)}
                onChange={(e) =>
                  setDraftPermissions((prev) => ({
                    ...prev,
                    allowExternalFiles: e.target.checked,
                  }))
                }
              />
              <span>
                {t("pluginModal.fsCheckPrefix")}
                <code>/picked/</code>, <code>/storage/</code>
                {t("pluginModal.fsCheckOr")} <code>/project/</code>
                {t("pluginModal.fsCheckSuffix")}
              </span>
            </label>
          </section>

          <section className="security-review-section" aria-label={t("pluginModal.domainsAria")}>
            <h3 className="security-review-section__title">{t("pluginModal.domainsTitle")}</h3>

            {!review.usesNetwork &&
            !review.usesBrowser &&
            allDomainKeys.length === 0 &&
            review.urlFindings.length === 0 ? (
              <div className="security-well is-success">
                <Icon name="wifi_off" size={16} />
                <span>{t("pluginModal.offlineOnly")}</span>
              </div>
            ) : (
              <div className="security-review-network-box">
                <LocalServiceWarning hosts={allDomainKeys} />
                <div className="security-review-network-box__master">
                  <SwitchControl
                    label={t("pluginModal.allowNetwork")}
                    description={
                      review.usesHttpPost
                        ? t("pluginModal.networkPostDesc")
                        : review.usesHttpGet
                          ? t("pluginModal.networkGetDesc")
                          : t("pluginModal.networkDefaultDesc")
                    }
                    checked={draftPermissions.allowNetwork}
                    onChange={(next) =>
                      setDraftPermissions((prev) => ({
                        ...prev,
                        allowNetwork: next,
                        allowBrowser: next ? prev.allowBrowser : false,
                      }))
                    }
                  />
                </div>

                <div className="security-review-network-box__browser">
                  <SwitchControl
                    label={t("pluginModal.allowBrowser")}
                    description={t("pluginModal.browserDesc")}
                    checked={draftPermissions.allowBrowser}
                    disabled={!draftPermissions.allowNetwork}
                    onChange={(next) =>
                      setDraftPermissions((prev) => ({
                        ...prev,
                        allowBrowser: next,
                      }))
                    }
                  />
                </div>

                {review.usesDynamicUrls && (
                  <div className="security-review-inline-warn" role="status">
                    <Icon name="warning" size={16} />
                    <span>{t("pluginModal.dynamicUrls")}</span>
                  </div>
                )}

                {allDomainKeys.length === 0 ? (
                  <div className="security-well">
                    <Icon name="public_off" size={16} />
                    <span>{t("pluginModal.noExplicitDomains")}</span>
                  </div>
                ) : (
                  <ul className="security-review-domain-list">
                    {allDomainKeys.map((domain) => {
                      const domainAllowed = Boolean(draftPermissions.allowedDomains[domain]);
                      return (
                        <li key={domain} className="security-review-domain-row">
                          <div className="security-review-domain-row__info">
                            <code className="security-domain-item__host">{domain}</code>
                            <span className="security-review-domain-row__hint">
                              {!draftPermissions.allowNetwork
                                ? t("pluginModal.domainBlockedOff")
                                : domainAllowed
                                  ? isLocalHost(domain)
                                    ? t("pluginModal.domainLocalAllowed")
                                    : t("pluginModal.domainApproved")
                                  : t("pluginModal.domainBlockedToggle")}
                            </span>
                          </div>
                          <SwitchControl
                            label={t("pluginModal.allowDomain", { domain })}
                            checked={domainAllowed}
                            disabled={!draftPermissions.allowNetwork}
                            onChange={(next) => handleDomainToggle(domain, next)}
                          />
                        </li>
                      );
                    })}
                  </ul>
                )}
              </div>
            )}
          </section>

          <section className="security-review-section" aria-label={t("pluginModal.sourceAria")}>
            <button
              type="button"
              className="security-review-source-toggle"
              aria-expanded={showSource}
              onClick={() => setShowSource((v) => !v)}
            >
              <span className="security-review-source-toggle__left">
                <Icon name="code" size={16} />
                <span>{t("pluginModal.inspectSource", { lines: review.lineCount })}</span>
              </span>
              <Icon name={showSource ? "expand_less" : "expand_more"} size={18} />
            </button>
            {showSource && (
              <pre className="security-review-source-pre">
                <code>{review.sourcePreview}</code>
              </pre>
            )}
          </section>

          {requiresTrustAck && (
            <label className="security-review-confirm-check" htmlFor={trustCheckId}>
              <input
                id={trustCheckId}
                type="checkbox"
                checked={trustConfirmed}
                onChange={(e) => setTrustConfirmed(e.target.checked)}
              />
              <span>{t("pluginModal.trustAck")}</span>
            </label>
          )}
        </div>
      )}
    </ModalDialog>
  );
}
