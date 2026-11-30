import { createFileRoute } from "@tanstack/react-router";
import { createServerFn } from "@tanstack/react-start";
import { getRequestHeaders, setResponseHeader } from "@tanstack/react-start/server";
import { getConsoleAuth } from "../auth/auth.server";
import { AuthScreen } from "../auth/auth-screen";
import { ConsoleShell, MetricsOverview } from "../console-shell";
import { readMetrics } from "../metrics.server";

const getAccess = createServerFn({ method: "GET" }).handler(async () => {
  setResponseHeader("Cache-Control", "no-store");
  const access = await getConsoleAuth().getAccess(new Headers(getRequestHeaders()));
  if (access === "admin" || access === "viewer") {
    return { access, metrics: await readMetrics() };
  }
  return { access };
});

export const Route = createFileRoute("/")({
  loader: () => getAccess(),
  component: Console,
});

function Console() {
  const { access, metrics } = Route.useLoaderData();
  if (access === "admin" || access === "viewer") {
    return (
      <ConsoleShell role={access}>
        <MetricsOverview metrics={metrics} />
      </ConsoleShell>
    );
  }
  return <AuthScreen enroll={access === "enroll"} />;
}
