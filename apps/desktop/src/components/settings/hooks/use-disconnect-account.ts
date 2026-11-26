import { useMutation, useQueryClient } from "@tanstack/react-query";
import { describeAccountError } from "../../../lib/error";
import { mailKeys } from "../../../lib/mail";
import { commands } from "../../../lib/tauri/generated/bindings";
import { readCommand } from "../../../lib/tauri/result";

export function useDisconnectAccount() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (accountId: number) =>
      readCommand(commands.disconnectAccount(accountId), describeAccountError),
    onSettled: () => queryClient.invalidateQueries({ queryKey: mailKeys.accountStatus }),
  });
}
