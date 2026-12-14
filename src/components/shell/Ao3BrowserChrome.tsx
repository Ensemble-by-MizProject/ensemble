import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { applyDocumentTheme, derivePreferenceFromTheme } from "../../lib/themeDom";
import { api, isTauriRuntime } from "../../lib/tauri";
import type { Ao3WebviewStatusDto } from "../../types/ipc";
import { Icon } from "../ui/Icon";

const appIconUrl = new URL("../../assets/icon.png", import.meta.url).href;

const EMPTY_STATUS: Ao3WebviewStatusDto = {
  isOpen: true,
  url: "https://archiveofourown.org/",
  title: "AO3 Browser Session",
  pageKind: "other",
  canImportWork: false,
  canImportSkin: false,
  suggestEntireWork: false,
  hasCapturedDownload: false,
  capturedDownloadFilename: null,
  capturedDownloadPreview: null,
};

export function Ao3BrowserChrome() {
  const [status, setStatus] = useState<Ao3WebviewStatusDto>(EMPTY_STATUS);
  const [isMaximized, setIsMaximized] = useState(false);
  const [importing, setImporting] = useState(false);
  const [notice, setNotice] = useState<{ text: string; isError: boolean } | null>(null);
  const inTauri = isTauriRuntime();

  useEffect(() => {
    let active = true;
    let unlistenStatus: (() => void) | undefined;
    let unlistenTheme: (() => void) | undefined;
    let unlistenResize: (() => void) | undefined;

    const refreshTheme = () => {
      void api
        .getThemeState()
        .then((ts) => {
          if (active) applyDocumentTheme(ts, derivePreferenceFromTheme(ts));
        })
        .catch(() => {});
    };

    refreshTheme();

    void api
      .ao3WebviewStatus()
      .then((s) => {
        if (active) setStatus(s);
      })
      .catch(() => {});

    void api
      .onAo3WebviewStatus((s) => {
        if (active) setStatus(s);
      })
      .then((fn) => {
        unlistenStatus = fn;
      });

    void api
      .onThemeUpdated((ts) => {
        if (active) applyDocumentTheme(ts, derivePreferenceFromTheme(ts));
      })
      .then((fn) => {
        unlistenTheme = fn;
      });

    if (inTauri) {
      const win = getCurrentWindow();
      win
        .isMaximized()
        .then((m) => {
          if (active) setIsMaximized(m);
        })
        .catch(() => {});

      win
        .onResized(() => {
          win
            .isMaximized()
            .then((m) => {
              if (active) setIsMaximized(m);
            })
            .catch(() => {});
        })
        .then((fn) => {
          unlistenResize = fn;
        })
        .catch(() => {});
    }

    window.addEventListener("focus", refreshTheme);
    return () => {
      active = false;
      window.removeEventListener("focus", refreshTheme);
      unlistenStatus?.();
      unlistenTheme?.();
      unlistenResize?.();
    };
  }, [inTauri]);

  const handleMinimize = () => {
    if (!inTauri) return;
    getCurrentWindow().minimize().catch(() => {});
  };

  const handleMaximize = () => {
    if (!inTauri) return;
    getCurrentWindow().toggleMaximize().catch(() => {});
  };

  const handleClose = () => {
    if (!inTauri) return;
    getCurrentWindow().close().catch(() => {});
  };

  const handleQuickImport = async () => {
    if (importing || !status.hasCapturedDownload) return;
    setImporting(true);
    setNotice(null);
    try {
      await api.ao3WebviewImportCapturedDownload();
      setNotice({ text: "Imported download to Ensemble", isError: false });
      window.setTimeout(() => setNotice(null), 2200);
    } catch (err) {
      setNotice({
        text: err instanceof Error ? err.message : String(err),
        isError: true,
      });
      window.setTimeout(() => setNotice(null), 5000);
    } finally {
      setImporting(false);
    }
  };

  return (
    <header className="titlebar ao3-chrome-bar">
      <div className="ao3-chrome-bar__left">
        <img
          src={appIconUrl}
          alt="Ensemble"
          width={20}
          height={20}
          className="titlebar__app-icon"
          draggable={false}
        />
        <button
          type="button"
          className="ao3-chrome-btn"
          aria-label="Back"
          title="Back"
          onClick={() => void api.ao3WebviewHistoryBack()}
        >
          <Icon name="arrow_back" size={16} />
        </button>
        <button
          type="button"
          className="ao3-chrome-btn"
          aria-label="Forward"
          title="Forward"
          onClick={() => void api.ao3WebviewHistoryForward()}
        >
          <Icon name="arrow_forward" size={16} />
        </button>
        <button
          type="button"
          className="ao3-chrome-btn"
          aria-label="Reload page"
          title="Reload"
          onClick={() => void api.ao3WebviewReload()}
        >
          <Icon name="refresh" size={16} />
        </button>
      </div>

      <div
        className="ao3-chrome-bar__center"
        data-tauri-drag-region={inTauri ? true : undefined}
      >
        <div
          className="ao3-chrome-bar__url-pill"
          data-tauri-drag-region={inTauri ? true : undefined}
        >
          <Icon name="lock" size={13} />
          <span
            className="ao3-chrome-bar__url-text"
            data-tauri-drag-region={inTauri ? true : undefined}
          >
            {status.url || "https://archiveofourown.org/"}
          </span>
        </div>
      </div>

      <div className="ao3-chrome-bar__right">
        {notice && (
          <span
            role="status"
            className={`ao3-chrome-bar__notice${notice.isError ? " is-error" : ""}`}
            title={notice.text}
          >
            {notice.text}
          </span>
        )}

        {status.hasCapturedDownload && (
          <button
            type="button"
            className="ao3-chrome-import-btn"
            disabled={importing}
            onClick={() => void handleQuickImport()}
          >
            <Icon name="download_done" size={14} />
            <span>{importing ? "Importing..." : "Import Download"}</span>
          </button>
        )}

        <span className="titlebar__divider" aria-hidden="true" />

        <div className="titlebar__win-controls">
          <button
            type="button"
            className="titlebar__win-btn"
            aria-label="Minimize window"
            onClick={handleMinimize}
          >
            <Icon name="minimize" size={16} />
          </button>
          <button
            type="button"
            className="titlebar__win-btn"
            aria-label={isMaximized ? "Restore window" : "Maximize window"}
            onClick={handleMaximize}
          >
            <Icon name={isMaximized ? "filter_none" : "crop_square"} size={14} />
          </button>
          <button
            type="button"
            className="titlebar__win-btn is-close"
            aria-label="Close window"
            onClick={handleClose}
          >
            <Icon name="close" size={16} />
          </button>
        </div>
      </div>
    </header>
  );
}
