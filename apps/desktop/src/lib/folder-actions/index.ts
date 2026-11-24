import {
  type MutationOptions,
  type QueryClient,
  useMutation,
  useQueryClient,
} from "@tanstack/react-query";
import { DesktopRequestError, describeCommandError, describeError } from "../error";
import { type FolderNode, folderAndDescendants, hasBracketSegment } from "../folders";
import { mailKeys } from "../mail";
import { type AccountStatus, commands } from "../tauri/generated/bindings";
import { readCommand } from "../tauri/result";

/**
 * Creating, renaming and deleting an account's folders. Rust asks the provider first and
 * changes its own mailbox list only when the provider agrees, so a failure leaves
 * everything as it was and the folder list is simply read again afterwards. Whatever the
 * provider calls a folder (a Gmail label, an IMAP folder), the interface only sees folders.
 */

/** The longest folder name Rust accepts, shown to the person as a field limit. */
export const MAX_FOLDER_NAME_LENGTH = 225;

/**
 * Why a folder name cannot be used, if it cannot. A bracketed part such as `[2026]` is a tool's
 * namespace, which the sidebar and the folder picker do not list, so such a folder would vanish.
 */
export function folderNameProblem(name: string): string | undefined {
  return hasBracketSegment(name.trim())
    ? "Folder names can’t include a part in square brackets, such as [2026]."
    : undefined;
}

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
    mutationFn: (request) => readCommand(commands.createFolder(request), describeCommandError),
    onSettled: (_id, _error, { accountId }) => refreshAccount(queryClient, accountId),
  };
}

export function renameFolderMutation(
  queryClient: QueryClient,
): MutationOptions<null, Error, RenameFolderRequest> {
  return {
    mutationFn: (request) => readCommand(commands.renameFolder(request), describeCommandError),
    onSettled: (_result, _error, { accountId }) => refreshAccount(queryClient, accountId),
  };
}

/** Deleting a folder never deletes mail. */
export function deleteFolderMutation(
  queryClient: QueryClient,
): MutationOptions<null, Error, DeleteFolderRequest> {
  return {
    mutationFn: ({ accountId, mailboxId }) =>
      readCommand(commands.deleteFolder(accountId, mailboxId), describeCommandError),
    onSettled: (_result, _error, { accountId }) => refreshAccount(queryClient, accountId),
  };
}

export function useCreateFolder() {
  const queryClient = useQueryClient();
  return useMutation(createFolderMutation(queryClient));
}

/** What a rename or delete changes: a folder of the tree and every folder below it. */
export type FolderChange = { mailboxId: number; name: string };

/**
 * The new full name of a folder and of each folder below it that has a mailbox, parents first.
 * Renaming `Clients` to `Customers` also renames `Clients/Acme`, so the tree stays together.
 * A folder that exists only as the parent of others has nothing to rename.
 */
export function renamedFolders(node: FolderNode, newName: string): FolderChange[] {
  const parent = node.path.includes("/") ? node.path.slice(0, node.path.lastIndexOf("/")) : "";
  const renamedPath = parent === "" ? newName : `${parent}/${newName}`;
  return folderAndDescendants(node).flatMap((folder) =>
    folder.mailbox
      ? [
          {
            mailboxId: folder.mailbox.id,
            name: renamedPath + folder.path.slice(node.path.length),
          },
        ]
      : [],
  );
}

/** The mailboxes to delete for a folder and everything below it, deepest first. */
export function deletionOrder(node: FolderNode): number[] {
  return folderAndDescendants(node)
    .filter((folder) => folder.mailbox !== null)
    .sort((first, second) => second.path.split("/").length - first.path.split("/").length)
    .map((folder) => (folder.mailbox as { id: number }).id);
}

/** Why folders of an account cannot be changed right now, or `undefined` when they can. */
export function folderManagementUnavailable(
  accountName: string,
  canOrganize: boolean,
  status: AccountStatus | undefined,
): string | undefined {
  if (!canOrganize) {
    return `${accountName} cannot change folders.`;
  }
  if (!status || status.authentication === "disconnected") {
    return `Connect ${accountName} to manage its folders.`;
  }
  if (status.authentication !== "authenticated") {
    return `Reconnect ${accountName} to manage its folders.`;
  }
  if (status.connection === "offline") {
    return `${accountName} is offline. Folders can be changed once it is back.`;
  }
  return undefined;
}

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

export type DeleteFolderTreeRequest = { accountId: number; mailboxIds: number[] };

/** Deletes deepest first. A mailbox already deleted by an earlier attempt is complete. */
export function deleteFolderTreeMutation(
  queryClient: QueryClient,
): MutationOptions<void, Error, DeleteFolderTreeRequest> {
  return {
    mutationFn: async ({ accountId, mailboxIds }) => {
      for (const mailboxId of mailboxIds) {
        try {
          await readCommand(commands.deleteFolder(accountId, mailboxId), describeCommandError);
        } catch (error) {
          if (!(error instanceof DesktopRequestError && error.kind === "mailboxNotFound")) {
            throw error;
          }
        }
      }
    },
    onSettled: (_result, _error, { accountId }) => refreshAccount(queryClient, accountId),
  };
}

export function useDeleteFolderTree() {
  return useMutation(deleteFolderTreeMutation(useQueryClient()));
}

export type FolderChoice = { id: number; name: string };
export type FolderCreation = { folder: FolderChoice | null; error: string | null };

/** Retains a created folder for retry if the subsequent conversation move is refused. */
export async function createAndMoveFolder(
  name: string,
  create: (name: string) => Promise<number>,
  move: (folder: FolderChoice) => Promise<boolean>,
): Promise<FolderCreation> {
  let folder: FolderChoice;
  try {
    folder = { id: await create(name), name: name.trim() };
  } catch (error) {
    return { folder: null, error: describeError(error) };
  }
  try {
    if (await move(folder)) {
      return { folder, error: null };
    }
  } catch {
    // The folder was acknowledged even if the move's transport result is unavailable.
  }
  return {
    folder,
    error: `Created ${folder.name}, but the conversation could not be moved. Select the folder to try again.`,
  };
}
