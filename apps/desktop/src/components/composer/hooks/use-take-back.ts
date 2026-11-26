import { useMutation, useQueryClient } from "@tanstack/react-query";
import { takeBackMutation } from "../../../lib/outgoing";

export function useTakeBack() {
  const queryClient = useQueryClient();
  return useMutation(takeBackMutation(queryClient));
}
