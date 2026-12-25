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
  const open = new Set<string>();
  const handoff = createSendHandoff({
    add: ({ id }) => {
      open.add(id);
      return id;
    },
    close: (id) => {
      open.delete(id);
    },
  });
  return { handoff, open: () => [...open] };
}

test("a replacing send closes only the last replacing toast", () => {
  const { handoff, open } = setup();
  handoff.show({ accountId: 1, queued: message("composer"), replacesEarlier: true });
  handoff.show({ accountId: 1, queued: message("drafts"), replacesEarlier: false });
  handoff.show({ accountId: 2, queued: message("invitation"), replacesEarlier: true });

  expect(open()).toEqual(["send-1-drafts", "send-2-invitation"]);
});

test("taking a joined message back closes its toast and keeps the replacing one", () => {
  const { handoff, open } = setup();
  handoff.show({ accountId: 1, queued: message("composer"), replacesEarlier: true });
  handoff.show({ accountId: 1, queued: message("drafts"), replacesEarlier: false });
  handoff.takenBack(1, "drafts");

  expect(open()).toEqual(["send-1-composer"]);
});

test("taking the replacing message back keeps the joined ones", () => {
  const { handoff, open } = setup();
  handoff.show({ accountId: 1, queued: message("unsubscribe"), replacesEarlier: false });
  handoff.show({ accountId: 1, queued: message("composer"), replacesEarlier: true });
  handoff.takenBack(1, "composer");

  expect(open()).toEqual(["send-1-unsubscribe"]);
});

test("an Undo that finishes after a newer send keeps the newer toast, which the next send replaces", () => {
  const { handoff, open } = setup();
  handoff.show({ accountId: 1, queued: message("first"), replacesEarlier: true });
  handoff.show({ accountId: 1, queued: message("second"), replacesEarlier: true });
  handoff.takenBack(1, "first");
  expect(open()).toEqual(["send-1-second"]);

  handoff.show({ accountId: 1, queued: message("third"), replacesEarlier: true });
  expect(open()).toEqual(["send-1-third"]);
});

test("an Undo that finishes before a newer send leaves only the newer toast", () => {
  const { handoff, open } = setup();
  handoff.show({ accountId: 1, queued: message("first"), replacesEarlier: true });
  handoff.takenBack(1, "first");
  handoff.show({ accountId: 1, queued: message("second"), replacesEarlier: true });

  expect(open()).toEqual(["send-1-second"]);
});

test("taking a message back leaves another account's message with the same id alone", () => {
  const { handoff, open } = setup();
  handoff.show({ accountId: 1, queued: message("7"), replacesEarlier: false });
  handoff.show({ accountId: 2, queued: message("7"), replacesEarlier: true });
  handoff.takenBack(1, "7");

  expect(open()).toEqual(["send-2-7"]);
});

test("taking a message back twice closes nothing else", () => {
  const { handoff, open } = setup();
  handoff.show({ accountId: 1, queued: message("drafts"), replacesEarlier: false });
  handoff.show({ accountId: 1, queued: message("composer"), replacesEarlier: true });
  handoff.takenBack(1, "drafts");
  handoff.takenBack(1, "drafts");

  expect(open()).toEqual(["send-1-composer"]);
});
