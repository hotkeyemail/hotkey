import type { Outcome } from "./types";

export const SECONDS_PER_HOUR = 3_600;

export interface RollupSummary {
  up: number;
  degraded: number;
  down: number;
  p50Ms: number | null;
  p95Ms: number | null;
}

export interface RollupSample {
  outcome: Outcome;
  latencyMs: number | null;
}

export function hourStart(epochSeconds: number): number {
  return epochSeconds - (epochSeconds % SECONDS_PER_HOUR);
}

export function summarize(samples: readonly RollupSample[]): RollupSummary {
  const counts = { up: 0, degraded: 0, down: 0 };
  const latencies: number[] = [];
  for (const sample of samples) {
    counts[sample.outcome] += 1;
    if (sample.outcome !== "down" && sample.latencyMs !== null) {
      latencies.push(sample.latencyMs);
    }
  }
  latencies.sort((left, right) => left - right);
  return { ...counts, p50Ms: percentile(latencies, 50), p95Ms: percentile(latencies, 95) };
}

function percentile(sorted: readonly number[], rank: number): number | null {
  if (sorted.length === 0) {
    return null;
  }
  const index = Math.max(0, Math.ceil((rank / 100) * sorted.length) - 1);
  return sorted[index] ?? null;
}
