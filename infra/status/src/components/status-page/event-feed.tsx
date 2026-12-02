import { Card } from "@hotkey/ui";
import { Link } from "@tanstack/react-router";
import type { IncidentSnapshot, MaintenanceSnapshot, ReportSnapshot } from "../../status/types";
import { formatDuration, formatInstant } from "./helpers/format";

export function IncidentList({ incidents }: { incidents: readonly IncidentSnapshot[] }) {
  if (incidents.length === 0) {
    return <p className="text-sm text-muted-foreground">No incidents in the recorded history.</p>;
  }
  return (
    <ul className="space-y-2">
      {incidents.map((incident) => (
        <li key={incident.id}>
          <Card className="space-y-1">
            <Link
              to="/incidents/$id"
              params={{ id: String(incident.id) }}
              className="text-base font-medium underline-offset-4 hover:underline"
            >
              {incident.monitorName} was unavailable
            </Link>
            <p className="text-sm text-muted-foreground">
              {formatInstant(incident.openedAt)}
              {incident.closedAt === null
                ? " · ongoing"
                : ` · resolved after ${formatDuration(incident.openedAt, incident.closedAt)}`}
            </p>
          </Card>
        </li>
      ))}
    </ul>
  );
}

export function ReportTimeline({ reports }: { reports: readonly ReportSnapshot[] }) {
  return (
    <ul className="space-y-3">
      {reports.map((report) => (
        <li key={report.id}>
          <Card className="space-y-3">
            <h3 className="text-base font-medium">{report.title}</h3>
            <ol className="space-y-2">
              {report.updates.map((update) => (
                <li key={update.at} className="text-sm">
                  <p className="font-medium capitalize">
                    {update.stage}
                    <span className="ml-2 font-normal text-muted-foreground">
                      {formatInstant(update.at)}
                    </span>
                  </p>
                  <p className="text-muted-foreground">{update.message}</p>
                </li>
              ))}
            </ol>
          </Card>
        </li>
      ))}
    </ul>
  );
}

export function MaintenanceList({ windows }: { windows: readonly MaintenanceSnapshot[] }) {
  return (
    <ul className="space-y-2">
      {windows.map((window) => (
        <li key={window.id}>
          <Card className="space-y-1">
            <h3 className="text-base font-medium">{window.title}</h3>
            <p className="text-sm text-muted-foreground">
              {formatInstant(window.from)} to {formatInstant(window.to)}
            </p>
            <p className="text-sm text-muted-foreground">{window.message}</p>
          </Card>
        </li>
      ))}
    </ul>
  );
}
