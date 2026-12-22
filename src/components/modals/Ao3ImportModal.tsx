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
        err instanceof Error ? err.message : String(err || "Could not parse the selected HTML file."),
      );
      setHtmlPreview(null);
    } finally {
      setPreviewLoading(false);
    }
  }, []);

  const readHtmlFile = useCallback(
    async (file: File) => {
      try {
        const text = await file.text();
        setSelectedFileName(file.name);
        setLoadedHtml(text);
        await refreshHtmlPreview(text, customCss);
      } catch (err) {
        setFileError(
          err instanceof Error ? err.message : String(err || `Could not read ${file.name}.`),
        );
      }
    },
    [customCss, refreshHtmlPreview],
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
        err instanceof Error ? err.message : String(err || "Could not extract Work Skin CSS from file."),
      );
    }
  };

  const handleImportLoadedHtml = async () => {
    if (!loadedHtml.trim() || importingFile) return;
    if (hasUnsavedChanges) {
      setFileError(
        "Save or discard your current unsaved work before importing another project.",
      );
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
        err instanceof Error ? err.message : String(err || "Failed to import AO3 HTML."),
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
      setWebviewError(
        "Save or discard your current unsaved work before importing another project.",
      );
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
      setWebviewError(
        "Save or discard your current unsaved work before importing another project.",
      );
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
        err instanceof Error ? err.message : String(err || "Could not fetch works from AO3."),
      );
    } finally {
      setLoadingWorks(false);
    }
  }, []);

  const fetchSkins = useCallback(async () => {
    setLoadingSkins(true);
    setSkinsError("");
    try {
      const list = await api.ao3FetchWorkSkins();
      setSkins(list);
    } catch (err) {
      setSkinsError(
        err instanceof Error ? err.message : String(err || "Could not fetch Work Skins from AO3."),
      );
    } finally {
      setLoadingSkins(false);
    }
  }, []);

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
        err instanceof Error ? err.message : String(err || "Could not check AO3 session."),
      );
    } finally {
      setCheckingAuth(false);
    }
  }, [fetchWorks, includeDrafts]);

  useEffect(() => {
    if (open && sourceTab === "legacy" && auth === null && !checkingAuth) {
      void checkLegacyAuth();
    }
  }, [auth, checkLegacyAuth, checkingAuth, open, sourceTab]);

  const handleLegacyLogin = async (event: FormEvent) => {
    event.preventDefault();
    if (loggingIn) return;
    if (!username.trim() || !cookieHeader.trim()) {
      setAuthError("Enter both your AO3 username and session cookie.");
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
        err instanceof Error ? err.message : String(err || "AO3 cookie sign-in failed."),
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
      setAuthError(err instanceof Error ? err.message : String(err || "Could not sign out."));
    }
  };

  const handleLegacyImportWork = async (workId: number) => {
    if (importingWorkId !== null) return;
    if (hasUnsavedChanges) {
      setImportError(
        "Save or discard your current unsaved work before importing another project.",
      );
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
        err instanceof Error ? err.message : String(err || `Could not import AO3 work #${workId}.`),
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
          Check the authorship confirmation box above to enable importing.
        </span>
        <Button
          variant="text"
          size="sm"
          icon="north"
          className="ao3-ownership-hint__btn"
          onClick={scrollToOwnershipConfirmation}
        >
          Go to confirmation
        </Button>
      </div>
    );
  };

  return (
    <ModalDialog
      open={open}
      onClose={onClose}
      title="Import Work from AO3"
      subtitle="Import downloaded AO3 HTML and Work Skins, browse in-app, or use legacy cookie fetch (deprecating soon in Q1 2027)"
      icon="cloud_download"
      size="lg"
      footer={
        <Button variant="outlined" onClick={onClose} disabled={anyBusy}>
          Close
        </Button>
      }
    >
      <div className="ao3-import-body">
        {hasUnsavedChanges && (
          <div className="modal-alert is-warning" role="alert">
            <Icon name="warning" size={18} />
            <div className="modal-alert__body">
              <p className="modal-alert__title">
                Save or discard your current unsaved work before importing
              </p>
              <p className="modal-alert__desc">
                You already have unsaved changes in your open project. Save it to disk or discard it first before importing another AO3 work.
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
                      {savingCurrent ? "Saving..." : "Save Current Project"}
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
                      {discardingCurrent ? "Discarding..." : "Discard Current Work"}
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
            <p className="modal-alert__title">Verify authorship before importing from AO3</p>
            <p className="modal-alert__desc">
              Public AO3 stories and Work Skins can be loaded without signing in, including pages written by other authors. Make sure any story or skin you import is your own work (or that you have the creator&apos;s explicit permission). Importing only reads a copy from the page and never modifies or submits drafts open in AO3.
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
            I confirm that the story or Work Skin I am importing belongs to me, or I have permission from the author.
          </span>
        </label>

        <div className="ao3-mode-header">
          <div className="editor-mode-track" role="tablist" aria-label="AO3 import methods">
            <button
              type="button"
              role="tab"
              aria-selected={sourceTab === "file"}
              className={`editor-mode-tab${sourceTab === "file" ? " is-active" : ""}`}
              onClick={() => setSourceTab("file")}
            >
              <Icon name="upload_file" size={15} />
              <span>File &amp; Browser</span>
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={sourceTab === "webview"}
              className={`editor-mode-tab${sourceTab === "webview" ? " is-active" : ""}`}
              onClick={() => setSourceTab("webview")}
            >
              <Icon name="web" size={15} />
              <span>In-App Browser</span>
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={sourceTab === "legacy"}
              aria-label="Legacy Cookie (Deprecating soon in Q1 2027)"
              className={`editor-mode-tab${sourceTab === "legacy" ? " is-active" : ""}`}
              onClick={() => setSourceTab("legacy")}
            >
              <Icon name="cookie" size={15} />
              <span>Legacy Cookie</span>
              <span className="status-pill is-warning">Deprecating Q1 2027</span>
            </button>
          </div>
        </div>

        {/* TAB 1: Manual / External Browser HTML + Work Skin CSS */}
        {sourceTab === "file" && (
          <div role="tabpanel" aria-label="File and external browser import" className="ao3-import-body">
            <div className="ao3-section-card">
              <div className="ao3-section-card__head">
                <div>
                  <h3 className="ao3-section-card__title">1. Download HTML from your browser</h3>
                  <p className="ao3-section-card__hint">
                    Open AO3 in your regular browser, click Download then HTML on your work (or use Save Page As for unpublished drafts), and load the file below.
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
                  Open AO3 Home
                </Button>
                <Button
                  variant="outlined"
                  size="sm"
                  icon="library_books"
                  onClick={() => void handleOpenExternal("https://archiveofourown.org/users/login")}
                >
                  Sign In on Browser
                </Button>
                <Button
                  variant="outlined"
                  size="sm"
                  icon="brush"
                  onClick={() => void handleOpenExternal("https://archiveofourown.org/skins")}
                >
                  Open AO3 Skins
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
              aria-label="Drop an AO3 HTML file here or press Enter to browse"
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
                  ? `Loaded: ${selectedFileName}`
                  : "Drop downloaded AO3 .html file here, or click to choose"}
              </div>
              <div className="ao3-dropzone__meta">
                Supports AO3 Download HTML exports and saved AO3 story or draft HTML pages (zero network requests).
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
              <LoadingStateCard title="Parsing AO3 HTML..." compact />
            )}

            {htmlPreview && !previewLoading && (
              <section className="ao3-preview-card" aria-label="Parsed AO3 work preview">
                <div className="ao3-preview-card__top">
                  <div className="ao3-work-card__info">
                    <div className="ao3-work-card__title-row">
                      <h4 className="ao3-work-card__title">{htmlPreview.title}</h4>
                      <span className="tag-chip">{htmlPreview.sourceKind}</span>
                    </div>
                    <div className="ao3-work-card__meta">
                      <span>by {htmlPreview.author}</span>
                      <span>{htmlPreview.rating}</span>
                      <span>
                        {htmlPreview.chapterCount}{" "}
                        {htmlPreview.chapterCount === 1 ? "chapter" : "chapters"}
                      </span>
                      <span>{htmlPreview.totalWords.toLocaleString()} words</span>
                      <span>
                        {htmlPreview.hasWorkSkin ? "Includes Work Skin CSS" : "No Work Skin CSS"}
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
                    {importingFile ? "Importing..." : "Import into Workspace"}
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
                          Suspicious instruction-like patterns detected in imported HTML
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
                  <h3 className="ao3-section-card__title">2. Optional Work Skin CSS</h3>
                  <p className="ao3-section-card__hint">
                    Paste custom Work Skin CSS here if your work uses one separately, or load a .css or saved AO3 skin HTML page.
                  </p>
                </div>
                <div className="ao3-css-actions">
                  <Button
                    variant="outlined"
                    size="sm"
                    icon="upload_file"
                    onClick={() => skinInputRef.current?.click()}
                  >
                    Load .css / Skin .html
                  </Button>
                  {hasActiveProject && onApplyWorkSkinCss && customCss.trim() && (
                    <Button
                      variant="tonal"
                      size="sm"
                      icon="brush"
                      onClick={() => onApplyWorkSkinCss(customCss.trim())}
                    >
                      Apply to Active Project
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
                  Work Skin CSS override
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
          <div role="tabpanel" aria-label="In-app AO3 browser import" className="ao3-import-body">
            <div className="modal-info-banner">
              <Icon name="security" size={18} />
              <p className="modal-info-banner__text">
                Opens an isolated Tauri browser window to archiveofourown.org. Sign in and open your work, draft, or Work Skin: clicking AO3&apos;s Download HTML captures it automatically. On Linux (WebKitGTK), AO3&apos;s post-incident traffic delays may still appear; if it stalls, use File &amp; Browser instead.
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
                    {webviewStatus.isOpen ? "Browser Open" : "Browser Closed"}
                  </span>
                  <strong className="ao3-work-card__title">
                    {webviewStatus.title || "AO3 Browser Session"}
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
                    ? "Opening..."
                    : webviewStatus.isOpen
                      ? "Focus AO3 Window"
                      : "Open AO3 Browser"}
                </Button>
                {webviewStatus.isOpen && (
                  <Button
                    variant="outlined"
                    size="sm"
                    icon="close"
                    disabled={webviewBusy !== ""}
                    onClick={() => void api.ao3WebviewClose().then(setWebviewStatus)}
                  >
                    Close Window
                  </Button>
                )}
              </div>
            </div>

            <div className="ao3-section-card">
              <div className="ao3-section-card__head">
                <div>
                  <h3 className="ao3-section-card__title">Quick Navigation inside In-App Browser</h3>
                  <p className="ao3-section-card__hint">
                    Jump to an AO3 section in the open window. For multi-chapter stories, load Entire Work before importing the open page.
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
                  AO3 Home
                </Button>
                <Button
                  variant="outlined"
                  size="sm"
                  icon="login"
                  onClick={() => void handleNavigateWebview("https://archiveofourown.org/users/login")}
                >
                  Sign In Page
                </Button>
                <Button
                  variant="outlined"
                  size="sm"
                  icon="brush"
                  onClick={() => void handleNavigateWebview("https://archiveofourown.org/skins")}
                >
                  Browse Skins
                </Button>
                {webviewStatus.suggestEntireWork && webviewStatus.url && (
                  <Button
                    variant="tonal"
                    size="sm"
                    icon="unfold_more"
                    onClick={() => void handleNavigateWebview(buildEntireWorkUrl(webviewStatus.url))}
                  >
                    Switch to Entire Work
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
                        Captured Download: {webviewStatus.capturedDownloadPreview.title}
                      </h4>
                      <span className="status-pill is-success">Ready</span>
                    </div>
                    <div className="ao3-work-card__meta">
                      <span>{webviewStatus.capturedDownloadFilename ?? "ao3-download.html"}</span>
                      <span>{webviewStatus.capturedDownloadPreview.chapterCount} chapters</span>
                      <span>
                        {webviewStatus.capturedDownloadPreview.totalWords.toLocaleString()} words
                      </span>
                    </div>
                    {webviewStatus.capturedDownloadPreview.suspiciousDirectiveWarnings &&
                      webviewStatus.capturedDownloadPreview.suspiciousDirectiveWarnings.length > 0 && (
                        <div className="modal-alert is-warning" role="alert">
                          <Icon name="gpp_maybe" size={18} />
                          <span>
                            Suspicious instruction-like or hidden control patterns detected in downloaded work.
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
                    {webviewBusy === "download" ? "Importing..." : "Import Downloaded Work"}
                  </Button>
                </div>
                {renderOwnershipHint()}
              </div>
            )}

            <div className="ao3-section-card">
              <div className="ao3-section-card__head">
                <div>
                  <h3 className="ao3-section-card__title">Capture Open Page</h3>
                  <p className="ao3-section-card__hint">
                    Use this when viewing a story, an unpublished draft, or a Work Skin page inside the AO3 Browser window.
                  </p>
                </div>
              </div>
              {webviewStatus.isOpen && webviewStatus.canImportWork && webviewStatus.suggestEntireWork && (
                <div className="modal-alert is-warning" role="alert">
                  <Icon name="warning" size={18} />
                  <div className="modal-alert__body">
                    <p className="modal-alert__title">
                      Single-chapter view detected: switch to Entire Work before importing
                    </p>
                    <p className="modal-alert__desc">
                      This AO3 page is not set to Entire Work (view_full_work=true). If this story has multiple chapters, the import engine may only grab the currently open chapter instead of every chapter.
                    </p>
                    <div className="modal-alert__actions">
                      <Button
                        variant="tonal"
                        size="sm"
                        icon="unfold_more"
                        onClick={() => void handleNavigateWebview(buildEntireWorkUrl(webviewStatus.url))}
                      >
                        Switch to Entire Work
                      </Button>
                    </div>
                  </div>
                </div>
              )}
              {webviewStatus.isOpen && !webviewStatus.canImportWork && (
                <p className="ao3-section-card__status-note" role="status">
                  Navigate to a story (/works/...) or Work Skin (/skins/...) page in the AO3 browser to enable page capture.
                </p>
              )}
              <div className="ao3-webview-actions">
                <Button
                  variant="tonal"
                  icon="article"
                  disabled={!ownershipConfirmed || hasUnsavedChanges || !webviewStatus.isOpen || !webviewStatus.canImportWork || webviewBusy !== ""}
                  onClick={() => void handleCaptureWebviewWork()}
                >
                  {webviewBusy === "work" ? "Capturing Work..." : "Import Open Page as Project"}
                </Button>
                <Button
                  variant="outlined"
                  icon="brush"
                  disabled={!ownershipConfirmed || !webviewStatus.isOpen || !webviewStatus.canImportSkin || webviewBusy !== ""}
                  onClick={() => void handleCaptureWebviewSkin()}
                >
                  {webviewBusy === "skin" ? "Extracting CSS..." : "Extract Work Skin CSS"}
                </Button>
              </div>
              {renderOwnershipHint()}

              {capturedSkinCss && (
                <div className="ao3-skin-card">
                  <div className="ao3-skin-card__header">
                    <h4 className="ao3-work-card__title">Captured Work Skin CSS</h4>
                    <div className="ao3-css-actions">
                      {hasActiveProject && onApplyWorkSkinCss && (
                        <Button
                          variant="tonal"
                          size="sm"
                          icon="brush"
                          onClick={() => onApplyWorkSkinCss(capturedSkinCss)}
                        >
                          Apply to Active Project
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
                        {copiedCapturedCss ? "Copied CSS" : "Copy CSS"}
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
          <div role="tabpanel" aria-label="Legacy cookie fetch" className="ao3-import-body">
            <div className="modal-alert is-warning" role="alert">
              <Icon name="warning" size={18} />
              <div className="modal-alert__body">
                <p className="modal-alert__title">
                  AO3 Import via Cookie Input: Deprecating soon in Q1 2027
                </p>
                <p className="modal-alert__desc">
                  Direct cookie import will be removed in Q1 2027. Following the October security incident and multi-week downtime, AO3 enforces stricter traffic delays and routes direct HTTP requests into heavily throttled bot servers (HTTP 429, HTTP 503, or timeouts). Use File &amp; Browser or In-App Browser for reliable imports.
                </p>
                <div className="modal-alert__actions">
                  <Button variant="tonal" size="sm" icon="upload_file" onClick={() => setSourceTab("file")}>
                    Use File &amp; Browser
                  </Button>
                  <Button variant="outlined" size="sm" icon="web" onClick={() => setSourceTab("webview")}>
                    Try In-App Browser
                  </Button>
                </div>
              </div>
            </div>

            {checkingAuth && !auth ? (
              <LoadingStateCard title="Checking AO3 session..." />
            ) : !auth?.authenticated ? (
              <form className="modal-form" onSubmit={handleLegacyLogin}>
                <div className="modal-info-banner">
                  <Icon name="shield" size={18} />
                  <p className="modal-info-banner__text">
                    Your AO3 session cookie stays in local memory only for this session and is never written into <code>.ao3proj</code> archives.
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
                    AO3 Username
                  </label>
                  <input
                    id={usernameId}
                    type="text"
                    className="form-input"
                    value={username}
                    onChange={(e) => setUsername(e.target.value)}
                    placeholder="Your Archive of Our Own username"
                    autoComplete="username"
                    disabled={loggingIn}
                  />
                </div>

                <div className="form-field">
                  <div className="form-field__label-row">
                    <label htmlFor={cookieId} className="form-field__label">
                      Session Cookie (Cookie header or _otwarchive_session)
                    </label>
                    <Button
                      variant="text"
                      size="sm"
                      icon={showCookie ? "visibility_off" : "visibility"}
                      onClick={() => setShowCookie((prev) => !prev)}
                    >
                      {showCookie ? "Hide" : "Show"}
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
                    Copy the Cookie header from your signed-in browser session on archiveofourown.org. Deprecating soon in Q1 2027; switch to File &amp; Browser or In-App Browser.
                  </span>
                </div>

                <div className="modal-form__actions">
                  <Button type="submit" variant="outlined" icon="login" disabled={loggingIn}>
                    {loggingIn ? "Verifying Cookie..." : "Try Legacy Cookie Sign-In"}
                  </Button>
                </div>
              </form>
            ) : (
              <div className="ao3-import-body">
                <div className="ao3-session-bar">
                  <div className="ao3-session-bar__user">
                    <Icon name="verified_user" size={18} className="ao3-session-bar__icon" />
                    <div>
                      <div className="ao3-session-bar__name">Signed in as {auth.username}</div>
                      <div className="ao3-session-bar__hint">
                        {auth.pseuds.length} {auth.pseuds.length === 1 ? "pseud" : "pseuds"} available
                      </div>
                    </div>
                  </div>
                  <Button
                    variant="outlined"
                    size="sm"
                    icon="logout"
                    onClick={() => void handleLegacyLogout()}
                  >
                    Sign Out
                  </Button>
                </div>

                <div className="ao3-tabs-bar">
                  <div className="editor-mode-track" role="tablist" aria-label="AO3 legacy sections">
                    <button
                      type="button"
                      role="tab"
                      aria-selected={legacyTab === "works"}
                      className={`editor-mode-tab${legacyTab === "works" ? " is-active" : ""}`}
                      onClick={() => setLegacyTab("works")}
                    >
                      <Icon name="library_books" size={15} />
                      <span>Works &amp; Drafts</span>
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
                      <span>Work Skins</span>
                    </button>
                  </div>

                  {legacyTab === "works" ? (
                    <div className="ao3-works-filters">
                      {pseudOptions.length > 0 && (
                        <div className="ao3-pseud-select">
                          <SelectField
                            id={pseudSelectId}
                            label="Pseud"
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
                        label="Include Drafts"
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
                        Refresh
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
                      Refresh Skins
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
                      title="Fetching works from AO3..."
                      detail="Loading your works and unposted drafts."
                    />
                  ) : worksError ? (
                    <ErrorStateCard
                      title="Could not fetch AO3 works"
                      cause={worksError}
                      onRetry={() => void fetchWorks(selectedPseud || auth.username, includeDrafts)}
                    />
                  ) : works.length === 0 ? (
                    <EmptyStateCard
                      icon="library_books"
                      title="No works found"
                      description="No works matched this pseud and draft setting on Archive of Our Own."
                      actionLabel="Refresh Works"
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
                                {work.isDraft && <span className="status-pill is-warning">Draft</span>}
                              </div>
                              <div className="ao3-work-card__meta">
                                <span>by {work.author}</span>
                                <span>{work.words.toLocaleString()} words</span>
                                <span>{work.chapters} chapters</span>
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
                                <M3LoadingIndicator size="compact" contained={false} label="Importing..." />
                              ) : (
                                <Button
                                  variant="tonal"
                                  size="sm"
                                  icon="download"
                                  disabled={!ownershipConfirmed || hasUnsavedChanges || importingWorkId !== null}
                                  onClick={() => void handleLegacyImportWork(work.workId)}
                                >
                                  Import Work
                                </Button>
                              )}
                            </div>
                          </article>
                        );
                      })}
                    </div>
                  )
                ) : loadingSkins ? (
                  <LoadingStateCard title="Fetching Work Skins from AO3..." />
                ) : skinsError ? (
                  <ErrorStateCard
                    title="Could not fetch Work Skins"
                    cause={skinsError}
                    onRetry={() => void fetchSkins()}
                  />
                ) : skins.length === 0 ? (
                  <EmptyStateCard
                    icon="brush"
                    title="No custom Work Skins found"
                    description="Your AO3 account has no custom Work Skins available to inspect."
                  />
                ) : (
                  <div className="ao3-skin-list" role="list">
                    {skins.map((skin) => (
                      <article key={skin.skinId} className="ao3-skin-card" role="listitem">
                        <div className="ao3-skin-card__header">
                          <div>
                            <h4 className="ao3-work-card__title">{skin.title}</h4>
                            <span className="ao3-skin-card__id">Skin #{skin.skinId}</span>
                          </div>
                          <Button
                            variant="outlined"
                            size="sm"
                            icon={copiedSkinId === skin.skinId ? "check" : "content_copy"}
                            onClick={() => void handleCopySkin(skin)}
                          >
                            {copiedSkinId === skin.skinId ? "Copied CSS" : "Copy CSS"}
                          </Button>
                        </div>
                        <pre className="ao3-skin-card__css">
                          <code>{skin.cssPreview || "/* Empty Work Skin */"}</code>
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
