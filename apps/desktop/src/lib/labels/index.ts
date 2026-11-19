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
 * Creating, renaming and deleting an account's labels. Rust asks the provider first and
 * changes its own mailbox list only when the provider agrees, so a failure leaves
 * everything as it was and the label list is simply read again afterwards.
 */

/** The longest label name Rust accepts, shown to the person as a field limit. */
export const MAX_LABEL_NAME_LENGTH = 225;

function refreshAccount(queryClient: QueryClient, accountId: number) {
  // After a failure too: the transport may have failed after Rust finished.
  return queryClient.invalidateQueries({ queryKey: mailKeys.account(accountId) });
}

type CreateLabelRequest = { accountId: number; name: string };
type RenameLabelRequest = { accountId: number; mailboxId: number; name: string };
type DeleteLabelRequest = { accountId: number; mailboxId: number };

/** Creates a label and resolves to its mailbox ID. */
export function createLabelMutation(
  queryClient: QueryClient,
): MutationOptions<number, Error, CreateLabelRequest> {
  return {
    mutationFn: (request) => readCommand(commands.createLabel(request), describeCommandError),
    onSettled: (_id, _error, { accountId }) => refreshAccount(queryClient, accountId),
  };
}

export function renameLabelMutation(
  queryClient: QueryClient,
): MutationOptions<null, Error, RenameLabelRequest> {
  return {
    mutationFn: (request) => readCommand(commands.renameLabel(request), describeCommandError),
    onSettled: (_result, _error, { accountId }) => refreshAccount(queryClient, accountId),
  };
}

/** Deleting a label never deletes mail: its messages only lose the label. */
export function deleteLabelMutation(
  queryClient: QueryClient,
): MutationOptions<null, Error, DeleteLabelRequest> {
  return {
    mutationFn: ({ accountId, mailboxId }) =>
      readCommand(commands.deleteLabel(accountId, mailboxId), describeCommandError),
    onSettled: (_result, _error, { accountId }) => refreshAccount(queryClient, accountId),
  };
}

export function useCreateLabel() {
  const queryClient = useQueryClient();
  return useMutation(createLabelMutation(queryClient));
}

export function useRenameLabel() {
  const queryClient = useQueryClient();
  return useMutation(renameLabelMutation(queryClient));
}

export function useDeleteLabel() {
  const queryClient = useQueryClient();
  return useMutation(deleteLabelMutation(queryClient));
}
