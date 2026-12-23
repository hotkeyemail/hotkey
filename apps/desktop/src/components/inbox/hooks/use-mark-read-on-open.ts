import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { type ListEntry, markOpenedReadMutation } from "../../../lib/conversations";
import { createReadOnOpen } from "../helpers/read-on-open";

function afterDelay(delay: number, callback: () => void): () => void {
  const timer = setTimeout(callback, delay);
  return () => clearTimeout(timer);
}

/**
 * Marks the selected conversation read once it has stayed open for a moment.
 *
 * Each conversation is marked at most once while the list is mounted, so marking one unread
 * again by hand sticks. The change goes through the ordinary organizing path (recorded
 * locally, synced later) but shows no undo notice: reading is not an action the person
 * took. A failure is ignored, because the conversation simply stays unread and the change
 * is reported by the attention indicator if it was recorded and then rejected.
 */
export function useMarkReadOnOpen(
  entry: ListEntry | undefined,
  canOrganize: boolean,
): { keepUnread: (key: string) => void } {
  const queryClient = useQueryClient();
  const { mutate: organize } = useMutation(markOpenedReadMutation(queryClient));
  const [readOnOpen] = useState(() => createReadOnOpen(afterDelay));
  const key = entry?.key;
  const accountId = entry?.accountId;
  const threadId = entry?.message.threadId;
  const unread = (entry?.unreadCount ?? 0) > 0;

  useEffect(() => {
    if (
      !canOrganize ||
      key === undefined ||
      accountId === undefined ||
      threadId === undefined ||
      !unread
    ) {
      return;
    }
    return readOnOpen.open(key, () =>
      organize({ accountId, threadId, change: { kind: "setUnread", unread: false } }),
    );
  }, [accountId, canOrganize, key, organize, readOnOpen, threadId, unread]);
  return { keepUnread: readOnOpen.keepUnread };
}
