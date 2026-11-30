import { MacIcon, MailSendIcon, ProfileIcon, RefreshCwIcon } from "@hotkey/ui/icons";
import type { GlyphsReport } from "./glyphs.server";
import { describePresence, GlyphsDashboard, RangeSwitch } from "./glyphs-dashboard";
import type { GlyphsRange } from "./glyphs-ranges";

export const services = [
  { id: "glyphs", title: "Glyphs", description: "Sender icon delivery and cache behavior" },
  { id: "relay", title: "Relay", description: "Gmail notification delivery" },
  { id: "updater", title: "Updater", description: "Desktop update checks and release channels" },
  { id: "telemetry", title: "Telemetry", description: "Desktop usage and adoption" },
] as const;

export const serviceIcons = {
  glyphs: ProfileIcon,
  relay: MailSendIcon,
  updater: RefreshCwIcon,
  telemetry: MacIcon,
};

export function ServiceDashboard({
  service,
  report,
  range,
}: {
  service: (typeof services)[number];
  report: GlyphsReport | null;
  range: GlyphsRange;
}) {
  const Icon = serviceIcons[service.id];
  const live = service.id === "glyphs";
  return (
    <>
      <header className="mb-8 flex flex-wrap items-start justify-between gap-4">
        <div>
          <h1 className="flex items-center gap-3 text-4xl font-semibold">
            <Icon aria-hidden="true" className="size-7 text-muted-foreground" />
            {service.title}
          </h1>
          <p className="mt-2 text-sm text-muted-foreground">{service.description}</p>
        </div>
        <div className="flex flex-wrap items-center gap-3">
          {live && <RangeSwitch service={service.id} range={range} />}
          <span className="border border-border bg-muted px-2 py-1 text-xs text-muted-foreground">
            {report ? describePresence(report) : "Unavailable"}
          </span>
        </div>
      </header>
      {report ? (
        <GlyphsDashboard report={report} />
      ) : (
        <p className="border border-border bg-card p-5 text-sm text-muted-foreground" role="status">
          {live
            ? "The metrics store is unavailable."
            : `${service.title} is not connected to the console yet.`}
        </p>
      )}
    </>
  );
}
