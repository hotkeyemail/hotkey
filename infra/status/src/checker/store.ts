import { SECONDS_PER_HOUR, summarize } from "./rollup";
import type { MonitorState } from "./transition";
import type { Outcome } from "./types";
import type { DeliveryAttempt } from "./webhook";

export type SqlValue = string | number | null;

export interface SqlDatabase {
  all<Row>(sql: string, params: readonly SqlValue[]): Promise<Row[]>;
  run(sql: string, params: readonly SqlValue[]): Promise<{ lastRowId: number }>;
}

export const RAW_RETENTION_SECONDS = 7 * 24 * SECONDS_PER_HOUR;
export const ROLLUP_RETENTION_SECONDS = 90 * 24 * SECONDS_PER_HOUR;

export type CronKind = "check" | "prune";

export interface RecordedCheck {
  monitorId: string;
  location: string;
  checkedAt: number;
  outcome: Outcome;
  latencyMs: number | null;
}

interface StateRow {
  state: Outcome;
  consecutive_failures: number;
  consecutive_successes: number;
  changed_at: number;
  last_checked_at: number;
}

interface SampleRow {
  outcome: Outcome;
  latency_ms: number | null;
}

export interface StatusStore {
  recordCheck(check: RecordedCheck): Promise<void>;
  refreshRollup(monitorId: string, location: string, bucketStart: number): Promise<void>;
  readState(monitorId: string): Promise<MonitorState | null>;
  writeState(monitorId: string, state: MonitorState): Promise<void>;
  openIncident(monitorId: string, at: number): Promise<number>;
  closeIncident(monitorId: string, at: number): Promise<number | null>;
  recordDelivery(attempt: DeliveryAttempt): Promise<void>;
  markCompleted(kind: CronKind, at: number): Promise<void>;
  prune(now: number): Promise<void>;
}

export function createStore(database: SqlDatabase): StatusStore {
  return {
    async recordCheck(check) {
      await database.run(
        "INSERT INTO results (monitor_id, location, checked_at, outcome, latency_ms) VALUES (?, ?, ?, ?, ?)",
        [check.monitorId, check.location, check.checkedAt, check.outcome, check.latencyMs],
      );
    },

    async refreshRollup(monitorId, location, bucketStart) {
      const samples = await database.all<SampleRow>(
        "SELECT outcome, latency_ms FROM results WHERE monitor_id = ? AND location = ? AND checked_at >= ? AND checked_at < ?",
        [monitorId, location, bucketStart, bucketStart + SECONDS_PER_HOUR],
      );
      const summary = summarize(
        samples.map((sample) => ({ outcome: sample.outcome, latencyMs: sample.latency_ms })),
      );
      await database.run(
        `INSERT INTO rollups (monitor_id, location, bucket_start, up, degraded, down, p50_ms, p95_ms)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (monitor_id, location, bucket_start) DO UPDATE SET
           up = excluded.up, degraded = excluded.degraded, down = excluded.down,
           p50_ms = excluded.p50_ms, p95_ms = excluded.p95_ms`,
        [
          monitorId,
          location,
          bucketStart,
          summary.up,
          summary.degraded,
          summary.down,
          summary.p50Ms,
          summary.p95Ms,
        ],
      );
    },

    async readState(monitorId) {
      const [row] = await database.all<StateRow>(
        "SELECT state, consecutive_failures, consecutive_successes, changed_at, last_checked_at FROM monitor_state WHERE monitor_id = ?",
        [monitorId],
      );
      return row === undefined
        ? null
        : {
            state: row.state,
            consecutiveFailures: row.consecutive_failures,
            consecutiveSuccesses: row.consecutive_successes,
            changedAt: row.changed_at,
            lastCheckedAt: row.last_checked_at,
          };
    },

    async writeState(monitorId, state) {
      await database.run(
        `INSERT INTO monitor_state (monitor_id, state, consecutive_failures, consecutive_successes, changed_at, last_checked_at)
         VALUES (?, ?, ?, ?, ?, ?)
         ON CONFLICT (monitor_id) DO UPDATE SET
           state = excluded.state,
           consecutive_failures = excluded.consecutive_failures,
           consecutive_successes = excluded.consecutive_successes,
           changed_at = excluded.changed_at,
           last_checked_at = excluded.last_checked_at`,
        [
          monitorId,
          state.state,
          state.consecutiveFailures,
          state.consecutiveSuccesses,
          state.changedAt,
          state.lastCheckedAt,
        ],
      );
    },

    async openIncident(monitorId, at) {
      const [open] = await database.all<{ id: number }>(
        "SELECT id FROM incidents WHERE monitor_id = ? AND closed_at IS NULL",
        [monitorId],
      );
      if (open !== undefined) {
        return open.id;
      }
      const inserted = await database.run(
        "INSERT INTO incidents (monitor_id, opened_at) VALUES (?, ?)",
        [monitorId, at],
      );
      return inserted.lastRowId;
    },

    async closeIncident(monitorId, at) {
      const [open] = await database.all<{ id: number }>(
        "SELECT id FROM incidents WHERE monitor_id = ? AND closed_at IS NULL",
        [monitorId],
      );
      if (open === undefined) {
        return null;
      }
      await database.run("UPDATE incidents SET closed_at = ? WHERE id = ?", [at, open.id]);
      return open.id;
    },

    async recordDelivery(attempt) {
      await database.run(
        "INSERT INTO webhook_deliveries (incident_id, monitor_id, attempt, attempted_at, status_code, failure) VALUES (?, ?, ?, ?, ?, ?)",
        [
          attempt.incidentId,
          attempt.monitorId,
          attempt.attempt,
          attempt.attemptedAt,
          attempt.statusCode,
          attempt.failure,
        ],
      );
    },

    async markCompleted(kind, at) {
      await database.run(
        `INSERT INTO cron_runs (kind, completed_at) VALUES (?, ?)
         ON CONFLICT (kind) DO UPDATE SET completed_at = excluded.completed_at`,
        [kind, at],
      );
    },

    async prune(now) {
      await database.run("DELETE FROM results WHERE checked_at < ?", [now - RAW_RETENTION_SECONDS]);
      await database.run("DELETE FROM rollups WHERE bucket_start < ?", [
        now - ROLLUP_RETENTION_SECONDS,
      ]);
    },
  };
}
