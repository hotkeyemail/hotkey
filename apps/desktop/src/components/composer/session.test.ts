import { expect, test } from "bun:test";
import { COMPOSER_UNSAVED_MESSAGE, EMPTY_DRAFT } from "../../lib/composer";
import { type ComposerState, NOTHING_OPEN } from "./context";
import { createComposerSession, type SessionPorts } from "./session";

function setup(overrides: Partial<SessionPorts> = {}) {
  let state: ComposerState = NOTHING_OPEN;
  const visits: number[] = [];
  const session = createComposerSession({
    account: () => 1,
    connect: () => {},
    showInDrafts: (id) => visits.push(id),
    leaveDrafts: () => {},
    showReply: () => {},
    replyView: () => null,
    save: async () => "saved",
    discard: async () => {},
    schedule: () => () => {},
    getDraft: async () => EMPTY_DRAFT,
    draftReply: async () => EMPTY_DRAFT,
    takeBack: async () => ({ id: "restored", draft: EMPTY_DRAFT }),
    send: fail,
    handoff: { show: () => {}, takenBack: () => {} },
    publish: (next) => {
      state = next;
    },
    ...overrides,
  });
  return { session, visits, state: () => state, key: () => state.composer?.key ?? -1 };
}

test("saves edits made while opening a stored draft", async () => {
  const bodies: string[] = [];
  const { session, visits } = setup({
    save: async (_, draft) => {
      bodies.push(draft.body);
      return "saved";
    },
    getDraft: async () => {
      session.edit({ body: "later" });
      return EMPTY_DRAFT;
    },
  });
  await session.startNewMessage();
  session.edit({ body: "first" });
  expect(await session.openDraft(2, "next")).toBeNull();
  expect(bodies).toEqual(["first", "later"]);
  expect(visits).toEqual([1, 2]);
});

test("late preparation leaves a newer message open", async () => {
  const { session, visits } = setup({
    getDraft: async () => {
      await session.startMessage({ subject: "newer" });
      return EMPTY_DRAFT;
    },
  });
  await session.startNewMessage();
  await session.openDraft(2, "late");
  expect(visits).toEqual([1, 1]);
});

async function fail(): Promise<never> {
  throw new Error("private diagnostic");
}

test("failed saves prevent Undo, quitting and closing until explicitly abandoned", async () => {
  let restored = false;
  const { session, state } = setup({
    save: fail,
    takeBack: async () => {
      restored = true;
      return fail();
    },
  });
  await session.startNewMessage();
  session.edit({ body: "keep" });
  expect(await session.takeBack(1, "out", "undo")).toBe(COMPOSER_UNSAVED_MESSAGE);
  expect(restored).toBe(false);
  expect(await session.flush()).toBe(false);
  await session.close();
  expect(state().composer).toMatchObject({ status: "failed", draft: { body: "keep" } });
  session.closeWithoutSaving();
  expect(state().composer).toBeNull();
});

test("a failed second save keeps the edits made during Undo", async () => {
  const { session, state } = setup({
    save: fail,
    takeBack: async () => {
      session.edit({ subject: "latest" });
      return { id: "restored", draft: EMPTY_DRAFT };
    },
  });
  await session.startNewMessage();
  expect(await session.takeBack(1, "out", "undo")).toBe(COMPOSER_UNSAVED_MESSAGE);
  expect(state().composer?.draft.subject).toBe("latest");
});

test("failed preparation and discard preserve the open draft and hide diagnostics", async () => {
  const { session, state } = setup({ getDraft: fail, discard: fail });
  await session.takeBack(1, "out", "undo");
  for (const result of [await session.openDraft(2, "missing"), await session.discard()]) {
    expect(result).toBeTruthy();
    expect(result).not.toContain("private diagnostic");
    expect(state().composer?.draftId).toBe("restored");
  }
});

test("reopening the current draft keeps its buffer", async () => {
  const { session, state } = setup({ getDraft: fail });
  await session.takeBack(1, "out", "undo");
  session.edit({ body: "typing" });
  expect(await session.openDraft(1, "restored")).toBeNull();
  expect(state().composer?.draft.body).toBe("typing");
});

test("an image read starting during save blocks flush, switching and close", async () => {
  const { session, state, key } = setup({
    save: async () => {
      session.setImageReadPending(key(), true);
      return "stored";
    },
  });
  await session.startNewMessage();
  session.edit({ subject: "photo" });
  expect(await session.flush()).toBe(false);
  expect(await session.openDraft(1, "other")).toBe("Wait for the images to finish loading.");
  await session.startNewMessage();
  await session.close();
  expect(state().composer?.draftId).toBe("stored");
  session.setImageReadPending(key(), false);
  await session.close();
  expect(state().composer).toBeNull();
});

test("a flush cannot acknowledge a message closed during save", async () => {
  const { session } = setup({
    save: async () => {
      session.closeWithoutSaving();
      return "saved";
    },
  });
  await session.startNewMessage();
  session.edit({ subject: "pending" });
  expect(await session.flush()).toBe(false);
});

test("the destination stores the text before the old copy is discarded", async () => {
  const writes: string[] = [];
  const { session } = setup({
    save: async (_, draft, id) => {
      writes.push(`${id} ${draft.body}`);
      return "new";
    },
    discard: async (id, draft) => {
      writes.push(`${id} discard ${draft}`);
    },
  });
  await session.openDraft(1, "old");
  session.edit({ body: "text" });
  expect(await session.changeSender(2)).toBeNull();
  expect(writes).toEqual(["2 text", "1 discard old"]);
});

test("replies keep their view and account and can be stored untouched", async () => {
  const target = { accountId: 2, messageId: 4, threadId: 3, subject: "subject" };
  const { session, state, visits } = setup({
    replyView: () => "inbox",
    draftReply: async () => ({ ...EMPTY_DRAFT, inReplyTo: 4 }),
  });
  await session.startReply(target, "reply");
  expect(state().reply).toEqual({ view: "inbox", target });
  expect(visits).toEqual([]);
  expect(await session.changeSender(1)).toBe("A reply is sent from the account it answers.");
  expect(await session.ensureStored()).toBe("saved");
});

test("late discard leaves the replacement open", async () => {
  const { session, state } = setup({
    discard: async () => {
      await session.startMessage({ subject: "replacement" });
    },
  });
  await session.openDraft(1, "old");
  await session.discard();
  expect(state().composer?.draft.subject).toBe("replacement");
  await session.discard();
  expect(state().composer).toBeNull();
});
