import { useQuery } from "@tanstack/react-query";
import { accountStatusQuery } from "../../../lib/mail";

export function useAccountStatus() {
  return useQuery(accountStatusQuery);
}
