import { useMutation, useQueryClient } from "@tanstack/react-query";
import { savePreferencesMutation } from "../../../lib/preferences";

export function useSavePreferences() {
  const queryClient = useQueryClient();
  return useMutation(savePreferencesMutation(queryClient));
}
