import { Notice, TooltipProvider } from "@hotkey/ui";
import type { StatusSnapshot } from "../../status/types";
import { IncidentList, MaintenanceList, ReportTimeline } from "./event-feed";
import { formatInstant } from "./helpers/format";
import { groupMonitors } from "./helpers/group-monitors";
import { MonitorGroup } from "./monitor-group";
import { StatusBanner } from "./status-banner";

export function StatusPage({ snapshot }: { snapshot: StatusSnapshot }) {
  const upcoming = snapshot.maintenance.filter(
    (window) => Date.parse(window.to) > Date.parse(snapshot.generatedAt),
  );
  const openReports = snapshot.reports.filter((report) => !report.resolved);
  return (
    <TooltipProvider>
      <main className="mx-auto max-w-3xl space-y-8 px-4 py-10">
        <header>
          <h1 className="text-lg font-semibold">Hotkey Status</h1>
        </header>
        {snapshot.stale ? (
          <Notice tone="warning" role="alert" title="Status data is out of date">
            {snapshot.lastCheckAt === null
              ? "No check has completed yet."
              : `The last completed check was ${formatInstant(snapshot.lastCheckAt)}.`}
          </Notice>
        ) : null}
        <StatusBanner overall={snapshot.overall} lastCheckAt={snapshot.lastCheckAt} />
        {openReports.length > 0 ? (
          <section aria-labelledby="active-reports" className="space-y-3">
            <h2 id="active-reports" className="text-sm font-semibold">
              Active reports
            </h2>
            <ReportTimeline reports={openReports} />
          </section>
        ) : null}
        {upcoming.length > 0 ? (
          <section aria-labelledby="maintenance" className="space-y-3">
            <h2 id="maintenance" className="text-sm font-semibold">
              Scheduled maintenance
            </h2>
            <MaintenanceList windows={upcoming} />
          </section>
        ) : null}
        <section aria-label="Services" className="space-y-6">
          {groupMonitors(snapshot.monitors).map(([name, monitors]) => (
            <MonitorGroup key={name} name={name} monitors={monitors} />
          ))}
        </section>
        <section aria-labelledby="incidents" className="space-y-3">
          <h2 id="incidents" className="text-sm font-semibold">
            Incidents
          </h2>
          <IncidentList incidents={snapshot.incidents} />
        </section>
      </main>
    </TooltipProvider>
  );
}
