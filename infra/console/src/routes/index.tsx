import { createFileRoute } from "@tanstack/react-router";
import { createServerFn } from "@tanstack/react-start";
import { getRequestHeaders, setResponseHeader } from "@tanstack/react-start/server";
import { getConsoleAuth } from "../auth/auth.server";
import { AuthScreen } from "../auth/auth-screen";
import { ConsoleShell } from "../console-shell";

const getAccess = createServerFn({ method: "GET" }).handler(async () => {
  setResponseHeader("Cache-Control", "no-store");
  return getConsoleAuth().getAccess(new Headers(getRequestHeaders()));
});

export const Route = createFileRoute("/")({
  loader: () => getAccess(),
  component: Console,
});

function Console() {
  const access = Route.useLoaderData();
  if (access === "admin" || access === "viewer") {
    return <ConsoleShell role={access} />;
  }
  return <AuthScreen enroll={access === "enroll"} />;
}
