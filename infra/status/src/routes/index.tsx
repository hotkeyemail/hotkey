import { createFileRoute } from "@tanstack/react-router";
import { createServerFn } from "@tanstack/react-start";
import { StatusPage } from "../components/status-page";

const getSnapshot = createServerFn({ method: "GET" }).handler(async () => {
  const { loadSnapshot } = await import("../status/snapshot.server");
  return loadSnapshot();
});

export const Route = createFileRoute("/")({
  loader: () => getSnapshot(),
  component: Home,
});

function Home() {
  const theme = Route.useRouteContext().theme;
  return <StatusPage snapshot={Route.useLoaderData()} theme={theme} />;
}
