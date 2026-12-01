import { Card } from "@hotkey/ui";
import { ChevronLeftIcon } from "@hotkey/ui/icons";
import { Link } from "@tanstack/react-router";
import type { IncidentDetail } from "../../status/types";
import type { Theme } from "../../theme/theme";
import { ReportTimeline } from "./event-feed";
import { formatDuration, formatInstant } from "./helpers/format";
import { stagger } from "./helpers/motion";
import { PageShell } from "./page-shell";

export function IncidentPage({ detail, theme }: { detail: IncidentDetail; theme: Theme | null }) {
  const { incident, reports, generatedAt } = detail;
  return (
    <PageShell theme={theme} updatedAt={generatedAt}>
      <Link
        to="/"
        className="enter inline-flex items-center gap-1 text-sm text-muted-foreground hover:text-foreground"
      >
        <ChevronLeftIcon aria-hidden="true" className="size-4" />
        All services
      </Link>
      <h1 className="enter -mt-4 text-2xl font-semibold" style={stagger(1)}>
        {incident.monitorName} was unavailable
      </h1>
      <Card className="enter space-y-1 text-base" style={stagger(2)}>
        <p>Started {formatInstant(incident.openedAt)}</p>
        <p>
          {incident.closedAt === null
            ? "Ongoing"
            : `Resolved ${formatInstant(incident.closedAt)} after ${formatDuration(incident.openedAt, incident.closedAt)}`}
        </p>
      </Card>
      {reports.length > 0 ? <ReportTimeline reports={reports} /> : null}
    </PageShell>
  );
}
