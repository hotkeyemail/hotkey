import { Card } from "@hotkey/ui";
import { Link } from "@tanstack/react-router";
import type { IncidentDetail } from "../../status/types";
import { ReportTimeline } from "./event-feed";
import { formatDuration, formatInstant } from "./helpers/format";

export function IncidentPage({ detail }: { detail: IncidentDetail }) {
  const { incident, reports } = detail;
  return (
    <main className="mx-auto max-w-4xl space-y-6 px-4 py-10">
      <Link to="/" className="text-sm text-muted-foreground underline-offset-4 hover:underline">
        All services
      </Link>
      <h1 className="text-2xl font-semibold">{incident.monitorName} was unavailable</h1>
      <Card className="space-y-1 text-base">
        <p>Started {formatInstant(incident.openedAt)}</p>
        <p>
          {incident.closedAt === null
            ? "Ongoing"
            : `Resolved ${formatInstant(incident.closedAt)} after ${formatDuration(incident.openedAt, incident.closedAt)}`}
        </p>
      </Card>
      {reports.length > 0 ? <ReportTimeline reports={reports} /> : null}
    </main>
  );
}
