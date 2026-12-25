import { useEffect, useId, useState } from "react";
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

function getRiskMeta(level: PluginSecurityReviewDto["riskLevel"]): {
  label: string;
  icon: string;
  className: string;
} {
  switch (level) {
    case "alert":
      return { label: "Security Alerts", icon: "gpp_maybe", className: "is-alert" };
    case "elevated":
      return { label: "Elevated Access", icon: "policy", className: "is-elevated" };
    case "standard":
    default:
      return { label: "Standard (Offline)", icon: "verified_user", className: "is-standard" };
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

  const riskMeta = review ? getRiskMeta(review.riskLevel) : null;
  const dialogTitle =
    mode === "edit"
      ? `Permissions & Security Audit${review ? `: ${review.name}` : ""}`
      : `Security Review${review ? `: ${review.name}` : ""}`;
  const dialogSubtitle =
    mode === "edit"
      ? "Inspect what this plugin accesses and adjust sandbox limits at any time."
      : "Review what this script tries to do, check domain access, and verify your source before installing.";

  return (
    <ModalDialog
      open={open}
      onClose={onClose}
      title={dialogTitle}
      subtitle={dialogSubtitle}
      icon="verified_user"
      size="lg"
      closeOnBackdrop={false}
      footer={
        <div className="security-review-footer">
          <div className="security-review-footer__meta">
            {review && !review.syntaxValid && (
              <span className="security-review-footer__blocker">
                Fix syntax errors in the .er file before installing.
              </span>
            )}
            {review && review.syntaxValid && requiresTrustAck && !trustConfirmed && (
              <span className="security-review-footer__hint">
                Confirm the trust verification box above to continue.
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
              Cancel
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
                  ? "Saving..."
                  : "Save Permissions"
                : submitting
                  ? "Installing..."
                  : review?.alreadyInstalled
                    ? "Replace & Install"
                    : "Trust & Install Plugin"}
            </Button>
          </div>
        </div>
      }
    >
      {loading ? (
        <LoadingStateCard
          title="Analyzing plugin script statically"
          detail="Parsing the .er AST, reading requested capabilities, and checking URLs without executing any plugin code..."
        />
      ) : error || !review ? (
        <ErrorStateCard
          title="Could not analyze plugin"
          cause={error || "The plugin inspection payload was empty."}
          retryLabel="Retry Analysis"
          onRetry={onRetry}
        />
      ) : (
        <div className="security-review">
          <div
            className={`security-review-advisory is-${review.riskLevel}`}
            role="note"
            aria-label="Plugin source trust advisory"
          >
            <Icon
              name={review.riskLevel === "alert" ? "gpp_maybe" : "shield_lock"}
              size={20}
              className="security-review-advisory__icon"
            />
            <div className="security-review-advisory__body">
              <div className="security-review-advisory__title">
                Only install plugins from sources you trust
              </div>
              <p className="security-review-advisory__text">
                {review.sourceKind === "sample"
                  ? "This sample ships with Ensemble, so you can review its permissions here before loading it. For any community or third-party plugin, security vulnerabilities are often discovered after release: confirm you downloaded it from an official repository or a developer you trust, and check with the community if you are unsure."
                  : review.sourceKind === "installed" || mode === "edit"
                    ? "Security issues in third-party plugins are often discovered late. Keep unused capabilities disabled, and check with the developer's repository or community if a plugin begins requesting unexpected domains or extra access."
                    : "Security vulnerabilities in third-party plugins are often discovered only after release. Before installing, make sure you downloaded this plugin from a trusted source repository or a developer you trust, and check with the community if you are unsure."}
              </p>
              <p className="security-review-advisory__sub">
                Ensemble enforces a memory cap, isolated plugin storage, and host
                allowlists, but no sandbox can judge a developer&apos;s intent or how remote servers
                handle data you allow a plugin to send.
              </p>
            </div>
          </div>

          <div
            className={`security-review-clipboard${
              review.usesClipboardRead ? " is-alert" : ""
            }`}
            role={review.usesClipboardRead ? "alert" : "note"}
            aria-label="Clipboard protection guarantee"
          >
            <Icon
              name={review.usesClipboardRead ? "gpp_maybe" : "content_paste_off"}
              size={18}
              className="security-review-clipboard__icon"
            />
            <div className="security-review-clipboard__body">
              <strong className="security-review-clipboard__title">
                {review.usesClipboardRead
                  ? "Clipboard read attempt detected (Blocked)"
                  : "Clipboard Protection Active"}
              </strong>
              <p className="security-review-clipboard__text">
                {review.usesClipboardRead
                  ? "This script references clipboard reading. Plugins cannot read your system clipboard and receive null unless you explicitly paste text yourself."
                  : "Plugins cannot read your system clipboard and receive null unless you explicitly paste text yourself."}
              </p>
            </div>
          </div>

          <section className="security-review-summary" aria-label="Plugin identity and hash">
            <div className="security-review-summary__top">
              <div className="security-review-summary__identity">
                <span className="security-review-summary__name">{review.name}</span>
                <span className="security-review-summary__meta">
                  v{review.version} · {review.author || "Unknown author"} ·{" "}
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
                {review.lineCount} lines · {formatByteSize(review.byteSize)} · SHA-256{" "}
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
                    ? "Bundled & Verified"
                    : effectiveTrustStatus === "user_trusted"
                      ? "Trusted Local Hash"
                      : "Unverified Script"}
                </span>
              </span>
              <Button
                type="button"
                variant="text"
                size="sm"
                icon={copiedHash ? "check" : "content_copy"}
                onClick={() => void handleCopySha()}
              >
                {copiedHash ? "Copied SHA-256" : "Copy SHA-256"}
              </Button>
            </div>

            {effectiveTrustStatus !== "bundled_verified" && (
              <div className="security-review-verify-row">
                <label htmlFor={verifyHashInputId} className="sr-only">
                  Verify publisher SHA-256
                </label>
                <input
                  id={verifyHashInputId}
                  type="text"
                  className="security-review-verify-row__input"
                  value={expectedHashInput}
                  onChange={(e) => setExpectedHashInput(e.target.value)}
                  placeholder="Paste developer 64-char SHA-256 to verify integrity"
                  spellCheck={false}
                />
                {hashComparisonState === "match" && (
                  <span className="security-review-verify-status is-match" role="status">
                    SHA-256 matches
                  </span>
                )}
                {hashComparisonState === "mismatch" && (
                  <span className="security-review-verify-status is-mismatch" role="alert">
                    Hash mismatch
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
                    {trustingHash ? "Saving..." : "Trust this hash"}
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
                <strong>{review.name}</strong> is already installed
                {review.existingVersion ? ` (v${review.existingVersion})` : ""}. Installing replaces
                its script and applies the permissions configured below.
              </span>
            </div>
          )}

          {(!review.syntaxValid ||
            review.riskReasons.length > 0 ||
            violatingUrlFindings.length > 0) && (
            <section className="security-review-section" aria-label="Security findings">
              <h3 className="security-review-section__title">Security Findings</h3>

              {!review.syntaxValid && review.syntaxError && (
                <div className="security-review-finding is-alert" role="alert">
                  <Icon name="error" size={16} />
                  <div>
                    <strong>Syntax error prevents safe installation:</strong>{" "}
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
                          <span>Blocked by sandbox</span>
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

          <section className="security-review-section" aria-label="Requested capabilities">
            <div className="security-review-section__header">
              <h3 className="security-review-section__title">What This Plugin Tries To Do</h3>
              <span className="security-review-section__count">
                {review.capabilities.length}{" "}
                {review.capabilities.length === 1 ? "capability" : "capabilities"}
              </span>
            </div>

            {review.capabilities.length === 0 ? (
              <div className="security-well">
                <Icon name="shield_lock" size={16} />
                <span>
                  This script does not call editor, storage, UI, or network host APIs.
                </span>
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
                              {cap.severity === "alert" ? "High visibility" : "Can alter or send"}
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
                          label={`Allow ${cap.title}`}
                          checked={checked}
                          onChange={(next) => handlePermissionToggle(key, next)}
                          className="security-review-cap-item__switch"
                        />
                      ) : (
                        <span className="plugin-scope-chip is-sandbox">Mediated</span>
                      )}
                    </div>
                  );
                })}
              </div>
            )}

            {review.hooks.length > 0 && (
              <div className="security-review-subblock">
                <h4 className="security-review-subblock__title">Triggers &amp; Entry Points</h4>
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
                  <strong>Does not request (blocked by default):</strong>{" "}
                  {review.unusedCapabilities.join(", ")}
                </span>
              </div>
            )}
          </section>

          <section
            className="security-review-section"
            aria-label="External file boundary and pseudo-FS"
          >
            <h3 className="security-review-section__title">
              File Boundary Access (Sandboxed Pseudo-FS)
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
                Allow grabbing files outside Ensemble&apos;s boundary (Sandboxed Pseudo-FS).
                Off by default. When enabled, you can pick files from your device to copy into
                this plugin&apos;s isolated virtual folders (<code>/picked/</code>,{" "}
                <code>/storage/</code>, or <code>/project/</code>). Real host folder paths are
                never exposed to the plugin.
              </span>
            </label>
          </section>

          <section className="security-review-section" aria-label="Domains and external access">
            <h3 className="security-review-section__title">Domains &amp; External Access</h3>

            {!review.usesNetwork &&
            !review.usesBrowser &&
            allDomainKeys.length === 0 &&
            review.urlFindings.length === 0 ? (
              <div className="security-well is-success">
                <Icon name="wifi_off" size={16} />
                <span>
                  Offline only. No network calls, browser windows, URLs, or external domains were
                  detected in this script.
                </span>
              </div>
            ) : (
              <div className="security-review-network-box">
                <LocalServiceWarning hosts={allDomainKeys} />
                <div className="security-review-network-box__master">
                  <SwitchControl
                    label="Allow network requests"
                    description={
                      review.usesHttpPost
                        ? "Script contains HTTP POST/GET calls. Keep disabled unless you trust every approved host below."
                        : review.usesHttpGet
                          ? "Script contains HTTP GET calls. Leave off to keep it strictly offline."
                          : "Enable only if you expect this plugin to make network requests."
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
                    label="Allow in-app browser (HTTPS, no-redirect)"
                    description="Lets this plugin open a dedicated HTTPS-only browser window locked to approved domains below. Redirects and non-HTTPS navigations are blocked."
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
                    <span>
                      This script builds URLs at runtime. Ensemble blocks requests to hosts you
                      haven’t approved.
                    </span>
                  </div>
                )}

                {allDomainKeys.length === 0 ? (
                  <div className="security-well">
                    <Icon name="public_off" size={16} />
                    <span>
                      No explicit external domain names were found in static analysis. Any runtime
                      domain not allowlisted remains blocked.
                    </span>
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
                                ? "Blocked (network access is off)"
                                : domainAllowed
                                  ? isLocalHost(domain) ? "Local HTTP and HTTPS allowed" : "Host approved"
                                  : "Blocked unless toggled on"}
                            </span>
                          </div>
                          <SwitchControl
                            label={`Allow ${domain}`}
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

          <section className="security-review-section" aria-label="Source inspection">
            <button
              type="button"
              className="security-review-source-toggle"
              aria-expanded={showSource}
              onClick={() => setShowSource((v) => !v)}
            >
              <span className="security-review-source-toggle__left">
                <Icon name="code" size={16} />
                <span>Inspect .er source code ({review.lineCount} lines)</span>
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
              <span>
                I verified this plugin came from a developer or repository I trust and reviewed the
                permissions and domains above.
              </span>
            </label>
          )}
        </div>
      )}
    </ModalDialog>
  );
}
