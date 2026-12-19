import { Fragment, useCallback, useEffect, useId, useState, type FormEvent } from "react";
import {
  COMMENT_AUTHOR_MAX_LENGTH,
  COMMENT_AUTHOR_MIN_LENGTH,
  COMMENT_MAX_LENGTH,
  COMMENT_TAG_MAX_LENGTH,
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
  RevocationAdvisoryDto,
  SamplePluginCatalogItemDto,
} from "../../types/ipc";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { M3LoadingIndicator } from "../ui/M3LoadingIndicator";
import { EmptyStateCard, ErrorStateCard } from "../ui/StateCards";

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
}

function formatByteSize(bytes: number): string {
  if (!bytes || bytes < 1024) return `${bytes || 0} B`;
  return `${(bytes / 1024).toFixed(1)} KB`;
}

function formatUtcTimestamp(iso: string): string {
  if (!iso) return "Unknown time";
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
}: MarketplaceItemDetailViewProps) {
  const authorInputId = useId();
  const tagInputId = useId();
  const bodyInputId = useId();

  const { targetType, targetId, portalPath } = buildCommentTarget(target);

  const [comments, setComments] = useState<MarketplaceCommentDto[]>([]);
  const [loadingComments, setLoadingComments] = useState(true);
  const [commentsError, setCommentsError] = useState<string | null>(null);
  const [effectivePortalUrl, setEffectivePortalUrl] = useState(portalUrl);

  const [author, setAuthor] = useState("");
  const [tag, setTag] = useState("");
  const [body, setBody] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);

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
    "This entry is blocked by a maintainer security advisory.";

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
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setCommentsError(message || "Could not load comments from the web portal.");
    } finally {
      setLoadingComments(false);
    }
  }, [targetType, targetId, portalUrl]);

  useEffect(() => {
    setFormError(null);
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

    const checked = validateAndSanitizeComment({
      author,
      tag:
        tag.trim() ||
        (target.kind === "skill"
          ? `v${target.skill.version}`
          : target.kind === "plugin"
            ? `v${target.plugin.version}`
            : target.pack.branch),
      markdown: body,
      maxLength: COMMENT_MAX_LENGTH,
    });

    if (!checked.ok) {
      setFormError(checked.error);
      return;
    }

    setSubmitting(true);
    try {
      const res = await api.postMarketplaceComment(
        targetType,
        targetId,
        checked.author,
        checked.tag,
        checked.markdown,
      );
      setComments(res.comments);
      setEffectivePortalUrl(res.portalUrl || portalUrl);
      setBody("");
      onNotify("Comment posted.", "success");
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setFormError(message || "Could not post comment.");
    } finally {
      setSubmitting(false);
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
          Back to Marketplace
        </Button>
        {target.kind === "skill" && target.pack && (
          <Button
            variant="text"
            size="sm"
            icon="folder_zip"
            onClick={() => onSelectPack(target.skill.repo)}
          >
            Pack: {target.skill.repo}
          </Button>
        )}
      </div>

      {isRevoked && (
        <div className="plugins-inline-banner is-danger" role="alert">
          <Icon name="gpp_bad" size={18} />
          <span className="plugins-inline-banner__text">
            <strong>
              {advisoryId ? `${advisoryId} (${advisorySeverity.toUpperCase()})` : "Revoked"}:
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
              View Advisory Details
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
                    ? "Repository Pack"
                    : "Plugin (.er)"}
              </span>
            </span>
            {target.kind === "skill" && (
              <code className="plugin-card__version">v{target.skill.version}</code>
            )}
            {target.kind === "plugin" && (
              <code className="plugin-card__version">v{target.plugin.version}</code>
            )}
            {target.kind === "pack" && (
              <code className="plugin-card__version">{target.pack.branch}</code>
            )}
            {isRevoked ? (
              <span className="plugin-status-pill is-danger">
                <Icon name="gpp_bad" size={12} />
                <span>Revoked</span>
              </span>
            ) : target.kind === "skill" && target.skill.installed ? (
              <span className="plugin-status-pill is-success">
                <Icon name="check_circle" size={12} />
                <span>Installed</span>
              </span>
            ) : target.kind === "plugin" && target.plugin.installed ? (
              <span className="plugin-status-pill is-success">
                <Icon name="check_circle" size={12} />
                <span>Installed</span>
              </span>
            ) : target.kind === "plugin" ? (
              <span className="plugin-status-pill">Sample Catalog</span>
            ) : null}
          </div>

          <h2 className="marketplace-detail__title">{headingTitle}</h2>

          <p className="marketplace-detail__desc">
            {target.kind === "skill"
              ? target.skill.description
              : target.kind === "pack"
                ? `GitHub skill repository containing ${target.pack.skillCount} indexed skill(s) on branch ${target.pack.branch}.`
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
                    onNotify(`Copied install spec for ${target.skill.slug}.`, "success"),
                  )
                }
              >
                Copy Spec
              </Button>
              <Button
                variant="primary"
                size="sm"
                icon="verified_user"
                disabled={isRevoked || skipRemoteScouring || inspectingKey === target.skill.id}
                onClick={() => onInspectSkill(target.skill)}
              >
                {skipRemoteScouring
                  ? "Dummy Fixture"
                  : inspectingKey === target.skill.id
                    ? "Checking..."
                    : "Inspect & Install"}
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
                    onNotify(`Copied https://github.com/${target.pack.repo}`, "success"),
                  )
                }
              >
                Copy Repo URL
              </Button>
              <Button
                variant="primary"
                size="sm"
                icon="verified_user"
                disabled={isRevoked || skipRemoteScouring || inspectingKey === target.pack.repo}
                onClick={() => onInspectPack(target.pack.repo, target.pack.ownerId)}
              >
                {skipRemoteScouring
                  ? "Dummy Fixture"
                  : inspectingKey === target.pack.repo
                    ? "Scanning..."
                    : "Inspect Pack"}
              </Button>
            </>
          )}

          {target.kind === "plugin" && (
            <Button variant="primary" size="sm" icon="extension" onClick={onManagePlugins}>
              Manage in Plugins
            </Button>
          )}

          <Button
            variant="outlined"
            size="sm"
            icon="open_in_new"
            onClick={openPortalItemPage}
          >
            Open on Web Portal
          </Button>
        </div>
      </header>

      <div className="marketplace-detail__grid">
        <div className="marketplace-detail__col">
          {target.kind === "skill" && (
            <article className="marketplace-detail__card">
              <div className="marketplace-detail__card-head">
                <h3 className="marketplace-detail__card-title">Provenance &amp; Verification</h3>
                <code className="plugin-card__version">{target.skill.branch}</code>
              </div>

              <dl className="marketplace-detail__spec-list">
                <div>
                  <dt>Author</dt>
                  <dd>{target.skill.author}</dd>
                </div>
                <div>
                  <dt>Owner ID</dt>
                  <dd>
                    <code>{target.skill.ownerId}</code>
                  </dd>
                </div>
                <div>
                  <dt>Repository</dt>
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
                  <dt>Commit SHA</dt>
                  <dd>
                    <code>{target.skill.commitSha}</code>
                  </dd>
                </div>
                <div>
                  <dt>File Size</dt>
                  <dd>
                    {formatByteSize(target.skill.byteSize)} ({target.skill.byteSize} bytes)
                  </dd>
                </div>
                {target.skill.fandom && (
                  <div>
                    <dt>Fandom</dt>
                    <dd>{target.skill.fandom}</dd>
                  </div>
                )}
              </dl>

              {target.skill.tags.length > 0 && (
                <div className="marketplace-tag-row">
                  {target.skill.tags.map((t) => (
                    <span key={t} className="marketplace-tag-chip">
                      {t}
                    </span>
                  ))}
                </div>
              )}

              <div className="marketplace-detail__hash-block">
                <span className="marketplace-detail__label">SHA-256 Checksum</span>
                <div className="marketplace-detail__code-box">{target.skill.sha256}</div>
                <Button
                  variant="outlined"
                  size="sm"
                  icon="content_copy"
                  disabled={isRevoked}
                  onClick={() =>
                    void copyToClipboard(target.skill.sha256).then(() =>
                      onNotify("Copied SHA-256 checksum.", "success"),
                    )
                  }
                >
                  Copy SHA-256
                </Button>
              </div>
            </article>
          )}

          {target.kind === "pack" && (
            <>
              <article className="marketplace-detail__card">
                <div className="marketplace-detail__card-head">
                  <h3 className="marketplace-detail__card-title">Pack Metadata</h3>
                  <code className="plugin-card__version">{target.pack.skillCount} skill(s)</code>
                </div>
                <dl className="marketplace-detail__spec-list">
                  <div>
                    <dt>Owner</dt>
                    <dd>{target.pack.owner}</dd>
                  </div>
                  <div>
                    <dt>Owner ID</dt>
                    <dd>
                      <code>{target.pack.ownerId}</code>
                    </dd>
                  </div>
                  <div>
                    <dt>Branch</dt>
                    <dd>
                      <code>{target.pack.branch}</code>
                    </dd>
                  </div>
                  <div>
                    <dt>Commit SHA</dt>
                    <dd>
                      <code>{target.pack.commitSha}</code>
                    </dd>
                  </div>
                  <div>
                    <dt>Indexed</dt>
                    <dd>{formatUtcTimestamp(target.pack.fetchedAt)}</dd>
                  </div>
                </dl>
              </article>

              <article className="marketplace-detail__card">
                <div className="marketplace-detail__card-head">
                  <h3 className="marketplace-detail__card-title">
                    Included Skills ({target.skills.length})
                  </h3>
                </div>
                {target.skills.length === 0 ? (
                  <p className="marketplace-detail__muted">
                    No individual skill entries are indexed for this pack.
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
                                <span>Revoked</span>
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
                              View Advisory
                            </Button>
                          )}
                          <Button
                            variant="outlined"
                            size="sm"
                            icon="forum"
                            onClick={() => onSelectSkill(skill.id)}
                          >
                            Details &amp; Comments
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
                <h3 className="marketplace-detail__card-title">Plugin Metadata &amp; Sandbox Scopes</h3>
                <code className="plugin-card__version">.er</code>
              </div>

              <dl className="marketplace-detail__spec-list">
                <div>
                  <dt>Author</dt>
                  <dd>{target.plugin.author}</dd>
                </div>
                <div>
                  <dt>Category</dt>
                  <dd>{target.plugin.category}</dd>
                </div>
                <div>
                  <dt>Package File</dt>
                  <dd>
                    <code>{target.plugin.filename}</code>
                  </dd>
                </div>
                <div>
                  <dt>Runtime</dt>
                  <dd>
                    <code>#![forbid(unsafe_code)]</code> AST sandbox (64 MB limit)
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

        <aside className="marketplace-detail__col marketplace-comments" aria-label="Comments">
          <article className="marketplace-detail__card">
            <div className="marketplace-detail__card-head">
              <div>
                <h3 className="marketplace-detail__card-title">
                  Discussion &amp; Comments ({comments.length})
                </h3>
                <p className="marketplace-detail__muted">
                  Synced with {effectivePortalUrl}
                </p>
              </div>
              <Button
                variant="outlined"
                size="sm"
                icon="refresh"
                disabled={loadingComments}
                onClick={() => void loadComments()}
              >
                Refresh
              </Button>
            </div>

            {isRevoked ? (
              <div className="plugins-inline-banner is-danger" role="alert">
                <Icon name="lock" size={16} />
                <span className="plugins-inline-banner__text">
                  Comments are locked because this entry is revoked
                  {advisoryId ? ` (${advisoryId})` : ""}.
                </span>
                {advisoryId && (
                  <Button
                    variant="outlined"
                    size="sm"
                    icon="open_in_new"
                    onClick={() => openAdvisoryPage(advisoryId)}
                  >
                    View Advisory Details
                  </Button>
                )}
              </div>
            ) : (
              <form className="marketplace-comment-form" onSubmit={(e) => void handleSubmit(e)}>
                <div className="marketplace-comment-form__row">
                  <div className="marketplace-comment-field">
                    <label htmlFor={authorInputId}>Handle / Display Name</label>
                    <input
                      id={authorInputId}
                      type="text"
                      className="marketplace-comment-input"
                      placeholder="e.g. alice_writes"
                      value={author}
                      minLength={COMMENT_AUTHOR_MIN_LENGTH}
                      maxLength={COMMENT_AUTHOR_MAX_LENGTH}
                      required
                      onChange={(e) => setAuthor(e.target.value)}
                    />
                  </div>
                  <div className="marketplace-comment-field">
                    <label htmlFor={tagInputId}>Version / Context Tag (optional)</label>
                    <input
                      id={tagInputId}
                      type="text"
                      className="marketplace-comment-input"
                      placeholder={
                        target.kind === "skill"
                          ? `e.g. v${target.skill.version}`
                          : target.kind === "plugin"
                            ? `e.g. v${target.plugin.version}`
                            : "e.g. Ensemble Desktop"
                      }
                      value={tag}
                      maxLength={COMMENT_TAG_MAX_LENGTH}
                      onChange={(e) => setTag(e.target.value)}
                    />
                  </div>
                </div>

                <div className="marketplace-comment-field">
                  <label htmlFor={bodyInputId}>Comment</label>
                  <textarea
                    id={bodyInputId}
                    className="marketplace-comment-textarea"
                    rows={4}
                    maxLength={COMMENT_MAX_LENGTH}
                    required
                    placeholder="Share notes, feedback, or compatibility reports (max 300 chars)..."
                    value={body}
                    onChange={(e) => setBody(e.target.value)}
                  />
                </div>

                <div className="marketplace-comment-form__footer">
                  <span className="marketplace-detail__muted">
                    Max {COMMENT_MAX_LENGTH} characters. HTML and unsafe links are stripped on both ends.
                  </span>
                  <div className="marketplace-comment-form__submit">
                    <span
                      className={`marketplace-comment-counter${body.length >= COMMENT_MAX_LENGTH ? " is-limit" : ""}`}
                    >
                      {body.length} / {COMMENT_MAX_LENGTH} chars
                    </span>
                    <Button
                      variant="primary"
                      size="sm"
                      icon="send"
                      type="submit"
                      disabled={submitting || isOverLimit}
                    >
                      {submitting ? "Posting..." : "Post Comment"}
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
                  <M3LoadingIndicator size="compact" contained={false} label="Loading comments..." />
                </div>
              ) : commentsError ? (
                <ErrorStateCard
                  title="Could not load comments"
                  cause={`${commentsError} (${effectivePortalUrl})`}
                  retryLabel="Retry"
                  onRetry={() => void loadComments()}
                />
              ) : comments.length === 0 ? (
                <EmptyStateCard
                  icon="forum"
                  title="No comments yet"
                  description={
                    isRevoked
                      ? "This revoked entry has no recorded comments."
                      : "Start the conversation with a short note or compatibility report above."
                  }
                />
              ) : (
                comments.map((comment) => {
                  const safeAuthor = sanitizeSingleLineText(comment.author, COMMENT_AUTHOR_MAX_LENGTH) || "Reader";
                  const safeTag = sanitizeSingleLineText(comment.tag, COMMENT_TAG_MAX_LENGTH);
                  return (
                    <article key={comment.id} className="marketplace-comment-item">
                      <header className="marketplace-comment-item__head">
                        <div className="marketplace-comment-item__author-row">
                          <span className="marketplace-comment-item__avatar" aria-hidden="true">
                            {safeAuthor.slice(0, 1).toUpperCase()}
                          </span>
                          <span className="marketplace-comment-item__author">{safeAuthor}</span>
                          {safeTag && <span className="plugin-scope-chip is-ui">{safeTag}</span>}
                        </div>
                        <time className="marketplace-comment-item__time">
                          {formatUtcTimestamp(comment.createdAt)}
                        </time>
                      </header>
                      <SafeCommentBody markdown={comment.markdown} />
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
