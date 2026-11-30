import { createFileRoute, notFound } from "@tanstack/react-router";
import { createServerFn } from "@tanstack/react-start";
import { getRequestHeaders, setResponseHeader } from "@tanstack/react-start/server";
import { getConsoleAuth } from "../auth/auth.server";
import { AuthScreen } from "../auth/auth-screen";
import { ConsoleShell } from "../console-shell";
import { ServiceMockup, services } from "../service-mockups";

const getAccess = createServerFn({ method: "GET" }).handler(() => {
  setResponseHeader("Cache-Control", "no-store");
  return getConsoleAuth().getAccess(new Headers(getRequestHeaders()));
});

export const Route = createFileRoute("/services/$service")({
  loader: async ({ params }) => {
    const service = services.find(({ id }) => id === params.service);
    if (!service) {
      throw notFound();
    }
    return { access: await getAccess(), service };
  },
  component: ServicePage,
});

function ServicePage() {
  const { access, service } = Route.useLoaderData();
  if (access === "admin" || access === "viewer") {
    return (
      <ConsoleShell role={access}>
        <ServiceMockup service={service} />
      </ConsoleShell>
    );
  }
  return <AuthScreen enroll={access === "enroll"} />;
}
