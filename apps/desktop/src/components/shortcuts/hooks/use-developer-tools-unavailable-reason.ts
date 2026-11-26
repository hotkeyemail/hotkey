import { useQuery } from "@tanstack/react-query";
import { describeTransportError } from "../../../lib/error";
import { appInfoQuery } from "../../../lib/preferences";

/** Why the developer tools command cannot run, or undefined when it can. */
export function useDeveloperToolsUnavailableReason(): string | undefined {
  const query = useQuery(appInfoQuery);
  if (query.isPending) {
    return "Checking developer tools availability…";
  }
  if (query.isError) {
    // The raw rejection may contain diagnostics; never display it.
    return describeTransportError();
  }
  if (!query.data.debugBuild) {
    return "Developer tools require a debug build.";
  }
  return undefined;
}
