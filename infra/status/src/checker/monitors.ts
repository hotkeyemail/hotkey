import type { Monitor } from "./types";

export const DEFAULT_TIMEOUT_MS = 10_000;
export const MAX_TIMEOUT_MS = 25_000;

const SMTP_PORT = 25;

const MONITOR_ID = /^[a-z][a-z0-9-]{0,39}$/;

export function validateMonitors(monitors: readonly Monitor[]): readonly Monitor[] {
  const seen = new Set<string>();
  for (const monitor of monitors) {
    if (!MONITOR_ID.test(monitor.id)) {
      throw new Error(`Monitor id "${monitor.id}" must be lowercase letters, digits and hyphens`);
    }
    if (seen.has(monitor.id)) {
      throw new Error(`Monitor id "${monitor.id}" is declared twice`);
    }
    seen.add(monitor.id);
    if (monitor.name.trim() === "" || monitor.group.trim() === "") {
      throw new Error(`Monitor "${monitor.id}" needs a name and a group`);
    }
    validateTimings(monitor);
    if (monitor.kind === "http") {
      validateHttpTarget(monitor.id, monitor.url);
    } else if (!Number.isInteger(monitor.port) || monitor.port < 1 || monitor.port > 65_535) {
      throw new Error(`Monitor "${monitor.id}" has an invalid port`);
    } else if (monitor.port === SMTP_PORT) {
      throw new Error(`Monitor "${monitor.id}" cannot use port ${SMTP_PORT}: Workers block it`);
    }
  }
  return monitors;
}

function validateTimings(monitor: Monitor): void {
  const timeout = monitor.timeoutMs ?? DEFAULT_TIMEOUT_MS;
  if (!Number.isInteger(timeout) || timeout < 1 || timeout > MAX_TIMEOUT_MS) {
    throw new Error(`Monitor "${monitor.id}" timeout must be 1 to ${MAX_TIMEOUT_MS} ms`);
  }
  const degraded = monitor.degradedAboveMs;
  if (
    degraded !== undefined &&
    (!Number.isInteger(degraded) || degraded < 1 || degraded >= timeout)
  ) {
    throw new Error(`Monitor "${monitor.id}" degraded threshold must be below its timeout`);
  }
}

function validateHttpTarget(id: string, url: string): void {
  let parsed: URL;
  try {
    parsed = new URL(url);
  } catch {
    throw new Error(`Monitor "${id}" has an invalid URL`);
  }
  if (parsed.protocol !== "https:") {
    throw new Error(`Monitor "${id}" must use https`);
  }
}
