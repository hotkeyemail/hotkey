import { useMutation, useQueryClient } from "@tanstack/react-query";
import { saveShortcutsMutation } from "../../../lib/shortcuts/storage";

export function useSaveShortcuts() {
  const queryClient = useQueryClient();
  return useMutation(saveShortcutsMutation(queryClient));
}
