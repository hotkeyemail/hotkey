import { useMutation, useQueryClient } from "@tanstack/react-query";
import { discardDraftMutation } from "../../../lib/drafts";

export function useDiscardDraft() {
  const queryClient = useQueryClient();
  return useMutation(discardDraftMutation(queryClient));
}
