import type { OutgoingMessage } from "../tauri/generated/bindings";
import { appToasts } from "../toasts";

export type QueuedSend = {
  accountId: number;
  queued: OutgoingMessage;
  /** Its toast takes the place of the last replacing send's, instead of joining it. */
  replacesEarlier: boolean;
};

export type SendHandoff = {
  /** Shows a queued message's delivery and its Undo. */
  show: (send: QueuedSend) => void;
  /** A queued message became a draft again: closes the last replacing send's toast. */
  takenBack: () => void;
};

export function createSendHandoff(toasts: Pick<typeof appToasts, "add" | "close">): SendHandoff {
  let lastReplacing: string | null = null;

  function closeLastReplacing() {
    if (lastReplacing !== null) {
      toasts.close(lastReplacing);
      lastReplacing = null;
    }
  }

  return {
    show({ accountId, queued, replacesEarlier }) {
      if (replacesEarlier) {
        closeLastReplacing();
      }
      const toast = toasts.add({
        id: `send-${accountId}-${queued.id}`,
        timeout: 0,
        data: { send: { accountId, queued } },
      });
      if (replacesEarlier) {
        lastReplacing = toast;
      }
    },
    takenBack: closeLastReplacing,
  };
}

/** The one handoff every queued message goes through, whichever screen queued it. */
export const sendHandoff: SendHandoff = createSendHandoff(appToasts);
