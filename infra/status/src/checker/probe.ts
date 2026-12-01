import { DEFAULT_TIMEOUT_MS } from "./monitors";
import type { Clock, Monitor, Outcome, Probe, ProbeResult } from "./types";

export interface TcpSocket {
  opened: Promise<unknown>;
  close(): Promise<void>;
}

export interface ProbeDependencies {
  fetch: (input: string, init: { signal: AbortSignal }) => Promise<Response>;
  connect: (address: { hostname: string; port: number }) => TcpSocket;
  now: Clock;
}

const FAILURE: ProbeResult = { outcome: "down", latencyMs: null };

export function createProbe(dependencies: ProbeDependencies): Probe {
  return async (monitor) => {
    const signal = AbortSignal.timeout(monitor.timeoutMs ?? DEFAULT_TIMEOUT_MS);
    const started = dependencies.now();
    try {
      const healthy =
        monitor.kind === "http"
          ? await probeHttp(dependencies, monitor, signal)
          : await probeTcp(dependencies, monitor, signal);
      return healthy ? classify(monitor, dependencies.now() - started) : FAILURE;
    } catch {
      return FAILURE;
    }
  };
}

function classify(monitor: Monitor, latencyMs: number): ProbeResult {
  const slow = monitor.degradedAboveMs !== undefined && latencyMs > monitor.degradedAboveMs;
  const outcome: Outcome = slow ? "degraded" : "up";
  return { outcome, latencyMs };
}

async function probeHttp(
  dependencies: ProbeDependencies,
  monitor: Extract<Monitor, { kind: "http" }>,
  signal: AbortSignal,
): Promise<boolean> {
  const response = await dependencies.fetch(monitor.url, { signal });
  const statusMatches =
    monitor.expectedStatus === undefined
      ? response.status >= 200 && response.status < 300
      : response.status === monitor.expectedStatus;
  if (!statusMatches) {
    await response.body?.cancel();
    return false;
  }
  if (monitor.bodyIncludes === undefined) {
    await response.body?.cancel();
    return true;
  }
  return (await response.text()).includes(monitor.bodyIncludes);
}

async function probeTcp(
  dependencies: ProbeDependencies,
  monitor: Extract<Monitor, { kind: "tcp" }>,
  signal: AbortSignal,
): Promise<boolean> {
  const socket = dependencies.connect({ hostname: monitor.host, port: monitor.port });
  try {
    await Promise.race([socket.opened, rejectWhenAborted(signal)]);
    return true;
  } finally {
    await socket.close().catch(() => undefined);
  }
}

function rejectWhenAborted(signal: AbortSignal): Promise<never> {
  return new Promise((_, reject) => {
    if (signal.aborted) {
      reject(signal.reason);
      return;
    }
    signal.addEventListener("abort", () => reject(signal.reason), { once: true });
  });
}
