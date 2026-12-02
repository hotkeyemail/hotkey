import { SECONDS_PER_HOUR } from "../checker/rollup";
import type { SqlDatabase } from "../checker/store";
import type { Monitor } from "../checker/types";
import {
  buildSnapshot,
  HISTORY_DAYS,
  type IncidentRow,
  incidentSnapshot,
  type RollupRow,
  reportSnapshot,
  type StateRow,
} from "./build-snapshot";
import type { Declarations } from "./reports";
import type { IncidentDetail, StatusSnapshot } from "./types";

const INCIDENT_LIMIT = 20;

interface RollupSql {
  monitor_id: string;
  bucket_start: number;
  up: number;
  degraded: number;
  down: number;
  p50_ms: number | null;
  p95_ms: number | null;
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

export async function readSnapshot(
  database: SqlDatabase,
  monitors: readonly Monitor[],
  declarations: Declarations,
  now: number,
): Promise<StatusSnapshot> {
  const since = now - HISTORY_DAYS * 24 * SECONDS_PER_HOUR;
  const [rollups, states, incidents, runs] = await Promise.all([
    database.all<RollupSql>(
      `SELECT monitor_id, bucket_start, SUM(up) AS up, SUM(degraded) AS degraded,
              SUM(down) AS down, CAST(AVG(p50_ms) AS INTEGER) AS p50_ms, CAST(AVG(p95_ms) AS INTEGER) AS p95_ms
       FROM rollups WHERE bucket_start >= ? GROUP BY monitor_id, bucket_start`,
      [since],
    ),
    database.all<{ monitor_id: string; state: StateRow["state"] }>(
      "SELECT monitor_id, state FROM monitor_state",
      [],
    ),
    database.all<IncidentSql>(
      `SELECT id, monitor_id, opened_at, closed_at FROM incidents WHERE closed_at IS NULL
       UNION ALL
       SELECT id, monitor_id, opened_at, closed_at FROM (
         SELECT id, monitor_id, opened_at, closed_at FROM incidents
         WHERE closed_at IS NOT NULL ORDER BY opened_at DESC LIMIT ?
       )
       ORDER BY opened_at DESC`,
      [INCIDENT_LIMIT],
    ),
    database.all<{ completed_at: number }>(
      "SELECT completed_at FROM cron_runs WHERE kind = 'check'",
      [],
    ),
  ]);
  return buildSnapshot({
    now,
    monitors,
    declarations,
    rollups: rollups.map(
      (row): RollupRow => ({
        monitorId: row.monitor_id,
        bucketStart: row.bucket_start,
        up: row.up,
        degraded: row.degraded,
        down: row.down,
        p50Ms: row.p50_ms,
        p95Ms: row.p95_ms,
      }),
    ),
    states: states.map((row) => ({ monitorId: row.monitor_id, state: row.state })),
    incidents: incidents.map(incidentRow),
    lastCheckAt: runs[0]?.completed_at ?? null,
  });
}

export async function readIncident(
  database: SqlDatabase,
  monitors: readonly Monitor[],
  declarations: Declarations,
  id: number,
  now: number,
): Promise<IncidentDetail | null> {
  const [row] = await database.all<IncidentSql>(
    "SELECT id, monitor_id, opened_at, closed_at FROM incidents WHERE id = ?",
    [id],
  );
  if (row === undefined) {
    return null;
  }
  const names = new Map(monitors.map((monitor) => [monitor.id, monitor.name]));
  return {
    generatedAt: new Date(now * 1000).toISOString(),
    incident: incidentSnapshot(incidentRow(row), names),
    reports: declarations.reports.filter((report) => report.incidentId === id).map(reportSnapshot),
  };
}
