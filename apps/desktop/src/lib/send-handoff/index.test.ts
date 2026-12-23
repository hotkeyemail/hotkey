import { expect, test } from "bun:test";
import type { OutgoingMessage } from "../tauri/generated/bindings";
import { createSendHandoff } from "./index";

function message(id: string): OutgoingMessage {
  return {
    id,
    state: "scheduled",
    subject: "Hello",
    recipients: "someone@example.test",
    sendAfter: "1700000010000",
    canUndo: true,
    canSendAgain: false,
    canMarkSent: false,
    canDiscard: false,
  };
}

function setup() {
  const open: string[] = [];
  const handoff = createSendHandoff({
    add: ({ id }) => {
      open.push(id);
      return id;
    },
    close: (id) => {
      open.splice(open.indexOf(id), 1);
    },
  });
  return { handoff, open };
}

test("a replacing send closes only the last replacing toast", () => {
  const { handoff, open } = setup();
  handoff.show({ accountId: 1, queued: message("composer"), replacesEarlier: true });
  handoff.show({ accountId: 1, queued: message("drafts"), replacesEarlier: false });
  handoff.show({ accountId: 2, queued: message("invitation"), replacesEarlier: true });

  expect(open).toEqual(["send-1-drafts", "send-2-invitation"]);
});

test("taking a message back closes the last replacing toast and keeps the others", () => {
  const { handoff, open } = setup();
  handoff.show({ accountId: 1, queued: message("unsubscribe"), replacesEarlier: false });
  handoff.show({ accountId: 1, queued: message("composer"), replacesEarlier: true });
  handoff.takenBack();
  handoff.takenBack();

  expect(open).toEqual(["send-1-unsubscribe"]);
});
