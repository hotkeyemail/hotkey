import { createFileRoute } from "@tanstack/react-router";
import { getConsoleAuth } from "../auth/auth.server";

export const Route = createFileRoute("/api/auth/$")({
  server: {
    handlers: {
      POST: ({ request }) => getConsoleAuth().handle(request),
    },
  },
});
