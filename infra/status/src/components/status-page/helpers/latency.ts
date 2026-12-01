import type { LatencyWindow } from "../../../status/types";

export const LATENCY_LABELS: Record<LatencyWindow, string> = {
  "24h": "Last 24 hours",
  "7d": "Last 7 days",
  "30d": "Last 30 days",
  "90d": "Last 90 days",
};

export function formatLatency(ms: number | null): string {
  return ms === null ? "–" : `${ms} ms`;
}
