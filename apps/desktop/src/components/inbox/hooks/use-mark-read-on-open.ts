import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useRef } from "react";
import { type ListEntry, markOpenedReadMutation } from "../../../lib/conversations";

/**
 * How long a conversation stays selected before it counts as opened. Moving through the
 * list with the keyboard selects every conversation in passing; without a delay each one
 * would be marked read.
 */
const OPEN_DELAY_MS = 1000;

/**
 * Marks the selected conversation read once it has stayed open for [`OPEN_DELAY_MS`].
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
  const alreadyMarked = useRef(new Set<string>());
  const key = entry?.key;
  const accountId = entry?.accountId;
  const threadId = entry?.message.threadId;
  const unread = (entry?.unreadCount ?? 0) > 0;
  const keepUnread = useCallback((unreadKey: string) => {
    alreadyMarked.current.add(unreadKey);
  }, []);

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
    if (alreadyMarked.current.has(key)) {
      return;
    }
    const timer = setTimeout(() => {
      if (alreadyMarked.current.has(key)) {
        return;
      }
      alreadyMarked.current.add(key);
      organize({ accountId, threadId, change: { kind: "setUnread", unread: false } });
    }, OPEN_DELAY_MS);
    return () => clearTimeout(timer);
  }, [accountId, canOrganize, key, organize, threadId, unread]);
  return { keepUnread };
}
