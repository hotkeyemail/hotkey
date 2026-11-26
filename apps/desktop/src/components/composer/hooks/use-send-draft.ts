import { useMutation, useQueryClient } from "@tanstack/react-query";
import { sendDraftMutation } from "../../../lib/outgoing";

export function useSendDraft() {
  const queryClient = useQueryClient();
  return useMutation(sendDraftMutation(queryClient));
}
