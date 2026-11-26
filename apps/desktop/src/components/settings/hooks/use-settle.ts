import { useMutation, useQueryClient } from "@tanstack/react-query";
import { settleMutation } from "../../../lib/outgoing";

export function useSettle() {
  const queryClient = useQueryClient();
  return useMutation(settleMutation(queryClient));
}
