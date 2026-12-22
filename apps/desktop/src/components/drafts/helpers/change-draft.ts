import { describeError } from "../../../lib/error";
import { describeOutgoingError } from "../../../lib/outgoing";
import type { SendHandoff } from "../../../lib/send-handoff";
import type { OutgoingMessage } from "../../../lib/tauri/generated/bindings";
import { type ComposerControls, MESSAGE_HANDLED_MESSAGE } from "../../composer/context";

export type StoredDraft = { accountId: number; draftId: string };

export type ChangeDraftPorts = {
  composer: Pick<ComposerControls, "draftStanding" | "discard">;
  /** Sends the open message and returns why it has to wait, if it does. */
  sendOpenMessage: () => string;
  send: (draft: StoredDraft) => Promise<OutgoingMessage>;
  discard: (draft: StoredDraft) => Promise<unknown>;
  handoff: Pick<SendHandoff, "show">;
  /** Shows a failure above the Drafts list. */
  report: (failure: string) => void;
};

/**
 * Sends or discards a listed draft, through the composer when it is the open message.
 * Resolves with why it failed, or with an empty text.
 */
export async function changeDraft(
  draft: StoredDraft,
  action: "send" | "discard",
  { composer, sendOpenMessage, send, discard, handoff, report }: ChangeDraftPorts,
): Promise<string> {
  switch (composer.draftStanding(draft.accountId, draft.draftId)) {
    case "handled":
      report(MESSAGE_HANDLED_MESSAGE);
      return MESSAGE_HANDLED_MESSAGE;
    case "open": {
      if (action === "send") {
        return sendOpenMessage();
      }
      const failure = (await composer.discard({ stay: true })) ?? "";
      report(failure);
      return failure;
    }
    case "stored":
      try {
        if (action === "send") {
          const queued = await send(draft);
          handoff.show({ accountId: draft.accountId, queued, replacesEarlier: false });
        } else {
          await discard(draft);
        }
        return "";
      } catch (error) {
        const failure = action === "send" ? describeOutgoingError(error) : describeError(error);
        report(failure);
        return failure;
      }
  }
}
