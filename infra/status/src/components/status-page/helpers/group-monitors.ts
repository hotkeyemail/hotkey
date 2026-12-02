import type { MonitorSnapshot } from "../../../status/types";

export function groupMonitors(monitors: readonly MonitorSnapshot[]): [string, MonitorSnapshot[]][] {
  const groups = new Map<string, MonitorSnapshot[]>();
  for (const monitor of monitors) {
    groups.set(monitor.group, [...(groups.get(monitor.group) ?? []), monitor]);
  }
  return [...groups];
}
