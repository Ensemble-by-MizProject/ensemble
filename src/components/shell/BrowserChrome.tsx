import { useCallback, useEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { I18nProvider, normalizeUiLanguage, type TranslationKey, type UiLanguageCode } from "../../i18n";
import { en } from "../../i18n/locales/en";
import { filPH } from "../../i18n/locales/fil-PH";
import { applyDocumentTheme, derivePreferenceFromTheme } from "../../lib/themeDom";
import { api, copyToClipboard, isTauriRuntime } from "../../lib/tauri";
import type { BrowserSessionStatusDto, SslCertificateInfoDto } from "../../types/ipc";
import { Icon } from "../ui/Icon";
import { M3LoadingIndicator } from "../ui/M3LoadingIndicator";
import { SwitchControl } from "../ui/SwitchControl";

function formatMsg(
  locale: UiLanguageCode,
  key: TranslationKey,
  vars?: Record<string, string | number>,
): string {
  const dict = locale === "fil-PH" ? filPH : en;
  const tpl = dict[key] ?? en[key] ?? key;
  if (!vars) return tpl;
  return tpl.replace(/\{(\w+)\}/g, (_m, name: string) =>
    Object.prototype.hasOwnProperty.call(vars, name) ? String(vars[name]) : `{${name}}`,
  );
}

const appIconUrl = new URL("../../assets/icon.png", import.meta.url).href;

const CHROME_HEIGHT_COLLAPSED = 46;
const CHROME_HEIGHT_EXPANDED = 348;

type ActiveChromePanel = null | "ssl" | "privacy";

export interface BrowserChromeProps {
  sessionId: string;
}

function makeInitialStatus(sessionId: string): BrowserSessionStatusDto {
  const isBuiltin = sessionId === "builtin-ao3";
  return {
    sessionId,
    isOpen: true,
    sourceKind: isBuiltin ? "builtin" : "plugin",
    sourcePluginId: isBuiltin ? null : sessionId,
    sourcePluginName: isBuiltin ? null : "Plugin",
    url: isBuiltin ? "https://archiveofourown.org/" : "",
    title: isBuiltin ? "AO3 Browser Session" : "Plugin Browser Session",
    allowedHost: null,
    noRedirect: !isBuiltin,
    javascriptEnabled: true,
    sendDoNotTrack: true,
    lastBlockedNavigation: null,
    sslInfo: null,
    pageKind: "other",
    canImportWork: false,
    canImportSkin: false,
    suggestEntireWork: false,
    hasCapturedDownload: false,
    capturedDownloadFilename: null,
    capturedDownloadPreview: null,
  };
}

function extractDisplayHost(url: string, fallbackHost: string | null): string {
  if (!url) return fallbackHost || "about:blank";
  try {
    const parsed = new URL(url);
    return parsed.hostname || url;
  } catch {
    return fallbackHost || url;
  }
}

export function BrowserChrome({ sessionId }: BrowserChromeProps) {
  const [uiLanguage, setUiLanguage] = useState<UiLanguageCode>("en");
  const uiLanguageRef = useRef<UiLanguageCode>(uiLanguage);
  uiLanguageRef.current = uiLanguage;
  const t = useCallback(
    (key: TranslationKey, vars?: Record<string, string | number>) =>
      formatMsg(uiLanguage, key, vars),
    [uiLanguage],
  );
  const tLive = useCallback(
    (key: TranslationKey, vars?: Record<string, string | number>) =>
      formatMsg(uiLanguageRef.current, key, vars),
    [],
  );

  const [status, setStatus] = useState<BrowserSessionStatusDto>(() =>
    makeInitialStatus(sessionId),
  );
  const [isMaximized, setIsMaximized] = useState(false);
  const [activePanel, setActivePanel] = useState<ActiveChromePanel>(null);

  const [sslInfo, setSslInfo] = useState<SslCertificateInfoDto | null>(null);
  const [sslLoading, setSslLoading] = useState(false);
  const [sslError, setSslError] = useState<string | null>(null);
  const [copiedFingerprint, setCopiedFingerprint] = useState(false);

  const [updatingPrivacy, setUpdatingPrivacy] = useState(false);
  const [privacyError, setPrivacyError] = useState<string | null>(null);

  const [importing, setImporting] = useState(false);
  const [notice, setNotice] = useState<{ text: string; isError: boolean } | null>(null);

  const inTauri = isTauriRuntime();

  useEffect(() => {
    setStatus(makeInitialStatus(sessionId));
    setActivePanel(null);
    setSslInfo(null);
    setSslError(null);
    setPrivacyError(null);
  }, [sessionId]);

  useEffect(() => {
    let active = true;
    let unlistenSession: (() => void) | undefined;
    let unlistenLegacyAo3: (() => void) | undefined;
    let unlistenTheme: (() => void) | undefined;
    let unlistenResize: (() => void) | undefined;

    const refreshTheme = () => {
      void api
        .getThemeState()
        .then((ts) => {
          if (active) {
            applyDocumentTheme(ts, derivePreferenceFromTheme(ts));
            setUiLanguage(normalizeUiLanguage(ts.settings.uiLanguage));
          }
        })
        .catch(() => {});
    };

    refreshTheme();

    void api
      .browserSessionStatus(sessionId)
      .then((s) => {
        if (active) {
          setStatus(s);
          if (s.sslInfo) {
            setSslInfo(s.sslInfo);
          }
        }
      })
      .catch(() => {});

    void api
      .onBrowserSessionUpdated((s) => {
        if (!active || s.sessionId !== sessionId) return;
        setStatus(s);
        if (s.sslInfo) {
          setSslInfo(s.sslInfo);
        }
      })
      .then((fn) => {
        unlistenSession = fn;
      });

    if (sessionId === "builtin-ao3") {
      void api
        .onAo3WebviewStatus((legacy) => {
          if (!active) return;
          setStatus((prev) => ({
            ...prev,
            isOpen: legacy.isOpen,
            url: legacy.url || prev.url,
            title: legacy.title || prev.title,
            pageKind: legacy.pageKind,
            canImportWork: legacy.canImportWork,
            canImportSkin: legacy.canImportSkin,
            suggestEntireWork: legacy.suggestEntireWork,
            hasCapturedDownload: legacy.hasCapturedDownload,
            capturedDownloadFilename: legacy.capturedDownloadFilename,
            capturedDownloadPreview: legacy.capturedDownloadPreview,
          }));
        })
        .then((fn) => {
          unlistenLegacyAo3 = fn;
        });
    }

    void api
      .onThemeUpdated((ts) => {
        if (active) {
          applyDocumentTheme(ts, derivePreferenceFromTheme(ts));
          setUiLanguage(normalizeUiLanguage(ts.settings.uiLanguage));
        }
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
      unlistenSession?.();
      unlistenLegacyAo3?.();
      unlistenTheme?.();
      unlistenResize?.();
    };
  }, [inTauri, sessionId]);

  useEffect(() => {
    const height = activePanel ? CHROME_HEIGHT_EXPANDED : CHROME_HEIGHT_COLLAPSED;
    void api.browserSetChromePanelHeight(sessionId, height).catch(() => {});
  }, [activePanel, sessionId]);

  const closePanel = useCallback(() => {
    setActivePanel(null);
  }, []);

  useEffect(() => {
    if (!activePanel) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        closePanel();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [activePanel, closePanel]);

  const inspectSsl = useCallback(async () => {
    setSslLoading(true);
    setSslError(null);
    try {
      const info = await api.browserInspectSsl(sessionId);
      setSslInfo(info);
      if (info.error) {
        setSslError(info.error);
      }
    } catch (err) {
      setSslError(err instanceof Error ? err.message : String(err));
    } finally {
      setSslLoading(false);
    }
  }, [sessionId]);

  const isPluginSession = status.sourceKind === "plugin";
  const isInsecureHttp = status.url.toLowerCase().startsWith("http://");

  const handleToggleSslPanel = () => {
    if (activePanel === "ssl") {
      setActivePanel(null);
      return;
    }
    setActivePanel("ssl");
    if (!isInsecureHttp) {
      void inspectSsl();
    }
  };

  const handleTogglePrivacyPanel = () => {
    setPrivacyError(null);
    setActivePanel((prev) => (prev === "privacy" ? null : "privacy"));
  };

  const handleUpdatePrivacy = async (
    nextJavascriptEnabled: boolean,
    nextSendDoNotTrack: boolean,
  ) => {
    if (updatingPrivacy) return;
    setUpdatingPrivacy(true);
    setPrivacyError(null);
    try {
      const updated = await api.browserUpdateSessionSettings(
        sessionId,
        nextJavascriptEnabled,
        nextSendDoNotTrack,
      );
      setStatus(updated);
      setNotice({
        text: tLive("browser.privacyUpdated"),
        isError: false,
      });
      window.setTimeout(() => setNotice(null), 2200);
    } catch (err) {
      setPrivacyError(err instanceof Error ? err.message : String(err));
    } finally {
      setUpdatingPrivacy(false);
    }
  };

  const handleCopyFingerprint = async () => {
    if (!sslInfo?.sha256Fingerprint) return;
    try {
      await copyToClipboard(sslInfo.sha256Fingerprint);
      setCopiedFingerprint(true);
      window.setTimeout(() => setCopiedFingerprint(false), 1800);
    } catch {
      // Clipboard write failures are non-fatal
    }
  };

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
      setNotice({ text: tLive("browser.importedDownload"), isError: false });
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

  const displayHost = extractDisplayHost(status.url, status.allowedHost);
  const sslVerified =
    !isInsecureHttp &&
    Boolean(sslInfo ? sslInfo.verified && !sslInfo.error : status.url.startsWith("https://"));
  const summonerTooltip = isPluginSession
    ? t("browser.summonerPluginTooltip", {
        name: status.sourcePluginName ?? status.sourcePluginId ?? t("browser.unknown"),
        id: status.sourcePluginId ?? "plugin",
        proto: isInsecureHttp ? t("browser.httpOverrideActive") : t("browser.httpsOnlyComma"),
      })
    : t("browser.summonerBuiltinTooltip");
  const hasPrivacyRestriction = !status.javascriptEnabled;

  return (
    <I18nProvider locale={uiLanguage}>
    <div className={`browser-chrome-shell${activePanel ? " has-drawer-open" : ""}`}>
      <header className="titlebar browser-chrome-bar">
        <div className="browser-chrome-bar__left">
          <img
            src={appIconUrl}
            alt="Ensemble"
            width={20}
            height={20}
            className="titlebar__app-icon"
            draggable={false}
          />

          <span
            className={`browser-summoner-pill${isPluginSession ? " is-plugin" : " is-builtin"}`}
            title={summonerTooltip}
          >
            <Icon name={isPluginSession ? "extension" : "verified_user"} size={13} />
            <span className="browser-summoner-pill__text">
              {isPluginSession
                ? t("browser.pluginLabel", {
                    name: status.sourcePluginName || status.sourcePluginId || t("browser.unknown"),
                  })
                : t("browser.builtinLabel")}
            </span>
          </span>

          <div className="browser-chrome-nav" role="group" aria-label={t("browser.navAria")}>
            <button
              type="button"
              className="ao3-chrome-btn"
              aria-label={t("common.back")}
              title={t("common.back")}
              onClick={() => void api.browserHistoryBack(sessionId)}
            >
              <Icon name="arrow_back" size={16} />
            </button>
            <button
              type="button"
              className="ao3-chrome-btn"
              aria-label={t("browser.forward")}
              title={t("browser.forward")}
              onClick={() => void api.browserHistoryForward(sessionId)}
            >
              <Icon name="arrow_forward" size={16} />
            </button>
            <button
              type="button"
              className="ao3-chrome-btn"
              aria-label={t("browser.reloadPage")}
              title={t("browser.reload")}
              onClick={() => void api.browserReload(sessionId)}
            >
              <Icon name="refresh" size={16} />
            </button>
          </div>
        </div>

        <div
          className="browser-chrome-bar__center"
          data-tauri-drag-region={inTauri ? true : undefined}
        >
          <button
            type="button"
            className={`browser-address-pill${activePanel === "ssl" ? " is-active" : ""}${
              isInsecureHttp ? " is-insecure-http" : !sslVerified ? " is-warning" : ""
            }`}
            aria-expanded={activePanel === "ssl"}
            aria-controls="browser-chrome-drawer"
            aria-label={
              isInsecureHttp
                ? t("browser.insecureHttpAria", { host: displayHost })
                : t("browser.inspectTlsAria", { host: displayHost })
            }
            title={
              isInsecureHttp
                ? t("browser.insecureHttpTitle", { host: displayHost })
                : t("browser.inspectTlsTitle", { host: displayHost })
            }
            onClick={handleToggleSslPanel}
          >
            <Icon
              name={isInsecureHttp ? "lock_open" : sslVerified ? "lock" : "gpp_maybe"}
              size={14}
              className="browser-address-pill__lock"
            />
            {isInsecureHttp && (
              <span className="browser-address-pill__http-label">{t("browser.notSecureHttp")}</span>
            )}
            <span className="browser-address-pill__text">
              {status.url || status.allowedHost || "https://"}
            </span>
          </button>
          <div
            className="browser-chrome-drag-spacer"
            data-tauri-drag-region={inTauri ? true : undefined}
          />
        </div>

        <div className="browser-chrome-bar__right">
          {notice && (
            <span
              role="status"
              className={`ao3-chrome-bar__notice${notice.isError ? " is-error" : ""}`}
              title={notice.text}
            >
              {notice.text}
            </span>
          )}

          {status.sourceKind === "builtin" && status.hasCapturedDownload && (
            <button
              type="button"
              className="ao3-chrome-import-btn"
              disabled={importing}
              onClick={() => void handleQuickImport()}
            >
              <Icon name="download_done" size={14} />
              <span>{importing ? t("browser.importing") : t("browser.importDownload")}</span>
            </button>
          )}

          <button
            type="button"
            className={`browser-privacy-btn${
              activePanel === "privacy" || hasPrivacyRestriction ? " is-active" : ""
            }`}
            aria-expanded={activePanel === "privacy"}
            aria-controls="browser-chrome-drawer"
            aria-label={t("browser.permissionsAria")}
            title={
              hasPrivacyRestriction
                ? t("browser.permissionsJsOffTitle")
                : t("browser.permissionsTitle")
            }
            onClick={handleTogglePrivacyPanel}
          >
            <Icon name={hasPrivacyRestriction ? "shield_lock" : "tune"} size={15} />
            {hasPrivacyRestriction && (
              <span className="browser-privacy-btn__label">{t("browser.jsOff")}</span>
            )}
          </button>

          <span className="titlebar__divider" aria-hidden="true" />

          <div className="titlebar__win-controls">
            <button
              type="button"
              className="titlebar__win-btn"
              aria-label={t("titlebar.minimizeWindow")}
              onClick={handleMinimize}
            >
              <Icon name="minimize" size={16} />
            </button>
            <button
              type="button"
              className="titlebar__win-btn"
              aria-label={isMaximized ? t("titlebar.restoreWindow") : t("titlebar.maximizeWindow")}
              onClick={handleMaximize}
            >
              <Icon name={isMaximized ? "filter_none" : "crop_square"} size={14} />
            </button>
            <button
              type="button"
              className="titlebar__win-btn is-close"
              aria-label={t("titlebar.closeWindow")}
              onClick={handleClose}
            >
              <Icon name="close" size={16} />
            </button>
          </div>
        </div>
      </header>

      {activePanel && (
        <section
          id="browser-chrome-drawer"
          className="browser-drawer"
          role="dialog"
          aria-label={
            activePanel === "ssl"
              ? t("browser.sslReviewAria")
              : t("browser.permissionsAria")
          }
        >
          <div className="browser-drawer__header">
            <div className="browser-drawer__title-group">
              <Icon
                name={
                  activePanel === "ssl"
                    ? isInsecureHttp
                      ? "lock_open"
                      : "lock"
                    : "shield_lock"
                }
                size={16}
                className={`browser-drawer__header-icon${isInsecureHttp && activePanel === "ssl" ? " is-danger" : ""}`}
              />
              <h2 className="browser-drawer__title">
                {activePanel === "ssl"
                  ? isInsecureHttp
                    ? t("browser.connSecurityHttp", { host: displayHost })
                    : t("browser.sslCertTitle", { host: displayHost })
                  : t("browser.permissionsPanelTitle", { host: displayHost })}
              </h2>
            </div>

            <div className="browser-drawer__header-actions">
              {activePanel === "ssl" && !isInsecureHttp && (
                <button
                  type="button"
                  className="browser-drawer__action-btn"
                  disabled={sslLoading}
                  onClick={() => void inspectSsl()}
                >
                  <Icon name="refresh" size={14} />
                  <span>{sslLoading ? t("browser.checking") : t("browser.recheck")}</span>
                </button>
              )}
              <button
                type="button"
                className="ao3-chrome-btn"
                aria-label={t("browser.closePanel")}
                title={t("browser.closePanelTitle")}
                onClick={closePanel}
              >
                <Icon name="close" size={16} />
              </button>
            </div>
          </div>

          <div className="browser-drawer__body">
            {activePanel === "ssl" && (
              <>
                {isInsecureHttp ? (
                  <div className="browser-drawer__error browser-drawer__error--http" role="alert">
                    <Icon name="lock_open" size={20} />
                    <div className="browser-drawer__error-body">
                      <strong>{t("browser.notSecureHttp")}</strong>
                      <span>
                        {t("browser.httpWarningBody")}
                      </span>
                    </div>
                  </div>
                ) : sslLoading ? (
                  <div className="browser-drawer__state">
                    <M3LoadingIndicator
                      size="compact"
                      contained={false}
                      label={t("browser.inspectingTls")}
                    />
                  </div>
                ) : sslError && !sslInfo?.verified ? (
                  <div className="browser-drawer__error" role="alert">
                    <Icon name="error" size={18} />
                    <div className="browser-drawer__error-body">
                      <strong>{t("browser.tlsVerifyFailed")}</strong>
                      <span>{sslError}</span>
                    </div>
                    <button
                      type="button"
                      className="browser-drawer__action-btn"
                      onClick={() => void inspectSsl()}
                    >
                      <Icon name="refresh" size={14} />
                      <span>{t("common.retry")}</span>
                    </button>
                  </div>
                ) : sslInfo ? (
                  <div className="browser-ssl-grid">
                    <div className="browser-ssl-card browser-ssl-card--wide">
                      <div className="browser-ssl-status-row">
                        <span
                          className={`browser-ssl-badge${
                            sslInfo.verified && !sslInfo.error ? " is-verified" : " is-invalid"
                          }`}
                        >
                          <Icon
                            name={sslInfo.verified && !sslInfo.error ? "verified_user" : "gpp_bad"}
                            size={14}
                          />
                          <span>
                            {sslInfo.verified && !sslInfo.error
                              ? t("browser.verifiedHttps")
                              : t("browser.certWarning")}
                          </span>
                        </span>
                        <span className="browser-ssl-meta">
                          <code>{sslInfo.tlsVersion || "TLS"}</code>
                          {sslInfo.cipherSuite && (
                            <>
                              <span aria-hidden="true">·</span>
                              <code>{sslInfo.cipherSuite}</code>
                            </>
                          )}
                          <span aria-hidden="true">·</span>
                          <span>
                            {t("browser.chainDepth", {
                              count: sslInfo.chainLength,
                              host: sslInfo.host,
                              port: sslInfo.port,
                            })}
                          </span>
                        </span>
                      </div>
                      {sslInfo.error && (
                        <p className="browser-ssl-warning">{sslInfo.error}</p>
                      )}
                    </div>

                    <dl className="browser-ssl-card browser-ssl-dl">
                      <div>
                        <dt>{t("browser.subject")}</dt>
                        <dd>
                          <strong>{sslInfo.subjectCn || sslInfo.host}</strong>
                          {sslInfo.subjectOrg && <span> ({sslInfo.subjectOrg})</span>}
                        </dd>
                      </div>
                      <div>
                        <dt>{t("browser.issuer")}</dt>
                        <dd>
                          <strong>{sslInfo.issuerCn || t("browser.unknownIssuer")}</strong>
                          {sslInfo.issuerOrg && <span> ({sslInfo.issuerOrg})</span>}
                        </dd>
                      </div>
                      <div>
                        <dt>{t("browser.validFrom")}</dt>
                        <dd>{sslInfo.validFrom || t("browser.unavailable")}</dd>
                      </div>
                      <div>
                        <dt>{t("browser.validUntil")}</dt>
                        <dd>{sslInfo.validUntil || t("browser.unavailable")}</dd>
                      </div>
                    </dl>

                    <div className="browser-ssl-card browser-ssl-details">
                      <div className="browser-ssl-field">
                        <span className="browser-ssl-field__label">{t("browser.sanDns")}</span>
                        {sslInfo.sanDnsNames.length > 0 ? (
                          <div className="browser-ssl-chips">
                            {sslInfo.sanDnsNames.slice(0, 12).map((dns) => (
                              <code key={dns} className="browser-ssl-chip">
                                {dns}
                              </code>
                            ))}
                            {sslInfo.sanDnsNames.length > 12 && (
                              <span className="browser-ssl-chip-more">
                                {t("browser.moreCount", { count: sslInfo.sanDnsNames.length - 12 })}
                              </span>
                            )}
                          </div>
                        ) : (
                          <span className="browser-ssl-field__empty">{t("browser.noSanEntries")}</span>
                        )}
                      </div>

                      <div className="browser-ssl-field">
                        <div className="browser-ssl-fp-head">
                          <span className="browser-ssl-field__label">{t("browser.sha256Fingerprint")}</span>
                          <button
                            type="button"
                            className="browser-drawer__action-btn"
                            onClick={() => void handleCopyFingerprint()}
                          >
                            <Icon name={copiedFingerprint ? "check" : "content_copy"} size={13} />
                            <span>{copiedFingerprint ? t("browser.copied") : t("ui.copy")}</span>
                          </button>
                        </div>
                        <code className="browser-ssl-fingerprint">
                          {sslInfo.sha256Fingerprint || t("browser.unavailable")}
                        </code>
                      </div>
                    </div>
                  </div>
                ) : (
                  <div className="browser-drawer__state">
                    <span>{t("browser.noCertDetails")}</span>
                    <button
                      type="button"
                      className="browser-drawer__action-btn"
                      onClick={() => void inspectSsl()}
                    >
                      {t("browser.inspectCertificate")}
                    </button>
                  </div>
                )}
              </>
            )}

            {activePanel === "privacy" && (
              <div className="browser-privacy-grid">
                <div className="browser-privacy-card">
                  <div className="browser-privacy-summoner">
                    <span className="browser-privacy-label">{t("browser.sessionSummoner")}</span>
                    <div className="browser-privacy-summoner__value">
                      <Icon
                        name={isPluginSession ? "extension" : "verified_user"}
                        size={15}
                      />
                      <strong>
                        {isPluginSession
                          ? t("browser.pluginLabel", {
                              name: status.sourcePluginName || status.sourcePluginId || t("browser.unknown"),
                            })
                          : t("browser.builtinLabel")}
                      </strong>
                      {isPluginSession && status.sourcePluginId && (
                        <code className="browser-ssl-chip">{status.sourcePluginId}</code>
                      )}
                    </div>
                  </div>

                  <div className="browser-privacy-chips" aria-label={t("browser.securityBoundariesAria")}>
                    <span className={`browser-sec-chip ${isInsecureHttp ? "is-danger" : "is-locked"}`}>
                      <Icon name={isInsecureHttp ? "lock_open" : "lock"} size={13} />
                      <span>{isInsecureHttp ? t("browser.notSecureHttp") : t("browser.httpsOnly")}</span>
                    </span>
                    {status.noRedirect && (
                      <span className="browser-sec-chip is-locked">
                        <Icon name="block" size={13} />
                        <span>{t("browser.noRedirects")}</span>
                      </span>
                    )}
                    {status.allowedHost && (
                      <span className="browser-sec-chip is-host">
                        <Icon name="dns" size={13} />
                        <code>{status.allowedHost}</code>
                      </span>
                    )}
                  </div>

                  {status.lastBlockedNavigation && (
                    <div className="browser-blocked-alert" role="alert">
                      <Icon name="gpp_maybe" size={16} />
                      <div className="browser-blocked-alert__body">
                        <strong>{t("browser.blockedNavigation")}</strong>
                        <code>{status.lastBlockedNavigation}</code>
                      </div>
                    </div>
                  )}
                </div>

                <div className="browser-privacy-card browser-privacy-switches">
                  <SwitchControl
                    label={t("browser.jsLabel")}
                    description={t("browser.jsDesc")}
                    checked={status.javascriptEnabled}
                    disabled={updatingPrivacy}
                    onChange={(next) =>
                      void handleUpdatePrivacy(next, status.sendDoNotTrack)
                    }
                  />
                  <div className="browser-privacy-divider" aria-hidden="true" />
                  <SwitchControl
                    label={t("browser.dntLabel")}
                    description={t("browser.dntDesc")}
                    checked={status.sendDoNotTrack}
                    disabled={updatingPrivacy}
                    onChange={(next) =>
                      void handleUpdatePrivacy(status.javascriptEnabled, next)
                    }
                  />
                  {privacyError && (
                    <div className="browser-privacy-error" role="alert">
                      <Icon name="error" size={15} />
                      <span>{privacyError}</span>
                    </div>
                  )}
                </div>
              </div>
            )}
          </div>
        </section>
      )}
    </div>
    </I18nProvider>
  );
}
