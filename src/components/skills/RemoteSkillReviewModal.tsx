import { useEffect, useId, useMemo, useState } from "react";
import { useI18n } from "../../i18n";
import type { RemoteSkillInspectionDto } from "../../types/ipc";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { ModalDialog } from "../ui/ModalDialog";

export interface RemoteSkillReviewModalProps {
  open: boolean;
  inspection: RemoteSkillInspectionDto | null;
  submitting: boolean;
  onClose: () => void;
  onConfirm: (inspectionId: string, selectedSlugs: string[], allowOverwrite: boolean) => void;
}

function formatByteSize(bytes: number): string {
  if (!bytes || bytes < 1024) return `${bytes || 0} B`;
  return `${(bytes / 1024).toFixed(1)} KB`;
}

export function RemoteSkillReviewModal({
  open,
  inspection,
  submitting,
  onClose,
  onConfirm,
}: RemoteSkillReviewModalProps) {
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
    const defaults = inspection.skills
      .filter((s) => s.selectable && !s.collisionMessage)
      .map((s) => s.slug);
    setSelectedSlugs(defaults);
    setAllowOverwrite(false);
  }, [inspection]);

  const hasSelectedCollision = useMemo(() => {
    if (!inspection) return false;
    return inspection.skills.some(
      (s) => selectedSlugs.includes(s.slug) && Boolean(s.collisionMessage),
    );
  }, [inspection, selectedSlugs]);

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

  const selectableCount = inspection?.skills.filter((s) => s.selectable).length ?? 0;

  return (
    <ModalDialog
      open={open && Boolean(inspection)}
      onClose={() => {
        if (!submitting) onClose();
      }}
      title={t("skillModal.remote.title")}
      subtitle={
        inspection
          ? `${inspection.repo} (${inspection.releaseTag || inspection.branch} @ ${inspection.commitSha.slice(0, 7)})`
          : t("skillModal.remote.subtitleDefault")
      }
      icon="verified_user"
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
      {inspection && (
        <div className="skill-review-body">
          <div className="skill-review-meta-row">
            <span className="plugin-telemetry-chip">
              <Icon name="source" size={14} />
              <span>{inspection.repo}</span>
            </span>
            <span className="plugin-telemetry-chip">
              <Icon name="verified" size={14} />
              <span>{inspection.releaseTag || inspection.branch}</span>
            </span>
            <span className="plugin-telemetry-chip">
              <Icon name="commit" size={14} />
              <span>{inspection.commitSha.slice(0, 12)}</span>
            </span>
          </div>

          <div className="plugins-inline-banner is-info" role="note">
            <Icon name="shield" size={16} />
            <span className="plugins-inline-banner__text">
              {t("skillModal.remote.memoryBanner")}
            </span>
          </div>

          <div className="remote-skill-list">
            {inspection.skills.map((skill) => {
              const checked = selectedSlugs.includes(skill.slug);
              const checkboxId = `remote-skill-${skill.slug}`;
              return (
                <article
                  key={skill.slug}
                  className={`remote-skill-item${skill.selectable ? "" : " is-blocked"}`}
                >
                  <div className="remote-skill-item__head">
                    <label htmlFor={checkboxId} className="remote-skill-item__check">
                      <input
                        id={checkboxId}
                        type="checkbox"
                        checked={checked}
                        disabled={!skill.selectable || submitting}
                        onChange={() => toggleSlug(skill.slug)}
                      />
                      <span className="remote-skill-item__title">{skill.title}</span>
                    </label>
                    <div className="remote-skill-item__badges">
                      {skill.version && (
                        <code className="plugin-card__version">v{skill.version}</code>
                      )}
                      <span
                        className={`plugin-status-pill ${skill.selectable ? "is-success" : "is-danger"}`}
                      >
                        <Icon
                          name={skill.selectable ? "check_circle" : "block"}
                          size={12}
                        />
                        <span>
                          {skill.revoked
                            ? t("skillModal.remote.statusRevoked")
                            : !skill.passedSecurity
                              ? t("skillModal.remote.statusBlocked")
                              : skill.shaMismatch
                                ? t("skillModal.remote.statusHashMismatch")
                                : skill.versionError
                                  ? t("skillModal.remote.statusInvalidSemver")
                                  : t("skillModal.remote.statusPassed")}
                        </span>
                      </span>
                    </div>
                  </div>

                  <p className="remote-skill-item__desc">{skill.description}</p>

                  <div className="remote-skill-item__meta">
                    <code>{skill.author}/{skill.slug}</code>
                    <span>{formatByteSize(skill.byteSize)}</span>
                    <code>sha256: {skill.sha256Hex.slice(0, 12)}</code>
                    {skill.fandom && <span>{t("skillModal.remote.fandom", { fandom: skill.fandom })}</span>}
                  </div>

                  {skill.revoked && (
                    <div className="plugins-inline-banner is-danger" role="alert">
                      <Icon name="gpp_bad" size={16} />
                      <span className="plugins-inline-banner__text">
                        {t("skillModal.remote.revokedBanner", {
                          advisory: skill.revocationAdvisoryId ?? t("skillModal.remote.advisoryFallback"),
                          reason: skill.revocationReason ?? t("skillModal.remote.revokedReasonFallback"),
                        })}
                      </span>
                    </div>
                  )}

                  {skill.contentChangedWithoutVersionBump && (
                    <div className="plugins-inline-banner is-warning" role="alert">
                      <Icon name="warning" size={16} />
                      <span className="plugins-inline-banner__text">
                        {t("skillModal.remote.noBumpBanner", {
                          version: skill.previousVersion ?? skill.version ?? "",
                        })}
                      </span>
                    </div>
                  )}

                  {skill.versionError && (
                    <div className="plugins-inline-banner is-danger" role="alert">
                      <Icon name="error" size={16} />
                      <span className="plugins-inline-banner__text">{skill.versionError}</span>
                    </div>
                  )}

                  {skill.shaMismatch && (
                    <div className="plugins-inline-banner is-danger" role="alert">
                      <Icon name="fingerprint" size={16} />
                      <span className="plugins-inline-banner__text">
                        {t("skillModal.remote.shaMismatch")}
                      </span>
                    </div>
                  )}

                  {skill.collisionMessage && (
                    <div className="plugins-inline-banner is-warning" role="note">
                      <Icon name="warning" size={16} />
                      <span className="plugins-inline-banner__text">
                        {skill.collisionMessage}
                      </span>
                    </div>
                  )}

                  {skill.extraNonMdFiles.length > 0 && (
                    <div className="plugins-inline-banner is-warning" role="note">
                      <Icon name="folder_zip" size={16} />
                      <span className="plugins-inline-banner__text">
                        {t("skillModal.remote.extraFiles", {
                          files: skill.extraNonMdFiles.slice(0, 5).join(", "),
                        })}
                      </span>
                    </div>
                  )}

                  {skill.report.findings.length > 0 && (
                    <ul className="remote-skill-findings">
                      {skill.report.findings.map((finding, idx) => (
                        <li key={`${finding.code}-${idx}`}>
                          <strong>[{finding.code}]</strong>{" "}
                          {finding.line ? `${t("skillModal.remote.linePrefix", { line: finding.line })} ` : ""}
                          {finding.message}
                        </li>
                      ))}
                    </ul>
                  )}
                </article>
              );
            })}
          </div>

          {hasSelectedCollision && (
            <label htmlFor={overwriteCheckboxId} className="flags-ack-row">
              <input
                id={overwriteCheckboxId}
                type="checkbox"
                checked={allowOverwrite}
                onChange={(e) => setAllowOverwrite(e.target.checked)}
              />
              <span>
                {t("skillModal.remote.overwriteConfirm")}
              </span>
            </label>
          )}
        </div>
      )}
    </ModalDialog>
  );
}
