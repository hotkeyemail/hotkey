import { expect, test } from "bun:test";
import { EMPTY_DRAFT } from "../../../lib/composer";
import { createSendHandoff } from "../../../lib/send-handoff";
import type { OutgoingMessage } from "../../../lib/tauri/generated/bindings";
import { type ComposerState, NOTHING_OPEN } from "../../composer/context";
import { createComposerSession } from "../../composer/session";
import { changeDraft } from "./change-draft";

const HANDLED = "This message is already being handled.";
const queued: OutgoingMessage = {
  id: "out",
  state: "scheduled",
  subject: "Hello",
  recipients: "someone@example.test",
  sendAfter: "1700000010000",
  canUndo: true,
  canSendAgain: false,
  canMarkSent: false,
  canDiscard: false,
};

/** The Drafts list and the composer over one engine that records what it was asked to do. */
function setup() {
  const asked: string[] = [];
  const reported: string[] = [];
  const toasts = new Set<string>();
  let state: ComposerState = NOTHING_OPEN;
  const engine = {
    send: async () => queued,
    discard: async () => {},
  };
  const send = ({ accountId, draftId }: { accountId: number; draftId: string }) => {
    asked.push(`send ${accountId}/${draftId}`);
    return engine.send();
  };
  const discard = (accountId: number, draftId: string) => {
    asked.push(`discard ${accountId}/${draftId}`);
    return engine.discard();
  };
  const handoff = createSendHandoff({
    add: ({ id }) => {
      toasts.add(id);
      return id;
    },
    close: (id) => {
      toasts.delete(id);
    },
  });
  const session = createComposerSession({
    account: () => 1,
    connect: () => {},
    showInDrafts: () => {},
    leaveDrafts: () => {},
    showReply: () => {},
    replyView: () => null,
    schedule: () => () => {},
    save: async (draftId) => draftId ?? "new",
    getDraft: async () => EMPTY_DRAFT,
    draftReply: async () => EMPTY_DRAFT,
    takeBack: async () => ({ id: "restored", draft: EMPTY_DRAFT }),
    send,
    discard,
    handoff,
    publish: (next) => {
      state = next;
    },
  });
  function change(action: "send" | "discard", draftId: string, accountId = 1) {
    return changeDraft({ accountId, draftId }, action, {
      composer: session,
      sendOpenMessage: () => {
        void session.send();
        return "";
      },
      send,
      discard: (draft) => discard(draft.accountId, draft.draftId),
      handoff,
      report: (failure) => reported.push(failure),
    });
  }
  return { asked, reported, toasts, engine, session, change, state: () => state };
}

test.each([
  ["send", "send"],
  ["send", "discard"],
  ["discard", "send"],
  ["discard", "discard"],
] as const)(
  "while a replaced message finishes its %s, the list refuses to %s its draft",
  async (running, action) => {
    const { asked, reported, engine, session, change } = setup();
    const answer = Promise.withResolvers<never>();
    const { send, discard } = engine;
    engine[running] = () => answer.promise;
    await session.openDraft(1, "a");
    const finished = session[running]();
    await session.openDraft(1, "b");

    expect(await change(action, "a")).toBe(HANDLED);
    expect(reported).toEqual([HANDLED]);
    expect(asked).toEqual([`${running} 1/a`]);

    answer.reject(new Error("connection reset"));
    await finished;
    Object.assign(engine, { send, discard });
    expect(await change(action, "a")).toBe("");
    expect(asked).toEqual([`${running} 1/a`, `${action} 1/a`]);
  },
);

test("other drafts, also one with the same ID in another account, can be changed meanwhile", async () => {
  const { asked, engine, session, change } = setup();
  const sending = Promise.withResolvers<OutgoingMessage>();
  engine.send = () => sending.promise;
  await session.openDraft(1, "a");
  const sent = session.send();
  await session.openDraft(1, "b");

  expect(await change("discard", "c")).toBe("");
  expect(await change("discard", "a", 2)).toBe("");
  expect(await change("discard", "b")).toBe("");
  expect(asked).toEqual(["send 1/a", "discard 1/c", "discard 2/a", "discard 1/b"]);
  sending.resolve(queued);
  await sent;
});

test("the earlier copy of a message moving to another account is not sent from the list", async () => {
  const { asked, engine, session, change } = setup();
  const removing = Promise.withResolvers<void>();
  const reached = Promise.withResolvers<void>();
  engine.discard = () => {
    reached.resolve();
    return removing.promise;
  };
  await session.openDraft(1, "a");
  const moved = session.changeSender(2);
  await reached.promise;

  expect(await change("send", "a")).toBe(HANDLED);
  expect(await change("send", "new", 2)).toBe(HANDLED);
  removing.resolve();
  await moved;
  expect(asked).toEqual(["discard 1/a"]);
});

test("discarding a draft that was open leaves the message that replaced it", async () => {
  const { asked, session, change, state } = setup();
  await session.openDraft(1, "a");
  await session.startMessage({ subject: "newer" });

  expect(await change("discard", "a")).toBe("");
  expect(asked).toEqual(["discard 1/a"]);
  expect(state().composer?.draft.subject).toBe("newer");
});

test("a failed discard of the open message is told by the composer and not by the list", async () => {
  const { reported, engine, session, change, state } = setup();
  engine.discard = () => Promise.reject(new Error("connection reset"));
  await session.openDraft(1, "a");

  expect(await change("discard", "a")).not.toBe("");
  expect(state().failure).not.toBe("");
  await session.close();
  expect(state()).toEqual(NOTHING_OPEN);
  expect(reported).toEqual([]);
});

test("a failed discard of a draft the composer does not hold is told by the list", async () => {
  const { reported, engine, change, state } = setup();
  engine.discard = () => Promise.reject(new Error("connection reset"));

  const failure = await change("discard", "a");
  expect(failure).not.toBe("");
  expect(reported).toEqual([failure]);
  expect(state().failure).toBe("");
});

test("Undo of a draft sent from the list keeps the toast of the composer's message", async () => {
  const { toasts, session, change } = setup();
  await session.openDraft(1, "a");
  await session.send();
  expect(await change("send", "b", 2)).toBe("");
  expect([...toasts]).toEqual(["send-1-out", "send-2-out"]);

  expect(await session.takeBack(2, "out", "undo")).toBeNull();
  expect([...toasts]).toEqual(["send-1-out"]);
});
