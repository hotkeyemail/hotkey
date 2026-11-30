import { createFileRoute, notFound } from "@tanstack/react-router";
import { createServerFn } from "@tanstack/react-start";
import { getRequestHeaders, setResponseHeader } from "@tanstack/react-start/server";
import { getConsoleAuth } from "../auth/auth.server";
import { AuthScreen } from "../auth/auth-screen";
import { ConsoleShell } from "../console-shell";
import { readGlyphsMetrics } from "../glyphs.server";
import { ServiceDashboard, services } from "../service-dashboard";

const getServiceData = createServerFn({ method: "GET" })
  .validator((id: unknown) => id === "glyphs")
  .handler(async ({ data }) => {
    setResponseHeader("Cache-Control", "no-store");
    const access = await getConsoleAuth().getAccess(new Headers(getRequestHeaders()));
    const metrics =
      data && (access === "admin" || access === "viewer") ? await readGlyphsMetrics() : null;
    return { access, metrics };
  });

export const Route = createFileRoute("/services/$service")({
  loader: async ({ params }) => {
    const service = services.find(({ id }) => id === params.service);
    if (!service) {
      throw notFound();
    }
    return { ...(await getServiceData({ data: service.id })), service };
  },
  component: ServicePage,
});

function ServicePage() {
  const { access, metrics, service } = Route.useLoaderData();
  if (access === "admin" || access === "viewer") {
    return (
      <ConsoleShell role={access}>
        <ServiceDashboard service={service} metrics={metrics} />
      </ConsoleShell>
    );
  }
  return <AuthScreen enroll={access === "enroll"} />;
}
