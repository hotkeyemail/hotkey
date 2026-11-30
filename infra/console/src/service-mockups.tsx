import { BellIcon, CameraIcon, MonitorIcon, RocketIcon } from "@hotkey/ui/icons";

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
  glyphs: CameraIcon,
  relay: BellIcon,
  updater: RocketIcon,
  telemetry: MonitorIcon,
};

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
      <dl className="grid grid-cols-1 divide-y divide-border border-y border-border sm:grid-cols-2 lg:grid-cols-4 sm:divide-x sm:divide-y-0">
        {service.metrics.map(([label, value]) => (
          <div key={label} className="px-4 py-5">
            <dt className="text-sm text-muted-foreground">{label}</dt>
            <dd className="mt-1 text-2xl font-semibold">{value}</dd>
          </div>
        ))}
      </dl>
      <MetricChart label={service.trend.label} values={service.trend.values} />
      <table className="mt-9 w-full border-collapse text-left text-sm">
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
    </>
  );
}

const days = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const formatCount = new Intl.NumberFormat("en");

function MetricChart({ label, values }: { label: string; values: readonly number[] }) {
  const scale = Math.ceil(Math.max(...values) / 100) * 100;
  return (
    <figure className="mt-8 border border-border bg-card p-4 text-card-foreground sm:p-5">
      <figcaption className="flex flex-wrap items-baseline justify-between gap-2">
        <h2 className="text-base font-semibold">{label}</h2>
        <span className="text-xs text-muted-foreground">Example week</span>
      </figcaption>
      <div aria-hidden="true" className="mt-4 grid grid-cols-[auto_1fr] gap-3">
        <div className="flex h-36 flex-col justify-between text-right text-xs text-muted-foreground">
          <span>{formatCount.format(scale)}</span>
          <span>0</span>
        </div>
        <div className="grid h-36 grid-cols-7 items-end gap-2 border-y border-border sm:gap-4">
          {values.map((value, index) => (
            <div
              key={days[index]}
              title={`${days[index]}: ${formatCount.format(value)}`}
              className="origin-bottom bg-chart-2 motion-safe:animate-[console-chart-rise_420ms_ease-out_both]"
              style={{ height: `${(value / scale) * 100}%` }}
            />
          ))}
        </div>
        <div />
        <div className="grid grid-cols-7 gap-2 text-center text-xs text-muted-foreground sm:gap-4">
          {days.map((day) => (
            <span key={day}>{day}</span>
          ))}
        </div>
      </div>
      <details className="mt-4 text-xs text-muted-foreground">
        <summary className="cursor-pointer">Daily values</summary>
        <dl className="mt-2 grid grid-cols-2 gap-2 sm:grid-cols-4">
          {values.map((value, index) => (
            <div
              key={days[index]}
              className="flex justify-between gap-2 border-b border-border py-1"
            >
              <dt>{days[index]}</dt>
              <dd className="tabular-nums">{formatCount.format(value)}</dd>
            </div>
          ))}
        </dl>
      </details>
    </figure>
  );
}
