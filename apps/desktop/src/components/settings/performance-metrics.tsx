import { useEffect, useState } from "react";
import { type IpcSnapshot, ipcMeasurements, percentile } from "../../lib/diagnostics";

/** A fixed 60-second UI history or the latest 120 IPC completions. */
function TimingGraph({
  values,
  label,
  capacity = 120,
}: {
  values: readonly number[];
  label: string;
  capacity?: number;
}) {
  const ceiling = Math.max(16.7, ...values);
  const points = values
    .map((value, index) => `${(index / (capacity - 1)) * 280},${48 - (value / ceiling) * 46}`)
    .join(" ");
  return (
    <svg viewBox="0 0 280 50" width="280" height="50" role="img" aria-label={label}>
      <title>{label}</title>
      <line x1="0" y1="49" x2="280" y2="49" stroke="currentColor" opacity="0.2" />
      <polyline points={points} fill="none" stroke="currentColor" strokeWidth="1.5" />
    </svg>
  );
}

/** Mounted by the shell only while debug diagnostics are enabled. */
export function PerformanceMetrics() {
  const [frames, setFrames] = useState<{ fps: number; p95: number; history: number[] } | null>(
    null,
  );
  const [ipc, setIpc] = useState<IpcSnapshot>(() => ipcMeasurements.snapshot());
  useEffect(() => {
    const stop = ipcMeasurements.start();
    let request = 0;
    let start: number | undefined;
    let previous: number | undefined;
    let times: number[] = [];
    const measure = (now: number) => {
      if (document.hidden) {
        start = previous = undefined;
        times = [];
      } else if (start === undefined || previous === undefined) {
        start = previous = now;
      } else {
        // Bound the per-second buffer even on high-refresh-rate displays.
        if (times.length < 1000) {
          times.push(now - previous);
        }
        previous = now;
        const elapsed = now - start;
        if (elapsed >= 1000) {
          const p95 = percentile(times, 0.95);
          const fps = Math.round((times.length * 1000) / elapsed);
          setFrames((old) => ({ fps, p95, history: [...(old?.history ?? []), p95].slice(-60) }));
          times = [];
          start = now;
        }
      }
      request = requestAnimationFrame(measure);
    };
    request = requestAnimationFrame(measure);
    const timer = setInterval(() => setIpc(ipcMeasurements.snapshot()), 1000);
    return () => {
      stop();
      clearInterval(timer);
      cancelAnimationFrame(request);
    };
  }, []);
  const latencies = ipc.samples.map((sample) => sample.milliseconds);
  const commands = [...new Set(ipc.samples.map((sample) => sample.command))].sort();
  return (
    <details className="performance-monitor">
      <summary>
        {frames ? `${frames.fps} fps · frame p95 ${frames.p95.toFixed(1)} ms` : "Measuring UI…"} ·
        IPC {ipc.inFlight} active
      </summary>
      <div className="performance-monitor-body">
        <h3>UI / graphics timing</h3>
        <TimingGraph
          values={frames?.history ?? []}
          capacity={60}
          label="Frame interval p95 in milliseconds, last 60 seconds"
        />
        <p>Animation-frame timing, not GPU utilization. Hidden-window time is excluded.</p>
        <h3>IPC round trips</h3>
        <TimingGraph
          values={latencies}
          label="IPC latency in milliseconds, latest 120 completed commands"
        />
        <p>
          {ipc.completed} completed · {ipc.failed} failed · p50{" "}
          {percentile(latencies, 0.5).toFixed(1)} ms · p95 {percentile(latencies, 0.95).toFixed(1)}{" "}
          ms
        </p>
        <table>
          <caption>Latest 120 commands · transport, scheduling and Rust work combined</caption>
          <thead>
            <tr>
              <th>Command</th>
              <th>Count</th>
              <th>p95 ms</th>
            </tr>
          </thead>
          <tbody>
            {commands.map((command) => {
              const samples = ipc.samples.filter((sample) => sample.command === command);
              return (
                <tr key={command}>
                  <td>{command}</td>
                  <td>{samples.length}</td>
                  <td>
                    {percentile(
                      samples.map((sample) => sample.milliseconds),
                      0.95,
                    ).toFixed(1)}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
        <p>
          Local session only. No arguments, message data or error details are collected. Disable in
          Developer settings to stop and clear collection.
        </p>
      </div>
    </details>
  );
}
