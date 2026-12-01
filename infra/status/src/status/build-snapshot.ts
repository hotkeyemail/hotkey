import { SECONDS_PER_HOUR } from "../checker/rollup";
import type { Monitor, Outcome } from "../checker/types";
import type { Declarations } from "./reports";
import type {
  DaySummary,
  IncidentSnapshot,
  MaintenanceSnapshot,
  MonitorHealth,
  MonitorSnapshot,
  OverallStatus,
  ReportSnapshot,
  StatusSnapshot,
} from "./types";

export const HISTORY_DAYS = 90;
export const STALE_AFTER_SECONDS = 300;
export const DOWN_DAY_SHARE = 0.01;
const SECONDS_PER_DAY = 24 * SECONDS_PER_HOUR;

export interface RollupRow {
  monitorId: string;
  bucketStart: number;
  up: number;
  degraded: number;
  down: number;
  p50Ms: number | null;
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

export interface SnapshotInput {
  now: number;
  monitors: readonly Monitor[];
  rollups: readonly RollupRow[];
  states: readonly StateRow[];
  incidents: readonly IncidentRow[];
  lastCheckAt: number | null;
  declarations: Declarations;
}

export function buildSnapshot(input: SnapshotInput): StatusSnapshot {
  const names = new Map(input.monitors.map((monitor) => [monitor.id, monitor.name]));
  const states = new Map(input.states.map((row) => [row.monitorId, row.state]));
  const monitors = input.monitors.map((monitor) => summarizeMonitor(input, monitor, states));
  return {
    generatedAt: iso(input.now),
    lastCheckAt: input.lastCheckAt === null ? null : iso(input.lastCheckAt),
    stale: input.lastCheckAt === null || input.now - input.lastCheckAt > STALE_AFTER_SECONDS,
    overall: overallStatus(monitors),
    monitors,
    incidents: input.incidents.map((row) => incidentSnapshot(row, names)),
    reports: input.declarations.reports.map(reportSnapshot),
    maintenance: input.declarations.maintenance.map(maintenanceSnapshot),
  };
}

export function incidentSnapshot(
  row: IncidentRow,
  names: ReadonlyMap<string, string>,
): IncidentSnapshot {
  return {
    id: row.id,
    monitorId: row.monitorId,
    monitorName: names.get(row.monitorId) ?? row.monitorId,
    openedAt: iso(row.openedAt),
    closedAt: row.closedAt === null ? null : iso(row.closedAt),
  };
}

export function reportSnapshot(report: Declarations["reports"][number]): ReportSnapshot {
  const updates = [...report.updates].sort(
    (left, right) => Date.parse(right.at) - Date.parse(left.at),
  );
  return {
    id: report.id,
    title: report.title,
    affected: [...report.affected],
    incidentId: report.incidentId ?? null,
    updates,
    resolved: updates[0]?.stage === "resolved",
  };
}

function maintenanceSnapshot(window: Declarations["maintenance"][number]): MaintenanceSnapshot {
  return { ...window, affected: [...window.affected] };
}

function summarizeMonitor(
  input: SnapshotInput,
  monitor: Monitor,
  states: ReadonlyMap<string, Outcome>,
): MonitorSnapshot {
  const days = summarizeDays(
    input.rollups.filter((row) => row.monitorId === monitor.id),
    input.now,
  );
  return {
    id: monitor.id,
    icon: monitor.icon,
    name: monitor.name,
    group: monitor.group,
    health: healthOf(monitor, states.get(monitor.id)),
    uptimePercent: uptimeOf(days),
    days,
  };
}

function healthOf(monitor: Monitor, state: Outcome | undefined): MonitorHealth {
  if (monitor.deployed === false) {
    return "planned";
  }
  return state ?? "unknown";
}

function summarizeDays(rows: readonly RollupRow[], now: number): DaySummary[] {
  const today = startOfDay(now);
  const days: DaySummary[] = [];
  for (let offset = HISTORY_DAYS - 1; offset >= 0; offset -= 1) {
    const start = today - offset * SECONDS_PER_DAY;
    const inDay = rows.filter(
      (row) => row.bucketStart >= start && row.bucketStart < start + SECONDS_PER_DAY,
    );
    days.push(summarizeDay(start, inDay));
  }
  return days;
}

function summarizeDay(start: number, rows: readonly RollupRow[]): DaySummary {
  let up = 0;
  let degraded = 0;
  let down = 0;
  let weighted = 0;
  let answered = 0;
  for (const row of rows) {
    up += row.up;
    degraded += row.degraded;
    down += row.down;
    if (row.p50Ms !== null) {
      const count = row.up + row.degraded;
      weighted += row.p50Ms * count;
      answered += count;
    }
  }
  const total = up + degraded + down;
  return {
    day: iso(start).slice(0, 10),
    up,
    degraded,
    down,
    status: dayStatus(up, degraded, down),
    uptimePercent: total === 0 ? null : ((up + degraded) / total) * 100,
    medianMs: answered === 0 ? null : Math.round(weighted / answered),
  };
}

function dayStatus(up: number, degraded: number, down: number): DaySummary["status"] {
  const total = up + degraded + down;
  if (total === 0) {
    return "nodata";
  }
  if (down / total >= DOWN_DAY_SHARE) {
    return "down";
  }
  return down > 0 || degraded > 0 ? "degraded" : "up";
}

function uptimeOf(days: readonly DaySummary[]): number | null {
  let available = 0;
  let total = 0;
  for (const day of days) {
    available += day.up + day.degraded;
    total += day.up + day.degraded + day.down;
  }
  return total === 0 ? null : (available / total) * 100;
}

function overallStatus(monitors: readonly MonitorSnapshot[]): OverallStatus {
  const live = monitors.filter((monitor) => monitor.health !== "planned");
  if (live.some((monitor) => monitor.health === "down")) {
    return "outage";
  }
  if (live.some((monitor) => monitor.health === "degraded")) {
    return "degraded";
  }
  if (live.length === 0 || live.some((monitor) => monitor.health === "unknown")) {
    return "unknown";
  }
  return "operational";
}

function startOfDay(epochSeconds: number): number {
  return epochSeconds - (epochSeconds % SECONDS_PER_DAY);
}

function iso(epochSeconds: number): string {
  return new Date(epochSeconds * 1000).toISOString();
}
