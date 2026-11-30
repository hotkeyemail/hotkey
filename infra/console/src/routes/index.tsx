import { createFileRoute } from "@tanstack/react-router";
import { createServerFn } from "@tanstack/react-start";
import { getRequestHeaders, setResponseHeader } from "@tanstack/react-start/server";
import { getConsoleAuth } from "../auth/auth.server";
import { AuthScreen } from "../auth/auth-screen";
import { ConsoleShell, MetricsOverview } from "../console-shell";
import { readGlyphsPresence } from "../glyphs.server";
import { readMetrics } from "../metrics.server";
import { defaultMetricsStore } from "../metrics-store.server";

const getAccess = createServerFn({ method: "GET" }).handler(async () => {
  setResponseHeader("Cache-Control", "no-store");
  const access = await getConsoleAuth().getAccess(new Headers(getRequestHeaders()));
  if (access === "admin" || access === "viewer") {
    const glyphs = await readGlyphsPresence(defaultMetricsStore()).catch(() => null);
    return { access, metrics: await readMetrics(), glyphs };
  }
  return { access };
});

export const Route = createFileRoute("/")({
  loader: () => getAccess(),
  component: Console,
});

function Console() {
  const data = Route.useLoaderData();
  const { access } = data;
  if (access === "admin" || access === "viewer") {
    return (
      <ConsoleShell role={access}>
        <MetricsOverview metrics={data.metrics} glyphs={data.glyphs} />
      </ConsoleShell>
    );
  }
  return <AuthScreen enroll={access === "enroll"} />;
}
