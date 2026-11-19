import { useEffect, useRef } from "react";
import { useOrganizeMessage } from "../../lib/mail";
import type { Message } from "../../lib/tauri/generated/bindings";

/**
 * How long a message stays selected before it counts as opened. Moving through the
 * list with the keyboard selects every message in passing; without a delay each one
 * would be marked read.
 */
const OPEN_DELAY_MS = 1000;

/**
 * Marks the selected message read once it has stayed open for [`OPEN_DELAY_MS`].
 *
 * Each message is marked at most once while the list is mounted, so marking one unread
 * again by hand sticks. The change goes through the ordinary organizing path (recorded
 * locally, synced later) but shows no undo notice: reading is not an action the person
 * took. A failure is ignored, because the message simply stays unread and the change
 * appears under Mail changes if it was recorded and then rejected.
 */
export function useMarkReadOnOpen(
  accountId: number,
  message: Message | undefined,
  canOrganize: boolean,
): void {
  const { mutate: organize } = useOrganizeMessage();
  const alreadyMarked = useRef(new Set<number>());
  const messageId = message?.id;
  const unread = message?.unread ?? false;

  useEffect(() => {
    if (!canOrganize || messageId === undefined || !unread) {
      return;
    }
    if (alreadyMarked.current.has(messageId)) {
      return;
    }
    const timer = setTimeout(() => {
      alreadyMarked.current.add(messageId);
      organize({ accountId, messageId, change: { kind: "setUnread", unread: false } });
    }, OPEN_DELAY_MS);
    return () => clearTimeout(timer);
  }, [accountId, canOrganize, messageId, organize, unread]);
}
