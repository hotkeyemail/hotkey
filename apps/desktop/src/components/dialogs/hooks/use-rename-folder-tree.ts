import { useMutation, useQueryClient } from "@tanstack/react-query";
import { describeCommandError } from "../../../lib/error";
import { type FolderChange, refreshAccount } from "../../../lib/folder-actions";
import { commands } from "../../../lib/tauri/generated/bindings";
import { readCommand } from "../../../lib/tauri/result";

/**
 * Renames a folder and the folders below it, one after another and parents first. If the
 * provider refuses one, the rest are not tried, and the list is read again to show what changed.
 */
export function useRenameFolderTree() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ accountId, changes }: { accountId: number; changes: FolderChange[] }) => {
      for (const change of changes) {
        await readCommand(
          commands.renameFolder({ accountId, mailboxId: change.mailboxId, name: change.name }),
          describeCommandError,
        );
      }
    },
    onSettled: (_result, _error, { accountId }) => refreshAccount(queryClient, accountId),
  });
}
