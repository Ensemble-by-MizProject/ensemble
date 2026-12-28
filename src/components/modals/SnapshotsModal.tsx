import { useCallback, useEffect, useId, useRef, useState, type FormEvent } from "react";
import { useI18n } from "../../i18n";
import { api, copyToClipboard } from "../../lib/tauri";
import type { SnapshotDiffDto, SnapshotRestorePreviewDto, SnapshotSummaryDto, WorkspaceStateDto } from "../../types/ipc";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { ModalDialog } from "../ui/ModalDialog";
import { EmptyStateCard, ErrorStateCard, LoadingStateCard } from "../ui/StateCards";

export interface SnapshotsModalProps {
  open: boolean;
  initialHash?: string;
  fullScreen: boolean;
  onToggleFullScreen: () => void;
  onClose: () => void;
  hasProject: boolean;
  autoSnapshotEnabled?: boolean;
  onOpenFlags?: () => void;
  onFlush: () => Promise<void>;
  onRestored: (workspace: WorkspaceStateDto) => void;
  onSnapshotCreated?: (snapshot: SnapshotSummaryDto) => void;
}

type SnapshotSourceKind = "manual" | "plugin" | "mcp" | "baseline";
type SnapshotFilter = "all" | "manual" | "plugin" | "mcp";

const SNAPSHOT_FILTERS = [
  { id: "all", labelKey: "snapshots.filterAll" },
  { id: "manual", labelKey: "snapshots.filterManual" },
  { id: "plugin", labelKey: "snapshots.filterPlugin" },
  { id: "mcp", labelKey: "snapshots.filterMcp" },
] as const;

function classifySnapshotSource(snap: SnapshotSummaryDto): SnapshotSourceKind {
  const msg = snap.message || "";
  const author = snap.author || "";
  if (msg.startsWith("[Auto · Plugin]") || author.startsWith("Plugin (")) {
    return "plugin";
  }
  if (msg.startsWith("[Auto · MCP]") || author.startsWith("MCP (")) {
    return "mcp";
  }
  if (msg.startsWith("Baseline before ") || author === "Baseline" || author.startsWith("Baseline <")) {
    return "baseline";
  }
  return "manual";
}

function getSourceBadgeKey(kind: SnapshotSourceKind) {
  switch (kind) {
    case "plugin":
      return "snapshots.filterPlugin" as const;
    case "mcp":
      return "snapshots.filterMcp" as const;
    case "baseline":
      return "snapshots.sourceBaseline" as const;
    case "manual":
    default:
      return "snapshots.filterManual" as const;
  }
}

type DiffLineKind = "add" | "del" | "hunk" | "meta" | "context";

function classifyDiffLine(line: string): DiffLineKind {
  if (line.startsWith("@@")) return "hunk";
  if (line.startsWith("+++") || line.startsWith("---") || line.startsWith("diff ") || line.startsWith("#")) {
    return "meta";
  }
  if (line.startsWith("+")) return "add";
  if (line.startsWith("-")) return "del";
  return "context";
}

function formatSnapshotDate(iso: string, unknownLabel: string): string {
  if (!iso) return unknownLabel;
  const parsed = new Date(iso);
  if (Number.isNaN(parsed.getTime())) return iso;
  return parsed.toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function SnapshotsModal({
  open,
  initialHash,
  fullScreen,
  onToggleFullScreen,
  onClose,
  hasProject,
  autoSnapshotEnabled = true,
  onOpenFlags,
  onSnapshotCreated,
  onFlush,
  onRestored,
}: SnapshotsModalProps) {
  const { t } = useI18n();
  const messageInputId = useId();

  const [snapshots, setSnapshots] = useState<SnapshotSummaryDto[]>([]);
  const [sourceFilter, setSourceFilter] = useState<SnapshotFilter>("all");
  const [loadingList, setLoadingList] = useState(false);
  const [listError, setListError] = useState("");

  const filteredSnapshots = snapshots.filter((snap) => {
    if (sourceFilter === "all") return true;
    const kind = classifySnapshotSource(snap);
    if (sourceFilter === "manual") return kind === "manual" || kind === "baseline";
    return kind === sourceFilter;
  });

  const [selection, setSelection] = useState("");
  useEffect(() => {
    if (open) setSelection(initialHash ?? "");
  }, [initialHash, open]);
  const selectedHash = filteredSnapshots.find(item => item.hash === selection)?.hash
    ?? filteredSnapshots[0]?.hash;
  const [preview, setPreview] = useState<SnapshotRestorePreviewDto | null>(null);
  const [reviewing, setReviewing] = useState(false);
  const [restoring, setRestoring] = useState(false);
  const [restoreError, setRestoreError] = useState("");
  const [refresh, setRefresh] = useState(0);
  const selectedRef = useRef<HTMLButtonElement>(null);
  const cancelRef = useRef<HTMLButtonElement>(null);
  const reviewRef = useRef<HTMLButtonElement>(null);
  const [diff, setDiff] = useState<SnapshotDiffDto | null>(null);
  const [loadingDiff, setLoadingDiff] = useState(false);
  const [diffError, setDiffError] = useState("");

  const [message, setMessage] = useState("");
  const [createdHash, setCreatedHash] = useState("");
  const [creating, setCreating] = useState(false);
  const [createError, setCreateError] = useState("");
  const [copiedDiff, setCopiedDiff] = useState(false);

  const busy = reviewing || restoring || creating;
  const closeRef = useRef(onClose);
  useEffect(() => {
    closeRef.current = busy ? () => {} : onClose;
  }, [busy, onClose]);
  const requestClose = useCallback(() => closeRef.current(), []);
  const shownDiff = preview ?? (diff?.hash === selectedHash ? diff : null);
  const diffLines = shownDiff?.diffText ? shownDiff.diffText.split("\n") : [];

  function clearReview() {
    setPreview(null);
    setRestoreError("");
    setCopiedDiff(false);
  }

  useEffect(() => {
    if (preview) cancelRef.current?.focus();
  }, [preview]);

  useEffect(() => {
    if (!open || !hasProject) {
      setSelection("");
      setCreatedHash("");
      setSnapshots([]);
      setSourceFilter("all");
      setMessage("");
      setCreateError("");
      clearReview();
      return;
    }
    let active = true;
    setListError("");
    setLoadingList(true);
    api.listSnapshots()
      .then(items => { if (active) setSnapshots(items); })
      .catch(err => { if (active) setListError(String(err || t("snapshots.errLoadList"))); })
      .finally(() => { if (active) setLoadingList(false); });
    return () => { active = false; };
  }, [open, hasProject, refresh, t]);

  useEffect(() => {
    selectedRef.current?.scrollIntoView({ block: "nearest" });
  }, [selectedHash, sourceFilter, fullScreen]);

  useEffect(() => {
    clearReview();
    setDiff(null);
    setDiffError("");
    if (!open || !selectedHash) return;
    let active = true;
    setLoadingDiff(true);
    api.getSnapshotDiff(selectedHash)
      .then(result => { if (active) setDiff(result); })
      .catch(err => { if (active) setDiffError(String(err || t("snapshots.errLoadDiff"))); })
      .finally(() => { if (active) setLoadingDiff(false); });
    return () => { active = false; };
  }, [open, selectedHash, refresh, t]);

  const handleReview = async () => {
    if (!selectedHash || busy) return;
    clearReview();
    setReviewing(true);
    try {
      await onFlush();
      setPreview(await api.previewSnapshotRestore(selectedHash));
    } catch (err) {
      setRestoreError(err instanceof Error ? err.message : String(err));
    } finally {
      setReviewing(false);
    }
  };

  const handleRestore = async () => {
    if (!selectedHash || !preview?.diffText || busy) return;
    setRestoring(true);
    try {
      await onFlush();
      onRestored(await api.restoreSnapshot(selectedHash, preview.revision));
    } catch (err) {
      clearReview();
      setRestoreError(err instanceof Error ? err.message : String(err));
    } finally {
      setRestoring(false);
    }
  };

  const handleCreateSnapshot = async (event: FormEvent) => {
    event.preventDefault();
    if (!hasProject || busy || preview) return;

    setCreating(true);
    setCreateError("");
    try {
      await onFlush();
      const created = await api.createSnapshot(message.trim() || t("snapshots.defaultMessage"));
      setMessage("");
      setSnapshots((prev) => [created, ...prev.filter((item) => item.hash !== created.hash)]);
      onSnapshotCreated?.(created);
      setSourceFilter("all");
      setSelection(created.hash);
      setCreatedHash(created.hash);
    } catch (err) {
      setCreateError(
        err instanceof Error ? err.message : String(err || t("snapshots.errCreate")),
      );
    } finally {
      setCreating(false);
    }
  };

  const handleCopyDiff = async () => {
    if (!shownDiff?.diffText) return;
    try {
      await copyToClipboard(shownDiff.diffText);
      setCopiedDiff(true);
      window.setTimeout(() => setCopiedDiff(false), 1800);
    } catch {
      setCreateError(t("snapshots.copyFailed"));
    }
  };


  return (
    <ModalDialog
      open={open}
      onClose={requestClose}
      title={t("snapshots.modalTitle")}
      subtitle={t("snapshots.modalSubtitle")}
      icon="history"
      size="xl"
      className="snapshot-window"
      asPage={fullScreen}
      headerActions={
        <Button
          variant="icon"
          icon={fullScreen ? "fullscreen_exit" : "fullscreen"}
          title={t(fullScreen ? "snapshots.compact" : "snapshots.expand")}
          aria-label={t(fullScreen ? "snapshots.compact" : "snapshots.expand")}
          onClick={onToggleFullScreen}
        />
      }
      footer={
        <div className="snapshots-footer-row">
          <div className="snapshots-auto-status" role="status">
            <span
              className={`snapshot-source-pill ${autoSnapshotEnabled ? "is-plugin" : "is-manual"}`}
            >
              <Icon name={autoSnapshotEnabled ? "history" : "history_toggle_off"} size={13} />
              <span>
                {autoSnapshotEnabled ? t("snapshots.autoOn") : t("snapshots.autoOff")}
              </span>
            </span>
            {onOpenFlags && (
              <Button variant="text" size="sm" icon="flag" disabled={busy} onClick={onOpenFlags}>
                {t("snapshots.configureFlags")}
              </Button>
            )}
          </div>
          <Button variant="outlined" disabled={busy} onClick={onClose}>
            {t(fullScreen ? "titlebar.backToEditor" : "common.close")}
          </Button>
        </div>
      }
    >
      {!hasProject ? (
        <EmptyStateCard
          icon="history"
          title={t("snapshots.emptyProjectTitle")}
          description={t("snapshots.emptyProjectDesc")}
        />
      ) : (
        <div className="snapshots-modal">
          <form className="snapshot-create-bar" onSubmit={handleCreateSnapshot}>
            <div className="form-field snapshot-create-bar__field">
              <div className="snapshot-create-bar__label">
                <label htmlFor={messageInputId} className="form-field__label">
                  {t("snapshots.messageLabel")}
                </label>
                <span role="status">
                  {createdHash === selectedHash && !message && t("toast.savedSnapshot")}
                </span>
              </div>
              <input
                id={messageInputId}
                type="text"
                className="form-input"
                value={message}
                onChange={(e) => setMessage(e.target.value)}
                placeholder={t("snapshots.messagePlaceholder")}
                disabled={busy || !!preview || loadingList}
              />
            </div>
            <Button
              type="submit"
              variant="primary"
              icon="add_circle"
              disabled={busy || !!preview || loadingList}
              className="snapshot-create-bar__cta"
            >
              {creating ? t("snapshots.creating") : t("snapshots.create")}
            </Button>
          </form>

          {createError && (
            <div className="modal-alert is-error" role="alert">
              <Icon name="error" size={18} />
              <span>{createError}</span>
            </div>
          )}

          <div className="snapshots-split">
            <section className="snapshots-list-pane" aria-label={t("snapshots.savedListAria")}>
              <div className="snapshots-pane-header">
                <h3 className="snapshots-pane-header__title">
                  {sourceFilter !== "all"
                    ? t("snapshots.savedCheckpointsFiltered", {
                        shown: filteredSnapshots.length,
                        total: snapshots.length,
                      })
                    : t("snapshots.savedCheckpoints", { count: filteredSnapshots.length })}
                </h3>
                <Button
                  variant="icon"
                  size="sm"
                  icon="refresh"
                  aria-label={t("snapshots.refreshAria")}
                  onClick={() => setRefresh(n => n + 1)}
                  disabled={loadingList || busy}
                />
              </div>

              {snapshots.length > 0 && (
                <div className="snapshots-filter-bar" role="group" aria-label={t("snapshots.filterAria")}>
                  {SNAPSHOT_FILTERS.map((chip) => {
                    const active = sourceFilter === chip.id;
                    return (
                      <button
                        key={chip.id}
                        type="button"
                        aria-pressed={active}
                        className={`snapshots-filter-chip${active ? " is-active" : ""}`}
                        disabled={busy}
                        onClick={() => { clearReview(); setSourceFilter(chip.id); }}
                      >
                        {t(chip.labelKey)}
                      </button>
                    );
                  })}
                </div>
              )}

              {loadingList && snapshots.length === 0 ? (
                <LoadingStateCard title={t("snapshots.loadingList")} compact />
              ) : listError ? (
                <ErrorStateCard
                  title={t("snapshots.errLoadListTitle")}
                  cause={listError}
                  onRetry={() => setRefresh(n => n + 1)}
                  compact
                />
              ) : snapshots.length === 0 ? (
                <EmptyStateCard
                  icon="history_toggle_off"
                  title={t("snapshots.emptyListTitle")}
                  description={t("snapshots.emptyListDesc")}
                  compact
                />
              ) : filteredSnapshots.length === 0 ? (
                <EmptyStateCard
                  icon="filter_alt_off"
                  title={t("snapshots.emptyFilteredTitle", {
                    source: t(
                      SNAPSHOT_FILTERS.find((f) => f.id === sourceFilter)?.labelKey ??
                        "snapshots.filterAll",
                    ),
                  })}
                  description={t("snapshots.emptyFilteredDesc")}
                  compact
                />
              ) : (
                <div className="snapshots-list" role="group">
                  {filteredSnapshots.map((snap) => {
                    const isActive = snap.hash === selectedHash;
                    const sourceKind = classifySnapshotSource(snap);
                    return (
                      <button
                        key={snap.hash}
                        ref={isActive ? selectedRef : null}
                        type="button"
                        disabled={busy}
                        className={`snapshot-item${isActive ? " is-active" : ""}`}
                        aria-current={isActive ? "true" : undefined}
                        onClick={() => { clearReview(); setSelection(snap.hash); }}
                      >
                        <div className="snapshot-item__top">
                          <span className="snapshot-item__message" title={snap.message}>{snap.message}</span>
                          <span className="snapshot-item__hash">{snap.hash.slice(0, 8)}</span>
                        </div>
                        <div className="snapshot-item__meta">
                          <span className="snapshot-item__author-wrap">
                            <span className={`snapshot-source-pill is-${sourceKind}`}>
                              {t(getSourceBadgeKey(sourceKind))}
                            </span>
                            <span className="snapshot-item__author">
                              {snap.author || t("snapshots.anonymousAuthor")}
                            </span>
                          </span>
                          <span>{formatSnapshotDate(snap.date, t("snapshots.unknownDate"))}</span>
                        </div>
                      </button>
                    );
                  })}
                </div>
              )}
            </section>

            <section className="snapshots-diff-pane" aria-label={t("snapshots.diffPaneAria")}>
              <div className="snapshots-pane-header">
                <h3 className="snapshots-pane-header__title">
                  {selectedHash
                    ? t(preview ? "snapshots.previewTitle" : "snapshots.diffTitleHash", { hash: selectedHash })
                    : t("snapshots.diffTitle")}
                </h3>
                <div className="snapshot-actions">
                  {shownDiff?.diffText && (
                    <Button variant="outlined" size="sm" icon={copiedDiff ? "check" : "content_copy"}
                      onClick={() => void handleCopyDiff()}>
                      {copiedDiff ? t("snapshots.copied") : t("snapshots.copyDiff")}
                    </Button>
                  )}
                  {selectedHash && !preview && !listError && (
                    <Button ref={reviewRef} variant="tonal" icon="restore" size="sm"
                      disabled={busy || loadingList} onClick={handleReview}>
                      {reviewing ? t("snapshots.comparing") : t("snapshots.review")}
                    </Button>
                  )}
                </div>
              </div>

              {restoreError && (
                <div className="modal-alert is-error" role="alert">
                  <span>{restoreError}</span>
                  <Button variant="text" size="sm" onClick={handleReview}>{t("common.retry")}</Button>
                </div>
              )}
              {preview && (
                <div className="snapshot-review">
                  <p role="status">
                    {!preview.diffText
                      ? t(preview.chaptersOnly ? "snapshots.matchChapters" : "snapshots.match")
                      : t(preview.chaptersOnly ? "snapshots.legacy" : "snapshots.scope")}
                    {preview.diffText && " " + t("snapshots.keepHistory")}
                  </p>
                  <div className="snapshot-actions">
                    <Button ref={cancelRef} variant="outlined" size="sm" disabled={restoring}
                      onClick={() => {
                        clearReview();
                        requestAnimationFrame(() => reviewRef.current?.focus());
                      }}>
                      {t(preview.diffText ? "common.cancel" : "snapshots.back")}
                    </Button>
                    {preview.diffText && (
                      <Button variant="primary" size="sm" disabled={restoring} onClick={handleRestore}>
                        {restoring ? t("snapshots.restoring") :
                          t(preview.chaptersOnly ? "snapshots.restoreChapters" : "snapshots.restore")}
                      </Button>
                    )}
                  </div>
                </div>
              )}
              {!selectedHash ? (
                <EmptyStateCard
                  icon="difference"
                  title={t("snapshots.selectTitle")}
                  description={t("snapshots.selectDesc")}
                  compact
                />
              ) : preview && !preview.diffText ? null : loadingDiff && !preview ? (
                <LoadingStateCard title={t("snapshots.loadingDiff")} compact />
              ) : diffError && !preview ? (
                <ErrorStateCard
                  title={t("snapshots.errLoadDiffTitle")}
                  cause={diffError}
                  onRetry={() => setRefresh(n => n + 1)}
                  compact
                />
              ) : diffLines.length === 0 || (diffLines.length === 1 && !diffLines[0].trim()) ? (
                <EmptyStateCard
                  icon="check_circle"
                  title={t("snapshots.noChangesTitle")}
                  description={t("snapshots.noChangesDesc")}
                  compact
                />
              ) : (
                <div className="snapshot-diff-scroll" tabIndex={0} key={selectedHash + String(!!preview)}>
                  <pre className="snapshot-diff" aria-label={t("snapshots.diffOutputAria")}>
                    {diffLines.map((line, index) => {
                      const kind = classifyDiffLine(line);
                      return (
                        <div key={index} className={`snapshot-diff__line is-${kind}`}>
                          <span className="snapshot-diff__gutter" aria-hidden="true">
                            {index + 1}
                          </span>
                          <span className="snapshot-diff__text">{line || " "}</span>
                        </div>
                      );
                    })}
                  </pre>
                </div>
              )}
            </section>
          </div>
        </div>
      )}
    </ModalDialog>
  );
}
