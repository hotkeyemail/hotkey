import type { IncidentSnapshot } from "../../../status/types";

const DAY_MS = 86_400_000;

export interface DayEvent {
  from: string;
  to: string;
  minutes: number;
}

export function dayEvents(
  day: string,
  monitorId: string,
  incidents: readonly IncidentSnapshot[],
  generatedAt: string,
): DayEvent[] {
  const dayStart = Date.parse(`${day}T00:00:00Z`);
  const dayEnd = dayStart + DAY_MS;
  const now = Date.parse(generatedAt);
  const events: DayEvent[] = [];
  for (const incident of incidents) {
    if (incident.monitorId !== monitorId) {
      continue;
    }
    const from = Math.max(Date.parse(incident.openedAt), dayStart);
    const to = Math.min(incident.closedAt === null ? now : Date.parse(incident.closedAt), dayEnd);
    if (to > from) {
      events.push({
        from: new Date(from).toISOString(),
        to: new Date(to).toISOString(),
        minutes: Math.max(1, Math.round((to - from) / 60_000)),
      });
    }
  }
  return events.sort((left, right) => Date.parse(left.from) - Date.parse(right.from));
}
