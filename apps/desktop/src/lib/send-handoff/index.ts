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
  /** A queued message became a draft again: closes its toast, if still open, and no other. */
  takenBack: (accountId: number, outgoingId: string) => void;
};

export function createSendHandoff(toasts: Pick<typeof appToasts, "add" | "close">): SendHandoff {
  let lastReplacing: string | null = null;

  return {
    show({ accountId, queued, replacesEarlier }) {
      const id = toastId(accountId, queued.id);
      if (replacesEarlier) {
        if (lastReplacing !== null) {
          toasts.close(lastReplacing);
        }
        lastReplacing = id;
      }
      toasts.add({ id, timeout: 0, data: { send: { accountId, queued } } });
    },
    takenBack(accountId, outgoingId) {
      toasts.close(toastId(accountId, outgoingId));
    },
  };
}

/** Outgoing ids are only unique within their account. */
function toastId(accountId: number, outgoingId: string): string {
  return `send-${accountId}-${outgoingId}`;
}

/** The one handoff every queued message goes through, whichever screen queued it. */
export const sendHandoff: SendHandoff = createSendHandoff(appToasts);
