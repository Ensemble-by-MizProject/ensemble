import {
  useCallback,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
} from "react";
import { useI18n } from "../../i18n";
import { api } from "../../lib/tauri";
import type {
  PluginExecutionResultDto,
  PluginVfsEntryDto,
  PluginVfsListDto,
  PluginWidgetDescriptorDto,
  PluginWindowDescriptorDto,
} from "../../types/ipc";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { M3LoadingIndicator } from "../ui/M3LoadingIndicator";
import "../../styles/plugins.css";

export interface PluginFloatingSession {
  window: PluginWindowDescriptorDto;
  x: number;
  y: number;
  width: number;
  height: number;
  zIndex: number;
  minimized: boolean;
  pinned: boolean;
}

export interface PluginWindowsLayerProps {
  sessions: PluginFloatingSession[];
  onCloseSession: (pluginId: string) => void;
  onFocusSession: (pluginId: string) => void;
  onMinimizeSession: (pluginId: string, minimized: boolean) => void;
  onTogglePinSession: (pluginId: string, pinned: boolean) => void;
  onMoveSession: (pluginId: string, x: number, y: number) => void;
  onResizeSession: (pluginId: string, width: number, height: number) => void;
  onUpdateSessionWindow: (
    pluginId: string,
    nextWindow: PluginWindowDescriptorDto,
  ) => void;
  getSelectedText?: () => string;
  onExecutionResult?: (result: PluginExecutionResultDto) => void;
  onNotify?: (
    message: string,
    tone?: "info" | "success" | "warning" | "danger",
  ) => void;
}

export interface PluginWindowModalProps {
  windowData: PluginWindowDescriptorDto | null;
  open?: boolean;
  onClose: () => void;
  onWindowUpdate?: (nextWindow: PluginWindowDescriptorDto | null) => void;
  onExecutionResult?: (result: PluginExecutionResultDto) => void;
  onNotify?: (
    message: string,
    tone?: "info" | "success" | "warning" | "danger",
  ) => void;
}

interface FeedbackNotice {
  tone: "info" | "success" | "warning" | "danger";
  text: string;
}

function buildInitialValues(
  widgets: PluginWidgetDescriptorDto[],
): Record<string, string> {
  const next: Record<string, string> = {};
  for (const widget of widgets) {
    if (
      widget.kind === "input" ||
      widget.kind === "textarea" ||
      widget.kind === "file_picker"
    ) {
      next[widget.id] = widget.value ?? "";
    }
  }
  return next;
}

function formatVfsBytes(bytes: number): string {
  if (!bytes || bytes < 1024) return `${bytes || 0} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

function parseAcceptExtensions(accept?: string | null): string[] | undefined {
  if (!accept) return undefined;
  const exts = accept
    .split(",")
    .map((item) => item.trim().replace(/^\./, "").toLowerCase())
    .filter((item) => /^[a-z0-9]{1,12}$/.test(item));
  return exts.length > 0 ? exts : undefined;
}

function formatWidgetFallbackLabel(id: string): string {
  return id
    .replace(/^(inp|txt|lbl|btn)_/i, "")
    .replace(/[_-]+/g, " ")
    .replace(/\b\w/g, (ch) => ch.toUpperCase());
}

interface FloatingPluginCardProps {
  session: PluginFloatingSession;
  isTopmost: boolean;
  onClose: (pluginId: string) => void;
  onFocus: (pluginId: string) => void;
  onMinimize: (pluginId: string, minimized: boolean) => void;
  onTogglePin: (pluginId: string, pinned: boolean) => void;
  onMove: (pluginId: string, x: number, y: number) => void;
  onResize: (pluginId: string, width: number, height: number) => void;
  onUpdateWindow: (
    pluginId: string,
    nextWindow: PluginWindowDescriptorDto,
  ) => void;
  getSelectedText?: () => string;
  onExecutionResult?: (result: PluginExecutionResultDto) => void;
  onNotify?: (
    message: string,
    tone?: "info" | "success" | "warning" | "danger",
  ) => void;
}

function FloatingPluginCard({
  session,
  isTopmost,
  onClose,
  onFocus,
  onMinimize,
  onTogglePin,
  onMove,
  onResize,
  onUpdateWindow,
  getSelectedText,
  onExecutionResult,
  onNotify,
}: FloatingPluginCardProps) {
  const { t } = useI18n();
  const formIdPrefix = useId();
  const effectiveWindow = session.window;
  const pluginId = effectiveWindow.pluginId;

  const [values, setValues] = useState<Record<string, string>>(() =>
    buildInitialValues(effectiveWindow.widgets),
  );
  const [busyWidgetId, setBusyWidgetId] = useState<string | null>(null);
  const [feedback, setFeedback] = useState<FeedbackNotice | null>(null);
  const [logs, setLogs] = useState<string[]>([]);
  const [vfsOpen, setVfsOpen] = useState(false);
  const [vfsLoading, setVfsLoading] = useState(false);
  const [vfsError, setVfsError] = useState<string | null>(null);
  const [vfsBusyPath, setVfsBusyPath] = useState<string | null>(null);
  const [vfsState, setVfsState] = useState<PluginVfsListDto | null>(null);

  const dragCleanupRef = useRef<(() => void) | null>(null);

  const refreshVfs = useCallback(async () => {
    setVfsLoading(true);
    setVfsError(null);
    try {
      const data = await api.listPluginVfsFiles(pluginId);
      setVfsState(data);
    } catch (err) {
      setVfsError(err instanceof Error ? err.message : String(err));
    } finally {
      setVfsLoading(false);
    }
  }, [pluginId]);

  const hasFilePickerWidget = useMemo(
    () => (effectiveWindow.widgets ?? []).some((w) => w.kind === "file_picker"),
    [effectiveWindow.widgets],
  );

  useEffect(() => {
    if (hasFilePickerWidget) {
      setVfsOpen(true);
    }
  }, [hasFilePickerWidget]);

  useEffect(() => {
    if (vfsOpen || hasFilePickerWidget) {
      void refreshVfs();
    }
  }, [vfsOpen, hasFilePickerWidget, refreshVfs]);

  useEffect(() => {
    setValues(buildInitialValues(effectiveWindow.widgets));
  }, [effectiveWindow.widgets]);

  useEffect(() => {
    return () => {
      dragCleanupRef.current?.();
      dragCleanupRef.current = null;
    };
  }, []);

  const widgets = effectiveWindow.widgets ?? [];
  const widgetGroups = useMemo(() => {
    const groups: Array<
      | { kind: "single"; widget: PluginWidgetDescriptorDto }
      | { kind: "buttons"; key: string; isChips: boolean; widgets: PluginWidgetDescriptorDto[] }
    > = [];
    for (const widget of widgets) {
      if (widget.kind === "button") {
        const isChip = widget.variant === "chip";
        const last = groups[groups.length - 1];
        if (last && last.kind === "buttons" && last.isChips === isChip) {
          last.widgets.push(widget);
        } else {
          groups.push({ kind: "buttons", key: `grp-${widget.id}`, isChips: isChip, widgets: [widget] });
        }
      } else {
        groups.push({ kind: "single", widget });
      }
    }
    return groups;
  }, [widgets]);
  const primaryButtonWidget = useMemo(
    () =>
      widgets.find(
        (w) => w.kind === "button" && Boolean(w.callback) && (w.variant ?? "primary") === "primary",
      ) ?? null,
    [widgets],
  );

  const handleFieldChange = (widgetId: string, nextValue: string) => {
    setValues((prev) => ({ ...prev, [widgetId]: nextValue }));
  };

  const handleTitlebarPointerDown = (
    event: ReactPointerEvent<HTMLDivElement>,
  ) => {
    const target = event.target as HTMLElement | null;
    if (target?.closest("button")) return;
    event.preventDefault();
    onFocus(pluginId);

    const startX = event.clientX;
    const startY = event.clientY;
    const origX = session.x;
    const origY = session.y;

    const onPointerMove = (moveEvent: PointerEvent) => {
      const dx = moveEvent.clientX - startX;
      const dy = moveEvent.clientY - startY;
      const maxX = Math.max(24, window.innerWidth - 180);
      const maxY = Math.max(48, window.innerHeight - 72);
      const nextX = Math.min(maxX, Math.max(8, Math.round(origX + dx)));
      const nextY = Math.min(maxY, Math.max(44, Math.round(origY + dy)));
      onMove(pluginId, nextX, nextY);
    };

    const cleanup = () => {
      window.removeEventListener("pointermove", onPointerMove);
      window.removeEventListener("pointerup", cleanup);
      dragCleanupRef.current = null;
    };

    dragCleanupRef.current?.();
    dragCleanupRef.current = cleanup;
    window.addEventListener("pointermove", onPointerMove);
    window.addEventListener("pointerup", cleanup);
  };

  const handleResizePointerDown = (
    event: ReactPointerEvent<HTMLDivElement>,
  ) => {
    event.preventDefault();
    event.stopPropagation();
    onFocus(pluginId);

    const startX = event.clientX;
    const startY = event.clientY;
    const origW = session.width;
    const origH = session.height;

    const onPointerMove = (moveEvent: PointerEvent) => {
      const maxW = Math.min(780, window.innerWidth - session.x - 12);
      const maxH = Math.min(720, window.innerHeight - session.y - 36);
      const nextW = Math.min(
        Math.max(320, maxW),
        Math.max(320, Math.round(origW + (moveEvent.clientX - startX))),
      );
      const nextH = Math.min(
        Math.max(220, maxH),
        Math.max(220, Math.round(origH + (moveEvent.clientY - startY))),
      );
      onResize(pluginId, nextW, nextH);
    };

    const cleanup = () => {
      window.removeEventListener("pointermove", onPointerMove);
      window.removeEventListener("pointerup", cleanup);
      dragCleanupRef.current = null;
    };

    dragCleanupRef.current?.();
    dragCleanupRef.current = cleanup;
    window.addEventListener("pointermove", onPointerMove);
    window.addEventListener("pointerup", cleanup);
  };

  const invokeCallback = async (
    widgetId: string,
    callbackName: string,
  ) => {
    if (!callbackName || busyWidgetId) return;
    setBusyWidgetId(widgetId);
    setFeedback(null);

    try {
      const result = await api.triggerPluginWidgetCallback(
        pluginId,
        widgetId,
        callbackName,
        values,
        getSelectedText?.() || undefined,
      );

      onExecutionResult?.(result);

      if (result.logs.length > 0) {
        setLogs(result.logs);
      }

      if (result.quarantines.length > 0) {
        const q = result.quarantines[0];
        const msg = t("pluginModal.win.quarantined", {
          name: q.pluginName,
          reason: q.reason,
          url: q.targetUrl,
        });
        setFeedback({ tone: "danger", text: msg });
        onNotify?.(msg, "danger");
      } else if (result.errors.length > 0) {
        const msg = result.errors.join(" ");
        setFeedback({ tone: "danger", text: msg });
        onNotify?.(msg, "danger");
      } else if (result.toastMessage) {
        setFeedback({ tone: "success", text: result.toastMessage });
        onNotify?.(result.toastMessage, "success");
      } else if (result.statusMessage) {
        setFeedback({ tone: "info", text: result.statusMessage });
        onNotify?.(result.statusMessage, "info");
      }

      if (result.openWindow) {
        if (!result.openWindow.visible) {
          if (!session.pinned) {
            onClose(pluginId);
          }
        } else {
          setValues(buildInitialValues(result.openWindow.widgets ?? []));
          onUpdateWindow(pluginId, result.openWindow);
        }
      }
      if (vfsOpen || hasFilePickerWidget || result.workspaceModified) {
        void refreshVfs();
      }
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setFeedback({ tone: "danger", text: message });
      onNotify?.(message, "danger");
    } finally {
      setBusyWidgetId(null);
    }
  };

  const handleButtonClick = async (widget: PluginWidgetDescriptorDto) => {
    if (!widget.callback) return;
    await invokeCallback(widget.id, widget.callback);
  };

  const applyExecutionPayload = (result: PluginExecutionResultDto) => {
    onExecutionResult?.(result);
    if (result.logs.length > 0) {
      setLogs(result.logs);
    }
    if (result.quarantines.length > 0) {
      const q = result.quarantines[0];
      const msg = t("pluginModal.win.quarantined", {
        name: q.pluginName,
        reason: q.reason,
        url: q.targetUrl,
      });
      setFeedback({ tone: "danger", text: msg });
      onNotify?.(msg, "danger");
    } else if (result.errors.length > 0) {
      const msg = result.errors.join(" ");
      setFeedback({ tone: "danger", text: msg });
      onNotify?.(msg, "danger");
    } else if (result.toastMessage) {
      setFeedback({ tone: "success", text: result.toastMessage });
      onNotify?.(result.toastMessage, "success");
    } else if (result.statusMessage) {
      setFeedback({ tone: "info", text: result.statusMessage });
      onNotify?.(result.statusMessage, "info");
    }
    if (result.openWindow) {
      if (!result.openWindow.visible) {
        if (!session.pinned) onClose(pluginId);
      } else {
        setValues((prev) => ({
          ...prev,
          ...buildInitialValues(result.openWindow?.widgets ?? []),
        }));
        onUpdateWindow(pluginId, result.openWindow);
      }
    }
  };

  const handlePickSandboxFile = async (
    widget?: PluginWidgetDescriptorDto,
    destination: "picked" | "project" = "picked",
  ) => {
    const busyKey = widget?.id ?? "__vfs_attach__";
    if (busyWidgetId) return;
    setBusyWidgetId(busyKey);
    setFeedback(null);
    setVfsError(null);
    try {
      const picked = await api.pickPluginSandboxFiles(pluginId, {
        acceptExtensions: parseAcceptExtensions(widget?.accept),
        destination,
        widgetId: widget?.id,
        callback: widget?.callback ?? null,
        widgetValues: values,
      });
      if (!picked) {
        return;
      }
      if (widget) {
        setValues((prev) => ({ ...prev, [widget.id]: picked.entry.virtualPath }));
      }
      setVfsOpen(true);
      if (picked.execution) {
        applyExecutionPayload(picked.execution);
      } else {
        const msg = t("pluginModal.win.copiedSandbox", { path: picked.entry.virtualPath });
        setFeedback({ tone: "success", text: msg });
        onNotify?.(msg, "success");
      }
      await refreshVfs();
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setVfsError(message);
      setFeedback({ tone: "danger", text: message });
      onNotify?.(message, "danger");
    } finally {
      setBusyWidgetId(null);
    }
  };

  const handleCopyVfsEntry = async (
    entry: PluginVfsEntryDto,
    destination: "storage" | "project",
  ) => {
    setVfsBusyPath(entry.virtualPath);
    setVfsError(null);
    try {
      const copied = await api.copyPluginVfsFile(
        pluginId,
        entry.virtualPath,
        destination,
      );
      const msg =
        destination === "project"
          ? t("pluginModal.win.savedProject", { path: copied.virtualPath })
          : t("pluginModal.win.copiedStorage", { path: copied.virtualPath });
      setFeedback({ tone: "success", text: msg });
      onNotify?.(msg, "success");
      if (destination === "project") {
        onExecutionResult?.({
          workspaceModified: true,
          statusMessage: null,
          toastMessage: msg,
          logs: [],
          openWindow: null,
          overlaysUpdated: false,
          diagnosticsUpdated: false,
          browserSessionOpened: null,
          quarantines: [],
          errors: [],
        });
      }
      await refreshVfs();
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setVfsError(message);
      onNotify?.(message, "danger");
    } finally {
      setVfsBusyPath(null);
    }
  };

  const handleDeleteVfsEntry = async (entry: PluginVfsEntryDto) => {
    setVfsBusyPath(entry.virtualPath);
    setVfsError(null);
    try {
      await api.deletePluginVfsFile(pluginId, entry.virtualPath);
      const msg = t("pluginModal.win.removedVfs", { path: entry.virtualPath });
      setFeedback({ tone: "info", text: msg });
      onNotify?.(msg, "info");
      if (entry.mount === "project") {
        onExecutionResult?.({
          workspaceModified: true,
          statusMessage: null,
          toastMessage: null,
          logs: [],
          openWindow: null,
          overlaysUpdated: false,
          diagnosticsUpdated: false,
          browserSessionOpened: null,
          quarantines: [],
          errors: [],
        });
      }
      await refreshVfs();
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setVfsError(message);
      onNotify?.(message, "danger");
    } finally {
      setVfsBusyPath(null);
    }
  };

  return (
    <section
      className={`plugin-floating-window${isTopmost ? " is-focused" : ""}${session.minimized ? " is-minimized" : ""}`}
      role="dialog"
      aria-modal="false"
      aria-label={effectiveWindow.title || t("pluginModal.win.defaultTitle")}
      style={{
        left: `${session.x}px`,
        top: `${session.y}px`,
        width: `${session.width}px`,
        height: session.minimized ? "auto" : `${session.height}px`,
        zIndex: session.zIndex,
      }}
      onPointerDown={() => onFocus(pluginId)}
    >
      <header
        className="plugin-floating-titlebar"
        onPointerDown={handleTitlebarPointerDown}
        onDoubleClick={(e) => {
          if (!(e.target as HTMLElement)?.closest("button")) {
            onMinimize(pluginId, !session.minimized);
          }
        }}
      >
        <div className="plugin-floating-titlebar__left">
          <Icon name="extension" size={16} />
          <div className="plugin-floating-titlebar__titles">
            <h3 className="plugin-floating-titlebar__title">
              {effectiveWindow.title || t("pluginModal.win.defaultTitle")}
            </h3>
            <span className="plugin-floating-titlebar__sub">{pluginId}</span>
          </div>
        </div>

        <div className="plugin-floating-titlebar__controls">
          <button
            type="button"
            className={`plugin-floating-win-btn${session.pinned ? " is-pinned" : ""}`}
            aria-label={
              session.pinned
                ? t("pluginModal.win.unpinAria", { title: effectiveWindow.title })
                : t("pluginModal.win.pinAria", { title: effectiveWindow.title })
            }
            aria-pressed={session.pinned}
            title={
              session.pinned
                ? t("pluginModal.win.unpinTitle")
                : t("pluginModal.win.pinTitle")
            }
            onClick={() => onTogglePin(pluginId, !session.pinned)}
          >
            <Icon name="push_pin" size={14} filled={session.pinned} />
          </button>
          <button
            type="button"
            className="plugin-floating-win-btn"
            aria-label={
              session.minimized
                ? t("pluginModal.win.expandAria", { title: effectiveWindow.title })
                : t("pluginModal.win.collapseAria", { title: effectiveWindow.title })
            }
            aria-expanded={!session.minimized}
            title={session.minimized ? t("pluginModal.win.expandTitle") : t("pluginModal.win.collapseTitle")}
            onClick={() => onMinimize(pluginId, !session.minimized)}
          >
            <Icon name={session.minimized ? "expand_more" : "remove"} size={15} />
          </button>
          <button
            type="button"
            className="plugin-floating-win-btn is-close"
            aria-label={t("pluginModal.win.closeAria", { title: effectiveWindow.title })}
            title={
              session.pinned
                ? t("pluginModal.win.closeTitlePinned")
                : t("pluginModal.win.closeTitle")
            }
            disabled={session.pinned}
            onClick={() => onClose(pluginId)}
          >
            <Icon name="close" size={15} />
          </button>
        </div>
      </header>

      {!session.minimized && (
        <>
          <div className="plugin-floating-body">
        {feedback && (
          <div
            className={`plugin-window-modal__notice is-${feedback.tone}`}
            role={feedback.tone === "danger" ? "alert" : "status"}
          >
            <Icon
              name={
                feedback.tone === "danger"
                  ? "error"
                  : feedback.tone === "warning"
                    ? "warning"
                    : feedback.tone === "success"
                      ? "check_circle"
                      : "info"
              }
              size={16}
            />
            <span>{feedback.text}</span>
          </div>
        )}

        {busyWidgetId !== null && (
          <div className="plugin-window-modal__busy" role="status">
            <M3LoadingIndicator
              size="compact"
              contained={false}
              label={t("pluginModal.win.running")}
            />
          </div>
        )}

        {widgets.length === 0 ? (
          <p className="plugin-window-modal__empty">
            {t("pluginModal.win.noControls")}
          </p>
        ) : (
          <div className="plugin-window-modal__widgets">
            {widgetGroups.map((group) => {
              if (group.kind === "buttons") {
                if (group.isChips) {
                  return (
                    <div key={group.key} className="plugin-window-modal__chips">
                      {group.widgets.map((btn) => (
                        <button
                          key={btn.id}
                          type="button"
                          className="plugin-window-modal__chip"
                          disabled={busyWidgetId !== null || !btn.callback}
                          onClick={() => void handleButtonClick(btn)}
                        >
                          {btn.text || formatWidgetFallbackLabel(btn.id)}
                        </button>
                      ))}
                    </div>
                  );
                }
                return (
                  <div key={group.key} className="plugin-window-modal__actions">
                    {group.widgets.map((btn) => {
                      const variant =
                        btn.variant === "tonal" ||
                        btn.variant === "outlined" ||
                        btn.variant === "text"
                          ? btn.variant
                          : "primary";
                      return (
                        <Button
                          key={btn.id}
                          variant={variant}
                          size="sm"
                          icon={variant === "primary" ? "play_arrow" : undefined}
                          disabled={busyWidgetId !== null || !btn.callback}
                          onClick={() => void handleButtonClick(btn)}
                        >
                          {busyWidgetId === btn.id
                            ? t("pluginModal.win.running")
                            : btn.text || formatWidgetFallbackLabel(btn.id)}
                        </Button>
                      );
                    })}
                  </div>
                );
              }

              const widget = group.widget;
              const fieldId = `${formIdPrefix}-${widget.id}`;
              if (widget.kind === "label") {
                return (
                  <p
                    key={widget.id}
                    className="plugin-window-modal__label-widget"
                  >
                    {widget.text}
                  </p>
                );
              }

              if (widget.kind === "input") {
                const submitCallback =
                  widget.callback || primaryButtonWidget?.callback || null;
                const submitWidgetId =
                  widget.callback
                    ? widget.id
                    : (primaryButtonWidget?.id ?? widget.id);
                return (
                  <div key={widget.id} className="plugin-window-modal__field">
                    <label
                      htmlFor={fieldId}
                      className="plugin-window-modal__field-label"
                    >
                      {widget.text || formatWidgetFallbackLabel(widget.id)}
                    </label>
                    <input
                      id={fieldId}
                      type="text"
                      className="plugin-window-modal__input"
                      value={values[widget.id] ?? ""}
                      onChange={(e) =>
                        handleFieldChange(widget.id, e.target.value)
                      }
                      onKeyDown={(e) => {
                        if (e.key === "Enter" && submitCallback) {
                          e.preventDefault();
                          void invokeCallback(submitWidgetId, submitCallback);
                        }
                      }}
                      disabled={busyWidgetId !== null}
                    />
                  </div>
                );
              }

              if (widget.kind === "textarea") {
                const isReadOnly = Boolean(widget.readOnly);
                return (
                  <div key={widget.id} className="plugin-window-modal__field">
                    <label
                      htmlFor={fieldId}
                      className="plugin-window-modal__field-label"
                    >
                      {widget.text || formatWidgetFallbackLabel(widget.id)}
                    </label>
                    <textarea
                      id={fieldId}
                      rows={isReadOnly ? 8 : 4}
                      readOnly={isReadOnly}
                      className={`plugin-window-modal__textarea${isReadOnly ? " is-readonly" : ""}`}
                      value={values[widget.id] ?? ""}
                      onChange={(e) =>
                        handleFieldChange(widget.id, e.target.value)
                      }
                      disabled={busyWidgetId !== null && !isReadOnly}
                    />
                  </div>
                );
              }

              if (widget.kind === "file_picker") {
                const attachedPath = values[widget.id] || widget.value || "";
                const checkingSandbox = vfsLoading || !vfsState;
                const externalAllowed = Boolean(vfsState?.allowExternalFiles);
                return (
                  <div key={widget.id} className="plugin-window-modal__field">
                    <span className="plugin-window-modal__field-label">
                      {widget.text || formatWidgetFallbackLabel(widget.id)}
                    </span>
                    <div className="plugin-vfs-picker-row">
                      <Button
                        type="button"
                        variant="outlined"
                        size="sm"
                        icon="upload_file"
                        disabled={busyWidgetId !== null || checkingSandbox || !externalAllowed}
                        onClick={() => void handlePickSandboxFile(widget, "picked")}
                      >
                        {busyWidgetId === widget.id
                          ? t("pluginModal.win.copying")
                          : checkingSandbox
                            ? t("pluginModal.win.checkingSandbox")
                            : t("pluginModal.win.chooseFile")}
                      </Button>
                      {attachedPath ? (
                        <code className="plugin-vfs-path-chip">{attachedPath}</code>
                      ) : (
                        <span className="plugin-vfs-picker-row__hint">
                          {checkingSandbox
                            ? t("pluginModal.win.checkingPerms")
                            : externalAllowed
                              ? t("pluginModal.win.hostPathsHidden")
                              : t("pluginModal.win.enableExternalHint")}
                        </span>
                      )}
                    </div>
                  </div>
                );
              }

              return null;
            })}
          </div>
        )}

        <section className="plugin-vfs-drawer" aria-label={t("pluginModal.win.vfsAria")}>
          <button
            type="button"
            className="plugin-vfs-drawer__toggle"
            aria-expanded={vfsOpen}
            onClick={() => setVfsOpen((open) => !open)}
          >
            <span className="plugin-vfs-drawer__toggle-left">
              <Icon name="folder_managed" size={15} />
              <span>
                {t("pluginModal.win.vfsTitle")}
                {vfsState ? ` (${vfsState.entries.length})` : ""}
              </span>
            </span>
            <Icon name={vfsOpen ? "expand_less" : "expand_more"} size={16} />
          </button>

          {vfsOpen && (
            <div className="plugin-vfs-drawer__body">
              <div className="plugin-vfs-drawer__toolbar">
                <span className="plugin-vfs-drawer__meta">
                  <Icon name="shield_lock" size={13} />
                  <span>
                    {t("pluginModal.win.hostFoldersHidden")}
                    {vfsState
                      ? ` · ${formatVfsBytes(vfsState.totalDiskBytes)} / ${formatVfsBytes(vfsState.maxDiskBytes)}`
                      : ""}
                  </span>
                </span>
                <div className="plugin-vfs-drawer__actions">
                  <Button
                    type="button"
                    variant="text"
                    size="sm"
                    icon="refresh"
                    disabled={vfsLoading}
                    onClick={() => void refreshVfs()}
                  >
                    {t("pluginModal.win.refresh")}
                  </Button>
                  <Button
                    type="button"
                    variant="outlined"
                    size="sm"
                    icon="upload_file"
                    disabled={
                      busyWidgetId !== null || !(vfsState?.allowExternalFiles ?? false)
                    }
                    title={
                      vfsState?.allowExternalFiles
                        ? t("pluginModal.win.attachTitleOn")
                        : t("pluginModal.win.attachTitleOff")
                    }
                    onClick={() => void handlePickSandboxFile(undefined, "picked")}
                  >
                    {t("pluginModal.win.attachFile")}
                  </Button>
                </div>
              </div>

              {vfsState && !vfsState.allowExternalFiles && (
                <p className="plugin-vfs-drawer__hint" role="note">
                  {t("pluginModal.win.vfsOffPrefix")}{" "}
                  <strong>{t("pluginModal.win.vfsOffStrong")}</strong>{" "}
                  {t("pluginModal.win.vfsOffSuffix")} <code>/picked/</code>.
                </p>
              )}

              {vfsLoading ? (
                <div className="plugin-vfs-drawer__state" role="status">
                  <M3LoadingIndicator
                    size="compact"
                    contained={false}
                    label={t("pluginModal.win.loadingFiles")}
                  />
                  <span>{t("pluginModal.win.readingMounts")}</span>
                </div>
              ) : vfsError ? (
                <div className="plugin-vfs-drawer__state is-error" role="alert">
                  <Icon name="error" size={15} />
                  <span>{vfsError}</span>
                  <Button
                    type="button"
                    variant="text"
                    size="sm"
                    onClick={() => void refreshVfs()}
                  >
                    {t("pluginModal.win.retry")}
                  </Button>
                </div>
              ) : !vfsState || vfsState.entries.length === 0 ? (
                <p className="plugin-vfs-drawer__empty">
                  {t("pluginModal.win.vfsEmptyPrefix")} <code>/picked/</code>
                  {t("pluginModal.win.vfsEmptyMid")} <code>/storage/</code>
                  {t("pluginModal.win.vfsEmptyAnd")} <code>/project/</code>.
                </p>
              ) : (
                <ul className="plugin-vfs-list">
                  {vfsState.entries.map((entry) => {
                    const rowBusy = vfsBusyPath === entry.virtualPath;
                    return (
                      <li key={entry.virtualPath} className="plugin-vfs-row">
                        <div className="plugin-vfs-row__info">
                          <code className="plugin-vfs-path-chip">{entry.virtualPath}</code>
                          <span className="plugin-vfs-row__meta">
                            {formatVfsBytes(entry.sizeBytes)} · {entry.mimeType}
                          </span>
                        </div>
                        <div className="plugin-vfs-row__actions">
                          {entry.mount === "picked" && (
                            <Button
                              type="button"
                              variant="text"
                              size="sm"
                              disabled={rowBusy}
                              onClick={() => void handleCopyVfsEntry(entry, "storage")}
                            >
                              {t("pluginModal.win.saveLocal")}
                            </Button>
                          )}
                          {entry.mount !== "project" && vfsState.hasActiveProject && (
                            <Button
                              type="button"
                              variant="text"
                              size="sm"
                              disabled={rowBusy}
                              onClick={() => void handleCopyVfsEntry(entry, "project")}
                            >
                              {t("pluginModal.win.saveProject")}
                            </Button>
                          )}
                          <Button
                            type="button"
                            variant="text"
                            size="sm"
                            disabled={rowBusy}
                            aria-label={t("pluginModal.win.removeAria", { path: entry.virtualPath })}
                            onClick={() => void handleDeleteVfsEntry(entry)}
                          >
                            {t("pluginModal.win.remove")}
                          </Button>
                        </div>
                      </li>
                    );
                  })}
                </ul>
              )}
            </div>
          )}
        </section>

        {logs.length > 0 && (
          <div className="plugin-window-modal__logs">
            <div className="plugin-window-modal__logs-title">{t("pluginModal.win.sandboxLog")}</div>
            <ul className="plugin-window-modal__logs-list">
              {logs.map((entry, idx) => (
                <li key={`${idx}-${entry}`}>{entry}</li>
              ))}
            </ul>
          </div>
        )}
      </div>

      <footer className="plugin-floating-footer">
        <span className="plugin-window-modal__sandbox-tag">
          <Icon name="verified_user" size={14} />
          <span>{t("pluginModal.win.footerTag")}</span>
        </span>
        {busyWidgetId && (
          <M3LoadingIndicator
            size="compact"
            contained={false}
            label={t("pluginModal.win.running")}
          />
        )}
      </footer>

      <div
        className="plugin-floating-resize-handle"
        aria-hidden="true"
        onPointerDown={handleResizePointerDown}
      />
        </>
      )}
    </section>
  );
}

export function PluginWindowsLayer({
  sessions,
  onCloseSession,
  onFocusSession,
  onMinimizeSession,
  onTogglePinSession,
  onMoveSession,
  onResizeSession,
  onUpdateSessionWindow,
  getSelectedText,
  onExecutionResult,
  onNotify,
}: PluginWindowsLayerProps) {
  if (sessions.length === 0) return null;

  const topZ = sessions.reduce(
    (max, s) => (s.zIndex > max ? s.zIndex : max),
    0,
  );

  return (
    <div className="plugin-floating-layer" aria-live="off">
      {sessions.map((session) => (
        <FloatingPluginCard
          key={session.window.pluginId}
          session={session}
          isTopmost={session.zIndex === topZ}
          onClose={onCloseSession}
          onFocus={onFocusSession}
          onMinimize={onMinimizeSession}
          onTogglePin={onTogglePinSession}
          onMove={onMoveSession}
          onResize={onResizeSession}
          onUpdateWindow={onUpdateSessionWindow}
          getSelectedText={getSelectedText}
          onExecutionResult={onExecutionResult}
          onNotify={onNotify}
        />
      ))}
    </div>
  );
}

export function PluginWindowModal({
  windowData,
  open,
  onClose,
  onWindowUpdate,
  onExecutionResult,
  onNotify,
}: PluginWindowModalProps) {
  const [pos, setPos] = useState({ x: 160, y: 90, width: 440, height: 400 });
  const [minimized, setMinimized] = useState(false);
  const [pinned, setPinned] = useState(false);
  const isOpen = open ?? Boolean(windowData && windowData.visible);

  if (!isOpen || !windowData) return null;

  return (
    <PluginWindowsLayer
      sessions={[
        {
          window: windowData,
          x: pos.x,
          y: pos.y,
          width: pos.width,
          height: pos.height,
          zIndex: 80,
          minimized,
          pinned,
        },
      ]}
      onCloseSession={() => {
        if (!pinned) onClose();
      }}
      onFocusSession={() => {}}
      onMinimizeSession={(_, next) => setMinimized(next)}
      onTogglePinSession={(_, next) => setPinned(next)}
      onMoveSession={(_, x, y) => setPos((p) => ({ ...p, x, y }))}
      onResizeSession={(_, width, height) =>
        setPos((p) => ({ ...p, width, height }))
      }
      onUpdateSessionWindow={(_, nextWin) => onWindowUpdate?.(nextWin)}
      onExecutionResult={onExecutionResult}
      onNotify={onNotify}
    />
  );
}
