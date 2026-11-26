import { useMutation, useQueryClient } from "@tanstack/react-query";
import { organizeThreadsMutation } from "../../../lib/conversations";

export function useOrganizeThreads() {
  const queryClient = useQueryClient();
  return useMutation(organizeThreadsMutation(queryClient));
}
