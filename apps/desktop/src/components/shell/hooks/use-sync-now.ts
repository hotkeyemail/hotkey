import { useMutation, useQueryClient } from "@tanstack/react-query";
import { describeCommandError } from "../../../lib/error";
import { invalidateSyncSnapshots } from "../../../lib/sync";
import { commands } from "../../../lib/tauri/generated/bindings";
import { readCommand } from "../../../lib/tauri/result";

/** Asks Rust's worker to check for mail now. It answers once the request is recorded. */
export function useSyncNow() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (accountId: number) =>
      readCommand(commands.syncAccountNow(accountId), describeCommandError),
    onSettled: () => invalidateSyncSnapshots(queryClient),
  });
}
