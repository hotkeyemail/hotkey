import { useMutation, useQueryClient } from "@tanstack/react-query";
import { setAccountAppearanceMutation } from "../../../lib/account-profile";

export function useSetAccountAppearance() {
  return useMutation(setAccountAppearanceMutation(useQueryClient()));
}
