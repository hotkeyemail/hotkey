export const services = [
  {
    id: "glyphs",
    title: "Glyphs",
    description: "Sender icon delivery and cache behavior",
    metrics: [
      ["Icon requests", "18,420"],
      ["Cache hit rate", "94.2%"],
      ["P95 latency", "74 ms"],
    ],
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
    ],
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
    ],
    section: "Release channels",
    columns: ["Channel", "Example version"],
    rows: [
      ["Stable", "0.19.2"],
      ["Nightly", "0.20.0-dev.42"],
    ],
  },
] as const;

export function ServiceMockup({ service }: { service: (typeof services)[number] }) {
  return (
    <>
      <header className="mb-8 flex flex-wrap items-start justify-between gap-4">
        <div>
          <h1 className="text-4xl font-semibold">{service.title}</h1>
          <p className="mt-2 text-sm text-muted-foreground">{service.description}</p>
        </div>
        <span className="border border-border bg-muted px-2 py-1 text-xs text-muted-foreground">
          Mock data
        </span>
      </header>
      <dl className="grid grid-cols-1 divide-y divide-border border-y border-border sm:grid-cols-3 sm:divide-x sm:divide-y-0">
        {service.metrics.map(([label, value]) => (
          <div key={label} className="px-4 py-5">
            <dt className="text-sm text-muted-foreground">{label}</dt>
            <dd className="mt-1 text-2xl font-semibold">{value}</dd>
          </div>
        ))}
      </dl>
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
