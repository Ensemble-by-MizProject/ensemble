import { useEffect, useId, useState } from "react";
import { useI18n } from "../../i18n";
import type { SkillSecurityReportDto } from "../../types/ipc";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { ModalDialog } from "../ui/ModalDialog";
import { ErrorStateCard, LoadingStateCard } from "../ui/StateCards";

export interface SkillSecurityReviewModalProps {
  open: boolean;
  sourcePath: string | null;
  report: SkillSecurityReportDto | null;
  loading: boolean;
  error: string | null;
  submitting: boolean;
  onRetry: () => void;
  onClose: () => void;
  onConfirm: (slugOverride?: string, authorOverride?: string) => void;
}

function formatByteSize(bytes: number): string {
  if (!bytes || bytes < 1024) return `${bytes || 0} B`;
  return `${(bytes / 1024).toFixed(1)} KB`;
}

function suggestSlug(fileName: string): string {
  const withoutExt = fileName.replace(/\.[^.]+$/, "");
  const clean = withoutExt
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9_-]+/g, "-")
    .replace(/^[-_]+|[-_]+$/g, "");
  return clean.slice(0, 64);
}

export function SkillSecurityReviewModal({
  open,
  sourcePath,
  report,
  loading,
  error,
  submitting,
  onRetry,
  onClose,
  onConfirm,
}: SkillSecurityReviewModalProps) {
  const { t } = useI18n();
  const authorInputId = useId();
  const slugInputId = useId();
  const [authorInput, setAuthorInput] = useState("local");
  const [authorError, setAuthorError] = useState<string | null>(null);
  const [slugInput, setSlugInput] = useState("");
  const [slugError, setSlugError] = useState<string | null>(null);

  useEffect(() => {
    if (report) {
      setAuthorInput("local");
      setAuthorError(null);
      setSlugInput(suggestSlug(report.fileName));
      setSlugError(null);
    } else {
      setAuthorInput("local");
      setAuthorError(null);
      setSlugInput("");
      setSlugError(null);
    }
  }, [report]);

  const validateSlugField = (raw: string, label: string): string | null => {
    const trimmed = raw.trim().toLowerCase();
    if (!trimmed) return null;
    if (trimmed.length < 2 || trimmed.length > 64) {
      return t("skillModal.local.errLength", { label });
    }
    if (!/^[a-z0-9][a-z0-9_-]*$/.test(trimmed)) {
      return t("skillModal.local.errChars", { label });
    }
    return null;
  };

  const handleConfirm = () => {
    if (!report?.allowed || submitting) return;
    const authorErr = validateSlugField(authorInput, t("skillModal.local.authorFieldName"));
    if (authorErr) {
      setAuthorError(authorErr);
      return;
    }
    const slugErr = validateSlugField(slugInput, t("skillModal.local.slugFieldName"));
    if (slugErr) {
      setSlugError(slugErr);
      return;
    }
    const cleanAuthor = authorInput.trim().toLowerCase();
    const cleanSlug = slugInput.trim().toLowerCase();
    onConfirm(cleanSlug || undefined, cleanAuthor || undefined);
  };

  const previewAuthor = authorInput.trim().toLowerCase() || "local";
  const previewSlug = slugInput.trim().toLowerCase() || "skill-name";

  return (
    <ModalDialog
      open={open}
      onClose={() => {
        if (!submitting) onClose();
      }}
      title={t("skillModal.local.title")}
      subtitle={
        sourcePath
          ? t("skillModal.local.subtitlePath", { path: sourcePath })
          : t("skillModal.local.subtitleDefault")
      }
      icon="verified_user"
      size="lg"
      protectedModal
      footer={
        <div className="security-review-footer">
          <span className="security-review-footer__meta">
            {report && !report.allowed && (
              <span className="security-review-footer__blocker">
                {t("skillModal.local.blocker")}
              </span>
            )}
          </span>
          <div className="security-review-footer__actions">
            <Button variant="text" onClick={onClose} disabled={submitting}>
              {t("skillModal.local.close")}
            </Button>
            <Button
              variant="primary"
              icon="upload_file"
              disabled={loading || Boolean(error) || !report?.allowed || submitting}
              onClick={handleConfirm}
            >
              {submitting ? t("skillModal.local.importing") : t("skillModal.local.importBtn")}
            </Button>
          </div>
        </div>
      }
    >
      {loading ? (
        <LoadingStateCard
          compact
          title={t("skillModal.local.loadingTitle")}
          detail={t("skillModal.local.loadingDetail")}
        />
      ) : error ? (
        <ErrorStateCard
          compact
          title={t("skillModal.local.errorTitle")}
          cause={error}
          retryLabel={t("skillModal.local.retry")}
          onRetry={onRetry}
        />
      ) : report ? (
        <div className="skill-review-body">
          <div
            className={`skill-review-verdict ${report.allowed ? "is-passed" : "is-blocked"}`}
            role={report.allowed ? "status" : "alert"}
          >
            <Icon name={report.allowed ? "check_circle" : "gpp_bad"} size={20} filled />
            <div className="skill-review-verdict__copy">
              <strong>
                {report.allowed
                  ? t("skillModal.local.passedTitle")
                  : t("skillModal.local.blockedTitle")}
              </strong>
              <span>{report.summary}</span>
            </div>
          </div>

          <div className="skill-review-meta-row">
            <span className="plugin-telemetry-chip">
              <Icon name="description" size={14} />
              <span>{report.fileName}</span>
            </span>
            <span className="plugin-telemetry-chip">
              <Icon name="straighten" size={14} />
              <span>
                {t("skillModal.local.linesMeta", {
                  size: formatByteSize(report.byteSize),
                  lines: report.lineCount,
                })}
              </span>
            </span>
            {report.sha256Hex && (
              <span className="plugin-telemetry-chip">
                <Icon name="fingerprint" size={14} />
                <span>SHA-256: {report.sha256Hex.slice(0, 12)}</span>
              </span>
            )}
          </div>

          {report.findings.length > 0 && (
            <div className="skill-review-findings">
              <h3 className="skill-review-findings__heading">
                {t("skillModal.local.findingsHeading", { count: report.findings.length })}
              </h3>
              <ul className="skill-review-findings__list">
                {report.findings.map((finding, idx) => (
                  <li key={`${finding.code}-${finding.line ?? "file"}-${idx}`} className="skill-finding-item">
                    <div className="skill-finding-item__top">
                      <span className="skill-finding-item__code">{finding.code}</span>
                      {finding.line !== null && (
                        <span className="skill-finding-item__line">
                          {t("skillModal.local.lineNum", { line: finding.line })}
                        </span>
                      )}
                    </div>
                    <p className="skill-finding-item__msg">{finding.message}</p>
                    {finding.excerpt && (
                      <code className="skill-finding-item__excerpt">{finding.excerpt}</code>
                    )}
                  </li>
                ))}
              </ul>
            </div>
          )}

          {report.allowed && (
            <div className="skill-slug-field">
              <label htmlFor={authorInputId} className="skill-slug-field__label">
                {t("skillModal.local.authorLabel")}
              </label>
              <input
                id={authorInputId}
                type="text"
                className={`skill-slug-field__input${authorError ? " has-error" : ""}`}
                value={authorInput}
                onChange={(e) => {
                  setAuthorInput(e.target.value);
                  setAuthorError(null);
                }}
                placeholder={t("skillModal.local.authorPlaceholder")}
                aria-invalid={Boolean(authorError)}
              />
              {authorError && (
                <div className="security-repo-form__feedback is-error" role="alert">
                  <Icon name="error" size={14} />
                  <span>{authorError}</span>
                </div>
              )}

              <label htmlFor={slugInputId} className="skill-slug-field__label">
                {t("skillModal.local.slugLabel")}
              </label>
              <input
                id={slugInputId}
                type="text"
                className={`skill-slug-field__input${slugError ? " has-error" : ""}`}
                value={slugInput}
                onChange={(e) => {
                  setSlugInput(e.target.value);
                  setSlugError(null);
                }}
                placeholder={t("skillModal.local.slugPlaceholder")}
                aria-invalid={Boolean(slugError)}
              />
              <span className="skill-slug-field__hint">
                {t("skillModal.local.storedHint")}{" "}
                <code>ensemble://skills/community/{previewAuthor}/{previewSlug}</code>.
              </span>
              {slugError && (
                <div className="security-repo-form__feedback is-error" role="alert">
                  <Icon name="error" size={14} />
                  <span>{slugError}</span>
                </div>
              )}
            </div>
          )}
        </div>
      ) : null}
    </ModalDialog>
  );
}
