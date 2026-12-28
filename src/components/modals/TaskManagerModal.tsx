import { useCallback, useEffect, useRef, useState } from "react";
import { useI18n } from "../../i18n";
import { api } from "../../lib/tauri";
import type { TaskManagerTelemetryDto } from "../../types/ipc";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { ModalDialog } from "../ui/ModalDialog";
import { EmptyStateCard, ErrorStateCard, LoadingStateCard } from "../ui/StateCards";
import { SwitchControl } from "../ui/SwitchControl";
import { formatBytes, formatCpuTime, processMetrics } from "./taskMetrics";

export interface TaskManagerModalProps {
  open: boolean;
  onClose: () => void;
}

type Snapshot = Omit<TaskManagerTelemetryDto, "processes"> & ReturnType<typeof processMetrics> & { updated: Date };

export function TaskManagerModal({ open, onClose }: TaskManagerModalProps) {
  const [autoRefresh, setAutoRefresh] = useState(true);
  if (!open) return null;
  return <TaskMonitor onClose={onClose} autoRefresh={autoRefresh} setAutoRefresh={setAutoRefresh} />;
}

function TaskMonitor({ onClose, autoRefresh, setAutoRefresh }: {
  onClose: () => void;
  autoRefresh: boolean;
  setAutoRefresh: (enabled: boolean) => void;
}) {
  const { t, locale } = useI18n();
  const [snapshot, setSnapshot] = useState<Snapshot | null>();
  const [loading, setLoading] = useState(true);
  const [failed, setFailed] = useState(false);
  const inFlight = useRef(false);
  const preview = snapshot === null;

  const refresh = useCallback(async () => {
    if (inFlight.current) return;
    inFlight.current = true;
    setLoading(true);
    try {
      const next = await api.getTaskManagerTelemetry();
      const updated = new Date();
      setSnapshot((last) => next && { ...next, ...processMetrics(next, last ?? undefined), updated });
      setFailed(false);
    } catch {
      setFailed(true);
    } finally {
      inFlight.current = false;
      setLoading(false);
    }
  }, []);

  useEffect(() => { void refresh(); }, [refresh]);
  useEffect(() => {
    if (!autoRefresh || preview || failed) return;
    const timer = window.setInterval(() => {
      if (!document.hidden) void refresh();
    }, 2000);
    return () => window.clearInterval(timer);
  }, [autoRefresh, refresh, preview, failed]);

  return (
    <ModalDialog
      open
      onClose={onClose}
      title={t("tasks.modalTitle")}
      subtitle={t("tasks.modalSubtitle")}
      icon="monitoring"
      size="lg"
      className="task-monitor"
      headerActions={
        <Button variant="outlined" size="sm" icon="refresh" onClick={refresh} disabled={loading}>
          {t("common.refresh")}
        </Button>
      }
      footer={
        <div className="task-mgr-footer">
          <SwitchControl label={t("tasks.autoRefresh")} checked={autoRefresh}
            onChange={setAutoRefresh} disabled={preview} className="task-mgr-footer__switch" />
          {snapshot && (
            <span className="task-mgr-note">
              {t("tasks.updated", { time: snapshot.updated.toLocaleTimeString(locale) })}
            </span>
          )}
          <Button variant="outlined" onClick={onClose}>{t("common.close")}</Button>
        </div>
      }
    >
      {snapshot ? (
        <div className="task-mgr">
          {failed && <div className="modal-alert is-error" role="alert">{t("tasks.stale")}</div>}
          <Activity snapshot={snapshot} />
        </div>
      ) : failed ? (
        <ErrorStateCard title={t("tasks.errTitle")} cause={t("tasks.errRead")} onRetry={refresh} />
      ) : preview ? (
        <EmptyStateCard icon="monitoring" title={t("tasks.desktopTitle")} description={t("tasks.desktopDesc")} />
      ) : (
        <LoadingStateCard title={t("tasks.loadingTitle")} detail={t("tasks.loadingDetail")} />
      )}
    </ModalDialog>
  );
}

function Activity({ snapshot }: { snapshot: Snapshot }) {
  const { t } = useI18n();
  const { processes, cpuPercent, residentBytes, plugins, project } = snapshot;
  const enabled = plugins?.filter((p) => p.enabled && !p.quarantined).length;
  const cpu = (value: number | null) => value === null ? "–" : value.toFixed(1) + "%";

  return (
    <>
      <dl className="task-mgr-stats">
        <div><dt>{t("tasks.cpu")}</dt><dd>{cpu(cpuPercent)}</dd></div>
        <div><dt>{t("tasks.resident")}</dt><dd>{processes.length ? formatBytes(residentBytes) : "–"}</dd></div>
        <div><dt>{t("tasks.processes")}</dt><dd>{processes.length}</dd></div>
        <div><dt>{t("tasks.enabledCount")}</dt><dd>{enabled ?? "–"}</dd></div>
      </dl>
      <section className="task-mgr-section" aria-labelledby="tasks-processes">
        <h3 id="tasks-processes"><Icon name="memory" size={18} />{t("tasks.builtin")}</h3>
        {processes.length ? (
          <>
            <div className="telemetry-table-wrap">
              <table className="telemetry-table" aria-labelledby="tasks-processes">
                <thead><tr>
                  <th scope="col">{t("tasks.process")}</th>
                  <th scope="col">{t("tasks.pid")}</th>
                  <th scope="col">{t("tasks.cpuTime")}</th>
                  <th scope="col">{t("tasks.cpu")}</th>
                  <th scope="col">{t("tasks.resident")}</th>
                </tr></thead>
                <tbody>
                  {processes.map((row) => (
                    <tr key={row.pid + "-" + row.startId}>
                      <th scope="row">{row.name}
                        {row.pid === snapshot.mainPid && <small>{t("tasks.main")}</small>}
                      </th>
                      <td>{row.pid}</td>
                      <td>{formatCpuTime(row.cpuTimeMs)}</td>
                      <td>{cpu(row.cpuPercent)}</td>
                      <td>{formatBytes(row.residentBytes)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
            <p className="task-mgr-note">{t("tasks.cpuHint")} {t("tasks.memoryHint")}</p>
          </>
        ) : <p className="task-mgr-note">{t("tasks.emptyProcesses")}</p>}
        <ul className="task-mgr-services">
          <li>{snapshot.mcpRunning ? t("tasks.mcpClients", { count: snapshot.mcpClients }) : t("tasks.mcpOff")}</li>
          <li>{snapshot.ao3BrowserOpen ? t("tasks.ao3Open") : t("tasks.ao3Closed")}</li>
        </ul>
      </section>

      <section className="task-mgr-section" aria-labelledby="tasks-plugins">
        <h3 id="tasks-plugins"><Icon name="extension" size={18} />{t("tasks.plugins")}</h3>
        {plugins?.length ? (
          <>
            <div className="telemetry-table-wrap">
              <table className="telemetry-table" aria-labelledby="tasks-plugins">
                <thead><tr>
                  <th scope="col">{t("tasks.plugin")}</th>
                  <th scope="col">{t("tasks.state")}</th>
                  <th scope="col">{t("tasks.runs")}</th>
                  <th scope="col">{t("tasks.duration")}</th>
                  <th scope="col">{t("tasks.peak")}</th>
                </tr></thead>
                <tbody>
                  {plugins.map((plugin) => (
                    <tr key={plugin.id}>
                      <th scope="row">{plugin.name || plugin.id}</th>
                      <td className="task-mgr-state">
                        {plugin.quarantined ? t("tasks.quarantined") : plugin.enabled ? t("tasks.enabled") : t("tasks.disabled")}
                        {plugin.hasError && !plugin.quarantined && <small>{t("tasks.error")}</small>}
                      </td>
                      <td>{plugin.successfulRuns}</td>
                      <td>{!plugin.successfulRuns ? "–" : plugin.lastExecMs ? plugin.lastExecMs + " ms" : "<1 ms"}</td>
                      <td>{plugin.successfulRuns ? formatBytes(plugin.peakMemoryBytes) : "–"}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
            <p className="task-mgr-note">{t("tasks.pluginHint")}</p>
          </>
        ) : <p className="task-mgr-note">{t(plugins ? "tasks.noPlugins" : "tasks.pluginsBusy")}</p>}
        {(snapshot.pluginWindows > 0 || snapshot.pluginBrowsers > 0) && (
          <ul className="task-mgr-services">
            <li>{t("tasks.windows", { count: snapshot.pluginWindows })}</li>
            <li>{t("tasks.browsers", { count: snapshot.pluginBrowsers })}</li>
          </ul>
        )}
      </section>
      {project && (
        <details className="task-mgr-project">
          <summary>{t("tasks.project")}</summary>
          <dl>
            <div><dt>{t("tasks.loaded")}</dt><dd>{project.loadedChapters}</dd></div>
            <div><dt>{t("tasks.offloaded")}</dt><dd>{project.offloadedChapters}</dd></div>
            <div><dt>{t("tasks.dirty")}</dt><dd>{project.dirtyChapters}</dd></div>
            <div><dt>{t("tasks.buffers")}</dt><dd>{formatBytes(project.chapterBufferBytes)}</dd></div>
            <div><dt>{t("tasks.disk")}</dt><dd>{formatBytes(project.offloadedDiskBytes)}</dd></div>
            <div><dt>{t("tasks.workSkinCss")}</dt><dd>{formatBytes(project.workSkinCssBytes)}</dd></div>
            <div><dt>{t("tasks.metaSnapshots")}</dt><dd>{formatBytes(project.metadataAndSnapshotsBytes)}</dd></div>
            <div><dt>{t("tasks.lore")}</dt><dd>{formatBytes(project.loreAndAgenticBytes)}</dd></div>
          </dl>
        </details>
      )}
      {snapshot.totalMemoryBytes > 0 && (
        <p className="task-mgr-note">{t("tasks.systemRam", {
          used: formatBytes(snapshot.usedMemoryBytes), total: formatBytes(snapshot.totalMemoryBytes),
        })}</p>
      )}
    </>
  );
}
