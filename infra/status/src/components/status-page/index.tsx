import { Notice, TooltipProvider } from "@hotkey/ui";
import type { StatusSnapshot } from "../../status/types";
import type { Theme } from "../../theme/theme";
import { Brand } from "./brand";
import { IncidentList, MaintenanceList, ReportTimeline } from "./event-feed";
import { Footer } from "./footer";
import { groupMonitors } from "./helpers/group-monitors";
import { MonitorGroup } from "./monitor-group";
import { StatusBanner } from "./status-banner";
import { TimestampTooltip } from "./timestamp-tooltip";

export function StatusPage({ snapshot, theme }: { snapshot: StatusSnapshot; theme: Theme | null }) {
  const upcoming = snapshot.maintenance.filter(
    (window) => Date.parse(window.to) > Date.parse(snapshot.generatedAt),
  );
  const openReports = snapshot.reports.filter((report) => !report.resolved);
  return (
    <TooltipProvider>
      <main className="mx-auto max-w-4xl space-y-10 px-4 py-12">
        <header>
          <h1 className="text-2xl font-semibold">
            <Brand />
          </h1>
        </header>
        {snapshot.stale ? (
          <Notice
            tone="warning"
            role="alert"
            title="Status data is out of date"
            className="text-sm"
          >
            {snapshot.lastCheckAt === null ? (
              "No check has completed yet."
            ) : (
              <>
                The last completed check was <TimestampTooltip value={snapshot.lastCheckAt} />.
              </>
            )}
          </Notice>
        ) : null}
        <StatusBanner overall={snapshot.overall} lastCheckAt={snapshot.lastCheckAt} />
        {openReports.length > 0 ? (
          <section aria-labelledby="active-reports" className="space-y-4">
            <h2 id="active-reports" className="text-base font-semibold">
              Active reports
            </h2>
            <ReportTimeline reports={openReports} />
          </section>
        ) : null}
        {upcoming.length > 0 ? (
          <section aria-labelledby="maintenance" className="space-y-4">
            <h2 id="maintenance" className="text-base font-semibold">
              Scheduled maintenance
            </h2>
            <MaintenanceList windows={upcoming} />
          </section>
        ) : null}
        <section aria-label="Services" className="space-y-8">
          {groupMonitors(snapshot.monitors).map(([name, monitors]) => (
            <MonitorGroup
              key={name}
              name={name}
              monitors={monitors}
              incidents={snapshot.incidents}
              generatedAt={snapshot.generatedAt}
            />
          ))}
        </section>
        <section aria-labelledby="incidents" className="space-y-4">
          <h2 id="incidents" className="text-base font-semibold">
            Incidents
          </h2>
          <IncidentList incidents={snapshot.incidents} />
        </section>
      </main>
      <Footer theme={theme} />
    </TooltipProvider>
  );
}
