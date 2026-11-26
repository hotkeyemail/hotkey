import { useMutation, useQueryClient } from "@tanstack/react-query";
import { createFolderMutation } from "../../../lib/folder-actions";

export function useCreateFolder() {
  const queryClient = useQueryClient();
  return useMutation(createFolderMutation(queryClient));
}
