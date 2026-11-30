import process from "node:process";

export type MetricsSnapshot =
  | { status: "unavailable" }
  | {
      status: "connected";
      memoryBytes: number | null;
      uptimeSeconds: number | null;
      rows: number | null;
    };

export async function readMetrics(): Promise<MetricsSnapshot> {
  try {
    const origin = process.env.CONSOLE_METRICS_URL ?? "http://127.0.0.1:8428";
    const response = await fetch(new URL("/metrics", origin), {
      signal: AbortSignal.timeout(1500),
      redirect: "error",
    });
    if (!response.ok) {
      return { status: "unavailable" };
    }

    const metrics = await response.text();
    if (!metrics.includes("vm_app_version")) {
      return { status: "unavailable" };
    }
    const memoryBytes = readMetric(metrics, "process_resident_memory_bytes");
    const startedAt = readMetric(metrics, "process_start_time_seconds");
    const rows = readMetric(metrics, "vm_rows_inserted_total");
    return {
      status: "connected",
      memoryBytes,
      uptimeSeconds: startedAt === null ? null : Math.max(0, Date.now() / 1000 - startedAt),
      rows,
    };
  } catch {
    return { status: "unavailable" };
  }
}

function readMetric(metrics: string, name: string): number | null {
  let total: number | null = null;
  for (const line of metrics.split("\n")) {
    if (line.startsWith(`${name} `) || line.startsWith(`${name}{`)) {
      const match = /\s([^\s]+)$/.exec(line);
      const value = Number(match?.[1]);
      if (Number.isFinite(value)) {
        total = (total ?? 0) + value;
      }
    }
  }
  return total;
}
