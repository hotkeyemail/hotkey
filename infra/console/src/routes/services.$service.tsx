import { createFileRoute, notFound } from "@tanstack/react-router";
import { createServerFn } from "@tanstack/react-start";
import { getRequestHeaders, setResponseHeader } from "@tanstack/react-start/server";
import { getConsoleAuth } from "../auth/auth.server";
import { AuthScreen } from "../auth/auth-screen";
import { ConsoleShell } from "../console-shell";
import { readGlyphsReport } from "../glyphs.server";
import { type GlyphsRange, parseGlyphsRange } from "../glyphs-ranges";
import { defaultMetricsStore, MetricsStoreError } from "../metrics-store.server";
import { ServiceDashboard, services } from "../service-dashboard";

const getServiceData = createServerFn({ method: "GET" })
  .validator((input: { service: string; range: GlyphsRange }) => ({
    service: String(input.service),
    range: parseGlyphsRange(input.range),
  }))
  .handler(async ({ data }) => {
    setResponseHeader("Cache-Control", "no-store");
    const access = await getConsoleAuth().getAccess(new Headers(getRequestHeaders()));
    if (data.service !== "glyphs" || (access !== "admin" && access !== "viewer")) {
      return { access, report: null };
    }
    try {
      return { access, report: await readGlyphsReport(defaultMetricsStore(), data.range) };
    } catch (error) {
      if (error instanceof MetricsStoreError) {
        return { access, report: null };
      }
      throw error;
    }
  });

export const Route = createFileRoute("/services/$service")({
  validateSearch: (search: Record<string, unknown>) => ({ range: parseGlyphsRange(search.range) }),
  loaderDeps: ({ search }) => ({ range: search.range }),
  loader: async ({ params, deps }) => {
    const service = services.find(({ id }) => id === params.service);
    if (!service) {
      throw notFound();
    }
    return {
      ...(await getServiceData({ data: { service: service.id, range: deps.range } })),
      service,
      range: deps.range,
    };
  },
  component: ServicePage,
});

function ServicePage() {
  const { access, report, service, range } = Route.useLoaderData();
  if (access === "admin" || access === "viewer") {
    return (
      <ConsoleShell role={access}>
        <ServiceDashboard service={service} report={report} range={range} />
      </ConsoleShell>
    );
  }
  return <AuthScreen enroll={access === "enroll"} />;
}
