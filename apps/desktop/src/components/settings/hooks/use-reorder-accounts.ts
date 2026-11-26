import { useMutation, useQueryClient } from "@tanstack/react-query";
import { inOrder } from "../../../lib/account-profile";
import { describeAccountError } from "../../../lib/error";
import { mailKeys } from "../../../lib/mail";
import { type AccountStatus, commands } from "../../../lib/tauri/generated/bindings";
import { readCommand } from "../../../lib/tauri/result";

/** Stores the order of the accounts, first first. A refusal puts the stored order back. */
export function useReorderAccounts() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (order: number[]) =>
      readCommand(commands.reorderAccounts(order), describeAccountError),
    onMutate: (order) => {
      const acknowledged = queryClient
        .getQueryData<{ accounts: AccountStatus[] }>(mailKeys.accountStatus)
        ?.accounts.map((item) => item.id);
      queryClient.setQueryData<{ accounts: AccountStatus[] }>(mailKeys.accountStatus, (current) =>
        current ? { ...current, accounts: inOrder(current.accounts, order) } : current,
      );
      return { acknowledged };
    },
    // Puts the order Rust has back at once, keeping any fresher status the cache holds.
    onError: (_error, _order, context) => {
      const acknowledged = context?.acknowledged;
      if (acknowledged) {
        queryClient.setQueryData<{ accounts: AccountStatus[] }>(
          mailKeys.accountStatus,
          (current) =>
            current ? { ...current, accounts: inOrder(current.accounts, acknowledged) } : current,
        );
      }
    },
    onSettled: () => queryClient.invalidateQueries({ queryKey: mailKeys.accountStatus }),
  });
}
