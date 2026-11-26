import { useQuery } from "@tanstack/react-query";
import { messageAttachmentsQuery } from "../../../lib/attachments";

/** The attachments of an open message; waits until `enabled` (its body has downloaded). */
export function useMessageAttachments(accountId: number, messageId: number, enabled: boolean) {
  return useQuery({ ...messageAttachmentsQuery(accountId, messageId), enabled });
}
