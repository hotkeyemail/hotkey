import { createFileRoute, notFound } from "@tanstack/react-router";
import { createServerFn } from "@tanstack/react-start";
import { IncidentPage } from "../components/status-page/incident-page";

const getIncident = createServerFn({ method: "GET" })
  .validator((id: number) => id)
  .handler(async ({ data }) => {
    const { loadIncident } = await import("../status/snapshot.server");
    return loadIncident(data);
  });

export const Route = createFileRoute("/incidents/$id")({
  loader: async ({ params }) => {
    const id = Number(params.id);
    const detail = Number.isInteger(id) && id > 0 ? await getIncident({ data: id }) : null;
    if (detail === null) {
      throw notFound();
    }
    return detail;
  },
  component: Incident,
});

function Incident() {
  return <IncidentPage detail={Route.useLoaderData()} theme={Route.useRouteContext().theme} />;
}
