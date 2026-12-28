import { Fragment, useCallback, useEffect, useId, useMemo, useState, type FormEvent } from "react";
import { useI18n } from "../../i18n";
import {
  COMMENT_AUTHOR_MAX_LENGTH,
  COMMENT_MAX_LENGTH,
  sanitizeSingleLineText,
  tokenizeSafeCommentLines,
  validateAndSanitizeComment,
} from "../../lib/commentSanitize";
import { api, copyToClipboard } from "../../lib/tauri";
import type {
  EnrichedCatalogPackDto,
  EnrichedCatalogSkillDto,
  MarketplaceCommentDto,
  MarketplaceCommentTargetType,
  MizProjectAccountStatusDto,
  RevocationAdvisoryDto,
  SamplePluginCatalogItemDto,
} from "../../types/ipc";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { M3LoadingIndicator } from "../ui/M3LoadingIndicator";
import { EmptyStateCard, ErrorStateCard } from "../ui/StateCards";
import { AltchaStatusBadge, type AltchaBadgeStatus } from "./AltchaStatusBadge";

type ReportReasonValue =
  | "spam"
  | "harassment"
  | "profanity"
  | "malicious_code"
  | "impersonation"
  | "other";

const REPORT_REASON_VALUES: ReportReasonValue[] = [
  "spam",
  "harassment",
  "profanity",
  "malicious_code",
  "impersonation",
  "other",
];

export type MarketplaceItemDetailTarget =
  | {
      kind: "skill";
      skill: EnrichedCatalogSkillDto;
      pack: EnrichedCatalogPackDto | null;
      advisory: RevocationAdvisoryDto | null;
    }
  | {
      kind: "pack";
      pack: EnrichedCatalogPackDto;
      skills: EnrichedCatalogSkillDto[];
      advisory: RevocationAdvisoryDto | null;
    }
  | {
      kind: "plugin";
      plugin: SamplePluginCatalogItemDto;
      advisory: RevocationAdvisoryDto | null;
    };

export interface MarketplaceItemDetailViewProps {
  target: MarketplaceItemDetailTarget;
  portalUrl: string;
  skipRemoteScouring: boolean;
  inspectingKey: string | null;
  onBack: () => void;
  onSelectSkill: (skillId: string) => void;
  onSelectPack: (repo: string) => void;
  onInspectSkill: (skill: EnrichedCatalogSkillDto) => void;
  onInspectPack: (repo: string, ownerId: number) => void;
  onManagePlugins: () => void;
  onNotify: (message: string, tone?: "info" | "success" | "warning" | "danger") => void;
  accountStatus?: MizProjectAccountStatusDto | null;
}

function formatByteSize(bytes: number): string {
  if (!bytes || bytes < 1024) return `${bytes || 0} B`;
  return `${(bytes / 1024).toFixed(1)} KB`;
}

function formatUtcTimestamp(iso: string, fallback: string): string {
  if (!iso) return fallback;
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return `${d.toISOString().replace("T", " ").slice(0, 16)} UTC`;
}

function buildCommentTarget(target: MarketplaceItemDetailTarget): {
  targetType: MarketplaceCommentTargetType;
  targetId: string;
  portalPath: string;
} {
  if (target.kind === "skill") {
    const [owner = "", repo = ""] = target.skill.repo.split("/");
    return {
      targetType: "skill",
      targetId: `${target.skill.repo.toLowerCase()}#${target.skill.slug.toLowerCase()}`,
      portalPath: `/skill/${encodeURIComponent(owner)}/${encodeURIComponent(repo)}/${encodeURIComponent(target.skill.slug)}`,
    };
  }
  if (target.kind === "pack") {
    const [owner = "", repo = ""] = target.pack.repo.split("/");
    return {
      targetType: "pack",
      targetId: target.pack.repo.toLowerCase(),
      portalPath: `/pack/${encodeURIComponent(owner)}/${encodeURIComponent(repo)}`,
    };
  }
  return {
    targetType: "plugin",
    targetId: target.plugin.id.toLowerCase(),
    portalPath: `/plugins/${encodeURIComponent(target.plugin.id)}`,
  };
}

function SafeCommentBody({ markdown }: { markdown: string }) {
  const paragraphs = tokenizeSafeCommentLines(markdown);
  if (paragraphs.length === 0) {
    return null;
  }

  return (
    <div className="marketplace-comment-item__body">
      {paragraphs.map((paragraph, pIdx) => (
        <p key={pIdx}>
          {paragraph.lines.map((line, lIdx) => (
            <Fragment key={lIdx}>
              {lIdx > 0 && <br />}
              {line.map((token, tIdx) => {
                if (token.kind === "bold") return <strong key={tIdx}>{token.value}</strong>;
                if (token.kind === "italic") return <em key={tIdx}>{token.value}</em>;
                if (token.kind === "code") return <code key={tIdx}>{token.value}</code>;
                return <Fragment key={tIdx}>{token.value}</Fragment>;
              })}
            </Fragment>
          ))}
        </p>
      ))}
    </div>
  );
}

export function MarketplaceItemDetailView({
  target,
  portalUrl,
  skipRemoteScouring,
  inspectingKey,
  onBack,
  onSelectSkill,
  onSelectPack,
  onInspectSkill,
  onInspectPack,
  onManagePlugins,
  onNotify,
  accountStatus,
}: MarketplaceItemDetailViewProps) {
  const { t } = useI18n();
  const bodyInputId = useId();
  const reportReasonOptions = useMemo(
    () =>
      REPORT_REASON_VALUES.map((value) => ({
        value,
        label: t(`marketplace.comments.reason.${value}`),
      })),
    [t],
  );

  const { targetType, targetId, portalPath } = buildCommentTarget(target);

  const [comments, setComments] = useState<MarketplaceCommentDto[]>([]);
  const [loadingComments, setLoadingComments] = useState(true);
  const [commentsError, setCommentsError] = useState<string | null>(null);
  const [effectivePortalUrl, setEffectivePortalUrl] = useState(portalUrl);
  const [threadLocked, setThreadLocked] = useState(false);
  const [threadLockReason, setThreadLockReason] = useState<string | null>(null);
  const [targetExists, setTargetExists] = useState(true);

  const [body, setBody] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);
  const [altchaStatus, setAltchaStatus] = useState<AltchaBadgeStatus>("ready");
  const [altchaError, setAltchaError] = useState<string | null>(null);

  const [editingId, setEditingId] = useState<string | null>(null);
  const [editBody, setEditBody] = useState("");
  const [savingEdit, setSavingEdit] = useState(false);

  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [deletingId, setDeletingId] = useState<string | null>(null);

  const [reportingComment, setReportingComment] = useState<MarketplaceCommentDto | null>(null);
  const [reportReason, setReportReason] = useState<ReportReasonValue>("spam");
  const [reportDetails, setReportDetails] = useState("");
  const [submittingReport, setSubmittingReport] = useState(false);
  const [reportError, setReportError] = useState<string | null>(null);

  const isSignedIn = Boolean(accountStatus?.signedIn && accountStatus.user);
  const lockedAuthor =
    isSignedIn && accountStatus?.user
      ? accountStatus.user.displayName || accountStatus.user.username
      : "";

  const advisoryId =
    target.kind === "skill"
      ? target.advisory?.advisoryId ?? target.skill.revocationAdvisoryId
      : target.kind === "pack"
        ? target.advisory?.advisoryId ?? target.pack.revocationAdvisoryId
        : target.advisory?.advisoryId ?? null;

  const advisorySeverity =
    target.advisory?.severity ??
    (target.kind === "skill" ? target.skill.revocationSeverity : null) ??
    "high";

  const advisoryReason =
    target.advisory?.reason ??
    (target.kind === "skill"
      ? target.skill.revocationReason
      : target.kind === "pack"
        ? target.pack.revocationReason
        : null) ??
    t("marketplace.detail.advisoryReasonFallback");

  const isRevoked = Boolean(
    target.kind === "skill"
      ? target.skill.revoked || target.advisory
      : target.kind === "pack"
        ? target.pack.revoked || target.advisory
        : target.advisory,
  );

  const loadComments = useCallback(async () => {
    setLoadingComments(true);
    setCommentsError(null);
    try {
      const res = await api.fetchMarketplaceComments(targetType, targetId);
      setComments(res.comments);
      setEffectivePortalUrl(res.portalUrl || portalUrl);
      setThreadLocked(Boolean(res.locked));
      setThreadLockReason(res.lockReason ?? null);
      setTargetExists(res.targetExists !== false);
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setCommentsError(message || t("marketplace.comments.loadErrorFallback"));
    } finally {
      setLoadingComments(false);
    }
  }, [targetType, targetId, portalUrl, t]);

  useEffect(() => {
    setFormError(null);
    setEditingId(null);
    setConfirmDeleteId(null);
    setReportingComment(null);
    setReportError(null);
    setAltchaStatus("ready");
    setAltchaError(null);
    void loadComments();
  }, [loadComments]);

  const openAdvisoryPage = (id: string) => {
    void api
      .openMarketplacePortalUrl(`/advisories/${encodeURIComponent(id)}`)
      .catch((err) => {
        const message = err instanceof Error ? err.message : String(err);
        onNotify(message, "warning");
      });
  };

  const openPortalItemPage = () => {
    void api.openMarketplacePortalUrl(portalPath).catch((err) => {
      const message = err instanceof Error ? err.message : String(err);
      onNotify(message, "warning");
    });
  };

  const handleSubmit = async (event: FormEvent) => {
    event.preventDefault();
    setFormError(null);
    setAltchaError(null);

    if (!isSignedIn) {
      setFormError(t("marketplace.comments.errSignIn"));
      return;
    }

    const checked = validateAndSanitizeComment({
      author: lockedAuthor,
      tag: "",
      markdown: body,
      maxLength: COMMENT_MAX_LENGTH,
    });

    if (!checked.ok) {
      setFormError(checked.error);
      return;
    }

    setSubmitting(true);
    setAltchaStatus("solving");
    try {
      const res = await api.postMarketplaceComment(
        targetType,
        targetId,
        checked.author,
        "",
        checked.markdown,
      );
      setComments(res.comments);
      setEffectivePortalUrl(res.portalUrl || portalUrl);
      setBody("");
      setAltchaStatus("verified");
      onNotify(t("marketplace.comments.toastPosted"), "success");
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      if (message.toLowerCase().includes("altcha") || message.toLowerCase().includes("verification")) {
        setAltchaStatus("error");
        setAltchaError(message);
      } else {
        setAltchaStatus("ready");
      }
      setFormError(message || t("marketplace.comments.errPost"));
    } finally {
      setSubmitting(false);
    }
  };

  const handleSaveEdit = async (commentId: string) => {
    setFormError(null);
    const checked = validateAndSanitizeComment({
      author: lockedAuthor || "member",
      tag: "",
      markdown: editBody,
      maxLength: COMMENT_MAX_LENGTH,
    });
    if (!checked.ok) {
      setFormError(checked.error);
      return;
    }
    setSavingEdit(true);
    setAltchaStatus("solving");
    try {
      const res = await api.editMarketplaceComment(
        commentId,
        targetType,
        targetId,
        checked.markdown,
      );
      setComments(res.comments);
      setEditingId(null);
      setEditBody("");
      setAltchaStatus("verified");
      onNotify(t("marketplace.comments.toastUpdated"), "success");
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setAltchaStatus("error");
      setAltchaError(message);
      setFormError(message || t("marketplace.comments.errUpdate"));
    } finally {
      setSavingEdit(false);
    }
  };

  const handleDeleteComment = async (commentId: string) => {
    setFormError(null);
    setDeletingId(commentId);
    try {
      const res = await api.deleteMarketplaceComment(commentId, targetType, targetId);
      setComments(res.comments);
      setConfirmDeleteId(null);
      onNotify(t("marketplace.comments.toastDeleted"), "info");
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setFormError(message || t("marketplace.comments.errDelete"));
    } finally {
      setDeletingId(null);
    }
  };

  const handleSubmitReport = async (event: FormEvent) => {
    event.preventDefault();
    if (!reportingComment) return;
    setReportError(null);

    const trimmedDetails = reportDetails.trim();
    if (trimmedDetails.length < 10 || trimmedDetails.length > 1000) {
      setReportError(t("marketplace.comments.errReportLen"));
      return;
    }

    setSubmittingReport(true);
    setAltchaStatus("solving");
    try {
      await api.reportMarketplaceComment(
        "comment",
        reportingComment.author,
        reportingComment.id,
        reportReason,
        trimmedDetails,
      );
      setReportingComment(null);
      setReportDetails("");
      setAltchaStatus("verified");
      onNotify(t("marketplace.comments.toastReported"), "success");
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setAltchaStatus("error");
      setAltchaError(message);
      setReportError(message || t("marketplace.comments.errReport"));
    } finally {
      setSubmittingReport(false);
    }
  };

  const headingTitle =
    target.kind === "skill"
      ? target.skill.title
      : target.kind === "pack"
        ? target.pack.repo
        : target.plugin.name;

  const trimmedBodyLen = body.replace(/\r\n|\r/g, "\n").trim().length;
  const isOverLimit = trimmedBodyLen > COMMENT_MAX_LENGTH || body.length > COMMENT_MAX_LENGTH;

  return (
    <div className="marketplace-detail">
      <div className="marketplace-detail__nav">
        <Button variant="text" size="sm" icon="arrow_back" onClick={onBack}>
          {t("marketplace.detail.back")}
        </Button>
        {target.kind === "skill" && target.pack && (
          <Button
            variant="text"
            size="sm"
            icon="folder_zip"
            onClick={() => onSelectPack(target.skill.repo)}
          >
            {t("marketplace.detail.packLink", { repo: target.skill.repo })}
          </Button>
        )}
      </div>

      {isRevoked && (
        <div className="plugins-inline-banner is-danger" role="alert">
          <Icon name="gpp_bad" size={18} />
          <span className="plugins-inline-banner__text">
            <strong>
              {advisoryId ? `${advisoryId} (${advisorySeverity.toUpperCase()})` : t("marketplace.status.revoked")}:
            </strong>{" "}
            {advisoryReason}
          </span>
          {advisoryId && (
            <Button
              variant="outlined"
              size="sm"
              icon="open_in_new"
              onClick={() => openAdvisoryPage(advisoryId)}
            >
              {t("marketplace.detail.viewAdvisory")}
            </Button>
          )}
        </div>
      )}

      <header className="marketplace-detail__hero">
        <div className="marketplace-detail__hero-main">
          <div className="marketplace-detail__eyebrow-row">
            <span className="plugin-scope-chip is-ui">
              <Icon
                name={
                  target.kind === "skill"
                    ? "menu_book"
                    : target.kind === "pack"
                      ? "folder_zip"
                      : "extension"
                }
                size={13}
              />
              <span>
                {target.kind === "skill"
                  ? "SKILL.md"
                  : target.kind === "pack"
                    ? t("marketplace.detail.kindPack")
                    : t("marketplace.detail.kindPlugin")}
              </span>
            </span>
            {target.kind === "skill" && (
              <code className="plugin-card__version">v{target.skill.version}</code>
            )}
            {target.kind === "plugin" && (
              <code className="plugin-card__version">v{target.plugin.version}</code>
            )}
            {target.kind === "pack" && (
              <code className="plugin-card__version">{target.pack.releaseTag || target.pack.branch}</code>
            )}
            {isRevoked ? (
              <span className="plugin-status-pill is-danger">
                <Icon name="gpp_bad" size={12} />
                <span>{t("marketplace.status.revoked")}</span>
              </span>
            ) : target.kind === "skill" && target.skill.installed ? (
              <span className="plugin-status-pill is-success">
                <Icon name="check_circle" size={12} />
                <span>{t("marketplace.status.installed")}</span>
              </span>
            ) : target.kind === "plugin" && target.plugin.installed ? (
              <span className="plugin-status-pill is-success">
                <Icon name="check_circle" size={12} />
                <span>{t("marketplace.status.installed")}</span>
              </span>
            ) : target.kind === "plugin" ? (
              <span className="plugin-status-pill">{t("marketplace.detail.sampleCatalog")}</span>
            ) : null}
          </div>

          <h2 className="marketplace-detail__title">{headingTitle}</h2>

          <p className="marketplace-detail__desc">
            {target.kind === "skill"
              ? target.skill.description
              : target.kind === "pack"
                ? t("marketplace.detail.packDesc", {
                    count: target.pack.skillCount,
                    ref: target.pack.releaseTag || target.pack.branch,
                  })
                : target.plugin.description}
          </p>
        </div>

        <div className="marketplace-detail__hero-actions">
          {target.kind === "skill" && (
            <>
              <Button
                variant="outlined"
                size="sm"
                icon="content_copy"
                disabled={isRevoked}
                onClick={() =>
                  void copyToClipboard(target.skill.installSpec).then(() =>
                    onNotify(
                      t("marketplace.skills.copiedSpec", { slug: target.skill.slug }),
                      "success",
                    ),
                  )
                }
              >
                {t("marketplace.skills.copySpec")}
              </Button>
              <Button
                variant="primary"
                size="sm"
                icon="verified_user"
                disabled={isRevoked || skipRemoteScouring || inspectingKey === target.skill.id}
                onClick={() => onInspectSkill(target.skill)}
              >
                {skipRemoteScouring
                  ? t("marketplace.skills.dummyFixture")
                  : inspectingKey === target.skill.id
                    ? t("marketplace.skills.checking")
                    : t("marketplace.skills.inspectInstall")}
              </Button>
            </>
          )}

          {target.kind === "pack" && (
            <>
              <Button
                variant="outlined"
                size="sm"
                icon="content_copy"
                disabled={isRevoked}
                onClick={() =>
                  void copyToClipboard(`https://github.com/${target.pack.repo}`).then(() =>
                    onNotify(
                      t("marketplace.packs.copiedUrl", {
                        url: `https://github.com/${target.pack.repo}`,
                      }),
                      "success",
                    ),
                  )
                }
              >
                {t("marketplace.plugins.copyRepoUrl")}
              </Button>
              <Button
                variant="primary"
                size="sm"
                icon="verified_user"
                disabled={isRevoked || skipRemoteScouring || inspectingKey === target.pack.repo}
                onClick={() => onInspectPack(target.pack.repo, target.pack.ownerId)}
              >
                {skipRemoteScouring
                  ? t("marketplace.skills.dummyFixture")
                  : inspectingKey === target.pack.repo
                    ? t("marketplace.packs.scanning")
                    : t("marketplace.packs.inspectPack")}
              </Button>
            </>
          )}

          {target.kind === "plugin" && (
            <Button variant="primary" size="sm" icon="extension" onClick={onManagePlugins}>
              {t("marketplace.detail.manageInPlugins")}
            </Button>
          )}

          <Button
            variant="outlined"
            size="sm"
            icon="open_in_new"
            onClick={openPortalItemPage}
          >
            {t("marketplace.detail.openPortal")}
          </Button>
        </div>
      </header>

      <div className="marketplace-detail__grid">
        <div className="marketplace-detail__col">
          {target.kind === "skill" && (
            <article className="marketplace-detail__card">
              <div className="marketplace-detail__card-head">
                <h3 className="marketplace-detail__card-title">
                  {t("marketplace.detail.provenanceTitle")}
                </h3>
                <code className="plugin-card__version">{target.skill.releaseTag || target.skill.branch}</code>
              </div>

              <dl className="marketplace-detail__spec-list">
                <div>
                  <dt>{t("marketplace.detail.author")}</dt>
                  <dd>{target.skill.author}</dd>
                </div>
                <div>
                  <dt>{t("marketplace.detail.ownerId")}</dt>
                  <dd>
                    <code>{target.skill.ownerId}</code>
                  </dd>
                </div>
                <div>
                  <dt>{t("marketplace.detail.repository")}</dt>
                  <dd>
                    <button
                      type="button"
                      className="marketplace-inline-link"
                      onClick={() => onSelectPack(target.skill.repo)}
                    >
                      {target.skill.repo}
                    </button>
                  </dd>
                </div>
                <div>
                  <dt>{t("marketplace.detail.commitSha")}</dt>
                  <dd>
                    <code>{target.skill.commitSha}</code>
                  </dd>
                </div>
                <div>
                  <dt>{t("marketplace.detail.fileSize")}</dt>
                  <dd>
                    {formatByteSize(target.skill.byteSize)}{" "}
                    {t("marketplace.detail.bytesSuffix", { bytes: target.skill.byteSize })}
                  </dd>
                </div>
                {target.skill.category && (
                  <div>
                    <dt>{t("marketplace.detail.category")}</dt>
                    <dd>
                      <code>
                        {target.skill.subcategory
                          ? `${target.skill.category}/${target.skill.subcategory}`
                          : target.skill.category}
                      </code>
                    </dd>
                  </div>
                )}
                {target.skill.fandom && (
                  <div>
                    <dt>{t("marketplace.detail.fandom")}</dt>
                    <dd>{target.skill.fandom}</dd>
                  </div>
                )}
              </dl>

              {target.skill.tags.length > 0 && (
                <div className="marketplace-tag-row">
                  {target.skill.tags.map((tItem) => (
                    <span key={tItem} className="marketplace-tag-chip">
                      {tItem}
                    </span>
                  ))}
                </div>
              )}

              <div className="marketplace-detail__hash-block">
                <span className="marketplace-detail__label">{t("marketplace.detail.sha256Label")}</span>
                <div className="marketplace-detail__code-box">{target.skill.sha256}</div>
                <Button
                  variant="outlined"
                  size="sm"
                  icon="content_copy"
                  disabled={isRevoked}
                  onClick={() =>
                    void copyToClipboard(target.skill.sha256).then(() =>
                      onNotify(t("marketplace.detail.copiedSha256"), "success"),
                    )
                  }
                >
                  {t("marketplace.detail.copySha256")}
                </Button>
              </div>
            </article>
          )}

          {target.kind === "pack" && (
            <>
              <article className="marketplace-detail__card">
                <div className="marketplace-detail__card-head">
                  <h3 className="marketplace-detail__card-title">
                    {t("marketplace.detail.packMetadata")}
                  </h3>
                  <code className="plugin-card__version">
                    {t("marketplace.detail.skillsCount", { count: target.pack.skillCount })}
                  </code>
                </div>
                <dl className="marketplace-detail__spec-list">
                  <div>
                    <dt>{t("marketplace.detail.owner")}</dt>
                    <dd>{target.pack.owner}</dd>
                  </div>
                  <div>
                    <dt>{t("marketplace.detail.ownerId")}</dt>
                    <dd>
                      <code>{target.pack.ownerId}</code>
                    </dd>
                  </div>
                  <div>
                    <dt>{t("marketplace.detail.sealedTag")}</dt>
                    <dd>
                      <code>{target.pack.releaseTag || target.pack.branch}</code>
                    </dd>
                  </div>
                  <div>
                    <dt>{t("marketplace.detail.commitSha")}</dt>
                    <dd>
                      <code>{target.pack.commitSha}</code>
                    </dd>
                  </div>
                  <div>
                    <dt>{t("marketplace.detail.indexed")}</dt>
                    <dd>
                      {formatUtcTimestamp(target.pack.fetchedAt, t("marketplace.detail.unknownTime"))}
                    </dd>
                  </div>
                </dl>
              </article>

              <article className="marketplace-detail__card">
                <div className="marketplace-detail__card-head">
                  <h3 className="marketplace-detail__card-title">
                    {t("marketplace.detail.includedSkills", { count: target.skills.length })}
                  </h3>
                </div>
                {target.skills.length === 0 ? (
                  <p className="marketplace-detail__muted">
                    {t("marketplace.detail.noPackSkills")}
                  </p>
                ) : (
                  <div className="marketplace-pack-skill-list">
                    {target.skills.map((skill) => (
                      <div key={skill.id} className="marketplace-pack-skill-row">
                        <div className="marketplace-pack-skill-row__info">
                          <button
                            type="button"
                            className="plugin-card__name-btn"
                            onClick={() => onSelectSkill(skill.id)}
                          >
                            {skill.title}
                          </button>
                          <div className="plugin-card__meta">
                            <code className="plugin-card__version">v{skill.version}</code>
                            <span className="plugin-card__dot" aria-hidden="true">
                              ·
                            </span>
                            <span>{formatByteSize(skill.byteSize)}</span>
                            {skill.revoked && (
                              <span className="plugin-status-pill is-danger">
                                <Icon name="gpp_bad" size={12} />
                                <span>{t("marketplace.status.revoked")}</span>
                              </span>
                            )}
                          </div>
                        </div>
                        <div className="marketplace-pack-skill-row__actions">
                          {skill.revoked && skill.revocationAdvisoryId && (
                            <Button
                              variant="outlined"
                              size="sm"
                              icon="open_in_new"
                              onClick={() => openAdvisoryPage(skill.revocationAdvisoryId!)}
                            >
                              {t("marketplace.viewAdvisory")}
                            </Button>
                          )}
                          <Button
                            variant="outlined"
                            size="sm"
                            icon="forum"
                            onClick={() => onSelectSkill(skill.id)}
                          >
                            {t("marketplace.skills.detailsComments")}
                          </Button>
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </article>
            </>
          )}

          {target.kind === "plugin" && (
            <article className="marketplace-detail__card">
              <div className="marketplace-detail__card-head">
                <h3 className="marketplace-detail__card-title">
                  {t("marketplace.detail.pluginMetadata")}
                </h3>
                <code className="plugin-card__version">.er</code>
              </div>

              <dl className="marketplace-detail__spec-list">
                <div>
                  <dt>{t("marketplace.detail.author")}</dt>
                  <dd>{target.plugin.author}</dd>
                </div>
                <div>
                  <dt>{t("marketplace.detail.category")}</dt>
                  <dd>{target.plugin.category}</dd>
                </div>
                <div>
                  <dt>{t("marketplace.detail.packageFile")}</dt>
                  <dd>
                    <code>{target.plugin.filename}</code>
                  </dd>
                </div>
                <div>
                  <dt>{t("marketplace.detail.runtime")}</dt>
                  <dd>
                    <code>#![forbid(unsafe_code)]</code> {t("marketplace.detail.runtimeValue")}
                  </dd>
                </div>
              </dl>

              <div className="plugin-card__scopes">
                {target.plugin.scopes.map((scope) => (
                  <span
                    key={scope.label}
                    className={`plugin-scope-chip is-${scope.kind}`}
                  >
                    <Icon name={scope.kind === "network" ? "public" : "shield_lock"} size={13} />
                    <span>{scope.label}</span>
                  </span>
                ))}
              </div>
            </article>
          )}
        </div>

        <aside className="marketplace-detail__col marketplace-comments" aria-label={t("marketplace.comments.aria")}>
          <article className="marketplace-detail__card">
            <div className="marketplace-detail__card-head">
              <div>
                <h3 className="marketplace-detail__card-title">
                  {t("marketplace.comments.title", { count: comments.length })}
                </h3>
                <p className="marketplace-detail__muted">
                  {t("marketplace.comments.syncedWith", { url: effectivePortalUrl })}
                </p>
              </div>
              <Button
                variant="outlined"
                size="sm"
                icon="refresh"
                disabled={loadingComments}
                onClick={() => void loadComments()}
              >
                {t("marketplace.refreshBtn")}
              </Button>
            </div>

            {isRevoked ? (
              <div className="plugins-inline-banner is-danger" role="alert">
                <Icon name="lock" size={16} />
                <span className="plugins-inline-banner__text">
                  {t("marketplace.comments.lockedRevoked", {
                    advisoryPart: advisoryId ? ` (${advisoryId})` : "",
                  })}
                </span>
                {advisoryId && (
                  <Button
                    variant="outlined"
                    size="sm"
                    icon="open_in_new"
                    onClick={() => openAdvisoryPage(advisoryId)}
                  >
                    {t("marketplace.detail.viewAdvisory")}
                  </Button>
                )}
              </div>
            ) : !targetExists ? (
              <div className="plugins-inline-banner is-warning" role="alert">
                <Icon name="info" size={16} />
                <span className="plugins-inline-banner__text">
                  {t("marketplace.comments.notPublished")}
                </span>
              </div>
            ) : threadLocked ? (
              <div className="plugins-inline-banner is-warning" role="alert">
                <Icon name="lock" size={16} />
                <span className="plugins-inline-banner__text">
                  {t("marketplace.comments.threadLocked", {
                    reasonPart: threadLockReason ? `: ${threadLockReason}` : ".",
                  })}
                </span>
              </div>
            ) : !isSignedIn ? (
              <div className="plugins-inline-banner" role="note">
                <Icon name="account_circle" size={16} />
                <span className="plugins-inline-banner__text">
                  {t("marketplace.comments.signInPrompt")}
                </span>
              </div>
            ) : (
              <form className="marketplace-comment-form" onSubmit={(e) => void handleSubmit(e)}>
                {accountStatus?.user && (
                  <p className="marketplace-detail__muted" role="status">
                    {t("marketplace.comments.signedInAs")} <strong>{lockedAuthor}</strong> (
                    <code>{accountStatus.user.handle}</code>, {t("marketplace.comments.accountSuffix")})
                  </p>
                )}

                <div className="marketplace-comment-field">
                  <label htmlFor={bodyInputId}>{t("marketplace.comments.label")}</label>
                  <textarea
                    id={bodyInputId}
                    className="marketplace-comment-textarea"
                    rows={4}
                    maxLength={COMMENT_MAX_LENGTH}
                    required
                    placeholder={t("marketplace.comments.placeholder")}
                    value={body}
                    onChange={(e) => setBody(e.target.value)}
                  />
                </div>

                <div className="marketplace-comment-form__footer">
                  <div className="marketplace-comment-form__meta">
                    <span className="marketplace-detail__muted">
                      {t("marketplace.comments.hint", { max: COMMENT_MAX_LENGTH })}
                    </span>
                    <AltchaStatusBadge status={altchaStatus} errorMessage={altchaError} />
                  </div>
                  <div className="marketplace-comment-form__submit">
                    <span
                      className={`marketplace-comment-counter${body.length >= COMMENT_MAX_LENGTH ? " is-limit" : ""}`}
                    >
                      {t("marketplace.comments.counter", {
                        count: body.length,
                        max: COMMENT_MAX_LENGTH,
                      })}
                    </span>
                    <Button
                      variant="primary"
                      size="sm"
                      icon="send"
                      type="submit"
                      disabled={submitting || isOverLimit}
                    >
                      {submitting
                        ? t("marketplace.comments.posting")
                        : t("marketplace.comments.postBtn")}
                    </Button>
                  </div>
                </div>

                {formError && (
                  <div className="plugins-inline-banner is-danger" role="alert">
                    <Icon name="error" size={16} />
                    <span className="plugins-inline-banner__text">{formError}</span>
                  </div>
                )}
              </form>
            )}

            <div className="marketplace-comment-list">
              {loadingComments ? (
                <div className="marketplace-comment-loading" role="status">
                  <M3LoadingIndicator
                    size="compact"
                    contained={false}
                    label={t("marketplace.comments.loading")}
                  />
                </div>
              ) : commentsError ? (
                <ErrorStateCard
                  title={t("marketplace.comments.loadErrorTitle")}
                  cause={`${commentsError} (${effectivePortalUrl})`}
                  retryLabel={t("marketplace.retry")}
                  onRetry={() => void loadComments()}
                />
              ) : comments.length === 0 ? (
                <EmptyStateCard
                  icon="forum"
                  title={t("marketplace.comments.emptyTitle")}
                  description={
                    isRevoked
                      ? t("marketplace.comments.emptyRevoked")
                      : t("marketplace.comments.emptyDesc")
                  }
                />
              ) : (
                comments.map((comment) => {
                  const safeAuthor =
                    sanitizeSingleLineText(comment.author, COMMENT_AUTHOR_MAX_LENGTH) ||
                    t("marketplace.comments.readerFallback");
                  const isEditing = editingId === comment.id;
                  const isConfirmingDelete = confirmDeleteId === comment.id;
                  const isReporting = reportingComment?.id === comment.id;
                  const canEdit = Boolean(comment.canEdit && !isRevoked && !threadLocked);
                  const canDelete = Boolean(comment.canDelete);
                  const canReport = Boolean(isSignedIn && !comment.canEdit);

                  return (
                    <article key={comment.id} className="marketplace-comment-item">
                      <header className="marketplace-comment-item__head">
                        <div className="marketplace-comment-item__author-row">
                          <span className="marketplace-comment-item__avatar" aria-hidden="true">
                            {safeAuthor.slice(0, 1).toUpperCase()}
                          </span>
                          <span className="marketplace-comment-item__author">{safeAuthor}</span>
                          {comment.isEdited && (
                            <span className="marketplace-comment-item__edited">
                              {t("marketplace.comments.edited")}
                            </span>
                          )}
                        </div>
                        <time className="marketplace-comment-item__time">
                          {formatUtcTimestamp(
                            comment.createdAt,
                            t("marketplace.detail.unknownTime"),
                          )}
                        </time>
                      </header>

                      {isEditing ? (
                        <div className="marketplace-comment-edit">
                          <textarea
                            className="marketplace-comment-textarea"
                            rows={3}
                            maxLength={COMMENT_MAX_LENGTH}
                            value={editBody}
                            aria-label={t("marketplace.comments.editAria")}
                            onChange={(e) => setEditBody(e.target.value)}
                          />
                          <div className="marketplace-comment-edit__actions">
                            <span
                              className={`marketplace-comment-counter${editBody.length >= COMMENT_MAX_LENGTH ? " is-limit" : ""}`}
                            >
                              {t("marketplace.comments.counter", {
                                count: editBody.length,
                                max: COMMENT_MAX_LENGTH,
                              })}
                            </span>
                            <Button
                              variant="text"
                              size="sm"
                              disabled={savingEdit}
                              onClick={() => {
                                setEditingId(null);
                                setEditBody("");
                              }}
                            >
                              {t("marketplace.comments.cancel")}
                            </Button>
                            <Button
                              variant="primary"
                              size="sm"
                              icon="save"
                              disabled={savingEdit || editBody.trim().length < 3}
                              onClick={() => void handleSaveEdit(comment.id)}
                            >
                              {savingEdit
                                ? t("marketplace.comments.saving")
                                : t("marketplace.comments.save")}
                            </Button>
                          </div>
                        </div>
                      ) : (
                        <SafeCommentBody markdown={comment.markdown} />
                      )}

                      {(canEdit || canDelete || canReport) && !isEditing && (
                        <div className="marketplace-comment-item__actions">
                          {canEdit && (
                            <Button
                              variant="text"
                              size="sm"
                              icon="edit"
                              onClick={() => {
                                setEditingId(comment.id);
                                setEditBody(comment.markdown);
                                setConfirmDeleteId(null);
                                setReportingComment(null);
                              }}
                            >
                              {t("marketplace.comments.edit")}
                            </Button>
                          )}
                          {canDelete && (
                            isConfirmingDelete ? (
                              <>
                                <Button
                                  variant="primary"
                                  size="sm"
                                  icon="delete"
                                  disabled={deletingId === comment.id}
                                  onClick={() => void handleDeleteComment(comment.id)}
                                >
                                  {deletingId === comment.id
                                    ? t("marketplace.comments.deleting")
                                    : t("marketplace.comments.confirmDelete")}
                                </Button>
                                <Button
                                  variant="text"
                                  size="sm"
                                  disabled={deletingId === comment.id}
                                  onClick={() => setConfirmDeleteId(null)}
                                >
                                  {t("marketplace.comments.cancel")}
                                </Button>
                              </>
                            ) : (
                              <Button
                                variant="text"
                                size="sm"
                                icon="delete"
                                onClick={() => {
                                  setConfirmDeleteId(comment.id);
                                  setReportingComment(null);
                                }}
                              >
                                {t("marketplace.comments.delete")}
                              </Button>
                            )
                          )}
                          {canReport && (
                            <Button
                              variant="text"
                              size="sm"
                              icon="flag"
                              onClick={() => {
                                if (isReporting) {
                                  setReportingComment(null);
                                  setReportError(null);
                                } else {
                                  setReportingComment(comment);
                                  setReportDetails("");
                                  setReportReason("spam");
                                  setReportError(null);
                                  setConfirmDeleteId(null);
                                }
                              }}
                            >
                              {isReporting
                                ? t("marketplace.comments.closeReport")
                                : t("marketplace.comments.report")}
                            </Button>
                          )}
                        </div>
                      )}

                      {isReporting && (
                        <form
                          className="marketplace-comment-report"
                          onSubmit={(e) => void handleSubmitReport(e)}
                        >
                          <div className="marketplace-comment-field">
                            <label htmlFor={`report-reason-${comment.id}`}>
                              {t("marketplace.comments.reasonLabel")}
                            </label>
                            <select
                              id={`report-reason-${comment.id}`}
                              className="marketplace-comment-input"
                              value={reportReason}
                              onChange={(e) => setReportReason(e.target.value as ReportReasonValue)}
                            >
                              {reportReasonOptions.map((opt) => (
                                <option key={opt.value} value={opt.value}>
                                  {opt.label}
                                </option>
                              ))}
                            </select>
                          </div>
                          <div className="marketplace-comment-field">
                            <label htmlFor={`report-details-${comment.id}`}>
                              {t("marketplace.comments.detailsLabel")}
                            </label>
                            <textarea
                              id={`report-details-${comment.id}`}
                              className="marketplace-comment-textarea"
                              rows={2}
                              minLength={10}
                              maxLength={1000}
                              required
                              placeholder={t("marketplace.comments.detailsPlaceholder")}
                              value={reportDetails}
                              onChange={(e) => setReportDetails(e.target.value)}
                            />
                          </div>
                          {reportError && (
                            <div className="plugins-inline-banner is-danger" role="alert">
                              <Icon name="error" size={14} />
                              <span className="plugins-inline-banner__text">{reportError}</span>
                            </div>
                          )}
                          <div className="marketplace-comment-edit__actions">
                            <Button
                              variant="text"
                              size="sm"
                              disabled={submittingReport}
                              onClick={() => {
                                setReportingComment(null);
                                setReportError(null);
                              }}
                            >
                              {t("marketplace.comments.cancel")}
                            </Button>
                            <Button
                              variant="primary"
                              size="sm"
                              icon="flag"
                              type="submit"
                              disabled={submittingReport}
                            >
                              {submittingReport
                                ? t("marketplace.comments.sending")
                                : t("marketplace.comments.submitReport")}
                            </Button>
                          </div>
                        </form>
                      )}
                    </article>
                  );
                })
              )}
            </div>
          </article>
        </aside>
      </div>
    </div>
  );
}
