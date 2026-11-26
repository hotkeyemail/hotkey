import { useMutation, useQueryClient } from "@tanstack/react-query";
import { accountIconSaveKey, setAccountAppearanceMutation } from "../../../lib/account-profile";

export function useSaveAccountIcon() {
  return useMutation({
    ...setAccountAppearanceMutation(useQueryClient()),
    mutationKey: accountIconSaveKey,
  });
}
