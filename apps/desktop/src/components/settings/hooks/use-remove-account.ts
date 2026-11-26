import { useMutation, useQueryClient } from "@tanstack/react-query";
import { removeAccountMutation } from "../../../lib/account-removal";

/** Permanently removes the account. Callers must have shown `describeLoss` first. */
export function useRemoveAccount() {
  const queryClient = useQueryClient();
  return useMutation(removeAccountMutation(queryClient));
}
