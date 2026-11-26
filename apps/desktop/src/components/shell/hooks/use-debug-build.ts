import { useQuery } from "@tanstack/react-query";
import { appInfoQuery } from "../../../lib/preferences";

/** Whether developer surfaces (metrics, sync inspector, devtools) may be shown. */
export function useDebugBuild(): boolean {
  const info = useQuery(appInfoQuery);
  return info.data?.debugBuild ?? false;
}
