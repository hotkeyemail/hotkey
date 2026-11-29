import { useMutation, useQueryClient } from "@tanstack/react-query";
import { describePreferencesError } from "../../../lib/error";
import { commands } from "../../../lib/tauri/generated/bindings";
import { readCommand } from "../../../lib/tauri/result";

/** Runs the mail check on the local model and reads the status again when it ends. */
export function useCheckAiModel() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: () => readCommand(commands.checkAiModel(), describePreferencesError),
    onSettled: () => queryClient.invalidateQueries({ queryKey: ["ai-status"] }),
  });
}
