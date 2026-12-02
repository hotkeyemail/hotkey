import { useMutation } from "@tanstack/react-query";
import { describeDeveloperError } from "../../../lib/error";
import { commands } from "../../../lib/tauri/generated/bindings";
import { readCommand } from "../../../lib/tauri/result";

export function useExportAiRuns() {
  return useMutation({
    mutationFn: () => readCommand(commands.exportAiRuns(), describeDeveloperError),
  });
}
