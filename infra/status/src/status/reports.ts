import type { Monitor } from "../checker/types";
import type { ReportStage } from "./types";

export interface ReportDeclaration {
  id: string;
  title: string;
  affected: readonly string[];
  incidentId?: number;
  updates: readonly { at: string; stage: ReportStage; message: string }[];
}

export interface MaintenanceDeclaration {
  id: string;
  title: string;
  affected: readonly string[];
  from: string;
  to: string;
  message: string;
}

export interface Declarations {
  reports: readonly ReportDeclaration[];
  maintenance: readonly MaintenanceDeclaration[];
}

export function validateDeclarations(
  declarations: Declarations,
  monitors: readonly Monitor[],
): Declarations {
  const monitorIds = new Set(monitors.map((monitor) => monitor.id));
  const seen = new Set<string>();
  const entries = [...declarations.reports, ...declarations.maintenance];
  for (const entry of entries) {
    if (seen.has(entry.id)) {
      throw new Error(`Declaration id "${entry.id}" is used twice`);
    }
    seen.add(entry.id);
    for (const monitorId of entry.affected) {
      if (!monitorIds.has(monitorId)) {
        throw new Error(`"${entry.id}" affects unknown monitor "${monitorId}"`);
      }
    }
  }
  for (const report of declarations.reports) {
    if (report.updates.length === 0) {
      throw new Error(`Report "${report.id}" needs at least one update`);
    }
    for (const update of report.updates) {
      requireInstant(report.id, update.at);
    }
  }
  for (const window of declarations.maintenance) {
    requireInstant(window.id, window.from);
    requireInstant(window.id, window.to);
    if (Date.parse(window.to) <= Date.parse(window.from)) {
      throw new Error(`Maintenance "${window.id}" must end after it starts`);
    }
  }
  return declarations;
}

function requireInstant(id: string, value: string): void {
  const shape = /^(\d{4}-\d\d-\d\d)T\d\d:\d\d(:\d\d(\.\d+)?)?Z$/.exec(value);
  const parsed = Date.parse(value);
  if (
    shape === null ||
    Number.isNaN(parsed) ||
    new Date(parsed).toISOString().slice(0, 10) !== shape[1]
  ) {
    throw new Error(`"${id}" has a time that is not an ISO UTC instant: ${value}`);
  }
}
