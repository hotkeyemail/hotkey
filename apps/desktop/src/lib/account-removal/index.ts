import {
  type MutationOptions,
  type QueryClient,
  useMutation,
  useQueryClient,
} from "@tanstack/react-query";
import { describeAccountError, describeCommandError } from "../error";
import { mailKeys } from "../mail";
import { commands, type RemoteRevocation, type UnsentWork } from "../tauri/generated/bindings";
import { readCommand } from "../tauri/result";

/**
 * Disconnecting and removing an account, and the disclosure that comes first.
 *
 * Rust decides what is lost; this module reads Rust's counts for the confirmation and says
 * what happened afterwards. It never decides on its own that nothing is at stake.
 */

/**
 * Reads what removing the account would destroy. Always fresh: the counts must describe the
 * moment of confirmation, not an earlier snapshot.
 */
export function readUnsentWork(accountId: number): Promise<UnsentWork> {
  return readCommand(commands.unsentWork(accountId), describeCommandError);
}

export function hasUnsentWork(work: UnsentWork): boolean {
  return work.pendingOperations + work.unsentMessages + work.unsyncedDrafts > 0;
}

function plural(count: number, one: string, many: string): string {
  return count === 1 ? `1 ${one}` : `${count} ${many}`;
}

/** Each kind of lost work with its count, nothing for kinds that have none. */
export function describeLoss(work: UnsentWork): string[] {
  const lines: string[] = [];
  if (work.unsentMessages > 0) {
    lines.push(`${plural(work.unsentMessages, "message", "messages")} that have not been sent`);
  }
  if (work.unsyncedDrafts > 0) {
    lines.push(
      `${plural(work.unsyncedDrafts, "draft", "drafts")} that ${work.unsyncedDrafts === 1 ? "exists" : "exist"} only on this device`,
    );
  }
  if (work.pendingOperations > 0) {
    lines.push(
      `${plural(work.pendingOperations, "mail change", "mail changes")} that Gmail has not confirmed`,
    );
  }
  return lines;
}

/** What Google said about revoking access, in words for the result of a disconnect or removal. */
export function describeRevocation(revocation: RemoteRevocation): string | null {
  switch (revocation) {
    case "revoked":
      return "Hotkey's access to your Google account was revoked.";
    case "failed":
      return "Hotkey could not reach Google to revoke its access. You can remove it at myaccount.google.com/permissions.";
    case "notNeeded":
      return null;
  }
}

async function reloadAccounts(queryClient: QueryClient): Promise<void> {
  await Promise.all([
    queryClient.invalidateQueries({ queryKey: mailKeys.accounts }),
    queryClient.invalidateQueries({ queryKey: mailKeys.accountStatus }),
    queryClient.invalidateQueries({ queryKey: mailKeys.attention }),
  ]);
}

export function removeAccountMutation(
  queryClient: QueryClient,
): MutationOptions<RemoteRevocation, Error, number> {
  return {
    mutationFn: (accountId) => readCommand(commands.removeAccount(accountId), describeAccountError),
    // Rust deleted the account's mail: its cached pages, drafts and queues must not linger.
    onSuccess: (_revocation, accountId) => {
      queryClient.removeQueries({ queryKey: mailKeys.account(accountId) });
    },
    // Also after a failure: Rust may have removed the account before the transport failed.
    onSettled: () => reloadAccounts(queryClient),
  };
}

/** Permanently removes the account. Callers must have shown `describeLoss` first. */
export function useRemoveAccount() {
  const queryClient = useQueryClient();
  return useMutation(removeAccountMutation(queryClient));
}
