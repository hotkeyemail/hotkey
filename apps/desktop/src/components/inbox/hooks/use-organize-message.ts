import { useMutation, useQueryClient } from "@tanstack/react-query";
import { organizeMessageMutation } from "../../../lib/mail";

/** Archive, trash, read, star and label changes, recorded by Rust before they resolve. */
export function useOrganizeMessage() {
  const queryClient = useQueryClient();
  return useMutation(organizeMessageMutation(queryClient));
}
