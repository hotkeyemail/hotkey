import { Notice } from "@hotkey/ui";
import type { StatusSnapshot } from "../../status/types";
import type { Theme } from "../../theme/theme";
import { IncidentList, MaintenanceList, ReportTimeline } from "./event-feed";
import { groupMonitors } from "./helpers/group-monitors";
import { stagger } from "./helpers/motion";
import { MonitorGroup } from "./monitor-group";
import { PageShell } from "./page-shell";
import { StatusBanner } from "./status-banner";
import { TimestampTooltip } from "./timestamp-tooltip";

export function StatusPage({ snapshot, theme }: { snapshot: StatusSnapshot; theme: Theme | null }) {
  const upcoming = snapshot.maintenance.filter(
    (window) => Date.parse(window.to) > Date.parse(snapshot.generatedAt),
  );
  const openReports = snapshot.reports.filter((report) => !report.resolved);
  return (
    <PageShell theme={theme} updatedAt={snapshot.lastCheckAt ?? snapshot.generatedAt}>
      {snapshot.stale ? (
        <Notice
          tone="warning"
          role="alert"
          title="Status data is out of date"
          className="enter text-sm"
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
      <div className="enter" style={stagger(0)}>
        <StatusBanner overall={snapshot.overall} lastCheckAt={snapshot.lastCheckAt} />
      </div>
      {openReports.length > 0 ? (
        <section aria-labelledby="active-reports" className="enter space-y-4" style={stagger(1)}>
          <h2 id="active-reports" className="text-base font-semibold">
            Active reports
          </h2>
          <ReportTimeline reports={openReports} />
        </section>
      ) : null}
      {upcoming.length > 0 ? (
        <section aria-labelledby="maintenance" className="enter space-y-4" style={stagger(1)}>
          <h2 id="maintenance" className="text-base font-semibold">
            Scheduled maintenance
          </h2>
          <MaintenanceList windows={upcoming} />
        </section>
      ) : null}
      <section aria-label="Services" className="space-y-8">
        {groupMonitors(snapshot.monitors).map(([name, monitors], index) => (
          <div key={name} className="enter" style={stagger(index + 2)}>
            <MonitorGroup
              name={name}
              monitors={monitors}
              incidents={snapshot.incidents}
              generatedAt={snapshot.generatedAt}
            />
          </div>
        ))}
      </section>
      <section aria-labelledby="incidents" className="enter space-y-4" style={stagger(4)}>
        <h2 id="incidents" className="text-base font-semibold">
          Incidents
        </h2>
        <IncidentList incidents={snapshot.incidents} />
      </section>
    </PageShell>
  );
}
