import { useQuery } from "@tanstack/react-query";
import { requestMessageBodyQuery } from "../../../lib/mail";

export function useRequestMessageBody(accountId: number, messageId: number, missing: boolean) {
  return useQuery({ ...requestMessageBodyQuery(accountId, messageId), enabled: missing });
}
