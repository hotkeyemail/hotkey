import { SECONDS_PER_HOUR } from "../checker/rollup";
import type { StatusStore } from "../checker/store";
import type { Monitor } from "../checker/types";
import { buildSnapshot, HISTORY_DAYS, incidentSnapshot, reportSnapshot } from "./build-snapshot";
import type { Declarations } from "./reports";
import type { IncidentDetail, StatusSnapshot } from "./types";

const INCIDENT_LIMIT = 20;

export async function readSnapshot(
  store: StatusStore,
  monitors: readonly Monitor[],
  declarations: Declarations,
  now: number,
): Promise<StatusSnapshot> {
  const since = now - HISTORY_DAYS * 24 * SECONDS_PER_HOUR;
  const history = await store.readHistory(since, INCIDENT_LIMIT);
  return buildSnapshot({ now, monitors, declarations, ...history });
}

export async function readIncident(
  store: StatusStore,
  monitors: readonly Monitor[],
  declarations: Declarations,
  id: number,
  now: number,
): Promise<IncidentDetail | null> {
  const row = await store.findIncident(id);
  if (row === null) {
    return null;
  }
  const names = new Map(monitors.map((monitor) => [monitor.id, monitor.name]));
  return {
    generatedAt: new Date(now * 1000).toISOString(),
    incident: incidentSnapshot(row, names),
    reports: declarations.reports.filter((report) => report.incidentId === id).map(reportSnapshot),
  };
}
