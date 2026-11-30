import { MacIcon, MailSendIcon, ProfileIcon, RefreshCwIcon } from "@hotkey/ui/icons";
import { lazy, Suspense } from "react";
import type { GlyphsMetrics } from "./glyphs.server";

const MetricChart = lazy(async () => ({
  default: (await import("@hotkey/ui/charts")).MetricChart,
}));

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
  metrics,
}: {
  service: (typeof services)[number];
  metrics: GlyphsMetrics | null;
}) {
  const Icon = serviceIcons[service.id];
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
        <span className="border border-border bg-muted px-2 py-1 text-xs text-muted-foreground">
          {metrics ? "Live metrics" : "Unavailable"}
        </span>
      </header>
      {metrics ? (
        <GlyphsDashboard metrics={metrics} />
      ) : (
        <p className="border border-border bg-card p-5 text-sm text-muted-foreground" role="status">
          {service.id === "glyphs"
            ? "The Glyphs metrics endpoint is unavailable."
            : `${service.title} metrics are unavailable.`}
        </p>
      )}
    </>
  );
}

const count = new Intl.NumberFormat("en");

function GlyphsDashboard({ metrics }: { metrics: GlyphsMetrics }) {
  const summary = [
    ["Requests", metrics.requests],
    ["Icons served", metrics.iconsServed],
    ["Cache entries", metrics.cacheEntries],
  ] as const;

  return (
    <>
      <dl className="grid gap-3 sm:grid-cols-3">
        {summary.map(([label, value]) => (
          <div key={label} className="border border-border bg-card px-4 py-5 text-card-foreground">
            <dt className="text-sm text-muted-foreground">{label}</dt>
            <dd className="mt-1 text-2xl font-semibold">
              {value === null ? "Unavailable" : count.format(value)}
            </dd>
          </div>
        ))}
      </dl>
      {metrics.points.length > 0 && (
        <div className="mt-6">
          <Suspense
            fallback={
              <p
                role="status"
                className="min-h-52 border border-border p-4 text-sm text-muted-foreground"
              >
                Loading chart…
              </p>
            }
          >
            <MetricChart
              label="Requests over time"
              period="Last 24 hours · UTC"
              points={metrics.points}
            />
          </Suspense>
        </div>
      )}
      <div className="mt-6 border border-border bg-card p-4 text-card-foreground sm:p-5">
        <table className="w-full border-collapse text-left text-sm">
          <caption className="mb-3 text-left text-base font-semibold">Request outcomes</caption>
          <thead className="bg-muted text-muted-foreground">
            <tr>
              <th scope="col" className="p-3">
                Outcome
              </th>
              <th scope="col" className="p-3 text-right">
                Requests
              </th>
            </tr>
          </thead>
          <tbody className="divide-y divide-border border-b border-border">
            {metrics.outcomes.map(({ label, value }) => (
              <tr key={label}>
                <th scope="row" className="p-3 font-medium">
                  {label}
                </th>
                <td className="p-3 text-right tabular-nums">{count.format(value)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </>
  );
}
