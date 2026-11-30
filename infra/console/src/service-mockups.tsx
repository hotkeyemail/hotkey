import { MacIcon, MailSendIcon, ProfileIcon, RefreshCwIcon } from "@hotkey/ui/icons";
import { lazy, Suspense } from "react";

const MetricChart = lazy(async () => ({
  default: (await import("@hotkey/ui/charts")).MetricChart,
}));

export const services = [
  {
    id: "glyphs",
    title: "Glyphs",
    description: "Sender icon delivery and cache behavior",
    metrics: [
      ["Icon requests", "18,420"],
      ["Cache hit rate", "94.2%"],
      ["P95 latency", "74 ms"],
      ["Fallback rate", "1.0%"],
    ],
    trend: { label: "Daily icon requests", values: [2270, 2480, 2710, 2510, 2980, 2640, 2830] },
    section: "Response breakdown",
    columns: ["Response", "Requests"],
    rows: [
      ["Cache hit", "17,352"],
      ["Origin fetch", "881"],
      ["Fallback", "187"],
    ],
  },
  {
    id: "relay",
    title: "Relay",
    description: "Gmail notification delivery",
    metrics: [
      ["Notifications received", "2,486"],
      ["Notifications delivered", "2,474"],
      ["Retries", "12"],
      ["Delivery rate", "99.5%"],
    ],
    trend: { label: "Daily notifications received", values: [304, 355, 331, 405, 381, 344, 366] },
    section: "Delivery breakdown",
    columns: ["Outcome", "Notifications"],
    rows: [
      ["Delivered on first attempt", "2,462"],
      ["Delivered after retry", "12"],
      ["Pending", "12"],
    ],
  },
  {
    id: "updater",
    title: "Updater",
    description: "Desktop update checks and release channels",
    metrics: [
      ["Update checks", "8,104"],
      ["Updates offered", "1,322"],
      ["Active channels", "2"],
      ["Offer rate", "16.3%"],
    ],
    trend: { label: "Daily update checks", values: [940, 1024, 1150, 1082, 1458, 1200, 1250] },
    section: "Release channels",
    columns: ["Channel", "Example version"],
    rows: [
      ["Stable", "0.19.2"],
      ["Nightly", "0.20.0-dev.42"],
    ],
  },
  {
    id: "telemetry",
    title: "Telemetry",
    description: "Desktop usage and adoption",
    metrics: [
      ["Daily active users", "1,640"],
      ["Monthly active users", "7,842"],
      ["DAU / MAU", "20.9%"],
      ["Crash-free sessions", "99.8%"],
    ],
    trend: { label: "Daily active users", values: [1210, 1390, 1355, 1510, 1665, 1520, 1640] },
    section: "Active users by platform",
    columns: ["Platform", "Daily active users"],
    rows: [
      ["macOS · Apple silicon", "1,412"],
      ["macOS · Intel", "228"],
    ],
  },
] as const;

export const serviceIcons = {
  glyphs: ProfileIcon,
  relay: MailSendIcon,
  updater: RefreshCwIcon,
  telemetry: MacIcon,
};

const days = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

export function ServiceMockup({ service }: { service: (typeof services)[number] }) {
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
          Mock data
        </span>
      </header>
      <dl className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        {service.metrics.map(([label, value]) => (
          <div key={label} className="border border-border bg-card px-4 py-5 text-card-foreground">
            <dt className="text-sm text-muted-foreground">{label}</dt>
            <dd className="mt-1 text-2xl font-semibold">{value}</dd>
          </div>
        ))}
      </dl>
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
            label={service.trend.label}
            period="Example week"
            points={service.trend.values.map((value, index) => ({ label: days[index], value }))}
          />
        </Suspense>
      </div>
      <div className="mt-6 border border-border bg-card p-4 text-card-foreground sm:p-5">
        <table className="w-full border-collapse text-left text-sm">
          <caption className="mb-3 text-left text-base font-semibold">{service.section}</caption>
          <thead className="bg-muted text-muted-foreground">
            <tr>
              {service.columns.map((column) => (
                <th key={column} scope="col" className="p-3 last:text-right">
                  {column}
                </th>
              ))}
            </tr>
          </thead>
          <tbody className="divide-y divide-border border-b border-border">
            {service.rows.map(([label, value]) => (
              <tr key={label}>
                <th scope="row" className="p-3 font-medium">
                  {label}
                </th>
                <td className="p-3 text-right tabular-nums">{value}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </>
  );
}
