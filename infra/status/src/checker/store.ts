import { hourStart, SECONDS_PER_HOUR, summarize } from "./rollup";
import { type MonitorState, nextState, type RecordedChange, type StateChange } from "./transition";
import type { Outcome, ProbeResult } from "./types";
import type { DeliveryAttempt } from "./webhook";

export type SqlValue = string | number | null;

export interface SqlDatabase {
  all<Row>(sql: string, params: readonly SqlValue[]): Promise<Row[]>;
  run(sql: string, params: readonly SqlValue[]): Promise<{ lastRowId: number }>;
}

export const RAW_RETENTION_SECONDS = 7 * 24 * SECONDS_PER_HOUR;
export const ROLLUP_RETENTION_SECONDS = 90 * 24 * SECONDS_PER_HOUR;

type CronKind = "check" | "prune";

export interface RecordedCheck {
  monitorId: string;
  location: string;
  checkedAt: number;
  result: ProbeResult;
}

export interface RollupRow {
  monitorId: string;
  bucketStart: number;
  up: number;
  degraded: number;
  down: number;
  p50Ms: number | null;
  p95Ms: number | null;
}

export interface StateRow {
  monitorId: string;
  state: Outcome;
}

export interface IncidentRow {
  id: number;
  monitorId: string;
  openedAt: number;
  closedAt: number | null;
}

export interface StatusHistory {
  rollups: readonly RollupRow[];
  states: readonly StateRow[];
  incidents: readonly IncidentRow[];
  lastCheckAt: number | null;
}

interface IncidentSql {
  id: number;
  monitor_id: string;
  opened_at: number;
  closed_at: number | null;
}

function incidentRow(row: IncidentSql): IncidentRow {
  return {
    id: row.id,
    monitorId: row.monitor_id,
    openedAt: row.opened_at,
    closedAt: row.closed_at,
  };
}

interface MonitorStateSql {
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

/** Owns the check history: results, rollups, monitor states, incidents and completed runs. */
export interface StatusStore {
  findIncident(id: number): Promise<IncidentRow | null>;
  readHistory(since: number, closedLimit: number): Promise<StatusHistory>;
  /**
   * Records one probe result and returns the state change it caused, if any. The state is written
   * last, so a failed incident write rejects and the next check retries the transition.
   */
  recordCheck(check: RecordedCheck): Promise<RecordedChange | null>;
  /** Marks a check run in which every monitor was recorded. */
  completeCheck(at: number): Promise<void>;
  /** Deletes history past its retention, then marks the prune complete. */
  prune(at: number): Promise<void>;
  recordDelivery(attempt: DeliveryAttempt): Promise<void>;
}

export function createStore(database: SqlDatabase): StatusStore {
  return {
    async findIncident(id) {
      const [row] = await database.all<IncidentSql>(
        "SELECT id, monitor_id, opened_at, closed_at FROM incidents WHERE id = ?",
        [id],
      );
      return row === undefined ? null : incidentRow(row);
    },

    readHistory: (since, closedLimit) => readHistory(database, since, closedLimit),

    async recordCheck({ monitorId, location, checkedAt, result }) {
      await insertResult(database, { monitorId, location, checkedAt, result });
      await refreshRollup(database, monitorId, location, hourStart(checkedAt));
      const previous = await readState(database, monitorId);
      const { state, change } = nextState(previous, result.outcome, checkedAt);
      const incidentId = await applyIncidentChange(database, monitorId, change);
      await writeState(database, monitorId, state);
      return change === null ? null : { ...change, monitorId, incidentId };
    },

    completeCheck: (at) => markCompleted(database, "check", at),

    async prune(at) {
      await database.run("DELETE FROM results WHERE checked_at < ?", [at - RAW_RETENTION_SECONDS]);
      await database.run("DELETE FROM rollups WHERE bucket_start < ?", [
        at - ROLLUP_RETENTION_SECONDS,
      ]);
      await markCompleted(database, "prune", at);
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
  };
}

async function insertResult(database: SqlDatabase, check: RecordedCheck): Promise<void> {
  await database.run(
    "INSERT INTO results (monitor_id, location, checked_at, outcome, latency_ms) VALUES (?, ?, ?, ?, ?)",
    [
      check.monitorId,
      check.location,
      check.checkedAt,
      check.result.outcome,
      check.result.latencyMs,
    ],
  );
}

async function refreshRollup(
  database: SqlDatabase,
  monitorId: string,
  location: string,
  bucketStart: number,
): Promise<void> {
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
}

async function readState(database: SqlDatabase, monitorId: string): Promise<MonitorState | null> {
  const [row] = await database.all<MonitorStateSql>(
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
}

async function writeState(
  database: SqlDatabase,
  monitorId: string,
  state: MonitorState,
): Promise<void> {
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
}

async function applyIncidentChange(
  database: SqlDatabase,
  monitorId: string,
  change: StateChange | null,
): Promise<number | null> {
  if (change?.opensIncident) {
    return openIncident(database, monitorId, change.at);
  }
  if (change?.closesIncident) {
    return closeIncident(database, monitorId, change.at);
  }
  return null;
}

async function openIncident(database: SqlDatabase, monitorId: string, at: number): Promise<number> {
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
}

async function closeIncident(
  database: SqlDatabase,
  monitorId: string,
  at: number,
): Promise<number | null> {
  const [open] = await database.all<{ id: number }>(
    "SELECT id FROM incidents WHERE monitor_id = ? AND closed_at IS NULL",
    [monitorId],
  );
  if (open === undefined) {
    return null;
  }
  await database.run("UPDATE incidents SET closed_at = ? WHERE id = ?", [at, open.id]);
  return open.id;
}

async function markCompleted(database: SqlDatabase, kind: CronKind, at: number): Promise<void> {
  await database.run(
    `INSERT INTO cron_runs (kind, completed_at) VALUES (?, ?)
     ON CONFLICT (kind) DO UPDATE SET completed_at = excluded.completed_at`,
    [kind, at],
  );
}

async function readHistory(
  database: SqlDatabase,
  since: number,
  closedLimit: number,
): Promise<StatusHistory> {
  const [rollups, states, incidents, runs] = await Promise.all([
    database.all<RollupRow>(
      `SELECT monitor_id AS monitorId, bucket_start AS bucketStart, SUM(up) AS up, SUM(degraded) AS degraded,
              SUM(down) AS down, CAST(AVG(p50_ms) AS INTEGER) AS p50Ms, CAST(AVG(p95_ms) AS INTEGER) AS p95Ms
       FROM rollups WHERE bucket_start >= ? GROUP BY monitor_id, bucket_start`,
      [since],
    ),
    database.all<StateRow>("SELECT monitor_id AS monitorId, state FROM monitor_state", []),
    database.all<IncidentSql>(
      `SELECT id, monitor_id, opened_at, closed_at FROM incidents WHERE closed_at IS NULL
       UNION ALL
       SELECT id, monitor_id, opened_at, closed_at FROM (
         SELECT id, monitor_id, opened_at, closed_at FROM incidents
         WHERE closed_at IS NOT NULL ORDER BY opened_at DESC LIMIT ?
       )
       ORDER BY opened_at DESC`,
      [closedLimit],
    ),
    database.all<{ completed_at: number }>(
      "SELECT completed_at FROM cron_runs WHERE kind = 'check'",
      [],
    ),
  ]);
  return {
    rollups,
    states,
    incidents: incidents.map(incidentRow),
    lastCheckAt: runs[0]?.completed_at ?? null,
  };
}
