import type { MonitorHealth, OverallStatus } from "../../../status/types";

export type Tone = "default" | "destructive" | "info" | "success" | "warning";

export const OVERALL_LABELS: Record<OverallStatus, { title: string; tone: Tone }> = {
  operational: { title: "All systems operational", tone: "success" },
  degraded: { title: "Some systems are degraded", tone: "warning" },
  outage: { title: "Some systems are down", tone: "destructive" },
  unknown: { title: "Status is not available yet", tone: "default" },
};

export const HEALTH_LABELS: Record<MonitorHealth, { title: string; tone: Tone }> = {
  up: { title: "Operational", tone: "success" },
  degraded: { title: "Degraded", tone: "warning" },
  down: { title: "Down", tone: "destructive" },
  unknown: { title: "No data yet", tone: "default" },
  planned: { title: "Not yet deployed", tone: "default" },
};
