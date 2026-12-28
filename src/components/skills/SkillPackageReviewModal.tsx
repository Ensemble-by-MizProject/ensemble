import { useEffect, useId, useMemo, useState } from "react";
import { useI18n } from "../../i18n";
import { copyToClipboard } from "../../lib/tauri";
import type { LocalSkillPackageInspectionDto } from "../../types/ipc";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { ModalDialog } from "../ui/ModalDialog";

export interface SkillPackageReviewModalProps {
  open: boolean;
  inspection: LocalSkillPackageInspectionDto | null;
  loading: boolean;
  error: string | null;
  submitting: boolean;
  onClose: () => void;
  onNotify?: (message: string, tone?: "info" | "success" | "warning" | "danger") => void;
  onConfirm: (inspectionId: string, selectedSlugs: string[], allowOverwrite: boolean) => void;
}

const REQUIRED_FRONTMATTER_EXAMPLE = `---
name: your-skill-slug
author: your-handle
version: 1.0.0
description: Concise summary of what this skill guides the agent to do.
category: lore
subcategory: descriptive-world
---`;

function formatByteSize(bytes: number): string {
  if (!bytes || bytes < 1024) return `${bytes || 0} B`;
  return `${(bytes / 1024).toFixed(1)} KB`;
}

export function SkillPackageReviewModal({
  open,
  inspection,
  loading,
  error,
  submitting,
  onClose,
  onNotify,
  onConfirm,
}: SkillPackageReviewModalProps) {
  const { t } = useI18n();
  const overwriteCheckboxId = useId();
  const [selectedSlugs, setSelectedSlugs] = useState<string[]>([]);
  const [allowOverwrite, setAllowOverwrite] = useState(false);

  useEffect(() => {
    if (!inspection) {
      setSelectedSlugs([]);
      setAllowOverwrite(false);
      return;
    }
    const defaults = inspection.candidates
      .filter((c) => c.selectable && !c.collisionMessage)
      .map((c) => c.slug);
    setSelectedSlugs(defaults);
    setAllowOverwrite(false);
  }, [inspection]);

  const hasSelectedCollision = useMemo(() => {
    if (!inspection) return false;
    return inspection.candidates.some(
      (c) => selectedSlugs.includes(c.slug) && Boolean(c.collisionMessage),
    );
  }, [inspection, selectedSlugs]);

  const hasMissingMetadata = useMemo(() => {
    if (!inspection) return false;
    return inspection.candidates.some((c) => !c.metadataValid || c.metadataErrors.length > 0);
  }, [inspection]);

  const selectableCount = inspection?.candidates.filter((c) => c.selectable).length ?? 0;

  const toggleSlug = (slug: string) => {
    setSelectedSlugs((prev) =>
      prev.includes(slug) ? prev.filter((item) => item !== slug) : [...prev, slug],
    );
  };

  const handleConfirm = () => {
    if (!inspection || selectedSlugs.length === 0 || submitting) return;
    if (hasSelectedCollision && !allowOverwrite) return;
    onConfirm(inspection.inspectionId, selectedSlugs, allowOverwrite);
  };

  return (
    <ModalDialog
      open={open}
      onClose={() => {
        if (!submitting) onClose();
      }}
      title={t("skillModal.package.title")}
      subtitle={
        inspection
          ? t("skillModal.package.subtitleSource", {
              name: inspection.sourceName,
              format: inspection.packageFormat.toUpperCase(),
            })
          : t("skillModal.package.subtitleDefault")
      }
      icon="inventory_2"
      size="lg"
      protectedModal
      footer={
        <div className="security-review-footer">
          <span className="security-review-footer__meta">
            {inspection && (
              <span>
                {t("skillModal.remote.selectedCount", {
                  selected: selectedSlugs.length,
                  total: selectableCount,
                })}
              </span>
            )}
          </span>
          <div className="security-review-footer__actions">
            <Button variant="text" onClick={onClose} disabled={submitting}>
              {t("skillModal.remote.cancel")}
            </Button>
            <Button
              variant="primary"
              icon="download"
              disabled={
                loading ||
                submitting ||
                !inspection ||
                selectedSlugs.length === 0 ||
                (hasSelectedCollision && !allowOverwrite)
              }
              onClick={handleConfirm}
            >
              {submitting
                ? t("skillModal.remote.installing")
                : t("skillModal.remote.installSelected", { count: selectedSlugs.length })}
            </Button>
          </div>
        </div>
      }
    >
      {loading && (
        <div className="plugins-inline-banner is-info" role="status">
          <Icon name="hourglass_top" size={16} />
          <span className="plugins-inline-banner__text">
            {t("skillModal.package.loadingDetail")}
          </span>
        </div>
      )}

      {!loading && error && (
        <div className="plugins-inline-banner is-danger" role="alert">
          <Icon name="error" size={16} />
          <span className="plugins-inline-banner__text">{error}</span>
        </div>
      )}

      {!loading && !error && inspection && (
        <div className="skill-review-body">
          <div className="skill-review-meta-row">
            <span className="plugin-telemetry-chip">
              <Icon name="folder_zip" size={14} />
              <span>{inspection.packageFormat.toUpperCase()}</span>
            </span>
            <span
              className={`plugin-status-pill ${inspection.archiveVerifiedCi ? "is-success" : "is-muted"}`}
            >
              <Icon
                name={inspection.archiveVerifiedCi ? "verified_user" : "inventory_2"}
                size={12}
              />
              <span>
                {inspection.archiveVerifiedCi
                  ? t("skillModal.package.ciVerified")
                  : t("skillModal.package.localUnverified")}
              </span>
            </span>
            {inspection.archiveRepository && (
              <span className="plugin-telemetry-chip">
                <Icon name="source" size={14} />
                <span>{inspection.archiveRepository}</span>
              </span>
            )}
            {inspection.archiveVersionId && (
              <span className="plugin-telemetry-chip">
                <Icon name="sell" size={14} />
                <span>{inspection.archiveVersionId}</span>
              </span>
            )}
          </div>

          {inspection.archiveErrors.length > 0 && (
            <div className="plugins-inline-banner is-danger" role="alert">
              <Icon name="gpp_bad" size={16} />
              <div className="plugins-inline-banner__text">
                <strong>{t("skillModal.package.archiveErrorsTitle")}</strong>
                <ul>
                  {inspection.archiveErrors.map((errMsg, idx) => (
                    <li key={idx}>{errMsg}</li>
                  ))}
                </ul>
              </div>
            </div>
          )}

          {hasMissingMetadata && (
            <div className="plugins-inline-banner is-warning" role="note">
              <Icon name="edit_note" size={16} />
              <div className="plugins-inline-banner__text" style={{ width: "100%" }}>
                <strong>{t("skillModal.package.frontmatterTitle")}</strong>
                <p>{t("skillModal.package.frontmatterBody")}</p>
                <pre className="skill-preview-markdown">{REQUIRED_FRONTMATTER_EXAMPLE}</pre>
                <Button
                  variant="outlined"
                  size="sm"
                  icon="content_copy"
                  onClick={() =>
                    void copyToClipboard(REQUIRED_FRONTMATTER_EXAMPLE).then(() =>
                      onNotify?.(t("skillModal.package.frontmatterCopied"), "success"),
                    )
                  }
                >
                  {t("skillModal.package.copyTemplate")}
                </Button>
              </div>
            </div>
          )}

          <div className="remote-skill-list">
            {inspection.candidates.map((cand) => {
              const checked = selectedSlugs.includes(cand.slug);
              const checkboxId = `pkg-skill-${cand.slug}`;
              const taxonomy =
                cand.category && cand.subcategory
                  ? `${cand.category}/${cand.subcategory}`
                  : cand.category || null;
              return (
                <article
                  key={`${cand.author}/${cand.slug}`}
                  className={`remote-skill-item${cand.selectable ? "" : " is-blocked"}`}
                >
                  <div className="remote-skill-item__head">
                    <label htmlFor={checkboxId} className="remote-skill-item__check">
                      <input
                        id={checkboxId}
                        type="checkbox"
                        checked={checked}
                        disabled={!cand.selectable || submitting}
                        onChange={() => toggleSlug(cand.slug)}
                      />
                      <span className="remote-skill-item__title">{cand.title}</span>
                    </label>
                    <div className="remote-skill-item__badges">
                      {cand.version && (
                        <code className="plugin-card__version">v{cand.version}</code>
                      )}
                      {taxonomy && (
                        <span className="plugin-scope-chip is-ui">
                          <Icon name="category" size={12} />
                          <span>{taxonomy}</span>
                        </span>
                      )}
                      <span
                        className={`plugin-status-pill ${cand.selectable ? "is-success" : "is-danger"}`}
                      >
                        <Icon name={cand.selectable ? "check_circle" : "block"} size={12} />
                        <span>
                          {cand.revoked
                            ? t("skillModal.remote.statusRevoked")
                            : !cand.passedSecurity
                              ? t("skillModal.remote.statusBlocked")
                              : cand.shaMismatch
                                ? t("skillModal.remote.statusHashMismatch")
                                : !cand.metadataValid
                                  ? t("skillModal.package.statusMissingMeta")
                                  : t("skillModal.remote.statusPassed")}
                        </span>
                      </span>
                    </div>
                  </div>

                  <p className="remote-skill-item__desc">{cand.description}</p>

                  <div className="remote-skill-item__meta">
                    <code>{cand.uri}</code>
                    <span>{formatByteSize(cand.byteSize)}</span>
                    <code>sha256: {cand.sha256Hex.slice(0, 12)}</code>
                    {cand.fandom && (
                      <span>{t("skillModal.remote.fandom", { fandom: cand.fandom })}</span>
                    )}
                  </div>

                  {cand.metadataErrors.length > 0 && (
                    <div className="plugins-inline-banner is-danger" role="alert">
                      <Icon name="error" size={16} />
                      <ul className="plugins-inline-banner__text">
                        {cand.metadataErrors.map((errMsg, idx) => (
                          <li key={idx}>{errMsg}</li>
                        ))}
                      </ul>
                    </div>
                  )}

                  {cand.metadataWarnings.length > 0 && (
                    <div className="plugins-inline-banner is-warning" role="status">
                      <Icon name="warning" size={16} />
                      <ul className="plugins-inline-banner__text">
                        {cand.metadataWarnings.map((warnMsg, idx) => (
                          <li key={idx}>{warnMsg}</li>
                        ))}
                      </ul>
                    </div>
                  )}

                  {cand.revoked && (
                    <div className="plugins-inline-banner is-danger" role="alert">
                      <Icon name="gpp_bad" size={16} />
                      <span className="plugins-inline-banner__text">
                        {t("skillModal.remote.revokedBanner", {
                          advisory:
                            cand.revocationAdvisoryId ?? t("skillModal.remote.advisoryFallback"),
                          reason:
                            cand.revocationReason ?? t("skillModal.remote.revokedReasonFallback"),
                        })}
                      </span>
                    </div>
                  )}

                  {cand.report.findings.length > 0 && (
                    <div className="plugins-inline-banner is-danger" role="alert">
                      <Icon name="security" size={16} />
                      <ul className="plugins-inline-banner__text">
                        {cand.report.findings.map((finding, idx) => (
                          <li key={idx}>
                            {finding.line !== null && finding.line > 0
                              ? `${t("skillModal.remote.linePrefix", { line: finding.line })} `
                              : ""}
                            <strong>{finding.code}</strong>: {finding.message}
                          </li>
                        ))}
                      </ul>
                    </div>
                  )}

                  {cand.collisionMessage && (
                    <div className="plugins-inline-banner is-warning" role="status">
                      <Icon name="sync_problem" size={16} />
                      <span className="plugins-inline-banner__text">{cand.collisionMessage}</span>
                    </div>
                  )}
                </article>
              );
            })}
          </div>

          {hasSelectedCollision && (
            <label htmlFor={overwriteCheckboxId} className="remote-skill-item__check">
              <input
                id={overwriteCheckboxId}
                type="checkbox"
                checked={allowOverwrite}
                disabled={submitting}
                onChange={(e) => setAllowOverwrite(e.target.checked)}
              />
              <span>{t("skillModal.remote.overwriteConfirm")}</span>
            </label>
          )}
        </div>
      )}
    </ModalDialog>
  );
}
