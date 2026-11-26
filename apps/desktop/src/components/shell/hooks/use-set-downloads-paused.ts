import { useMutation, useQueryClient } from "@tanstack/react-query";
import { describeCommandError } from "../../../lib/error";
import { invalidateSyncSnapshots } from "../../../lib/sync";
import { commands } from "../../../lib/tauri/generated/bindings";
import { readCommand } from "../../../lib/tauri/result";

export function useSetDownloadsPaused() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ accountId, paused }: { accountId: number; paused: boolean }) =>
      readCommand(commands.setDownloadsPaused(accountId, paused), describeCommandError),
    onSettled: () => invalidateSyncSnapshots(queryClient),
  });
}
