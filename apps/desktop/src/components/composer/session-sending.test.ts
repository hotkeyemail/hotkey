import { beforeEach, expect, mock, test } from "bun:test";
import { MutationObserver, QueryObserver } from "@tanstack/react-query";
import type { OutgoingMessage } from "../../lib/tauri/generated/bindings";
import type { ComposerState } from "./context";

let calls: string[] = [];
let engine: Record<string, (args: Record<string, unknown>) => unknown> = {};
const tauriCore = { ...(await import("@tauri-apps/api/core")) };
mock.module("@tauri-apps/api/core", () => ({
  ...tauriCore,
  invoke: async (command: string, args: Record<string, unknown> = {}) => {
    calls.push(command);
    return engine[command]?.(args) ?? [];
  },
}));
const { COMPOSER_UNSAVED_MESSAGE, EMPTY_DRAFT } = await import("../../lib/composer");
const { discardDraftMutation, draftsQuery, getDraft, saveDraft } = await import("../../lib/drafts");
const { draftReply, outgoingQuery, sendDraftMutation, takeBackMutation } = await import(
  "../../lib/outgoing"
);
const { createQueryClient } = await import("../../lib/query");
const { createSendHandoff } = await import("../../lib/send-handoff");
const { createComposerSession } = await import("./session");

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
const HANDLED = "This message is already being handled.";
const IMAGES_LOADING = "Wait for the images to finish loading.";

beforeEach(() => {
  calls = [];
  engine = {
    save_draft: ({ draftId }) => draftId ?? "stored",
    send_draft: () => queued,
    get_draft: () => EMPTY_DRAFT,
    draft_reply: () => ({ ...EMPTY_DRAFT, inReplyTo: 4 }),
    discard_draft: () => null,
    undo_send: () => ({ id: "restored", draft: { ...EMPTY_DRAFT, body: "taken back" } }),
  };
});

function setup() {
  const client = createQueryClient();
  let state: ComposerState | undefined;
  const toasts: string[] = [];
  const session = createComposerSession({
    account: () => 1,
    connect: () => {},
    showInDrafts: () => {},
    leaveDrafts: () => {},
    showReply: () => {},
    replyView: () => "inbox",
    schedule: () => () => {},
    save: (draftId, draft, accountId) => saveDraft(accountId, draftId, draft),
    discard: (accountId, draftId) =>
      new MutationObserver(client, discardDraftMutation(client)).mutate({ accountId, draftId }),
    getDraft,
    draftReply,
    send: (request) => new MutationObserver(client, sendDraftMutation(client)).mutate(request),
    takeBack: (request) => new MutationObserver(client, takeBackMutation(client)).mutate(request),
    handoff: createSendHandoff({
      add: ({ id }) => {
        toasts.push(id);
        return id;
      },
      close: (id) => {
        if (toasts.includes(id)) {
          toasts.splice(toasts.indexOf(id), 1);
        }
      },
    }),
    publish: (next) => {
      state = next;
    },
  });
  function current() {
    if (!state) {
      throw new Error("Nothing was published");
    }
    return state;
  }
  return { session, toasts, client, state: current };
}

function asked(command: string) {
  return calls.filter((call) => call === command).length;
}

test("sending stores the latest text, queues it, closes the message and shows its toast", async () => {
  const { session, state, toasts } = setup();
  const sent: unknown[] = [];
  engine.send_draft = (args) => {
    sent.push(args);
    return queued;
  };
  await session.startNewMessage();
  session.edit({ body: "latest" });
  await session.send();

  expect(calls.slice(0, 2)).toEqual(["save_draft", "send_draft"]);
  expect(sent).toEqual([{ accountId: 1, draftId: "stored" }]);
  expect(state().composer).toBeNull();
  expect(toasts).toEqual(["send-1-out"]);
});

test("an untouched reply is stored and sent", async () => {
  const { session } = setup();
  await session.startReply({ accountId: 2, messageId: 4, threadId: 3, subject: "s" }, "reply");
  await session.send();

  expect(calls.slice(0, 3)).toEqual(["draft_reply", "save_draft", "send_draft"]);
});

test("two presses queue one message and refuse to close, discard or move it meanwhile", async () => {
  const { session, state } = setup();
  const sending = Promise.withResolvers<OutgoingMessage>();
  engine.send_draft = () => sending.promise;
  await session.openDraft(1, "a");
  const first = session.send();
  expect(state().operation).toBe("sending");
  await session.send();
  await session.close();
  expect(await session.discard()).toBe(HANDLED);
  expect(await session.changeSender(2)).toBe(HANDLED);
  expect(state()).toMatchObject({ operation: "sending", failure: "" });
  sending.resolve(queued);
  await first;

  expect(asked("send_draft")).toBe(1);
  expect(asked("discard_draft")).toBe(0);
});

test("sending waits for images, also ones that start loading while the text is stored", async () => {
  const { session, state } = setup();
  await session.startNewMessage();
  const key = state().composer?.key ?? -1;
  session.setImageReadPending(key, true);
  expect(state().imagesLoading).toBe(true);
  await session.send();
  expect(asked("save_draft")).toBe(0);
  session.setImageReadPending(key, false);
  engine.save_draft = () => {
    session.setImageReadPending(key, true);
    return "stored";
  };
  await session.send();

  expect(asked("send_draft")).toBe(0);
  expect(state()).toMatchObject({ operation: null, failure: IMAGES_LOADING });
});

test("nothing is queued when the text could not be stored", async () => {
  const { session, state } = setup();
  engine.save_draft = () => Promise.reject({ kind: "readUnavailable" });
  await session.startNewMessage();
  session.edit({ body: "keep" });
  await session.send();

  expect(asked("send_draft")).toBe(0);
  expect(state()).toMatchObject({
    composer: { draft: { body: "keep" }, status: "failed" },
    operation: null,
    failure: "Nothing was sent: the message could not be saved first.",
  });
});

test("a refusal or unknown result keeps the text and says why", async () => {
  const { session, state, toasts } = setup();
  await session.startNewMessage();
  session.edit({ body: "keep" });
  engine.send_draft = () => Promise.reject({ kind: "invalidRecipients" });
  await session.send();
  expect(state().failure).toContain("Check the recipients.");

  engine.send_draft = () => Promise.reject(new Error("private diagnostic"));
  await session.send();
  expect(state().failure).toContain(
    "Check your Sent mailbox in your provider before trying again.",
  );
  expect(state().composer?.draft.body).toBe("keep");
  expect(toasts).toEqual([]);

  engine.send_draft = () => queued;
  await session.send();
  expect(state().composer).toBeNull();
});

test.each([
  ["success", () => queued],
  ["a refusal", () => Promise.reject({ kind: "invalidRecipients" })],
  ["an unknown result", () => Promise.reject(new Error("connection reset"))],
])("the queue and drafts are read again after %s", async (_outcome, answer) => {
  const { session, client } = setup();
  const stop = [
    new QueryObserver(client, outgoingQuery(1)).subscribe(() => {}),
    new QueryObserver(client, draftsQuery(1)).subscribe(() => {}),
  ];
  engine.send_draft = answer;
  await session.openDraft(1, "a");
  await client.refetchQueries();
  calls = [];
  await session.send();
  for (const unsubscribe of stop) {
    unsubscribe();
  }

  expect(calls.toSorted()).toEqual(["list_drafts", "outgoing_messages", "send_draft"]);
});

test("a send that finishes late leaves the newer message alone and shows its toast", async () => {
  const { session, state, toasts } = setup();
  const sending = Promise.withResolvers<OutgoingMessage>();
  engine.send_draft = () => sending.promise;
  await session.openDraft(1, "a");
  const sent = session.send();
  await session.startMessage({ subject: "newer" });
  expect(state().operation).toBeNull();
  expect(await session.openDraft(1, "a")).toBe(HANDLED);
  sending.resolve(queued);
  await sent;

  expect(state().composer?.draft.subject).toBe("newer");
  expect(toasts).toEqual(["send-1-out"]);
});

test.each([
  ["send", "send_draft"],
  ["discard", "discard_draft"],
] as const)(
  "a late %s failure waits for its own message to be opened again",
  async (action, command) => {
    const { session, state } = setup();
    const answer = Promise.withResolvers<never>();
    engine[command] = () => answer.promise;
    await session.openDraft(1, "a");
    const finished = session[action]();
    await session.startMessage({ subject: "newer" });
    answer.reject(new Error("connection reset"));
    await finished;
    expect(state().failure).toBe("");

    expect(await session.openDraft(1, "a")).toBeNull();
    expect(state()).toMatchObject({ composer: { draftId: "a" }, operation: null });
    expect(state().failure).not.toBe("");
  },
);

test("Undo saves the open message, then opens Rust's draft and closes the toast", async () => {
  const { session, state, toasts } = setup();
  await session.openDraft(1, "a");
  await session.send();
  await session.startNewMessage();
  session.edit({ body: "other" });
  calls = [];
  expect(await session.takeBack(1, "out", "undo")).toBeNull();

  expect(calls.slice(0, 2)).toEqual(["save_draft", "undo_send"]);
  expect(state().composer).toMatchObject({ draftId: "restored", draft: { body: "taken back" } });
  expect(toasts).toEqual([]);
});

test("Undo keeps the toast when it comes too late or the open message cannot be saved", async () => {
  const { session, state, toasts } = setup();
  await session.openDraft(1, "a");
  await session.send();
  engine.undo_send = () => Promise.reject({ kind: "operationUnavailable" });
  expect(await session.takeBack(1, "out", "undo")).toBe("This mail change is no longer available.");

  await session.startNewMessage();
  session.edit({ body: "other" });
  engine.save_draft = () => Promise.reject({ kind: "readUnavailable" });
  expect(await session.takeBack(1, "out", "undo")).toBe(COMPOSER_UNSAVED_MESSAGE);
  expect(state().composer?.draft.body).toBe("other");
  expect(asked("undo_send")).toBe(1);
  expect(toasts).toEqual(["send-1-out"]);
});
