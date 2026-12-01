import { useQuery } from "@tanstack/react-query";
import { describeDeveloperError } from "../../../lib/error";
import { commands } from "../../../lib/tauri/generated/bindings";
import { readCommand } from "../../../lib/tauri/result";

const REFRESH_MS = 2_000;

export function useAiRuns() {
  return useQuery({
    queryKey: ["developer", "ai-runs"],
    queryFn: () => readCommand(commands.aiRuns(), describeDeveloperError),
    refetchInterval: REFRESH_MS,
  });
}
