import type { TaskManagerTelemetryDto } from "../../types/ipc";

export function processMetrics(current: TaskManagerTelemetryDto, previous?: TaskManagerTelemetryDto) {
  const elapsed = previous ? current.sampledAtMs - previous.sampledAtMs : 0;
  const before = new Map(previous?.processes.map((row) => [row.pid, row]));
  const processes = current.processes.map((row) => {
    const last = before.get(row.pid);
    const cpuPercent = last && last.startId === row.startId && elapsed > 0 && row.cpuTimeMs >= last.cpuTimeMs
      ? (row.cpuTimeMs - last.cpuTimeMs) / elapsed * 100
      : null;
    return { ...row, cpuPercent };
  });
  const cpuPercent = processes.length && processes.every((row) => row.cpuPercent !== null)
    ? processes.reduce((total, row) => total + (row.cpuPercent ?? 0), 0)
    : null;
  const residentBytes = processes.reduce((total, row) => total + row.residentBytes, 0);
  return { processes, cpuPercent, residentBytes };
}

export function formatBytes(bytes: number): string {
  if (bytes <= 0) return "0 B";
  const units = ["B", "KiB", "MiB", "GiB", "TiB"];
  const index = Math.min(units.length - 1, Math.floor(Math.log2(bytes) / 10));
  return (bytes / 1024 ** index).toFixed(index === 0 ? 0 : 1) + " " + units[index];
}

export function formatCpuTime(ms: number): string {
  const seconds = Math.floor(ms / 1000);
  const minutes = Math.floor(seconds / 60);
  return [Math.floor(minutes / 60), minutes % 60, seconds % 60]
    .map((n) => String(n).padStart(2, "0")).join(":");
}
