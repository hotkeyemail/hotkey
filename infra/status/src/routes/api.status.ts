import { createFileRoute } from "@tanstack/react-router";

export const Route = createFileRoute("/api/status")({
  server: {
    handlers: {
      GET: async () => {
        const { loadSnapshot, SNAPSHOT_TTL_SECONDS } = await import("../status/snapshot.server");
        return Response.json(await loadSnapshot(), {
          headers: { "Cache-Control": `public, max-age=${SNAPSHOT_TTL_SECONDS}` },
        });
      },
    },
  },
});
