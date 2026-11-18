import { queryOptions, useQuery } from "@tanstack/react-query";
import { describeTransportError } from "../error";
import { commands } from "../tauri/generated/bindings";

export const developerToolsAvailableQuery = queryOptions({
  queryKey: ["developer-tools", "available"],
  queryFn: () => commands.developerToolsAvailable(),
  // A property of the native build; it cannot change while the app runs.
  staleTime: Number.POSITIVE_INFINITY,
});

/** Why the developer tools command cannot run, or undefined when it can. */
export function useDeveloperToolsUnavailableReason(): string | undefined {
  const query = useQuery(developerToolsAvailableQuery);
  if (query.isPending) {
    return "Checking developer tools availability…";
  }
  if (query.isError) {
    // The raw rejection may contain diagnostics; never display it.
    return describeTransportError();
  }
  if (!query.data) {
    return "Developer tools require a debug build.";
  }
  return undefined;
}
