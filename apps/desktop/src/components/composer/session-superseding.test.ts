import { expect, test } from "bun:test";
import { COMPOSER_UNSAVED_MESSAGE, EMPTY_DRAFT } from "../../lib/composer";
import type { Draft_Serialize, OutgoingMessage } from "../../lib/tauri/generated/bindings";
import { type ComposerState, NOTHING_OPEN } from "./context";
import { type ComposerSession, createComposerSession, type SessionPorts } from "./session";

const QUEUED: OutgoingMessage = {
  id: "out",
  state: "scheduled",
  subject: "",
  recipients: "someone@example.test",
  sendAfter: "1700000010000",
  canUndo: true,
  canSendAgain: false,
  canMarkSent: false,
  canDiscard: false,
};

function setup(overrides: Partial<SessionPorts> = {}) {
  let state: ComposerState = NOTHING_OPEN;
  const reads = new Map<string, PromiseWithResolvers<Draft_Serialize>>();
  const session = createComposerSession({
    account: () => 1,
    connect: () => {},
    showInDrafts: () => {},
    leaveDrafts: () => {},
    showReply: () => {},
    replyView: () => null,
    save: async (draftId) => draftId ?? "stored",
    discard: async () => {},
    schedule: () => () => {},
    getDraft: (_, draftId) => {
      const read = Promise.withResolvers<Draft_Serialize>();
      reads.set(draftId, read);
      return read.promise;
    },
    draftReply: async () => EMPTY_DRAFT,
    takeBack: async () => ({ id: "restored", draft: EMPTY_DRAFT }),
    send: async () => QUEUED,
    handoff: { show: () => {}, takenBack: () => {} },
    publish: (next) => {
      state = next;
    },
    ...overrides,
  });
  async function read(draftId: string) {
    while (!reads.has(draftId)) {
      await Promise.resolve();
    }
    reads.get(draftId)?.resolve({ ...EMPTY_DRAFT, subject: draftId });
  }
  async function reading(draftId: string) {
    const opened = session.openDraft(1, draftId);
    while (!reads.has(draftId)) {
      await Promise.resolve();
    }
    return { opened };
  }
  return { session, state: () => state, read, reading };
}

const FINISHES: [string, (session: ComposerSession) => Promise<unknown>][] = [
  ["closed", (session) => session.close()],
  ["closed without saving", async (session) => session.closeWithoutSaving()],
  ["discarded", (session) => session.discard()],
  ["sent", (session) => session.send()],
];

test.each(FINISHES)(
  "a late draft stays closed after a newer message was opened and %s",
  async (_how, finish) => {
    const { session, state, read, reading } = setup();
    const { opened } = await reading("late");
    await session.startMessage({ subject: "newer" });
    await finish(session);
    await read("late");

    expect(await opened).toBeNull();
    expect(state().composer).toBeNull();
  },
);

test.each(FINISHES)(
  "a late draft stays closed once the message it would replace is %s",
  async (_how, finish) => {
    const { session, state, read, reading } = setup();
    await session.startMessage({ subject: "original" });
    const { opened } = await reading("late");
    await finish(session);
    await read("late");

    expect(await opened).toBeNull();
    expect(state().composer).toBeNull();
  },
);

test.each([
  ["first", "second"],
  ["second", "first"],
])("the draft asked for last opens when the %s read finishes first", async (one, other) => {
  const { state, read, reading } = setup();
  const first = await reading("first");
  const second = await reading("second");
  await read(one);
  await read(other);

  expect([await first.opened, await second.opened]).toEqual([null, null]);
  expect(state().composer?.draft.subject).toBe("second");
});

test("going back to the open draft keeps it open when an earlier read finishes", async () => {
  const { session, state, read, reading } = setup();
  await session.takeBack(1, "out", "undo");
  const { opened } = await reading("late");
  await session.openDraft(1, "restored");
  await read("late");

  expect(await opened).toBeNull();
  expect(state().composer?.draftId).toBe("restored");
});

test("a draft asked for while the open message is being sent opens after the send", async () => {
  const sending = Promise.withResolvers<OutgoingMessage>();
  const { session, state, read, reading } = setup({ send: () => sending.promise });
  await session.startMessage({ subject: "original" });
  const sent = session.send();
  const { opened } = await reading("next");
  sending.resolve(QUEUED);
  await sent;
  await read("next");

  expect(await opened).toBeNull();
  expect(state().composer?.draft.subject).toBe("next");
});

test("a send finishing while the next draft waits for a save is not a failed save", async () => {
  const sending = Promise.withResolvers<OutgoingMessage>();
  const queueing = Promise.withResolvers<void>();
  const saving = Promise.withResolvers<string>();
  const { session, state } = setup({
    send: () => {
      queueing.resolve();
      return sending.promise;
    },
    save: () => saving.promise,
    getDraft: async () => ({ ...EMPTY_DRAFT, subject: "next" }),
  });
  await session.takeBack(1, "out", "undo");
  const sent = session.send();
  await queueing.promise;
  session.edit({ body: "typed while sending" });
  const opened = session.openDraft(1, "next");
  sending.resolve(QUEUED);
  await sent;
  saving.resolve("restored");

  expect(await opened).toBeNull();
  expect(state().composer?.draft.subject).toBe("next");
});

test("a message closed while it is saved is not reported as unsaved", async () => {
  const saving = Promise.withResolvers<string>();
  const { session, state } = setup({ save: () => saving.promise });
  await session.startNewMessage();
  session.edit({ subject: "original" });
  const opened = session.startMessage({ subject: "next" });
  session.closeWithoutSaving();
  saving.resolve("stored");

  expect(await opened).toBeNull();
  expect(state().composer).toBeNull();
});

test("Undo still takes the message back when a newer message opens during its save", async () => {
  const saving = Promise.withResolvers<string>();
  const taken: string[] = [];
  const { session, state } = setup({
    save: () => saving.promise,
    takeBack: async ({ outgoingId }) => {
      taken.push(outgoingId);
      return { id: "restored", draft: EMPTY_DRAFT };
    },
  });
  await session.startNewMessage();
  session.edit({ subject: "original" });
  const undone = session.takeBack(1, "out", "undo");
  const opened = session.startMessage({ subject: "newer" });
  saving.resolve("stored");

  expect([await undone, await opened]).toEqual([null, null]);
  expect(taken).toEqual(["out"]);
  expect(state().composer?.draft.subject).toBe("newer");
});

const REPLIED = { accountId: 1, threadId: 1, messageId: 1, subject: "" };

const ORDINARY_OPENS: [string, (session: ComposerSession) => Promise<string | null>][] = [
  ["draft", (session) => session.openDraft(1, "late")],
  ["reply", (session) => session.startReply(REPLIED, "reply")],
];

test.each(ORDINARY_OPENS)(
  "a %s superseded while the open message is saved is never loaded",
  async (_kind, open) => {
    const saving = Promise.withResolvers<string>();
    let loads = 0;
    const load = async () => {
      loads += 1;
      return EMPTY_DRAFT;
    };
    const { session, state } = setup({
      save: () => saving.promise,
      getDraft: load,
      draftReply: load,
    });
    await session.startNewMessage();
    session.edit({ subject: "original" });
    const late = open(session);
    const newer = session.startMessage({ subject: "newer" });
    saving.resolve("stored");

    expect([await late, await newer]).toEqual([null, null]);
    expect(loads).toBe(0);
    expect(state().composer?.draft.subject).toBe("newer");
  },
);

test.each(ORDINARY_OPENS)("a superseded %s that fails to load is not reported", async (_, open) => {
  const started = Promise.withResolvers<void>();
  const loading = Promise.withResolvers<never>();
  const load = () => {
    started.resolve();
    return loading.promise;
  };
  const { session, state } = setup({ getDraft: load, draftReply: load });
  const late = open(session);
  await started.promise;
  await session.startMessage({ subject: "newer" });
  loading.reject({ kind: "operationUnavailable" });

  expect(await late).toBeNull();
  expect(state().composer?.draft.subject).toBe("newer");
});

test.each<[string, (session: ComposerSession) => Promise<string | null>]>([
  ...ORDINARY_OPENS,
  ["Undo", (session) => session.takeBack(1, "out", "undo")],
])("a superseded %s does not save the newer message once it loads", async (_, open) => {
  const started = Promise.withResolvers<void>();
  const loading = Promise.withResolvers<void>();
  const saved: string[] = [];
  const load = async () => {
    started.resolve();
    await loading.promise;
    return EMPTY_DRAFT;
  };
  const { session, state } = setup({
    save: async (_draftId, draft) => {
      saved.push(draft.subject);
      return "stored";
    },
    getDraft: load,
    draftReply: load,
    takeBack: async () => ({ id: "restored", draft: await load() }),
  });
  const late = open(session);
  await started.promise;
  await session.startNewMessage();
  session.edit({ subject: "newer" });
  loading.resolve();

  expect(await late).toBeNull();
  expect(saved).toEqual([]);
  expect(state().composer?.draft.subject).toBe("newer");
});

test("a superseded open does not save a newer message that replaced the one being saved", async () => {
  const started = Promise.withResolvers<void>();
  const saving = Promise.withResolvers<string>();
  const saved: string[] = [];
  const { session, state } = setup({
    save: (_draftId, draft) => {
      saved.push(draft.subject);
      started.resolve();
      return saving.promise;
    },
  });
  await session.startNewMessage();
  session.edit({ subject: "original" });
  const late = session.openDraft(1, "late");
  await started.promise;
  session.closeWithoutSaving();
  await session.startNewMessage();
  session.edit({ subject: "newer" });
  saving.resolve("stored");

  expect(await late).toBeNull();
  expect(saved).toEqual(["original"]);
  expect(state().composer?.draft.subject).toBe("newer");
});

test("a late Undo failure is still reported while the newer message stays open", async () => {
  const undoing = Promise.withResolvers<never>();
  const { session, state } = setup({ takeBack: () => undoing.promise });
  const undone = session.takeBack(1, "out", "undo");
  await session.startMessage({ subject: "newer" });
  undoing.reject({ kind: "operationUnavailable" });

  expect(await undone).toBe("This mail change is no longer available.");
  expect(state().composer?.draft.subject).toBe("newer");
});

test("a save that really fails is still reported and keeps the open message", async () => {
  const { session, state } = setup({ save: () => Promise.reject(new Error("private diagnostic")) });
  await session.startNewMessage();
  session.edit({ subject: "keep" });

  expect(await session.openDraft(1, "next")).toBe(COMPOSER_UNSAVED_MESSAGE);
  expect(state().composer?.draft.subject).toBe("keep");
});

test.each(Array.from({ length: 24 }, (_, turns) => turns))(
  "closing %i microtasks into an open never leaves the late draft over a newer message",
  async (turns) => {
    const { session, state } = setup({ getDraft: async () => EMPTY_DRAFT });
    await session.startNewMessage();
    session.edit({ subject: "original" });
    const opened = session.openDraft(1, "late");
    for (let turn = 0; turn < turns; turn++) {
      await Promise.resolve();
    }
    session.closeWithoutSaving();
    const newer = session.startMessage({ subject: "newer" });

    expect([await opened, await newer]).toEqual([null, null]);
    expect(state().composer?.draft.subject).toBe("newer");
  },
);
