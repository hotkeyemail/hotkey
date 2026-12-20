import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useRouter } from "@tanstack/react-router";
import { removeAccountMutation } from "../../../lib/account-removal";

/** Permanently removes the account. Callers must have shown `describeLoss` first. */
export function useRemoveAccount() {
  const queryClient = useQueryClient();
  const router = useRouter();
  const removal = removeAccountMutation(queryClient);
  return useMutation({
    ...removal,
    onSettled: async (...settled) => {
      await removal.onSettled?.(...settled);
      // The account's card is gone by now. Loading the route again drops the account, and the
      // mailbox or folder in it, from the address.
      void router.invalidate();
    },
  });
}
