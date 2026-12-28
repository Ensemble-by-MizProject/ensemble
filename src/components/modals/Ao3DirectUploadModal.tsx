import { useCallback, useEffect, useState } from "react";
import { useI18n } from "../../i18n";
import { api } from "../../lib/tauri";
import type {
  Ao3InspectResultDto,
  Ao3UploadExecuteResultDto,
  Ao3UploadStage,
} from "../../types/ipc";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { M3LoadingIndicator } from "../ui/M3LoadingIndicator";
import { ModalDialog } from "../ui/ModalDialog";

export interface Ao3DirectUploadModalProps {
  open: boolean;
  onClose: () => void;
  activeChapterIndex: number;
  onOpenSettings: () => void;
}

export function Ao3DirectUploadModal({
  open,
  onClose,
  activeChapterIndex,
  onOpenSettings,
}: Ao3DirectUploadModalProps) {
  const { t } = useI18n();
  const [inspecting, setInspecting] = useState(false);
  const [uploading, setUploading] = useState(false);
  const [stage, setStage] = useState<Ao3UploadStage>("idle");
  const [inspection, setInspection] = useState<Ao3InspectResultDto | null>(null);
  const [result, setResult] = useState<Ao3UploadExecuteResultDto | null>(null);
  const [errorMsg, setErrorMsg] = useState("");

  const runInspection = useCallback(async () => {
    setInspecting(true);
    setResult(null);
    setErrorMsg("");
    try {
      const res = await api.ao3UploadInspectProject(activeChapterIndex);
      setInspection(res);
    } catch (err) {
      setInspection(null);
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setInspecting(false);
    }
  }, [activeChapterIndex]);

  useEffect(() => {
    if (!open) {
      setStage("idle");
      return;
    }
    let unlisten: (() => void) | null = null;
    let disposed = false;
    void api
      .onAo3UploadStage((nextStage) => {
        if (!disposed) setStage(nextStage);
      })
      .then((fn) => {
        if (disposed) {
          fn();
        } else {
          unlisten = fn;
        }
      })
      .catch(() => {});
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [open]);

  useEffect(() => {
    if (open) {
      void runInspection();
    } else {
      setInspection(null);
      setResult(null);
      setErrorMsg("");
      setInspecting(false);
      setUploading(false);
      setStage("idle");
    }
  }, [open, runInspection]);

  const handleExecute = async (publishOverride?: boolean) => {
    const report = inspection?.report;
    if (!report?.ok || !report.verificationToken || uploading) return;
    setUploading(true);
    setErrorMsg("");
    try {
      const execRes = await api.ao3UploadExecute(
        report.verificationToken,
        publishOverride,
      );
      setResult(execRes);
      if (!execRes.ok) {
        setErrorMsg(execRes.message);
      }
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setUploading(false);
    }
  };

  const report = inspection?.report ?? null;
  const plan = report?.plannedAction ?? null;
  const isCloudflare =
    inspection?.errorKind === "cloudflare_challenge" ||
    inspection?.errorKind === "cloudflare_blocked" ||
    result?.errorKind === "cloudflare_challenge" ||
    result?.errorKind === "cloudflare_blocked";
  const uploadMode = inspection?.uploadMode ?? "draft";
  const isBusy = inspecting || uploading;
  const activeStageLabel =
    stage === "decrypting"
      ? t("ao3Upload.stageDecrypting")
      : stage === "encrypting"
        ? t("ao3Upload.stageEncrypting")
        : stage === "uploading" || uploading
          ? t("ao3Upload.stageUploading")
          : t("ao3Upload.checking");

  return (
    <ModalDialog
      open={open}
      onClose={onClose}
      title={t("ao3Upload.modalTitle")}
      subtitle={t("ao3Upload.modalSubtitle")}
      icon="cloud_upload"
      size="lg"
      footer={
        <>
          <Button variant="text" onClick={onClose} disabled={uploading}>
            {t("common.close")}
          </Button>
          <Button
            variant="outlined"
            icon="refresh"
            disabled={isBusy}
            onClick={() => void runInspection()}
          >
            {t("ao3Upload.recheckBtn")}
          </Button>
          {!result?.ok && report?.ok && plan?.kind === "update_existing_chapter" && (
            <Button
              variant="primary"
              icon="publish"
              disabled={isBusy}
              onClick={() => void handleExecute(false)}
            >
              {uploading ? t("ao3Upload.uploading") : t("ao3Upload.updateBtn")}
            </Button>
          )}
          {!result?.ok && report?.ok && plan?.kind === "append_new_chapter" && uploadMode === "draft" && (
            <Button
              variant="primary"
              icon="draft"
              disabled={isBusy}
              onClick={() => void handleExecute(false)}
            >
              {uploading ? t("ao3Upload.uploading") : t("ao3Upload.saveDraftBtn")}
            </Button>
          )}
          {!result?.ok && report?.ok && plan?.kind === "append_new_chapter" && uploadMode === "publish" && (
            <Button
              variant="primary"
              icon="publish"
              disabled={isBusy}
              onClick={() => void handleExecute(true)}
            >
              {uploading ? t("ao3Upload.uploading") : t("ao3Upload.publishBtn")}
            </Button>
          )}
          {!result?.ok && report?.ok && plan?.kind === "append_new_chapter" && uploadMode === "ask" && (
            <>
              <Button
                variant="tonal"
                icon="draft"
                disabled={isBusy}
                onClick={() => void handleExecute(false)}
              >
                {t("ao3Upload.saveDraftBtn")}
              </Button>
              <Button
                variant="primary"
                icon="publish"
                disabled={isBusy}
                onClick={() => void handleExecute(true)}
              >
                {uploading ? t("ao3Upload.uploading") : t("ao3Upload.publishBtn")}
              </Button>
            </>
          )}
        </>
      }
    >
      <div className="modal-form">
        {isBusy && (
          <div className="settings-note-banner" role="status" aria-live="polite">
            <M3LoadingIndicator size="md" contained label={activeStageLabel} layout="row" />
          </div>
        )}

        {isCloudflare && (
          <div className="flags-warning-banner" role="alert">
            <Icon name="verified_user" size={18} />
            <div style={{ display: "flex", flexDirection: "column", gap: "0.45rem" }}>
              <strong>{t("ao3Upload.cfTitle")}</strong>
              <span>{result?.message || inspection?.message}</span>
              <div style={{ display: "flex", gap: "0.5rem", flexWrap: "wrap" }}>
                <Button
                  variant="outlined"
                  icon="open_in_browser"
                  onClick={() => void api.ao3UploadOpenAuthBrowser()}
                >
                  {t("ao3Upload.openBrowserBtn")}
                </Button>
                <Button
                  variant="text"
                  icon="settings"
                  onClick={() => {
                    onClose();
                    onOpenSettings();
                  }}
                >
                  {t("ao3Upload.openSettingsBtn")}
                </Button>
              </div>
            </div>
          </div>
        )}

        {!isCloudflare && (errorMsg || (inspection && !inspection.ok && !report?.conflicts?.length)) && (
          <div className="modal-alert is-error" role="alert">
            <Icon name="error" size={18} />
            <div style={{ display: "flex", flexDirection: "column", gap: "0.4rem" }}>
              <span>{errorMsg || inspection?.message}</span>
              {(inspection?.errorKind === "not_authenticated" ||
                inspection?.errorKind === "session_expired") && (
                <Button
                  variant="outlined"
                  icon="settings"
                  onClick={() => {
                    onClose();
                    onOpenSettings();
                  }}
                >
                  {t("ao3Upload.openSettingsBtn")}
                </Button>
              )}
            </div>
          </div>
        )}

        {result?.ok && (
          <div className="settings-note-banner" role="status">
            <Icon name="check_circle" size={18} />
            <div style={{ display: "flex", flexDirection: "column", gap: "0.4rem" }}>
              <strong>{t("ao3Upload.successTitle")}</strong>
              <span>{result.message}</span>
              {result.resultUrl && (
                <Button
                  variant="outlined"
                  icon="open_in_new"
                  onClick={() => void api.openExternalReferenceUrl(result.resultUrl)}
                >
                  {t("ao3Upload.openOnAo3Btn")}
                </Button>
              )}
            </div>
          </div>
        )}

        {report && (
          <div style={{ display: "flex", flexDirection: "column", gap: "0.85rem" }}>
            <div className="modal-meta-strip">
              <span className="modal-meta-chip">
                <Icon name="book" size={14} />
                <span>{report.remoteTitle || `#${report.workId}`}</span>
              </span>
              <span className="modal-meta-chip">
                <Icon name="person" size={14} />
                <span>{report.signedInUser}</span>
              </span>
              <span className="modal-meta-chip">
                <Icon name="format_list_numbered" size={14} />
                <span>
                  Local: {report.localChapterCount} / AO3: {report.remoteChapterCount}
                </span>
              </span>
            </div>

            <div className="settings-card" style={{ padding: "0.85rem 1rem" }}>
              <h3 className="settings-card__title" style={{ fontSize: "0.92rem", marginBottom: "0.6rem" }}>
                {t("ao3Upload.checksHeading")}
              </h3>
              <ul style={{ listStyle: "none", padding: 0, margin: 0, display: "flex", flexDirection: "column", gap: "0.5rem" }}>
                {report.checks.map((chk) => (
                  <li
                    key={chk.id}
                    style={{ display: "flex", alignItems: "flex-start", gap: "0.55rem", fontSize: "0.86rem" }}
                  >
                    <Icon
                      name={chk.status === "pass" ? "check_circle" : chk.status === "warn" ? "warning" : "error"}
                      size={16}
                    />
                    <div>
                      <strong>{chk.label}:</strong> {chk.detail}
                    </div>
                  </li>
                ))}
              </ul>
            </div>

            {report.conflicts.length > 0 && (
              <div className="flags-danger-banner" role="alert" style={{ flexDirection: "column", alignItems: "stretch", gap: "0.5rem" }}>
                <div style={{ display: "flex", alignItems: "center", gap: "0.45rem" }}>
                  <Icon name="difference" size={18} />
                  <strong>{t("ao3Upload.conflictsTitle")}</strong>
                </div>
                <div style={{ overflowX: "auto" }}>
                  <table style={{ width: "100%", borderCollapse: "collapse", fontSize: "0.82rem" }}>
                    <thead>
                      <tr>
                        <th style={{ textAlign: "left", padding: "4px 6px" }}>#</th>
                        <th style={{ textAlign: "left", padding: "4px 6px" }}>Local</th>
                        <th style={{ textAlign: "left", padding: "4px 6px" }}>AO3</th>
                        <th style={{ textAlign: "left", padding: "4px 6px" }}>Reason</th>
                      </tr>
                    </thead>
                    <tbody>
                      {report.conflicts.map((c, i) => (
                        <tr key={`${c.position}-${i}`}>
                          <td style={{ padding: "4px 6px" }}>{c.position}</td>
                          <td style={{ padding: "4px 6px" }}>{c.localTitle || "(missing)"}</td>
                          <td style={{ padding: "4px 6px" }}>{c.remoteTitle || "(missing)"}</td>
                          <td style={{ padding: "4px 6px" }}>{c.reason}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </div>
            )}

            {report.ok && plan && !result?.ok && (
              <div className="settings-note-banner" role="note">
                <Icon name="info" size={18} />
                <div style={{ display: "flex", flexDirection: "column", gap: "0.25rem" }}>
                  <span>
                    {plan.kind === "append_new_chapter"
                      ? t("ao3Upload.planAppend", {
                          position: plan.position,
                          title: plan.chapterTitle,
                          workId: report.workId,
                        })
                      : t("ao3Upload.planUpdate", {
                          position: plan.position,
                          title: plan.chapterTitle,
                          chapterId: plan.chapterId,
                        })}
                  </span>
                  {plan.kind === "update_existing_chapter" && (
                    <span style={{ fontSize: "0.8rem", opacity: 0.9 }}>
                      {t("ao3Upload.planUpdateCaution")}
                    </span>
                  )}
                </div>
              </div>
            )}
          </div>
        )}
      </div>
    </ModalDialog>
  );
}
