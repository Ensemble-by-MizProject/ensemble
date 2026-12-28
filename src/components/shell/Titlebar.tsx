import { useEffect, useRef, useState, type ReactNode } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useI18n } from "../../i18n";
import { isTauriRuntime } from "../../lib/tauri";
import type {
  ConnectedDeviceSessionDto,
  MizProjectAccountStatusDto,
  ThemePreference,
} from "../../types/ipc";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import type { PopoverMenuItem } from "../ui/PopoverMenu";
import { SplitPillButton } from "../ui/SplitPillButton";
import { AppMenuDropdown } from "./AppMenuDropdown";
import { ThemeSwitcherPopover } from "./ThemeSwitcherPopover";

const appIconUrl = new URL("../../assets/icon.png", import.meta.url).href;

export interface TitlebarProps {
  projectTitle?: string;
  chapterTitle?: string;
  hasProject: boolean;
  isDirty?: boolean;
  isSaving?: boolean;
  isDarkMode: boolean;
  activeThemePreference: ThemePreference;
  materialYouAccentHex?: string;
  previewOpen?: boolean;
  diagnosticErrors?: number;
  diagnosticWarnings?: number;
  diagnosticsOpen?: boolean;
  backLabel?: string;
  rightExtra?: ReactNode;
  onBack?: () => void;
  onProjectSwitcherClick?: () => void;
  onSaveProject: () => void;
  onTogglePreview?: () => void;
  onCopyAo3Html?: () => void;
  copyAo3MenuItems?: PopoverMenuItem[];
  onToggleDiagnostics?: () => void;
  onSelectThemePreference: (pref: ThemePreference) => void;
  onNewProject: () => void;
  onOpenProject: () => void;
  onSaveAs?: () => void;
  onOpenProperties?: () => void;
  onOpenAo3Import?: () => void;
  onOpenLore?: () => void;
  onOpenTaskManager?: () => void;
  onOpenPlugins?: () => void;
  onOpenSkills?: () => void;
  onOpenMarketplace?: () => void;
  onOpenSettings: () => void;
  onOpenHelp?: () => void;
  onReturnToWelcome?: () => void;
  accountStatus?: MizProjectAccountStatusDto | null;
  accountBusy?: boolean;
  onAccountSignIn?: () => void;
  onAccountSignOut?: () => void;
  onAccountSignOutAllDevices?: () => void;
  onAccountCheckDeviceSession?: () => void;
  onAccountListDeviceSessions?: () => Promise<ConnectedDeviceSessionDto[]>;
  onAccountRevokeDeviceSession?: (familyId: string) => Promise<ConnectedDeviceSessionDto[]>;
  onAccountSyncSkills?: () => void;
  onAccountOpenSettings?: () => void;
  agentPanelOpen?: boolean;
  onToggleAgentPanel?: () => void;
}

export function Titlebar({
  projectTitle,
  chapterTitle,
  hasProject,
  isDirty = false,
  isSaving = false,
  isDarkMode,
  activeThemePreference,
  materialYouAccentHex,
  previewOpen = false,
  diagnosticErrors = 0,
  diagnosticWarnings = 0,
  diagnosticsOpen = false,
  backLabel,
  rightExtra,
  onBack,
  onProjectSwitcherClick,
  onSaveProject,
  onTogglePreview,
  onCopyAo3Html,
  copyAo3MenuItems,
  onToggleDiagnostics,
  onSelectThemePreference,
  onNewProject,
  onOpenProject,
  onSaveAs,
  onOpenProperties,
  onOpenAo3Import,
  onOpenLore,
  onOpenTaskManager,
  onOpenPlugins,
  onOpenSkills,
  onOpenMarketplace,
  onOpenSettings,
  onOpenHelp,
  onReturnToWelcome,
  accountStatus,
  accountBusy = false,
  onAccountSignIn,
  onAccountSignOut,
  onAccountSignOutAllDevices,
  onAccountCheckDeviceSession,
  onAccountListDeviceSessions,
  onAccountRevokeDeviceSession,
  onAccountSyncSkills,
  onAccountOpenSettings,
  agentPanelOpen = false,
  onToggleAgentPanel,
}: TitlebarProps) {
  const { t } = useI18n();
  const [menuOpen, setMenuOpen] = useState(false);
  const [themeOpen, setThemeOpen] = useState(false);
  const [signInOpen, setSignInOpen] = useState(false);
  const [accountActionsOpen, setAccountActionsOpen] = useState(false);
  const [isMaximized, setIsMaximized] = useState(false);
  const [confirmSignOutAll, setConfirmSignOutAll] = useState(false);
  const [devicesOpen, setDevicesOpen] = useState(false);
  const [devicesLoading, setDevicesLoading] = useState(false);
  const [devicesError, setDevicesError] = useState<string | null>(null);
  const [devicesList, setDevicesList] = useState<ConnectedDeviceSessionDto[]>([]);

  const menuBtnRef = useRef<HTMLButtonElement>(null);
  const themeBtnRef = useRef<HTMLButtonElement>(null);
  const signInBtnRef = useRef<HTMLButtonElement>(null);
  const signInPopoverRef = useRef<HTMLDivElement>(null);
  const accountActionsRef = useRef<HTMLDivElement>(null);

  const inTauri = isTauriRuntime();

  useEffect(() => {
    if (!inTauri) return;
    let active = true;
    const win = getCurrentWindow();

    win
      .isMaximized()
      .then((max) => {
        if (active) setIsMaximized(max);
      })
      .catch(() => {});

    let unlisten: (() => void) | undefined;
    win
      .onResized(() => {
        win
          .isMaximized()
          .then((max) => {
            if (active) setIsMaximized(max);
          })
          .catch(() => {});
      })
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {});

    return () => {
      active = false;
      unlisten?.();
    };
  }, [inTauri]);

  useEffect(() => {
    if (!signInOpen) {
      setAccountActionsOpen(false);
      setConfirmSignOutAll(false);
      return;
    }

    const handlePointerDown = (event: MouseEvent) => {
      const target = event.target as Node | null;
      if (
        signInPopoverRef.current?.contains(target) ||
        signInBtnRef.current?.contains(target)
      ) {
        if (accountActionsOpen && !accountActionsRef.current?.contains(target)) {
          setAccountActionsOpen(false);
        }
        return;
      }
      setAccountActionsOpen(false);
      setSignInOpen(false);
    };

    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        if (accountActionsOpen) {
          setAccountActionsOpen(false);
          return;
        }
        setSignInOpen(false);
        signInBtnRef.current?.focus();
      }
    };

    document.addEventListener("mousedown", handlePointerDown);
    document.addEventListener("keydown", handleKeyDown);
    return () => {
      document.removeEventListener("mousedown", handlePointerDown);
      document.removeEventListener("keydown", handleKeyDown);
    };
  }, [signInOpen, accountActionsOpen]);

  const handleMinimize = () => {
    if (!inTauri) return;
    getCurrentWindow()
      .minimize()
      .catch(() => {});
  };

  const handleMaximize = () => {
    if (!inTauri) return;
    getCurrentWindow()
      .toggleMaximize()
      .catch(() => {});
  };

  const handleClose = () => {
    if (!inTauri) return;
    getCurrentWindow()
      .close()
      .catch(() => {});
  };

  const totalProblems = diagnosticErrors + diagnosticWarnings;
  const diagnosticTone =
    diagnosticErrors > 0 ? "danger" : diagnosticWarnings > 0 ? "warning" : "success";
  const diagnosticIcon =
    diagnosticErrors > 0 ? "error" : diagnosticWarnings > 0 ? "warning" : "check_circle";
  const diagnosticLabel =
    totalProblems === 0
      ? t("titlebar.diagZero")
      : diagnosticErrors > 0
        ? `${t(
            diagnosticErrors === 1
              ? "titlebar.diagErrorSingular"
              : "titlebar.diagErrorPlural",
            { count: diagnosticErrors },
          )}${diagnosticWarnings > 0 ? `, ${t("titlebar.diagWarnShort", { count: diagnosticWarnings })}` : ""}`
        : t(
            diagnosticWarnings === 1
              ? "titlebar.diagWarningSingular"
              : "titlebar.diagWarningPlural",
            { count: diagnosticWarnings },
          );

  const resolvedCopyItems: PopoverMenuItem[] = copyAo3MenuItems ?? [
    {
      id: "copy-ao3-chapter",
      label: t("titlebar.copySanitizedAo3Html"),
      icon: "content_copy",
      onSelect: () => onCopyAo3Html?.(),
    },
  ];

  const pillLabel = hasProject ? projectTitle || t("common.untitledWork") : "Ensemble";

  const loadDeviceSessions = async () => {
    if (!onAccountListDeviceSessions) return;
    setDevicesLoading(true);
    setDevicesError(null);
    try {
      const list = await onAccountListDeviceSessions();
      setDevicesList(list);
    } catch (err) {
      setDevicesError(err instanceof Error ? err.message : String(err));
    } finally {
      setDevicesLoading(false);
    }
  };

  const windowControlsNode = (
    <div
      className="titlebar__win-controls"
      role="group"
      aria-label={t("titlebar.windowControls")}
    >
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
  );

  return (
    <header className="titlebar titlebar-chrome">
      <div className="titlebar__left">
        <div className="titlebar__menu-anchor">
          <Button
            ref={menuBtnRef}
            variant="icon"
            size="sm"
            icon="menu"
            className="titlebar__icon-btn"
            aria-label={t("titlebar.openMenu")}
            aria-haspopup="menu"
            aria-expanded={menuOpen}
            onClick={() => {
              setThemeOpen(false);
              setSignInOpen(false);
              setMenuOpen((prev) => !prev);
            }}
          />
          <AppMenuDropdown
            open={menuOpen}
            onClose={() => setMenuOpen(false)}
            anchorRef={menuBtnRef}
            hasProject={hasProject}
            onNewProject={onNewProject}
            onOpenProject={onOpenProject}
            onSaveProject={onSaveProject}
            onSaveAs={onSaveAs}
            onOpenProperties={onOpenProperties}
            onOpenAo3Import={onOpenAo3Import}
            onOpenLore={onOpenLore}
            onOpenTaskManager={onOpenTaskManager}
            onOpenPlugins={onOpenPlugins}
            onOpenSkills={onOpenSkills}
            onOpenMarketplace={onOpenMarketplace}
            onOpenSettings={onOpenSettings}
            onOpenHelp={onOpenHelp}
            onReturnToWelcome={onReturnToWelcome}
          />
        </div>

        <img
          src={appIconUrl}
          alt="Ensemble"
          width={22}
          height={22}
          className="titlebar__app-icon"
          draggable={false}
        />

        {backLabel && onBack ? (
          <Button
            variant="text"
            size="sm"
            icon="arrow_back"
            className="titlebar__back-btn"
            onClick={onBack}
          >
            {backLabel}
          </Button>
        ) : (
          <button
            type="button"
            className={`titlebar__project-pill${hasProject ? "" : " is-brand-only"}`}
            onClick={onProjectSwitcherClick ?? onOpenProject}
            aria-label={hasProject ? t("titlebar.activeProjectAria", { name: pillLabel }) : t("titlebar.openRecentAria")}
          >
            <span className="titlebar__project-name">{pillLabel}</span>
            {hasProject && isDirty && (
              <span
                className="titlebar__dirty-dot"
                title={t("status.dirty")}
                aria-label={t("status.dirty")}
              />
            )}
            <Icon name="keyboard_arrow_down" size={15} className="titlebar__project-caret" />
          </button>
        )}

        {hasProject && (
          <Button
            variant="icon"
            size="sm"
            icon="save"
            active={isDirty}
            disabled={isSaving}
            className={`titlebar__save-btn${isDirty ? " is-dirty" : ""}`}
            aria-label={isSaving ? t("titlebar.savingProjectAria") : isDirty ? t("titlebar.saveUnsavedAria") : t("titlebar.saveProjectAria")}
            title={t("titlebar.saveProjectTitle")}
            onClick={onSaveProject}
          />
        )}
      </div>

      <div
        className="titlebar__center"
        data-tauri-drag-region={inTauri ? true : undefined}
      >
        {chapterTitle && (
          <span
            className="titlebar__chapter-title"
            data-tauri-drag-region={inTauri ? true : undefined}
          >
            {chapterTitle}
          </span>
        )}
      </div>

      <div className="titlebar__right">
        {onToggleAgentPanel && (
          <Button
            variant="tonal"
            size="sm"
            icon="forum"
            active={agentPanelOpen}
            aria-pressed={agentPanelOpen}
            className={`titlebar__agent-btn${agentPanelOpen ? " is-active" : ""}`}
            onClick={onToggleAgentPanel}
          >
            {t("titlebar.agent")}
          </Button>
        )}

        {onTogglePreview && (
          <Button
            variant="tonal"
            size="sm"
            icon="visibility"
            active={previewOpen}
            aria-pressed={previewOpen}
            className={`titlebar__preview-btn${previewOpen ? " is-active" : ""}`}
            onClick={onTogglePreview}
          >
            {t("titlebar.preview")}
          </Button>
        )}

        {onCopyAo3Html && (
          <SplitPillButton
            label={t("titlebar.copyAo3Html")}
            icon="content_copy"
            variant="tonal"
            size="sm"
            align="right"
            onPrimaryClick={onCopyAo3Html}
            items={resolvedCopyItems}
            footer={t("titlebar.sanitizerFooter")}
            menuAriaLabel={t("titlebar.exportOptionsAria")}
            chevronAriaLabel={t("titlebar.moreCopyOptionsAria")}
          />
        )}

        {onToggleDiagnostics && (
          <button
            type="button"
            className={`titlebar__diag-chip is-${diagnosticTone}${diagnosticsOpen ? " is-open" : ""}`}
            aria-pressed={diagnosticsOpen}
            onClick={onToggleDiagnostics}
            aria-label={t("titlebar.diagnosticsAria", { label: diagnosticLabel })}
          >
            <Icon name={diagnosticIcon} size={14} />
            <span>{diagnosticLabel}</span>
          </button>
        )}

        {rightExtra}

        <div className="titlebar__signin-anchor">
          <button
            ref={signInBtnRef}
            type="button"
            className={`titlebar__signin-btn${signInOpen ? " is-open" : ""}`}
            aria-label={
              accountStatus?.signedIn && accountStatus.user
                ? t("titlebar.accountAria", { handle: accountStatus.user.handle })
                : t("titlebar.signInAria")
            }
            aria-haspopup="dialog"
            aria-expanded={signInOpen}
            title={
              accountStatus?.signedIn && accountStatus.user
                ? `${accountStatus.user.displayName} (${accountStatus.user.handle})`
                : t("titlebar.signInTitle")
            }
            onClick={() => {
              setMenuOpen(false);
              setThemeOpen(false);
              setSignInOpen((prev) => !prev);
            }}
          >
            <Icon name="account_circle" size={16} />
            <span className="titlebar__signin-label">
              {accountStatus?.signedIn && accountStatus.user
                ? accountStatus.user.handle
                : t("titlebar.signIn")}
            </span>
          </button>

          {signInOpen && (
            <div
              ref={signInPopoverRef}
              className="titlebar-signin-popover"
              role="dialog"
              aria-label={t("account.title")}
            >
              <div className="titlebar-signin-popover__header">
                <div className="titlebar-signin-popover__title-group">
                  <Icon name="account_circle" size={18} />
                  <span className="titlebar-signin-popover__title">{t("account.title")}</span>
                </div>
                {accountStatus?.signedIn && accountStatus.user ? (
                  <span className="titlebar-signin-popover__badge">
                    {accountStatus.user.isDevSimulated
                      ? t("account.devSimulated")
                      : t("account.connected")}
                  </span>
                ) : (
                  <span className="titlebar-signin-popover__badge">{t("account.oauthBadge")}</span>
                )}
              </div>

              {accountStatus?.revocationWarning && (
                <div className="titlebar-account-alert" role="alert">
                  <Icon name="warning" size={16} />
                  <span>{accountStatus.revocationWarning}</span>
                </div>
              )}

              {accountStatus?.remoteSignOutNotice && (
                <div className="titlebar-account-alert" role="alert">
                  <Icon name="logout" size={16} />
                  <span>{accountStatus.remoteSignOutNotice}</span>
                </div>
              )}

              {accountStatus?.signedIn && accountStatus.user ? (
                <>
                  <div className="titlebar-signin-popover__body">
                    <strong>{accountStatus.user.displayName}</strong>
                    <br />
                    <code>{accountStatus.user.handle}</code> · {accountStatus.user.uidCode}
                    <br />
                    {t("account.syncedSkills", {
                      count: accountStatus.syncedSkills.length,
                      mode:
                        accountStatus.skillSyncMode === "auto"
                          ? t("account.modeAuto")
                          : t("account.modeManual"),
                    })}
                    {accountStatus.missingSkillsCount > 0 && (
                      <>
                        <br />
                        {t("account.missingSkills", { count: accountStatus.missingSkillsCount })}
                      </>
                    )}
                    {accountStatus.offlineWarning && (
                      <>
                        <br />
                        {t("account.offlineMode", { message: accountStatus.offlineWarning })}
                      </>
                    )}
                  </div>

                  {devicesOpen && (
                    <div className="titlebar-devices-panel" role="region" aria-label={t("account.activeDevices")}>
                      <div className="titlebar-devices-panel__header">
                        <span>{t("account.activeDevices")}</span>
                        <button
                          type="button"
                          className="titlebar-devices-panel__refresh"
                          disabled={devicesLoading}
                          onClick={() => void loadDeviceSessions()}
                        >
                          {devicesLoading ? t("account.checkingDevices") : t("common.refresh")}
                        </button>
                      </div>
                      {devicesError && (
                        <p className="titlebar-devices-panel__error" role="alert">
                          {devicesError}
                        </p>
                      )}
                      {!devicesLoading && !devicesError && devicesList.length === 0 && (
                        <p className="titlebar-devices-panel__empty">
                          {t("account.devicesEmpty")}
                        </p>
                      )}
                      {devicesList.map((dev) => (
                        <div key={dev.familyId} className="titlebar-devices-panel__row">
                          <div className="titlebar-devices-panel__meta">
                            <span className="titlebar-devices-panel__label">
                              <span className="titlebar-devices-panel__name" title={dev.deviceLabel}>
                                {dev.deviceLabel}
                              </span>
                              {dev.isCurrent && (
                                <span className="titlebar-devices-panel__badge">
                                  {t("account.currentDevice")}
                                </span>
                              )}
                            </span>
                            <span className="titlebar-devices-panel__time">
                              {dev.lastSeenAt
                                ? t("account.activeOn", { date: dev.lastSeenAt.slice(0, 10) })
                                : t("account.addedOn", { date: dev.createdAt.slice(0, 10) })}
                            </span>
                          </div>
                          {onAccountRevokeDeviceSession && (
                            <button
                              type="button"
                              className="titlebar-devices-panel__revoke"
                              disabled={accountBusy}
                              onClick={() => {
                                void onAccountRevokeDeviceSession(dev.familyId)
                                  .then((updated) => setDevicesList(updated))
                                  .catch((err) =>
                                    setDevicesError(
                                      err instanceof Error ? err.message : String(err),
                                    ),
                                  );
                              }}
                            >
                              {t("common.revoke")}
                            </button>
                          )}
                        </div>
                      ))}
                    </div>
                  )}

                  {confirmSignOutAll && onAccountSignOutAllDevices && (
                    <div className="titlebar-signout-confirm" role="alertdialog" aria-label={t("account.signOutAllConfirm")}>
                      <p className="titlebar-signout-confirm__text">
                        <strong>{t("account.signOutAllConfirm")}</strong>{" "}
                        {t("account.signOutAllHint")}
                      </p>
                      <div className="titlebar-signout-confirm__actions">
                        <Button
                          variant="text"
                          size="sm"
                          onClick={() => setConfirmSignOutAll(false)}
                        >
                          {t("common.cancel")}
                        </Button>
                        <Button
                          variant="primary"
                          size="sm"
                          icon="logout"
                          disabled={accountBusy}
                          onClick={() => {
                            setConfirmSignOutAll(false);
                            setSignInOpen(false);
                            onAccountSignOutAllDevices();
                          }}
                        >
                          {t("account.signOutAllConfirmBtn")}
                        </Button>
                      </div>
                    </div>
                  )}

                  <div className="titlebar-account-bar">
                    {onAccountSyncSkills && (
                      <button
                        type="button"
                        className="titlebar-account-bar__primary"
                        disabled={accountBusy}
                        onClick={() => {
                          onAccountSyncSkills();
                        }}
                      >
                        <Icon name="sync" size={15} />
                        <span>
                          {accountStatus.missingSkillsCount > 0
                            ? t("account.syncMissing", { count: accountStatus.missingSkillsCount })
                            : t("account.syncSkills")}
                        </span>
                      </button>
                    )}

                    <div className="titlebar-account-actions" ref={accountActionsRef}>
                      <button
                        type="button"
                        className={`titlebar-account-bar__menu-btn${accountActionsOpen ? " is-open" : ""}`}
                        aria-haspopup="menu"
                        aria-expanded={accountActionsOpen}
                        aria-label={t("account.actionsMenu")}
                        onClick={() => setAccountActionsOpen((prev) => !prev)}
                      >
                        <span>{t("common.actions")}</span>
                        <Icon
                          name={accountActionsOpen ? "keyboard_arrow_up" : "keyboard_arrow_down"}
                          size={15}
                        />
                      </button>

                      {accountActionsOpen && (
                        <div
                          className="titlebar-account-menu"
                          role="menu"
                          aria-label={t("account.actionsMenu")}
                        >
                          {onAccountCheckDeviceSession && (
                            <button
                              type="button"
                              role="menuitem"
                              className="titlebar-account-menu__item"
                              disabled={accountBusy}
                              onClick={() => {
                                setAccountActionsOpen(false);
                                onAccountCheckDeviceSession();
                              }}
                            >
                              <Icon name="verified_user" size={16} />
                              <span>{t("account.checkStatus")}</span>
                            </button>
                          )}
                          {onAccountListDeviceSessions && (
                            <button
                              type="button"
                              role="menuitem"
                              className="titlebar-account-menu__item"
                              disabled={accountBusy}
                              onClick={() => {
                                setAccountActionsOpen(false);
                                const nextOpen = !devicesOpen;
                                setDevicesOpen(nextOpen);
                                if (nextOpen) void loadDeviceSessions();
                              }}
                            >
                              <Icon name="devices" size={16} />
                              <span>{t("account.activeDevices")}</span>
                            </button>
                          )}
                          {onAccountOpenSettings && (
                            <button
                              type="button"
                              role="menuitem"
                              className="titlebar-account-menu__item"
                              onClick={() => {
                                setAccountActionsOpen(false);
                                setSignInOpen(false);
                                onAccountOpenSettings();
                              }}
                            >
                              <Icon name="open_in_new" size={16} />
                              <span>{t("account.webSettings")}</span>
                            </button>
                          )}
                          <div className="titlebar-account-menu__divider" role="separator" />
                          {onAccountSignOut && (
                            <button
                              type="button"
                              role="menuitem"
                              className="titlebar-account-menu__item"
                              disabled={accountBusy}
                              onClick={() => {
                                setAccountActionsOpen(false);
                                setConfirmSignOutAll(false);
                                setSignInOpen(false);
                                onAccountSignOut();
                              }}
                            >
                              <Icon name="logout" size={16} />
                              <span>{t("account.signOut")}</span>
                            </button>
                          )}
                          {onAccountSignOutAllDevices && (
                            <button
                              type="button"
                              role="menuitem"
                              className="titlebar-account-menu__item is-danger"
                              disabled={accountBusy}
                              onClick={() => {
                                setAccountActionsOpen(false);
                                setConfirmSignOutAll(true);
                              }}
                            >
                              <Icon name="phonelink_erase" size={16} />
                              <span>{t("account.signOutAll")}</span>
                            </button>
                          )}
                        </div>
                      )}
                    </div>
                  </div>
                </>
              ) : (
                <>
                  <p className="titlebar-signin-popover__body">
                    {t("account.signedOutBody")}
                  </p>
                  <div className="titlebar-signin-popover__actions">
                    {onAccountSignIn && (
                      <Button
                        variant="primary"
                        size="sm"
                        icon="login"
                        disabled={accountBusy}
                        onClick={() => {
                          onAccountSignIn();
                        }}
                      >
                        {accountBusy ? t("account.waitingBrowser") : t("account.signInButton")}
                      </Button>
                    )}
                    {onOpenMarketplace && (
                      <Button
                        variant="tonal"
                        size="sm"
                        icon="storefront"
                        onClick={() => {
                          setSignInOpen(false);
                          onOpenMarketplace();
                        }}
                      >
                        {t("nav.marketplace")}
                      </Button>
                    )}
                    <Button
                      variant="text"
                      size="sm"
                      onClick={() => {
                        setSignInOpen(false);
                        signInBtnRef.current?.focus();
                      }}
                    >
                      {t("common.close")}
                    </Button>
                  </div>
                </>
              )}
            </div>
          )}
        </div>

        <div className="titlebar__theme-anchor">
          <Button
            ref={themeBtnRef}
            variant="icon"
            size="sm"
            icon={isDarkMode ? "dark_mode" : "light_mode"}
            iconSize={17}
            className="titlebar__icon-btn"
            aria-label={t("titlebar.switchThemeAria")}
            aria-haspopup="dialog"
            aria-expanded={themeOpen}
            onClick={() => {
              setMenuOpen(false);
              setSignInOpen(false);
              setThemeOpen((prev) => !prev);
            }}
          />
          <ThemeSwitcherPopover
            open={themeOpen}
            onClose={() => setThemeOpen(false)}
            anchorRef={themeBtnRef}
            activePreference={activeThemePreference}
            onSelectPreference={onSelectThemePreference}
            materialYouAccentHex={materialYouAccentHex}
          />
        </div>

        <span className="titlebar__divider" aria-hidden="true" />
        {windowControlsNode}
      </div>
    </header>
  );
}
