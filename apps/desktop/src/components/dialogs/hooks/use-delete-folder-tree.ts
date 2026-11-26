import { useMutation, useQueryClient } from "@tanstack/react-query";
import { deleteFolderTreeMutation } from "../../../lib/folder-actions";

export function useDeleteFolderTree() {
  return useMutation(deleteFolderTreeMutation(useQueryClient()));
}
