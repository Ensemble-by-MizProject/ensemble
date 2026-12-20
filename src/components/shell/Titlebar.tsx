import { useEffect, useRef, useState, type ReactNode } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { isTauriRuntime } from "../../lib/tauri";
import type { MizProjectAccountStatusDto, ThemePreference } from "../../types/ipc";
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
  onAccountSyncSkills?: () => void;
  onAccountOpenSettings?: () => void;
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
  onAccountSyncSkills,
  onAccountOpenSettings,
}: TitlebarProps) {
  const [menuOpen, setMenuOpen] = useState(false);
  const [themeOpen, setThemeOpen] = useState(false);
  const [signInOpen, setSignInOpen] = useState(false);
  const [isMaximized, setIsMaximized] = useState(false);

  const menuBtnRef = useRef<HTMLButtonElement>(null);
  const themeBtnRef = useRef<HTMLButtonElement>(null);
  const signInBtnRef = useRef<HTMLButtonElement>(null);
  const signInPopoverRef = useRef<HTMLDivElement>(null);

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
    if (!signInOpen) return;

    const handlePointerDown = (event: MouseEvent) => {
      const target = event.target as Node | null;
      if (
        signInPopoverRef.current?.contains(target) ||
        signInBtnRef.current?.contains(target)
      ) {
        return;
      }
      setSignInOpen(false);
    };

    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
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
  }, [signInOpen]);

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
      ? "0 Problems"
      : diagnosticErrors > 0
        ? `${diagnosticErrors} ${diagnosticErrors === 1 ? "Error" : "Errors"}${diagnosticWarnings > 0 ? `, ${diagnosticWarnings}W` : ""}`
        : `${diagnosticWarnings} ${diagnosticWarnings === 1 ? "Warning" : "Warnings"}`;

  const resolvedCopyItems: PopoverMenuItem[] = copyAo3MenuItems ?? [
    {
      id: "copy-ao3-chapter",
      label: "Copy Sanitized AO3 HTML",
      icon: "content_copy",
      onSelect: () => onCopyAo3Html?.(),
    },
  ];

  const pillLabel = hasProject ? `${projectTitle || "Untitled Work"}.ao3proj` : "Ensemble";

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
            aria-label="Open application menu"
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
            aria-label={hasProject ? `Active project ${pillLabel}` : "Open recent project"}
          >
            <span className="titlebar__project-name">{pillLabel}</span>
            {hasProject && isDirty && (
              <span
                className="titlebar__dirty-dot"
                title="Unsaved changes"
                aria-label="Unsaved changes"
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
            aria-label={isSaving ? "Saving project" : isDirty ? "Save unsaved changes" : "Save project"}
            title="Save Project (Ctrl+S)"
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
            Preview
          </Button>
        )}

        {onCopyAo3Html && (
          <SplitPillButton
            label="Copy AO3 HTML"
            icon="content_copy"
            variant="tonal"
            size="sm"
            align="right"
            onPrimaryClick={onCopyAo3Html}
            items={resolvedCopyItems}
            footer="Sanitizer: AO3 Strict Mode"
            menuAriaLabel="AO3 HTML export options"
            chevronAriaLabel="More AO3 HTML copy options"
          />
        )}

        {onToggleDiagnostics && (
          <button
            type="button"
            className={`titlebar__diag-chip is-${diagnosticTone}${diagnosticsOpen ? " is-open" : ""}`}
            aria-pressed={diagnosticsOpen}
            onClick={onToggleDiagnostics}
            aria-label={`AO3 HTML diagnostics: ${diagnosticLabel}`}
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
                ? `MizProject Account (${accountStatus.user.handle})`
                : "Sign in to MizProject Account"
            }
            aria-haspopup="dialog"
            aria-expanded={signInOpen}
            title={
              accountStatus?.signedIn && accountStatus.user
                ? `${accountStatus.user.displayName} (${accountStatus.user.handle})`
                : "Sign in with MizProject Account"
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
                : "Sign In"}
            </span>
          </button>

          {signInOpen && (
            <div
              ref={signInPopoverRef}
              className="titlebar-signin-popover"
              role="dialog"
              aria-label="MizProject Account"
            >
              <div className="titlebar-signin-popover__header">
                <div className="titlebar-signin-popover__title-group">
                  <Icon name="account_circle" size={18} />
                  <span className="titlebar-signin-popover__title">MizProject Account</span>
                </div>
                {accountStatus?.signedIn && accountStatus.user ? (
                  <span className="titlebar-signin-popover__badge">
                    {accountStatus.user.isDevSimulated ? "Dev Simulated" : "Connected"}
                  </span>
                ) : (
                  <span className="titlebar-signin-popover__badge">OAuth + PKCE</span>
                )}
              </div>

              {accountStatus?.signedIn && accountStatus.user ? (
                <>
                  <div className="titlebar-signin-popover__body">
                    <strong>{accountStatus.user.displayName}</strong>
                    <br />
                    <code>{accountStatus.user.handle}</code> · {accountStatus.user.uidCode}
                    <br />
                    Synced skills: {accountStatus.syncedSkills.length} (
                    {accountStatus.skillSyncMode === "auto" ? "Auto re-download" : "Manual re-download"})
                    {accountStatus.missingSkillsCount > 0 && (
                      <>
                        <br />
                        {accountStatus.missingSkillsCount} saved skill(s) not installed locally.
                      </>
                    )}
                    {accountStatus.offlineWarning && (
                      <>
                        <br />
                        Offline mode: {accountStatus.offlineWarning}
                      </>
                    )}
                  </div>
                  <div className="titlebar-signin-popover__actions" style={{ flexWrap: "wrap" }}>
                    {onAccountSyncSkills && (
                      <Button
                        variant="tonal"
                        size="sm"
                        icon="sync"
                        disabled={accountBusy}
                        onClick={() => {
                          onAccountSyncSkills();
                        }}
                      >
                        {accountStatus.missingSkillsCount > 0
                          ? `Sync Missing (${accountStatus.missingSkillsCount})`
                          : "Sync Skills"}
                      </Button>
                    )}
                    {onAccountOpenSettings && (
                      <Button
                        variant="outlined"
                        size="sm"
                        icon="open_in_new"
                        onClick={() => {
                          setSignInOpen(false);
                          onAccountOpenSettings();
                        }}
                      >
                        Settings
                      </Button>
                    )}
                    {onAccountSignOut && (
                      <Button
                        variant="text"
                        size="sm"
                        icon="logout"
                        disabled={accountBusy}
                        onClick={() => {
                          setSignInOpen(false);
                          onAccountSignOut();
                        }}
                      >
                        Sign Out
                      </Button>
                    )}
                  </div>
                </>
              ) : (
                <>
                  <p className="titlebar-signin-popover__body">
                    Sign in via browser OAuth 2.0 + PKCE to post attributed Marketplace comments and
                    sync downloaded skills across sessions. Drafting, plugins, and offline skills
                    still work locally without an account.
                  </p>
                  <div className="titlebar-signin-popover__actions" style={{ flexWrap: "wrap" }}>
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
                        {accountBusy ? "Waiting for browser..." : "Sign in with MizProject"}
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
                        Marketplace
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
                      Close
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
            aria-label="Switch appearance theme"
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
