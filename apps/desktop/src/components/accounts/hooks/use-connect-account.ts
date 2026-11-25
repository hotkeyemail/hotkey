import { useMutation, useQueryClient } from "@tanstack/react-query";
import { connectAccountMutation } from "../../../lib/mail";

export function useConnectAccount() {
  const queryClient = useQueryClient();
  return useMutation(connectAccountMutation(queryClient));
}
