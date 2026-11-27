import { beforeEach, expect, mock, test } from "bun:test";
import { MutationObserver, QueryObserver } from "@tanstack/react-query";

type Handler = (command: string, args?: Record<string, unknown>) => Promise<unknown>;

let calls: string[] = [];
let requests: unknown[] = [];
let handle: Handler = async () => null;
const tauriCore = { ...(await import("@tauri-apps/api/core")) };
mock.module("@tauri-apps/api/core", () => ({
  ...tauriCore,
  invoke: (command: string, args?: Record<string, unknown>) => {
    calls.push(command);
    requests.push(args);
    return handle(command, args);
  },
}));
const { DesktopTransportError } = await import("../error");
const { draftsQuery } = await import("../drafts");
const { mailKeys } = await import("../mail");
const { createQueryClient } = await import("../query");
const {
  describeOutgoingError,
  draftReply,
  outgoingQuery,
  outgoingStatusExplanations,
  outgoingStatusLabels,
  pendingDeliveryQuery,
  secondsUntilSend,
  sendDraftMutation,
  settleMutation,
  takeBackMutation,
} = await import("./index");

type Client = ReturnType<typeof createQueryClient>;

const draft = {
  to: "someone@example.test",
  cc: "",
  bcc: "",
  subject: "Hello",
  body: "Synthetic body",
  inReplyTo: null,
};
const queued = {
  id: "5",
  state: "scheduled",
  subject: "Hello",
  recipients: "someone@example.test",
  sendAfter: "1700000010000",
  canUndo: true,
  canSendAgain: false,
  canMarkSent: false,
  canDiscard: false,
};

beforeEach(() => {
  calls = [];
  requests = [];
  handle = async () => null;
});

function send(queryClient: Client) {
  return new MutationObserver(queryClient, sendDraftMutation(queryClient)).mutate({
    accountId: 1,
    draftId: "3",
  });
}

/**
 * Shows account 1's queue, as the screen that lists it does: the query has a subscriber,
 * so an invalidation re-reads it. Returns the unsubscribe function.
 */
async function showQueue(queryClient: Client) {
  handle = async () => [];
  const visibleQueue = new QueryObserver(queryClient, outgoingQuery(1));
  const unsubscribe = visibleQueue.subscribe(() => {});
  await visibleQueue.refetch();
  calls = [];
  requests = [];
  return unsubscribe;
}

test("sending leaves the undo window to Rust's stored preference and returns the queued message", async () => {
  handle = async (command) => (command === "send_draft" ? queued : []);
  const queryClient = createQueryClient();

  const result = await send(queryClient);

  expect(result).toEqual(queued);
  expect(requests[0]).toEqual({ accountId: 1, draftId: "3" });
});

test("a send re-reads the account's queue and drafts instead of predicting them", async () => {
  const queryClient = createQueryClient();
  const unsubscribe = await showQueue(queryClient);
  const visibleDrafts = new QueryObserver(queryClient, draftsQuery(1));
  const unsubscribeDrafts = visibleDrafts.subscribe(() => {});
  await visibleDrafts.refetch();
  calls = [];
  handle = async (command) => (command === "send_draft" ? queued : [queued]);

  await send(queryClient);
  unsubscribe();
  unsubscribeDrafts();

  expect(calls.toSorted()).toEqual(["list_drafts", "outgoing_messages", "send_draft"]);
  expect(queryClient.getQueryData(outgoingQuery(1).queryKey)).toEqual([queued]);
});

test("a typed refusal is reported safely and leaves the queue as Rust holds it", async () => {
  const queryClient = createQueryClient();
  const unsubscribe = await showQueue(queryClient);
  handle = async (command) => {
    if (command === "send_draft") {
      throw { kind: "invalidRecipients" };
    }
    return [];
  };

  await expect(send(queryClient)).rejects.toThrow("Check the recipients.");
  unsubscribe();
});

test("a transport failure still re-reads the queue and never invites repeating the send", async () => {
  const queryClient = createQueryClient();
  const unsubscribe = await showQueue(queryClient);
  handle = async (command) => {
    if (command === "send_draft") {
      throw new Error("connection reset");
    }
    return [queued];
  };

  const failure = await send(queryClient).catch((error: unknown) => error);
  unsubscribe();

  expect(failure).toBeInstanceOf(DesktopTransportError);
  expect(describeOutgoingError(failure)).toContain("Check your Sent mailbox");
  expect(calls).toEqual(["send_draft", "outgoing_messages"]);
  expect(queryClient.getQueryData(outgoingQuery(1).queryKey)).toEqual([queued]);
});

test("undo and discard both name the stored draft to reopen through different commands", async () => {
  const queryClient = createQueryClient();
  const restored = { id: "8", draft };
  handle = async (command) => (command === "outgoing_messages" ? [] : restored);

  const undone = await new MutationObserver(queryClient, takeBackMutation(queryClient)).mutate({
    accountId: 1,
    outgoingId: "5",
    action: "undo",
  });
  const discarded = await new MutationObserver(queryClient, takeBackMutation(queryClient)).mutate({
    accountId: 1,
    outgoingId: "6",
    action: "discard",
  });

  expect(undone).toEqual(restored);
  expect(discarded).toEqual(restored);
  expect(calls.filter((call) => call !== "outgoing_messages")).toEqual([
    "undo_send",
    "discard_outgoing",
  ]);
  expect(requests[0]).toEqual({ accountId: 1, outgoingId: "5" });
});

test("send again and mark as sent keep the message in the queue and re-read it", async () => {
  const queryClient = createQueryClient();
  const unsubscribe = await showQueue(queryClient);
  handle = async () => null;

  for (const action of ["sendAgain", "markSent"] as const) {
    await new MutationObserver(queryClient, settleMutation(queryClient)).mutate({
      accountId: 1,
      outgoingId: "5",
      action,
    });
  }
  unsubscribe();

  expect(calls.filter((call) => call !== "outgoing_messages")).toEqual(["send_again", "mark_sent"]);
});

test("a decision Rust no longer allows is explained without raw details", async () => {
  const queryClient = createQueryClient();
  handle = async () => {
    throw { kind: "operationUnavailable" };
  };

  const failure = await new MutationObserver(queryClient, takeBackMutation(queryClient))
    .mutate({ accountId: 1, outgoingId: "5", action: "undo" })
    .catch((error: unknown) => error);

  expect(describeOutgoingError(failure)).toBe("This mail change is no longer available.");
});

test("every delivery state has a label, and only the uncertain ones warn about duplicates", () => {
  expect(Object.keys(outgoingStatusLabels).toSorted()).toEqual([
    "failed",
    "scheduled",
    "sending",
    "sent",
    "uncertain",
  ]);
  expect(outgoingStatusExplanations.uncertain).toContain("may or may not have been sent");
  expect(outgoingStatusExplanations.uncertain).toContain("duplicate");
  expect(outgoingStatusExplanations.failed).toContain("nothing was sent");
  expect(outgoingStatusExplanations.sent).toBeNull();
});

test("the undo countdown follows Rust's deadline and never goes negative", () => {
  const deadline = "1700000010000";

  expect(secondsUntilSend(deadline, 1700000000000)).toBe(10);
  expect(secondsUntilSend(deadline, 1700000000001)).toBe(10);
  expect(secondsUntilSend(deadline, 1700000009001)).toBe(1);
  expect(secondsUntilSend(deadline, 1700000010000)).toBe(0);
  expect(secondsUntilSend(deadline, 1700000020000)).toBe(0);
  expect(secondsUntilSend("not a time", 0)).toBe(0);
});

test("a reply draft is requested for exactly the message and mode asked", async () => {
  handle = async () => draft;

  const started = await draftReply(1, 7, "all");

  expect(started).toEqual(draft);
  expect(calls).toEqual(["draft_reply"]);
  expect(requests[0]).toEqual({ accountId: 1, messageId: 7, mode: "all" });
});

test("a reply to a message that is gone fails with a safe explanation", async () => {
  handle = async () => {
    throw { kind: "messageNotFound" };
  };

  await expect(draftReply(1, 7, "reply")).rejects.toThrow("This message is unavailable.");
});

test("send notices outlast undo but expire when delivery waits offline", async () => {
  const { sendNoticeMilliseconds } = await import("./index");
  expect(sendNoticeMilliseconds("11000", 1000)).toBe(18000);
  expect(sendNoticeMilliseconds("1000", 1000)).toBe(8000);
  expect(sendNoticeMilliseconds("0", 1000)).toBe(8000);
  expect(sendNoticeMilliseconds("999999999", 1000)).toBe(68000);
  expect(sendNoticeMilliseconds("invalid", 1000)).toBe(8000);
});

test("resolving a persisted uncertain message refreshes the attention count", async () => {
  const { attentionQuery } = await import("../attention");
  let uncertain = true;
  handle = async (command) => {
    if (command === "mark_sent") {
      uncertain = false;
      return null;
    }
    if (command === "needs_attention") {
      return [
        {
          accountId: 1,
          failedOperations: 0,
          failedMessages: 0,
          uncertainMessages: uncertain ? 1 : 0,
        },
      ];
    }
    return [];
  };
  const client = createQueryClient();
  const visible = new QueryObserver(client, attentionQuery);
  const unsubscribe = visible.subscribe(() => {});
  await visible.refetch();
  await new MutationObserver(client, settleMutation(client)).mutate({
    accountId: 1,
    outgoingId: "5",
    action: "markSent",
  });
  expect(client.getQueryData(attentionQuery.queryKey)?.[0]?.uncertainMessages).toBe(0);
  unsubscribe();
  client.clear();
});

test("Outbox keeps unresolved delivery visible and clears after the account snapshot reports sent", async () => {
  const sending = { ...queued, id: "6", state: "sending" };
  const failed = { ...queued, id: "7", state: "failed" };
  const uncertain = { ...queued, id: "8", state: "uncertain" };
  const sent = { ...queued, id: "9", state: "sent" };
  handle = async () => [queued, sending, failed, uncertain, sent];
  const queryClient = createQueryClient();
  const queue = new QueryObserver(queryClient, pendingDeliveryQuery(1));
  const unsubscribe = queue.subscribe(() => {});

  try {
    await queue.refetch();
    expect(queue.getCurrentResult().data).toEqual([queued, sending, failed, uncertain]);
    expect(queryClient.getQueryData(outgoingQuery(1).queryKey)).toContainEqual(sent);

    handle = async () => [sent, { ...queued, state: "sent" }];
    await queryClient.invalidateQueries({ queryKey: mailKeys.account(1) });
    expect(queue.getCurrentResult().data).toEqual([]);
  } finally {
    unsubscribe();
    queryClient.clear();
  }
});
