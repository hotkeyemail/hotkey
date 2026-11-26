import { useMutation, useQueryClient } from "@tanstack/react-query";
import { organizeThreadMutation } from "../../../lib/conversations";

/** Archive, trash, read, star and label changes applied to a whole conversation. */
export function useOrganizeThread() {
  const queryClient = useQueryClient();
  return useMutation(organizeThreadMutation(queryClient));
}
