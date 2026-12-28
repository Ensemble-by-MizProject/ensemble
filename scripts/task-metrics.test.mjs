import assert from "node:assert/strict";
import test from "node:test";
import { formatBytes, formatCpuTime, processMetrics } from "../src/components/modals/taskMetrics.ts";

const row = (pid, cpuTimeMs, startId = "first") => ({
  pid, startId, cpuTimeMs, residentBytes: 1024, name: "Ensemble",
});
const initial = { sampledAtMs: 2000, processes: [row(10, 120), row(11, 230)] };

test("CPU needs two samples from the same process lifetime", () => {
  assert.equal(processMetrics(initial).cpuPercent, null);
  assert.equal(processMetrics(initial, initial).cpuPercent, null);
  const changed = { sampledAtMs: 4000, processes: [row(10, 320), row(11, 450, "new")] };
  const metrics = processMetrics(changed, initial);
  assert.equal(metrics.processes[0].cpuPercent, 10);
  assert.equal(metrics.processes[1].cpuPercent, null);
  assert.equal(metrics.cpuPercent, null);
});

test("uses elapsed time and counts only present processes, never plugin allocations", () => {
  const sample = {
    sampledAtMs: 2500,
    processes: [row(10, 870)],
    plugins: [{ peakMemoryBytes: 100000 }],
  };
  const metrics = processMetrics(sample, initial);
  assert.equal(metrics.cpuPercent, 150);
  assert.equal(metrics.residentBytes, 1024);
  assert.equal(formatBytes(1024), "1.0 KiB");
  assert.equal(formatCpuTime(3_666_100), "01:01:06");
});
