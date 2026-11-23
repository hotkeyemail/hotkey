import {
  type MutationOptions,
  type QueryClient,
  useMutation,
  useQueryClient,
} from "@tanstack/react-query";
import { describeCommandError } from "../error";
import { mailKeys } from "../mail";
import { commands } from "../tauri/generated/bindings";
import { readCommand } from "../tauri/result";

/**
 * Creating, renaming and deleting an account's folders. Rust asks the provider first and
 * changes its own mailbox list only when the provider agrees, so a failure leaves
 * everything as it was and the folder list is simply read again afterwards. Whatever the
 * provider calls a folder (a Gmail label, an IMAP folder), the interface only sees folders.
 */

/** The longest folder name Rust accepts, shown to the person as a field limit. */
export const MAX_FOLDER_NAME_LENGTH = 225;

function refreshAccount(queryClient: QueryClient, accountId: number) {
  // After a failure too: the transport may have failed after Rust finished.
  return queryClient.invalidateQueries({ queryKey: mailKeys.account(accountId) });
}

type CreateFolderRequest = { accountId: number; name: string };
type RenameFolderRequest = { accountId: number; mailboxId: number; name: string };
type DeleteFolderRequest = { accountId: number; mailboxId: number };

/** Creates a folder and resolves to its mailbox ID. */
export function createFolderMutation(
  queryClient: QueryClient,
): MutationOptions<number, Error, CreateFolderRequest> {
  return {
    mutationFn: (request) => readCommand(commands.createLabel(request), describeCommandError),
    onSettled: (_id, _error, { accountId }) => refreshAccount(queryClient, accountId),
  };
}

export function renameFolderMutation(
  queryClient: QueryClient,
): MutationOptions<null, Error, RenameFolderRequest> {
  return {
    mutationFn: (request) => readCommand(commands.renameLabel(request), describeCommandError),
    onSettled: (_result, _error, { accountId }) => refreshAccount(queryClient, accountId),
  };
}

/** Deleting a folder never deletes mail. */
export function deleteFolderMutation(
  queryClient: QueryClient,
): MutationOptions<null, Error, DeleteFolderRequest> {
  return {
    mutationFn: ({ accountId, mailboxId }) =>
      readCommand(commands.deleteLabel(accountId, mailboxId), describeCommandError),
    onSettled: (_result, _error, { accountId }) => refreshAccount(queryClient, accountId),
  };
}

export function useCreateFolder() {
  const queryClient = useQueryClient();
  return useMutation(createFolderMutation(queryClient));
}

export function useRenameFolder() {
  const queryClient = useQueryClient();
  return useMutation(renameFolderMutation(queryClient));
}

export function useDeleteFolder() {
  const queryClient = useQueryClient();
  return useMutation(deleteFolderMutation(queryClient));
}
