import {
  useCallback,
  useEffect,
  useId,
  useRef,
  useState,
  type ChangeEvent,
  type DragEvent,
  type FormEvent,
} from "react";
import { useI18n } from "../../i18n";
import { api, copyToClipboard } from "../../lib/tauri";
import type {
  Ao3AuthStatusDto,
  Ao3HtmlPreviewDto,
  Ao3WebviewStatusDto,
  Ao3WorkSkinDto,
  Ao3WorkSummaryDto,
  WorkspaceStateDto,
} from "../../types/ipc";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { M3LoadingIndicator } from "../ui/M3LoadingIndicator";
import { ModalDialog } from "../ui/ModalDialog";
import { SelectField } from "../ui/SelectField";
import { EmptyStateCard, ErrorStateCard, LoadingStateCard } from "../ui/StateCards";
import { SwitchControl } from "../ui/SwitchControl";

export interface Ao3ImportModalProps {
  open: boolean;
  onClose: () => void;
  hasActiveProject?: boolean;
  hasUnsavedChanges?: boolean;
  onSaveCurrentProject?: () => Promise<boolean>;
  onDiscardCurrentProject?: () => Promise<boolean>;
  onApplyWorkSkinCss?: (css: string) => void;
  onImported: (workspace: WorkspaceStateDto) => void;
}

type Ao3SourceTab = "file" | "webview" | "legacy";
type Ao3LegacySubTab = "works" | "skins";

const EMPTY_WEBVIEW_STATUS: Ao3WebviewStatusDto = {
  isOpen: false,
  url: "",
  title: "",
  pageKind: "other",
  canImportWork: false,
  canImportSkin: false,
  suggestEntireWork: false,
  hasCapturedDownload: false,
  capturedDownloadFilename: null,
  capturedDownloadPreview: null,
};

function buildEntireWorkUrl(rawUrl: string): string {
  try {
    const parsed = new URL(rawUrl);
    parsed.pathname = parsed.pathname.replace(/\/chapters\/[^/]+\/?$/i, "");
    parsed.searchParams.set("view_full_work", "true");
    parsed.hash = "";
    return parsed.toString();
  } catch {
    const base = rawUrl.split("#")[0].split("?")[0].replace(/\/chapters\/[^/]+\/?$/i, "");
    return base ? `${base}?view_full_work=true` : rawUrl;
  }
}

export function Ao3ImportModal({
  open,
  onClose,
  hasActiveProject = false,
  hasUnsavedChanges = false,
  onSaveCurrentProject,
  onDiscardCurrentProject,
  onApplyWorkSkinCss,
  onImported,
}: Ao3ImportModalProps) {
  const { t } = useI18n();
  const baseId = useId();
  const usernameId = `${baseId}-username`;
  const cookieId = `${baseId}-cookie`;
  const pseudSelectId = `${baseId}-pseud`;
  const customCssId = `${baseId}-custom-css`;
  const htmlFileInputId = `${baseId}-html-file`;
  const skinFileInputId = `${baseId}-skin-file`;

  const htmlInputRef = useRef<HTMLInputElement>(null);
  const skinInputRef = useRef<HTMLInputElement>(null);
  const ownershipSectionRef = useRef<HTMLLabelElement>(null);
  const ownershipCheckboxRef = useRef<HTMLInputElement>(null);

  const [sourceTab, setSourceTab] = useState<Ao3SourceTab>("file");

  // File & External Browser state
  const [selectedFileName, setSelectedFileName] = useState("");
  const [loadedHtml, setLoadedHtml] = useState("");
  const [customCss, setCustomCss] = useState("");
  const [htmlPreview, setHtmlPreview] = useState<Ao3HtmlPreviewDto | null>(null);
  const [previewLoading, setPreviewLoading] = useState(false);
  const [fileError, setFileError] = useState("");
  const [dragOver, setDragOver] = useState(false);
  const [importingFile, setImportingFile] = useState(false);

  // In-App AO3 WebView state
  const [webviewStatus, setWebviewStatus] = useState<Ao3WebviewStatusDto>(EMPTY_WEBVIEW_STATUS);
  const [webviewBusy, setWebviewBusy] = useState<"" | "open" | "work" | "skin" | "download">("");
  const [webviewError, setWebviewError] = useState("");
  const [capturedSkinCss, setCapturedSkinCss] = useState("");
  const [copiedCapturedCss, setCopiedCapturedCss] = useState(false);

  // Legacy Cookie state
  const [auth, setAuth] = useState<Ao3AuthStatusDto | null>(null);
  const [checkingAuth, setCheckingAuth] = useState(false);
  const [authError, setAuthError] = useState("");
  const [username, setUsername] = useState("");
  const [cookieHeader, setCookieHeader] = useState("");
  const [showCookie, setShowCookie] = useState(false);
  const [loggingIn, setLoggingIn] = useState(false);
  const [legacyTab, setLegacyTab] = useState<Ao3LegacySubTab>("works");
  const [selectedPseud, setSelectedPseud] = useState("");
  const [includeDrafts, setIncludeDrafts] = useState(true);
  const [works, setWorks] = useState<Ao3WorkSummaryDto[]>([]);
  const [loadingWorks, setLoadingWorks] = useState(false);
  const [worksError, setWorksError] = useState("");
  const [importingWorkId, setImportingWorkId] = useState<number | null>(null);
  const [importError, setImportError] = useState("");
  const [ownershipConfirmed, setOwnershipConfirmed] = useState(false);
  const [savingCurrent, setSavingCurrent] = useState(false);
  const [discardingCurrent, setDiscardingCurrent] = useState(false);
  const [skins, setSkins] = useState<Ao3WorkSkinDto[]>([]);
  const [loadingSkins, setLoadingSkins] = useState(false);
  const [skinsError, setSkinsError] = useState("");
  const [copiedSkinId, setCopiedSkinId] = useState<number | null>(null);

  const anyBusy =
    importingFile ||
    webviewBusy !== "" ||
    importingWorkId !== null ||
    savingCurrent ||
    discardingCurrent;

  // Keep In-App WebView status synchronized while modal is open
  useEffect(() => {
    if (!open) return;
    let active = true;
    let unlisten: (() => void) | undefined;

    void api
      .ao3WebviewStatus()
      .then((status) => {
        if (active) setWebviewStatus(status);
      })
      .catch(() => {});

    void api.onAo3WebviewStatus((status) => {
      if (active) setWebviewStatus(status);
    }).then((fn) => {
      unlisten = fn;
    });

    return () => {
      active = false;
      unlisten?.();
    };
  }, [open]);

  useEffect(() => {
    if (!open) return;
    setFileError("");
    setWebviewError("");
    setImportError("");
    setOwnershipConfirmed(false);
  }, [open]);

  const refreshHtmlPreview = useCallback(async (html: string, cssOverride: string) => {
    if (!html.trim()) {
      setHtmlPreview(null);
      return;
    }
    setPreviewLoading(true);
    setFileError("");
    try {
      const preview = await api.ao3PreviewHtmlImport(html, cssOverride.trim() || undefined);
      setHtmlPreview(preview);
    } catch (err) {
      setFileError(
        err instanceof Error ? err.message : String(err || t("import.errParseHtml")),
      );
      setHtmlPreview(null);
    } finally {
      setPreviewLoading(false);
    }
  }, [t]);

  const readHtmlFile = useCallback(
    async (file: File) => {
      try {
        const text = await file.text();
        setSelectedFileName(file.name);
        setLoadedHtml(text);
        await refreshHtmlPreview(text, customCss);
      } catch (err) {
        setFileError(
          err instanceof Error
            ? err.message
            : String(err || t("import.errReadFile", { name: file.name })),
        );
      }
    },
    [customCss, refreshHtmlPreview, t],
  );

  const handleHtmlInputChange = (event: ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    if (file) {
      void readHtmlFile(file);
    }
    event.target.value = "";
  };

  const handleDrop = (event: DragEvent<HTMLDivElement>) => {
    event.preventDefault();
    setDragOver(false);
    const file = event.dataTransfer.files?.[0];
    if (file) {
      void readHtmlFile(file);
    }
  };

  const handleSkinInputChange = async (event: ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    event.target.value = "";
    if (!file) return;
    try {
      const raw = await file.text();
      const extracted = await api.ao3ExtractWorkSkinCss(raw);
      setCustomCss(extracted);
      setFileError("");
      if (loadedHtml.trim()) {
        await refreshHtmlPreview(loadedHtml, extracted);
      }
    } catch (err) {
      setFileError(
        err instanceof Error ? err.message : String(err || t("import.errExtractCss")),
      );
    }
  };

  const handleImportLoadedHtml = async () => {
    if (!loadedHtml.trim() || importingFile) return;
    if (hasUnsavedChanges) {
      setFileError(t("import.errUnsavedBlocker"));
      return;
    }
    setImportingFile(true);
    setFileError("");
    try {
      const ws = await api.ao3ImportFromHtml(loadedHtml, customCss.trim() || undefined);
      onImported(ws);
      onClose();
    } catch (err) {
      setFileError(
        err instanceof Error ? err.message : String(err || t("import.errImportHtml")),
      );
    } finally {
      setImportingFile(false);
    }
  };

  const handleOpenExternal = async (url: string) => {
    try {
      await api.ao3OpenExternalUrl(url);
    } catch (err) {
      setFileError(err instanceof Error ? err.message : String(err));
    }
  };

  // In-App WebView actions
  const handleOpenWebview = async (startUrl?: string) => {
    setWebviewBusy("open");
    setWebviewError("");
    try {
      const status = await api.ao3WebviewOpen(startUrl);
      setWebviewStatus(status);
    } catch (err) {
      setWebviewError(err instanceof Error ? err.message : String(err));
    } finally {
      setWebviewBusy("");
    }
  };

  const handleNavigateWebview = async (url: string) => {
    setWebviewError("");
    try {
      if (!webviewStatus.isOpen) {
        const status = await api.ao3WebviewOpen(url);
        setWebviewStatus(status);
      } else {
        await api.ao3WebviewNavigate(url);
      }
    } catch (err) {
      setWebviewError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleCaptureWebviewWork = async () => {
    if (hasUnsavedChanges) {
      setWebviewError(t("import.errUnsavedBlocker"));
      return;
    }
    setWebviewBusy("work");
    setWebviewError("");
    try {
      const ws = await api.ao3WebviewCaptureWork(customCss.trim() || undefined);
      onImported(ws);
      onClose();
    } catch (err) {
      setWebviewError(err instanceof Error ? err.message : String(err));
    } finally {
      setWebviewBusy("");
    }
  };

  const handleImportCapturedDownload = async () => {
    if (hasUnsavedChanges) {
      setWebviewError(t("import.errUnsavedBlocker"));
      return;
    }
    setWebviewBusy("download");
    setWebviewError("");
    try {
      const ws = await api.ao3WebviewImportCapturedDownload(customCss.trim() || undefined);
      onImported(ws);
      onClose();
    } catch (err) {
      setWebviewError(err instanceof Error ? err.message : String(err));
    } finally {
      setWebviewBusy("");
    }
  };

  const handleCaptureWebviewSkin = async () => {
    setWebviewBusy("skin");
    setWebviewError("");
    try {
      const css = await api.ao3WebviewCaptureSkin();
      setCapturedSkinCss(css);
      setCustomCss(css);
    } catch (err) {
      setWebviewError(err instanceof Error ? err.message : String(err));
    } finally {
      setWebviewBusy("");
    }
  };

  // Legacy Cookie actions
  const fetchWorks = useCallback(async (pseud: string, drafts: boolean) => {
    setLoadingWorks(true);
    setWorksError("");
    try {
      const list = await api.ao3FetchWorks(pseud, drafts);
      setWorks(list);
    } catch (err) {
      setWorksError(
        err instanceof Error ? err.message : String(err || t("import.errFetchWorks")),
      );
    } finally {
      setLoadingWorks(false);
    }
  }, [t]);

  const fetchSkins = useCallback(async () => {
    setLoadingSkins(true);
    setSkinsError("");
    try {
      const list = await api.ao3FetchWorkSkins();
      setSkins(list);
    } catch (err) {
      setSkinsError(
        err instanceof Error ? err.message : String(err || t("import.errFetchSkins")),
      );
    } finally {
      setLoadingSkins(false);
    }
  }, [t]);

  const checkLegacyAuth = useCallback(async () => {
    setCheckingAuth(true);
    setAuthError("");
    try {
      const status = await api.ao3GetAuthStatus();
      setAuth(status);
      if (status.authenticated) {
        const defaultPseud = status.pseuds[0] || status.username;
        setSelectedPseud(defaultPseud);
        void fetchWorks(defaultPseud, includeDrafts);
      }
    } catch (err) {
      setAuthError(
        err instanceof Error ? err.message : String(err || t("import.errCheckSession")),
      );
    } finally {
      setCheckingAuth(false);
    }
  }, [fetchWorks, includeDrafts, t]);

  useEffect(() => {
    if (open && sourceTab === "legacy" && auth === null && !checkingAuth) {
      void checkLegacyAuth();
    }
  }, [auth, checkLegacyAuth, checkingAuth, open, sourceTab]);

  const handleLegacyLogin = async (event: FormEvent) => {
    event.preventDefault();
    if (loggingIn) return;
    if (!username.trim() || !cookieHeader.trim()) {
      setAuthError(t("import.errCredentialsRequired"));
      return;
    }

    setLoggingIn(true);
    setAuthError("");
    try {
      const status = await api.ao3LoginWithCookie(username.trim(), cookieHeader.trim());
      setAuth(status);
      setCookieHeader("");
      const defaultPseud = status.pseuds[0] || status.username;
      setSelectedPseud(defaultPseud);
      await fetchWorks(defaultPseud, includeDrafts);
    } catch (err) {
      setAuthError(
        err instanceof Error ? err.message : String(err || t("import.errCookieSignIn")),
      );
    } finally {
      setLoggingIn(false);
    }
  };

  const handleLegacyLogout = async () => {
    try {
      const status = await api.ao3Logout();
      setAuth(status);
      setWorks([]);
      setSkins([]);
      setSelectedPseud("");
      setAuthError("");
      setImportError("");
    } catch (err) {
      setAuthError(err instanceof Error ? err.message : String(err || t("import.errSignOut")));
    }
  };

  const handleLegacyImportWork = async (workId: number) => {
    if (importingWorkId !== null) return;
    if (hasUnsavedChanges) {
      setImportError(t("import.errUnsavedBlocker"));
      return;
    }
    setImportingWorkId(workId);
    setImportError("");
    try {
      const nextWorkspace = await api.ao3ImportWork(workId);
      onImported(nextWorkspace);
      onClose();
    } catch (err) {
      setImportError(
        err instanceof Error
          ? err.message
          : String(err || t("import.errImportWork", { id: workId })),
      );
    } finally {
      setImportingWorkId(null);
    }
  };

  const handleCopySkin = async (skin: Ao3WorkSkinDto) => {
    try {
      await copyToClipboard(skin.cssPreview);
      setCopiedSkinId(skin.skinId);
      window.setTimeout(
        () => setCopiedSkinId((curr) => (curr === skin.skinId ? null : curr)),
        1800,
      );
    } catch {
      // Clipboard error ignored
    }
  };

  const pseudOptions = (auth?.pseuds.length ? auth.pseuds : auth?.username ? [auth.username] : []).map(
    (p) => ({ value: p, label: p }),
  );

  const scrollToOwnershipConfirmation = () => {
    const prefersReduced =
      typeof window !== "undefined" &&
      window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
    ownershipSectionRef.current?.scrollIntoView({
      behavior: prefersReduced ? "auto" : "smooth",
      block: "center",
    });
    window.setTimeout(
      () => {
        ownershipCheckboxRef.current?.focus({ preventScroll: true });
      },
      prefersReduced ? 0 : 180,
    );
  };

  const renderOwnershipHint = () => {
    if (ownershipConfirmed) return null;
    return (
      <div className="ao3-ownership-hint" role="status">
        <Icon name="info" size={15} className="ao3-ownership-hint__icon" />
        <span className="ao3-ownership-hint__text">
          {t("import.ownershipHint")}
        </span>
        <Button
          variant="text"
          size="sm"
          icon="north"
          className="ao3-ownership-hint__btn"
          onClick={scrollToOwnershipConfirmation}
        >
          {t("import.goToConfirmation")}
        </Button>
      </div>
    );
  };

  return (
    <ModalDialog
      open={open}
      onClose={onClose}
      title={t("import.modalTitle")}
      subtitle={t("import.modalSubtitle")}
      icon="cloud_download"
      size="lg"
      footer={
        <Button variant="outlined" onClick={onClose} disabled={anyBusy}>
          {t("common.close")}
        </Button>
      }
    >
      <div className="ao3-import-body">
        {hasUnsavedChanges && (
          <div className="modal-alert is-warning" role="alert">
            <Icon name="warning" size={18} />
            <div className="modal-alert__body">
              <p className="modal-alert__title">
                {t("import.unsavedTitle")}
              </p>
              <p className="modal-alert__desc">
                {t("import.unsavedDesc")}
              </p>
              {(onSaveCurrentProject || onDiscardCurrentProject) && (
                <div className="modal-alert__actions">
                  {onSaveCurrentProject && (
                    <Button
                      variant="tonal"
                      size="sm"
                      icon="save"
                      disabled={anyBusy}
                      onClick={() => {
                        setSavingCurrent(true);
                        void onSaveCurrentProject().finally(() => setSavingCurrent(false));
                      }}
                    >
                      {savingCurrent ? t("import.savingCurrent") : t("import.saveCurrent")}
                    </Button>
                  )}
                  {onDiscardCurrentProject && (
                    <Button
                      variant="outlined"
                      size="sm"
                      icon="delete_outline"
                      className="m3-btn--danger-outline"
                      disabled={anyBusy}
                      onClick={() => {
                        setDiscardingCurrent(true);
                        void onDiscardCurrentProject().finally(() => setDiscardingCurrent(false));
                      }}
                    >
                      {discardingCurrent ? t("import.discardingCurrent") : t("import.discardCurrent")}
                    </Button>
                  )}
                </div>
              )}
            </div>
          </div>
        )}

        <div className="modal-alert is-warning" role="note">
          <Icon name="verified_user" size={18} />
          <div className="modal-alert__body">
            <p className="modal-alert__title">{t("import.authorshipTitle")}</p>
            <p className="modal-alert__desc">
              {t("import.authorshipDesc")}
            </p>
          </div>
        </div>

        <label
          ref={ownershipSectionRef}
          className={`ao3-ownership-ack${ownershipConfirmed ? " is-confirmed" : " is-required"}`}
        >
          <input
            ref={ownershipCheckboxRef}
            type="checkbox"
            checked={ownershipConfirmed}
            disabled={anyBusy}
            onChange={(e) => setOwnershipConfirmed(e.target.checked)}
          />
          <span>
            {t("import.authorshipAck")}
          </span>
        </label>

        <div className="ao3-mode-header">
          <div className="editor-mode-track" role="tablist" aria-label={t("import.methodsAria")}>
            <button
              type="button"
              role="tab"
              aria-selected={sourceTab === "file"}
              className={`editor-mode-tab${sourceTab === "file" ? " is-active" : ""}`}
              onClick={() => setSourceTab("file")}
            >
              <Icon name="upload_file" size={15} />
              <span>{t("import.tabFile")}</span>
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={sourceTab === "webview"}
              className={`editor-mode-tab${sourceTab === "webview" ? " is-active" : ""}`}
              onClick={() => setSourceTab("webview")}
            >
              <Icon name="web" size={15} />
              <span>{t("import.tabWebview")}</span>
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={sourceTab === "legacy"}
              aria-label={t("import.tabLegacyAria")}
              className={`editor-mode-tab${sourceTab === "legacy" ? " is-active" : ""}`}
              onClick={() => setSourceTab("legacy")}
            >
              <Icon name="cookie" size={15} />
              <span>{t("import.tabLegacy")}</span>
              <span className="status-pill is-warning">{t("import.deprecatingBadge")}</span>
            </button>
          </div>
        </div>

        {/* TAB 1: Manual / External Browser HTML + Work Skin CSS */}
        {sourceTab === "file" && (
          <div role="tabpanel" aria-label={t("import.filePanelAria")} className="ao3-import-body">
            <div className="ao3-section-card">
              <div className="ao3-section-card__head">
                <div>
                  <h3 className="ao3-section-card__title">{t("import.step1Title")}</h3>
                  <p className="ao3-section-card__hint">
                    {t("import.step1Hint")}
                  </p>
                </div>
              </div>
              <div className="ao3-external-links">
                <Button
                  variant="outlined"
                  size="sm"
                  icon="open_in_new"
                  onClick={() => void handleOpenExternal("https://archiveofourown.org/")}
                >
                  {t("import.openAo3Home")}
                </Button>
                <Button
                  variant="outlined"
                  size="sm"
                  icon="library_books"
                  onClick={() => void handleOpenExternal("https://archiveofourown.org/users/login")}
                >
                  {t("import.signInBrowser")}
                </Button>
                <Button
                  variant="outlined"
                  size="sm"
                  icon="brush"
                  onClick={() => void handleOpenExternal("https://archiveofourown.org/skins")}
                >
                  {t("import.openAo3Skins")}
                </Button>
              </div>
            </div>

            {fileError && (
              <div className="modal-alert is-error" role="alert">
                <Icon name="error" size={18} />
                <span>{fileError}</span>
              </div>
            )}

            <div
              role="button"
              tabIndex={0}
              className={`ao3-dropzone${dragOver ? " is-drag-over" : ""}`}
              aria-label={t("import.dropzoneAria")}
              onClick={() => htmlInputRef.current?.click()}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  htmlInputRef.current?.click();
                }
              }}
              onDragOver={(e) => {
                e.preventDefault();
                setDragOver(true);
              }}
              onDragLeave={() => setDragOver(false)}
              onDrop={handleDrop}
            >
              <Icon name="description" size={26} />
              <div className="ao3-dropzone__title">
                {selectedFileName
                  ? t("import.dropzoneLoaded", { name: selectedFileName })
                  : t("import.dropzoneEmpty")}
              </div>
              <div className="ao3-dropzone__meta">
                {t("import.dropzoneMeta")}
              </div>
              <input
                ref={htmlInputRef}
                id={htmlFileInputId}
                type="file"
                accept=".html,.htm,text/html"
                className="ao3-file-input-hidden"
                onChange={handleHtmlInputChange}
              />
            </div>

            {previewLoading && (
              <LoadingStateCard title={t("import.parsingHtml")} compact />
            )}

            {htmlPreview && !previewLoading && (
              <section className="ao3-preview-card" aria-label={t("import.previewAria")}>
                <div className="ao3-preview-card__top">
                  <div className="ao3-work-card__info">
                    <div className="ao3-work-card__title-row">
                      <h4 className="ao3-work-card__title">{htmlPreview.title}</h4>
                      <span className="tag-chip">{htmlPreview.sourceKind}</span>
                    </div>
                    <div className="ao3-work-card__meta">
                      <span>{t("import.byAuthor", { author: htmlPreview.author })}</span>
                      <span>{htmlPreview.rating}</span>
                      <span>
                        {htmlPreview.chapterCount === 1
                          ? t("import.chapterOne", { count: htmlPreview.chapterCount })
                          : t("import.chapterMany", { count: htmlPreview.chapterCount })}
                      </span>
                      <span>{t("import.wordsCount", { count: htmlPreview.totalWords.toLocaleString() })}</span>
                      <span>
                        {htmlPreview.hasWorkSkin ? t("import.hasWorkSkin") : t("import.noWorkSkin")}
                      </span>
                    </div>
                    {(htmlPreview.fandoms.length > 0 || htmlPreview.tags.length > 0) && (
                      <div className="ao3-work-card__tags">
                        {htmlPreview.fandoms.slice(0, 3).map((f) => (
                          <span key={`f-${f}`} className="tag-chip">
                            {f}
                          </span>
                        ))}
                        {htmlPreview.tags.slice(0, 4).map((t) => (
                          <span key={`t-${t}`} className="tag-chip is-muted">
                            {t}
                          </span>
                        ))}
                      </div>
                    )}
                  </div>
                  <Button
                    variant="primary"
                    icon="download_done"
                    disabled={!ownershipConfirmed || hasUnsavedChanges || importingFile || htmlPreview.chapterCount === 0}
                    onClick={() => void handleImportLoadedHtml()}
                  >
                    {importingFile ? t("import.importing") : t("import.importWorkspace")}
                  </Button>
                </div>

                {renderOwnershipHint()}

                {htmlPreview.warnings.map((w) => (
                  <div key={w} className="modal-alert is-warning" role="alert">
                    <Icon name="warning" size={18} />
                    <span>{w}</span>
                  </div>
                ))}

                {htmlPreview.suspiciousDirectiveWarnings &&
                  htmlPreview.suspiciousDirectiveWarnings.length > 0 && (
                    <div className="modal-alert is-warning" role="alert">
                      <Icon name="gpp_maybe" size={18} />
                      <div className="modal-alert__body">
                        <p className="modal-alert__title">
                          {t("import.suspiciousTitle")}
                        </p>
                        <p className="modal-alert__desc">
                          {htmlPreview.suspiciousDirectiveWarnings.join(" ")}
                        </p>
                      </div>
                    </div>
                  )}
              </section>
            )}

            <div className="ao3-section-card">
              <div className="ao3-section-card__head">
                <div>
                  <h3 className="ao3-section-card__title">{t("import.step2Title")}</h3>
                  <p className="ao3-section-card__hint">
                    {t("import.step2Hint")}
                  </p>
                </div>
                <div className="ao3-css-actions">
                  <Button
                    variant="outlined"
                    size="sm"
                    icon="upload_file"
                    onClick={() => skinInputRef.current?.click()}
                  >
                    {t("import.loadSkinFile")}
                  </Button>
                  {hasActiveProject && onApplyWorkSkinCss && customCss.trim() && (
                    <Button
                      variant="tonal"
                      size="sm"
                      icon="brush"
                      onClick={() => onApplyWorkSkinCss(customCss.trim())}
                    >
                      {t("import.applyActiveProject")}
                    </Button>
                  )}
                </div>
                <input
                  ref={skinInputRef}
                  id={skinFileInputId}
                  type="file"
                  accept=".css,.html,.htm,text/css,text/html"
                  className="ao3-file-input-hidden"
                  onChange={(e) => void handleSkinInputChange(e)}
                />
              </div>

              <div className="form-field">
                <label htmlFor={customCssId} className="form-field__label">
                  {t("import.cssOverrideLabel")}
                </label>
                <textarea
                  id={customCssId}
                  rows={4}
                  className="form-textarea is-mono"
                  placeholder="#workskin .message { ... }"
                  value={customCss}
                  onChange={(e) => setCustomCss(e.target.value)}
                />
              </div>
            </div>
          </div>
        )}

        {/* TAB 2: In-App Tauri WebView */}
        {sourceTab === "webview" && (
          <div role="tabpanel" aria-label={t("import.webviewPanelAria")} className="ao3-import-body">
            <div className="modal-info-banner">
              <Icon name="security" size={18} />
              <p className="modal-info-banner__text">
                {t("import.webviewBanner")}
              </p>
            </div>

            {webviewError && (
              <div className="modal-alert is-error" role="alert">
                <Icon name="error" size={18} />
                <span>{webviewError}</span>
              </div>
            )}

            <div className="ao3-webview-status">
              <div className="ao3-webview-status__meta">
                <div className="ao3-webview-status__title-row">
                  <span className={`status-pill ${webviewStatus.isOpen ? "is-success" : ""}`}>
                    {webviewStatus.isOpen ? t("import.browserOpen") : t("import.browserClosed")}
                  </span>
                  <strong className="ao3-work-card__title">
                    {webviewStatus.title || t("import.browserSessionDefault")}
                  </strong>
                </div>
                <div className="ao3-webview-status__url">
                  {webviewStatus.url || "https://archiveofourown.org/users/login"}
                </div>
              </div>

              <div className="ao3-webview-actions">
                <Button
                  variant="primary"
                  size="sm"
                  icon={webviewStatus.isOpen ? "open_in_new" : "public"}
                  disabled={webviewBusy !== ""}
                  onClick={() => void handleOpenWebview()}
                >
                  {webviewBusy === "open"
                    ? t("import.opening")
                    : webviewStatus.isOpen
                      ? t("import.focusAo3Window")
                      : t("import.openAo3Browser")}
                </Button>
                {webviewStatus.isOpen && (
                  <Button
                    variant="outlined"
                    size="sm"
                    icon="close"
                    disabled={webviewBusy !== ""}
                    onClick={() => void api.ao3WebviewClose().then(setWebviewStatus)}
                  >
                    {t("import.closeWindow")}
                  </Button>
                )}
              </div>
            </div>

            <div className="ao3-section-card">
              <div className="ao3-section-card__head">
                <div>
                  <h3 className="ao3-section-card__title">{t("import.quickNavTitle")}</h3>
                  <p className="ao3-section-card__hint">
                    {t("import.quickNavHint")}
                  </p>
                </div>
              </div>
              <div className="ao3-webview-actions">
                <Button
                  variant="outlined"
                  size="sm"
                  icon="home"
                  onClick={() => void handleNavigateWebview("https://archiveofourown.org/")}
                >
                  {t("import.ao3Home")}
                </Button>
                <Button
                  variant="outlined"
                  size="sm"
                  icon="login"
                  onClick={() => void handleNavigateWebview("https://archiveofourown.org/users/login")}
                >
                  {t("import.signInPage")}
                </Button>
                <Button
                  variant="outlined"
                  size="sm"
                  icon="brush"
                  onClick={() => void handleNavigateWebview("https://archiveofourown.org/skins")}
                >
                  {t("import.browseSkins")}
                </Button>
                {webviewStatus.suggestEntireWork && webviewStatus.url && (
                  <Button
                    variant="tonal"
                    size="sm"
                    icon="unfold_more"
                    onClick={() => void handleNavigateWebview(buildEntireWorkUrl(webviewStatus.url))}
                  >
                    {t("import.switchEntireWork")}
                  </Button>
                )}
              </div>
            </div>

            {webviewStatus.hasCapturedDownload && webviewStatus.capturedDownloadPreview && (
              <div className="ao3-captured-download">
                <div className="ao3-captured-download__row">
                  <div className="ao3-work-card__info">
                    <div className="ao3-work-card__title-row">
                      <h4 className="ao3-work-card__title">
                        {t("import.capturedDownloadTitle", {
                          title: webviewStatus.capturedDownloadPreview.title,
                        })}
                      </h4>
                      <span className="status-pill is-success">{t("import.readyBadge")}</span>
                    </div>
                    <div className="ao3-work-card__meta">
                      <span>{webviewStatus.capturedDownloadFilename ?? "ao3-download.html"}</span>
                      <span>
                        {webviewStatus.capturedDownloadPreview.chapterCount === 1
                          ? t("import.chapterOne", {
                              count: webviewStatus.capturedDownloadPreview.chapterCount,
                            })
                          : t("import.chapterMany", {
                              count: webviewStatus.capturedDownloadPreview.chapterCount,
                            })}
                      </span>
                      <span>
                        {t("import.wordsCount", {
                          count: webviewStatus.capturedDownloadPreview.totalWords.toLocaleString(),
                        })}
                      </span>
                    </div>
                    {webviewStatus.capturedDownloadPreview.suspiciousDirectiveWarnings &&
                      webviewStatus.capturedDownloadPreview.suspiciousDirectiveWarnings.length > 0 && (
                        <div className="modal-alert is-warning" role="alert">
                          <Icon name="gpp_maybe" size={18} />
                          <span>
                            {t("import.capturedDownloadSuspicious")}
                          </span>
                        </div>
                      )}
                  </div>
                  <Button
                    variant="primary"
                    size="sm"
                    icon="download_done"
                    disabled={!ownershipConfirmed || hasUnsavedChanges || webviewBusy !== ""}
                    onClick={() => void handleImportCapturedDownload()}
                  >
                    {webviewBusy === "download"
                      ? t("import.importing")
                      : t("import.importDownloadedWork")}
                  </Button>
                </div>
                {renderOwnershipHint()}
              </div>
            )}

            <div className="ao3-section-card">
              <div className="ao3-section-card__head">
                <div>
                  <h3 className="ao3-section-card__title">{t("import.captureOpenTitle")}</h3>
                  <p className="ao3-section-card__hint">
                    {t("import.captureOpenHint")}
                  </p>
                </div>
              </div>
              {webviewStatus.isOpen && webviewStatus.canImportWork && webviewStatus.suggestEntireWork && (
                <div className="modal-alert is-warning" role="alert">
                  <Icon name="warning" size={18} />
                  <div className="modal-alert__body">
                    <p className="modal-alert__title">
                      {t("import.singleChapterTitle")}
                    </p>
                    <p className="modal-alert__desc">
                      {t("import.singleChapterDesc")}
                    </p>
                    <div className="modal-alert__actions">
                      <Button
                        variant="tonal"
                        size="sm"
                        icon="unfold_more"
                        onClick={() => void handleNavigateWebview(buildEntireWorkUrl(webviewStatus.url))}
                      >
                        {t("import.switchEntireWork")}
                      </Button>
                    </div>
                  </div>
                </div>
              )}
              {webviewStatus.isOpen && !webviewStatus.canImportWork && (
                <p className="ao3-section-card__status-note" role="status">
                  {t("import.navigateHint")}
                </p>
              )}
              <div className="ao3-webview-actions">
                <Button
                  variant="tonal"
                  icon="article"
                  disabled={!ownershipConfirmed || hasUnsavedChanges || !webviewStatus.isOpen || !webviewStatus.canImportWork || webviewBusy !== ""}
                  onClick={() => void handleCaptureWebviewWork()}
                >
                  {webviewBusy === "work" ? t("import.capturingWork") : t("import.importOpenPage")}
                </Button>
                <Button
                  variant="outlined"
                  icon="brush"
                  disabled={!ownershipConfirmed || !webviewStatus.isOpen || !webviewStatus.canImportSkin || webviewBusy !== ""}
                  onClick={() => void handleCaptureWebviewSkin()}
                >
                  {webviewBusy === "skin"
                    ? t("import.extractingCss")
                    : t("import.extractWorkSkinCss")}
                </Button>
              </div>
              {renderOwnershipHint()}

              {capturedSkinCss && (
                <div className="ao3-skin-card">
                  <div className="ao3-skin-card__header">
                    <h4 className="ao3-work-card__title">{t("import.capturedSkinTitle")}</h4>
                    <div className="ao3-css-actions">
                      {hasActiveProject && onApplyWorkSkinCss && (
                        <Button
                          variant="tonal"
                          size="sm"
                          icon="brush"
                          onClick={() => onApplyWorkSkinCss(capturedSkinCss)}
                        >
                          {t("import.applyActiveProject")}
                        </Button>
                      )}
                      <Button
                        variant="outlined"
                        size="sm"
                        icon={copiedCapturedCss ? "check" : "content_copy"}
                        onClick={() => {
                          void copyToClipboard(capturedSkinCss).then(() => {
                            setCopiedCapturedCss(true);
                            window.setTimeout(() => setCopiedCapturedCss(false), 1800);
                          });
                        }}
                      >
                        {copiedCapturedCss ? t("import.copiedCss") : t("import.copyCss")}
                      </Button>
                    </div>
                  </div>
                  <pre className="ao3-skin-card__css">
                    <code>{capturedSkinCss}</code>
                  </pre>
                </div>
              )}
            </div>
          </div>
        )}

        {/* TAB 3: Legacy Cookie Direct Fetch (Deprecating Q1 2027 & Post-October Warning) */}
        {sourceTab === "legacy" && (
          <div role="tabpanel" aria-label={t("import.legacyPanelAria")} className="ao3-import-body">
            <div className="modal-alert is-warning" role="alert">
              <Icon name="warning" size={18} />
              <div className="modal-alert__body">
                <p className="modal-alert__title">
                  {t("import.legacyWarnTitle")}
                </p>
                <p className="modal-alert__desc">
                  {t("import.legacyWarnDesc")}
                </p>
                <div className="modal-alert__actions">
                  <Button variant="tonal" size="sm" icon="upload_file" onClick={() => setSourceTab("file")}>
                    {t("import.useFileBrowser")}
                  </Button>
                  <Button variant="outlined" size="sm" icon="web" onClick={() => setSourceTab("webview")}>
                    {t("import.tryInAppBrowser")}
                  </Button>
                </div>
              </div>
            </div>

            {checkingAuth && !auth ? (
              <LoadingStateCard title={t("import.checkingSession")} />
            ) : !auth?.authenticated ? (
              <form className="modal-form" onSubmit={handleLegacyLogin}>
                <div className="modal-info-banner">
                  <Icon name="shield" size={18} />
                  <p className="modal-info-banner__text">
                    {t("import.cookieLocalOnly")}
                  </p>
                </div>

                {authError && (
                  <div className="modal-alert is-error" role="alert">
                    <Icon name="error" size={18} />
                    <span>{authError}</span>
                  </div>
                )}

                <div className="form-field">
                  <label htmlFor={usernameId} className="form-field__label">
                    {t("import.ao3Username")}
                  </label>
                  <input
                    id={usernameId}
                    type="text"
                    className="form-input"
                    value={username}
                    onChange={(e) => setUsername(e.target.value)}
                    placeholder={t("import.ao3UsernamePlaceholder")}
                    autoComplete="username"
                    disabled={loggingIn}
                  />
                </div>

                <div className="form-field">
                  <div className="form-field__label-row">
                    <label htmlFor={cookieId} className="form-field__label">
                      {t("import.sessionCookieLabel")}
                    </label>
                    <Button
                      variant="text"
                      size="sm"
                      icon={showCookie ? "visibility_off" : "visibility"}
                      onClick={() => setShowCookie((prev) => !prev)}
                    >
                      {showCookie ? t("import.hide") : t("import.show")}
                    </Button>
                  </div>
                  <input
                    id={cookieId}
                    type={showCookie ? "text" : "password"}
                    className="form-input is-mono"
                    value={cookieHeader}
                    onChange={(e) => setCookieHeader(e.target.value)}
                    placeholder="_otwarchive_session=..."
                    disabled={loggingIn}
                  />
                  <span className="form-field__helper">
                    {t("import.sessionCookieHelper")}
                  </span>
                </div>

                <div className="modal-form__actions">
                  <Button type="submit" variant="outlined" icon="login" disabled={loggingIn}>
                    {loggingIn ? t("import.verifyingCookie") : t("import.tryLegacySignIn")}
                  </Button>
                </div>
              </form>
            ) : (
              <div className="ao3-import-body">
                <div className="ao3-session-bar">
                  <div className="ao3-session-bar__user">
                    <Icon name="verified_user" size={18} className="ao3-session-bar__icon" />
                    <div>
                      <div className="ao3-session-bar__name">
                        {t("import.signedInAs", { username: auth.username })}
                      </div>
                      <div className="ao3-session-bar__hint">
                        {auth.pseuds.length === 1
                          ? t("import.pseudOne", { count: auth.pseuds.length })
                          : t("import.pseudMany", { count: auth.pseuds.length })}
                      </div>
                    </div>
                  </div>
                  <Button
                    variant="outlined"
                    size="sm"
                    icon="logout"
                    onClick={() => void handleLegacyLogout()}
                  >
                    {t("import.signOut")}
                  </Button>
                </div>

                <div className="ao3-tabs-bar">
                  <div className="editor-mode-track" role="tablist" aria-label={t("import.legacySectionsAria")}>
                    <button
                      type="button"
                      role="tab"
                      aria-selected={legacyTab === "works"}
                      className={`editor-mode-tab${legacyTab === "works" ? " is-active" : ""}`}
                      onClick={() => setLegacyTab("works")}
                    >
                      <Icon name="library_books" size={15} />
                      <span>{t("import.worksAndDrafts")}</span>
                    </button>
                    <button
                      type="button"
                      role="tab"
                      aria-selected={legacyTab === "skins"}
                      className={`editor-mode-tab${legacyTab === "skins" ? " is-active" : ""}`}
                      onClick={() => {
                        setLegacyTab("skins");
                        if (skins.length === 0 && !loadingSkins) {
                          void fetchSkins();
                        }
                      }}
                    >
                      <Icon name="brush" size={15} />
                      <span>{t("import.workSkins")}</span>
                    </button>
                  </div>

                  {legacyTab === "works" ? (
                    <div className="ao3-works-filters">
                      {pseudOptions.length > 0 && (
                        <div className="ao3-pseud-select">
                          <SelectField
                            id={pseudSelectId}
                            label={t("import.pseudLabel")}
                            value={selectedPseud}
                            options={pseudOptions}
                            onChange={(nextPseud) => {
                              setSelectedPseud(nextPseud);
                              void fetchWorks(nextPseud, includeDrafts);
                            }}
                          />
                        </div>
                      )}
                      <SwitchControl
                        label={t("import.includeDrafts")}
                        checked={includeDrafts}
                        onChange={(checked) => {
                          setIncludeDrafts(checked);
                          void fetchWorks(selectedPseud || auth.username, checked);
                        }}
                      />
                      <Button
                        variant="outlined"
                        size="sm"
                        icon="refresh"
                        onClick={() => void fetchWorks(selectedPseud || auth.username, includeDrafts)}
                        disabled={loadingWorks}
                      >
                        {t("common.refresh")}
                      </Button>
                    </div>
                  ) : (
                    <Button
                      variant="outlined"
                      size="sm"
                      icon="refresh"
                      onClick={() => void fetchSkins()}
                      disabled={loadingSkins}
                    >
                      {t("import.refreshSkins")}
                    </Button>
                  )}
                </div>

                {importError && (
                  <div className="modal-alert is-error" role="alert">
                    <Icon name="error" size={18} />
                    <span>{importError}</span>
                  </div>
                )}

                {legacyTab === "works" ? (
                  loadingWorks ? (
                    <LoadingStateCard
                      title={t("import.fetchingWorks")}
                      detail={t("import.fetchingWorksDetail")}
                    />
                  ) : worksError ? (
                    <ErrorStateCard
                      title={t("import.errFetchWorksTitle")}
                      cause={worksError}
                      onRetry={() => void fetchWorks(selectedPseud || auth.username, includeDrafts)}
                    />
                  ) : works.length === 0 ? (
                    <EmptyStateCard
                      icon="library_books"
                      title={t("import.noWorksTitle")}
                      description={t("import.noWorksDesc")}
                      actionLabel={t("import.refreshWorks")}
                      actionIcon="refresh"
                      onAction={() => void fetchWorks(selectedPseud || auth.username, includeDrafts)}
                    />
                  ) : (
                    <div className="ao3-work-list" role="list">
                      {renderOwnershipHint()}
                      {works.map((work) => {
                        const isImporting = importingWorkId === work.workId;
                        return (
                          <article key={work.workId} className="ao3-work-card" role="listitem">
                            <div className="ao3-work-card__info">
                              <div className="ao3-work-card__title-row">
                                <h4 className="ao3-work-card__title">{work.title}</h4>
                                {work.isDraft && (
                                  <span className="status-pill is-warning">
                                    {t("import.draftBadge")}
                                  </span>
                                )}
                              </div>
                              <div className="ao3-work-card__meta">
                                <span>{t("import.byAuthor", { author: work.author })}</span>
                                <span>{t("import.wordsCount", { count: work.words.toLocaleString() })}</span>
                                <span>
                                  {work.chapters.trim() === "1"
                                    ? t("import.chapterOne", { count: work.chapters })
                                    : t("import.chapterMany", { count: work.chapters })}
                                </span>
                              </div>
                              {work.fandoms.length > 0 && (
                                <div className="ao3-work-card__tags">
                                  {work.fandoms.map((f) => (
                                    <span key={f} className="tag-chip">
                                      {f}
                                    </span>
                                  ))}
                                </div>
                              )}
                            </div>
                            <div className="ao3-work-card__action">
                              {isImporting ? (
                                <M3LoadingIndicator
                                  size="compact"
                                  contained={false}
                                  label={t("import.importing")}
                                />
                              ) : (
                                <Button
                                  variant="tonal"
                                  size="sm"
                                  icon="download"
                                  disabled={!ownershipConfirmed || hasUnsavedChanges || importingWorkId !== null}
                                  onClick={() => void handleLegacyImportWork(work.workId)}
                                >
                                  {t("import.importWork")}
                                </Button>
                              )}
                            </div>
                          </article>
                        );
                      })}
                    </div>
                  )
                ) : loadingSkins ? (
                  <LoadingStateCard title={t("import.fetchingSkins")} />
                ) : skinsError ? (
                  <ErrorStateCard
                    title={t("import.errFetchSkinsTitle")}
                    cause={skinsError}
                    onRetry={() => void fetchSkins()}
                  />
                ) : skins.length === 0 ? (
                  <EmptyStateCard
                    icon="brush"
                    title={t("import.noSkinsTitle")}
                    description={t("import.noSkinsDesc")}
                  />
                ) : (
                  <div className="ao3-skin-list" role="list">
                    {skins.map((skin) => (
                      <article key={skin.skinId} className="ao3-skin-card" role="listitem">
                        <div className="ao3-skin-card__header">
                          <div>
                            <h4 className="ao3-work-card__title">{skin.title}</h4>
                            <span className="ao3-skin-card__id">
                              {t("import.skinIdLabel", { id: skin.skinId })}
                            </span>
                          </div>
                          <Button
                            variant="outlined"
                            size="sm"
                            icon={copiedSkinId === skin.skinId ? "check" : "content_copy"}
                            onClick={() => void handleCopySkin(skin)}
                          >
                            {copiedSkinId === skin.skinId ? t("import.copiedCss") : t("import.copyCss")}
                          </Button>
                        </div>
                        <pre className="ao3-skin-card__css">
                          <code>{skin.cssPreview || t("import.emptyWorkSkinComment")}</code>
                        </pre>
                      </article>
                    ))}
                  </div>
                )}
              </div>
            )}
          </div>
        )}
      </div>
    </ModalDialog>
  );
}
