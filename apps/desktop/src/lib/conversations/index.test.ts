import { beforeEach, expect, mock, test } from "bun:test";

type Handler = (command: string, args?: Record<string, unknown>) => Promise<unknown>;

let requests: { command: string; args: Record<string, unknown> | undefined }[] = [];
let handle: Handler = async () => null;
const tauriCore = { ...(await import("@tauri-apps/api/core")) };
mock.module("@tauri-apps/api/core", () => ({
  ...tauriCore,
  invoke: (command: string, args?: Record<string, unknown>) => {
    requests.push({ command, args });
    return handle(command, args);
  },
}));
const { createQueryClient } = await import("../query");
const { DesktopRequestError, DesktopTransportError } = await import("../error");
const { mailKeys } = await import("../mail");
const { MutationObserver } = await import("@tanstack/react-query");
const {
  chosenChangeKey,
  conversationListQuery,
  conversationPageQuery,
  expansionFor,
  inBatches,
  listingFromPages,
  listingFromSearch,
  markOpenedReadMutation,
  MAX_BATCH_THREADS,
  organizeInBatches,
  organizeThreadMutation,
  organizeThreadsMutation,
  threadKey,
  threadQuery,
  unifiedFromParam,
  unreadCountOf,
} = await import("./index");

beforeEach(() => {
  requests = [];
  handle = async () => null;
});

const newest = { kind: "newest" } as const;

function message(id: number, threadId: number, unread = true) {
  return {
    id,
    threadId,
    sender: { name: null, address: "a@example.test" },
    subject: "Subject",
    snippet: "",
    bodyComplete: true,
    receivedAt: "100",
    unread,
    starred: false,
    mailboxIds: [1],
  };
}

test("a folder or a merged category is requested by its own scope and cached apart from a mailbox", async () => {
  handle = async () => ({
    conversations: [],
    total: 0,
    coverage: "complete",
    older: null,
    newer: null,
  });
  const queryClient = createQueryClient();

  await queryClient.fetchQuery(
    conversationPageQuery({ kind: "folder", accountId: 2, path: "Clients" }, newest, false),
  );
  await queryClient.fetchQuery(
    conversationPageQuery({ kind: "unifiedCategory", category: "social" }, newest, false),
  );

  const scopes = requests.map(
    (request) => (request.args as { request: { scope: unknown } }).request.scope,
  );
  expect(scopes).toEqual([
    { kind: "folder", accountId: 2, path: "Clients" },
    { kind: "unifiedCategory", category: "social" },
  ]);
  const keys = [
    conversationPageQuery({ kind: "folder", accountId: 2, path: "Clients" }, newest, false)
      .queryKey,
    conversationPageQuery({ kind: "folder", accountId: 2, path: "Other" }, newest, false).queryKey,
    conversationPageQuery({ kind: "mailbox", accountId: 2, mailboxId: undefined }, newest, false)
      .queryKey,
  ].map((key) => JSON.stringify(key));
  expect(new Set(keys).size).toBe(3);
});

test("a mailbox list asks Rust for that account's mailbox and shows its conversations", async () => {
  handle = async () => ({
    conversations: [{ accountId: 2, messageCount: 3, unreadCount: 1, latest: message(9, 4) }],
    total: 1,
    coverage: "complete",
    older: null,
    newer: null,
  });
  const queryClient = createQueryClient();

  const listing = await queryClient.fetchQuery(
    conversationPageQuery({ kind: "mailbox", accountId: 2, mailboxId: undefined }, newest, true),
  );

  expect(requests[0]?.command).toBe("conversation_page");
  expect(requests[0]?.args).toEqual({
    request: {
      scope: { kind: "mailbox", accountId: 2, mailboxId: null },
      position: newest,
      limit: 25,
      unreadOnly: true,
    },
  });
  expect(listing.entries).toEqual([
    {
      key: "2:4",
      accountId: 2,
      message: message(9, 4),
      messageCount: 3,
      unreadCount: 1,
    },
  ]);
});

test("account and unified lists never share cache entries, and change events reach each", async () => {
  handle = async () => ({
    conversations: [],
    total: 0,
    coverage: "complete",
    older: null,
    newer: null,
  });
  const queryClient = createQueryClient();
  const mailbox = conversationPageQuery(
    { kind: "mailbox", accountId: 1, mailboxId: undefined },
    newest,
    false,
  );
  const otherMailbox = conversationPageQuery(
    { kind: "mailbox", accountId: 1, mailboxId: 5 },
    newest,
    false,
  );
  const unified = conversationPageQuery({ kind: "unifiedInbox" }, newest, false);
  await queryClient.ensureQueryData(mailbox);
  await queryClient.ensureQueryData(otherMailbox);
  await queryClient.ensureQueryData(unified);
  expect(requests).toHaveLength(3);

  await queryClient.invalidateQueries({ queryKey: mailKeys.unified });

  expect(queryClient.getQueryState(unified.queryKey)?.isInvalidated).toBe(true);
  expect(queryClient.getQueryState(mailbox.queryKey)?.isInvalidated).toBe(false);
  expect(queryClient.getQueryState(otherMailbox.queryKey)?.isInvalidated).toBe(false);

  await queryClient.invalidateQueries({ queryKey: mailKeys.account(1) });

  expect(queryClient.getQueryState(mailbox.queryKey)?.isInvalidated).toBe(true);
  expect(queryClient.getQueryState(otherMailbox.queryKey)?.isInvalidated).toBe(true);
});

test("a thread is read under its account so that account's change events refresh it", async () => {
  handle = async () => [];
  const queryClient = createQueryClient();
  await queryClient.ensureQueryData(threadQuery(1, 7));
  await queryClient.ensureQueryData(threadQuery(2, 7));

  await queryClient.invalidateQueries({ queryKey: mailKeys.account(1) });

  expect(queryClient.getQueryState(threadQuery(1, 7).queryKey)?.isInvalidated).toBe(true);
  expect(queryClient.getQueryState(threadQuery(2, 7).queryKey)?.isInvalidated).toBe(false);
  expect(requests[0]?.command).toBe("thread_messages");
  expect(requests[0]?.args).toEqual({ request: { accountId: 1, threadId: 7 } });
});

test("a failed thread read throws a safe message and caches nothing", async () => {
  handle = async () => {
    throw new Error("secret mailbox path");
  };
  const queryClient = createQueryClient();

  await expect(queryClient.fetchQuery(threadQuery(1, 7))).rejects.toThrow();
  expect(queryClient.getQueryData(threadQuery(1, 7).queryKey)).toBeUndefined();
});

test("search results become rows keyed by their thread, with unknown thread size as one", () => {
  const listing = listingFromSearch(3, {
    messages: [message(1, 8, false), message(2, 9, true)],
    total: 2,
    coverage: "complete",
    search: { coverage: "complete", complete: true, moreAvailable: false },
  });

  expect(
    listing.entries.map((entry) => [entry.key, entry.messageCount, entry.unreadCount]),
  ).toEqual([
    ["3:8", 1, 0],
    ["3:9", 1, 1],
  ]);
});

test("a thread change invalidates the account and the unified lists even when it fails", async () => {
  handle = async () => {
    throw new Error("failed");
  };
  const queryClient = createQueryClient();
  const unified = conversationPageQuery({ kind: "unifiedInbox" }, newest, false);
  handle = async () => ({
    conversations: [],
    total: 0,
    coverage: "complete",
    older: null,
    newer: null,
  });
  await queryClient.ensureQueryData(unified);
  handle = async () => {
    throw new Error("failed");
  };
  const options = organizeThreadMutation(queryClient);

  await options.onSettled?.(
    undefined,
    new Error("failed"),
    { accountId: 1, threadId: 2, change: { kind: "setUnread", unread: false } },
    undefined,
    // The callback context is not used by the mutation.
    undefined as never,
  );

  expect(queryClient.getQueryState(unified.queryKey)?.isInvalidated).toBe(true);
});

test("a chosen change is counted while it saves, without the screen that started it", () => {
  handle = () => new Promise(() => {});
  const change = { kind: "move", folder: "archive" } as const;
  const one = createQueryClient();
  void new MutationObserver(one, organizeThreadMutation(one)).mutate({
    accountId: 1,
    threadId: 2,
    change,
  });
  const several = createQueryClient();
  void new MutationObserver(several, organizeThreadsMutation(several)).mutate({
    threads: [{ accountId: 1, threadId: 2 }],
    change,
  });

  expect(one.isMutating({ mutationKey: chosenChangeKey })).toBe(1);
  expect(several.isMutating({ mutationKey: chosenChangeKey })).toBe(1);
});

test("marking an opened conversation read is not counted as a chosen change", () => {
  handle = () => new Promise(() => {});
  const queryClient = createQueryClient();
  void new MutationObserver(queryClient, markOpenedReadMutation(queryClient)).mutate({
    accountId: 1,
    threadId: 2,
    change: { kind: "setUnread", unread: false },
  });

  expect(queryClient.isMutating()).toBe(1);
  expect(queryClient.isMutating({ mutationKey: chosenChangeKey })).toBe(0);
});

test("the newest and unread messages start open, and a choice survives reading", () => {
  const messages = [
    { id: 1, unread: false },
    { id: 2, unread: true },
    { id: 3, unread: false },
  ];

  const first = expansionFor(new Map(), messages);
  expect([...first]).toEqual([
    [1, false],
    [2, true],
    [3, true],
  ]);

  // Reading message 2 does not close it, and an unchanged thread keeps the same map.
  const afterReading = expansionFor(first, [
    { id: 1, unread: false },
    { id: 2, unread: false },
    { id: 3, unread: false },
  ]);
  expect(afterReading).toBe(first);

  // A reply that arrives later opens, and the previous newest keeps its own choice.
  const withReply = expansionFor(first, [...messages, { id: 4, unread: true }]);
  expect(withReply.get(4)).toBe(true);
  expect(withReply.get(3)).toBe(true);
  expect(withReply.get(1)).toBe(false);
});

test("a thread with no messages decides nothing", () => {
  const empty = new Map<number, boolean>();
  expect(expansionFor(empty, [])).toBe(empty);
});

test("unread counts are looked up by mailbox and absent mailboxes have none", () => {
  const counts = [
    { mailboxId: 1, conversations: 4 },
    { mailboxId: 3, conversations: 1 },
  ];
  expect(unreadCountOf(counts, 1)).toBe(4);
  expect(unreadCountOf(counts, 2)).toBe(0);
  expect(unreadCountOf(counts, undefined)).toBe(0);
  expect(unreadCountOf(undefined, 1)).toBe(0);
});

test("thread keys and the unified flag read untrusted state strictly", () => {
  expect(threadKey(2, 9)).toBe("2:9");
  expect(unifiedFromParam(true)).toBe("inbox");
  expect(unifiedFromParam("sent")).toBe("sent");
  expect(unifiedFromParam("drafts")).toBeUndefined();
  for (const value of [false, "true", 1, null, undefined]) {
    expect(unifiedFromParam(value)).toBeUndefined();
  }
});

function conversation(threadId: number) {
  return {
    accountId: 2,
    messageCount: 1,
    unreadCount: 0,
    latest: message(threadId * 10, threadId),
  };
}

test("the list reads the newest page, then each older page from the cursor the last one returned", async () => {
  handle = async (_command, args) => {
    const { position } = (args as { request: { position: { kind: string; cursor?: string } } })
      .request;
    if (position.kind === "newest") {
      return {
        conversations: [conversation(3), conversation(2)],
        total: 3,
        coverage: "complete",
        older: "c2",
        newer: null,
      };
    }
    return {
      conversations: [conversation(1)],
      total: 3,
      coverage: "complete",
      older: null,
      newer: "c1",
    };
  };
  const queryClient = createQueryClient();
  const options = conversationListQuery({ kind: "unifiedInbox" }, false);

  const data = await queryClient.fetchInfiniteQuery({ ...options, pages: 2 });

  expect(requests.map((request) => (request.args as { request: unknown }).request)).toEqual([
    { scope: { kind: "unifiedInbox" }, position: newest, limit: 50, unreadOnly: false },
    {
      scope: { kind: "unifiedInbox" },
      position: { kind: "olderThan", cursor: "c2" },
      limit: 50,
      unreadOnly: false,
    },
  ]);
  expect(listingFromPages(data.pages)?.entries.map((entry) => entry.key)).toEqual([
    "2:3",
    "2:2",
    "2:1",
  ]);
});

test("the list stops when the last page has no older cursor", () => {
  const options = conversationListQuery({ kind: "unifiedInbox" }, false);
  const last = { entries: [], total: 0, coverage: "complete", older: null, newer: null } as const;

  expect(options.getNextPageParam(last, [last], newest, [newest])).toBeUndefined();
  expect(options.getNextPageParam({ ...last, older: "c9" }, [last], newest, [newest])).toEqual({
    kind: "olderThan",
    cursor: "c9",
  });
});

test("a conversation that moved between page reads is listed once, at its newer row", () => {
  const row = (threadId: number, unreadCount: number) => ({
    key: threadKey(2, threadId),
    accountId: 2,
    message: message(threadId * 10, threadId),
    messageCount: 1,
    unreadCount,
  });
  const newestPage = {
    entries: [row(3, 0), row(2, 1)],
    total: 9,
    coverage: "history",
    older: "a",
    newer: null,
  } as const;
  const olderPage = {
    entries: [row(2, 0), row(1, 0)],
    total: 8,
    coverage: "complete",
    older: null,
    newer: "b",
  } as const;

  const listing = listingFromPages([newestPage, olderPage]);

  expect(listing?.entries.map((entry) => [entry.key, entry.unreadCount])).toEqual([
    ["2:3", 0],
    ["2:2", 1],
    ["2:1", 0],
  ]);
  // The newest page speaks for the whole list; the oldest page says whether more remains.
  expect(listing).toMatchObject({ total: 9, coverage: "history", older: null });
  expect(listingFromPages([])).toBeUndefined();
});

test("the unread filter is sent with the request and cached apart from the whole list", async () => {
  handle = async () => ({
    conversations: [],
    total: 0,
    coverage: "complete",
    older: null,
    newer: null,
  });
  const queryClient = createQueryClient();
  const scope = { kind: "unifiedInbox" } as const;

  await queryClient.fetchInfiniteQuery(conversationListQuery(scope, false));
  await queryClient.fetchInfiniteQuery(conversationListQuery(scope, true));

  expect(requests.map((request) => request.args)).toMatchObject([
    { request: { unreadOnly: false } },
    { request: { unreadOnly: true } },
  ]);
});

test("a list is cached under its account or the unified key, so change events reach it", async () => {
  handle = async () => ({
    conversations: [],
    total: 0,
    coverage: "complete",
    older: null,
    newer: null,
  });
  const queryClient = createQueryClient();
  const account = conversationListQuery(
    { kind: "mailbox", accountId: 2, mailboxId: undefined },
    false,
  );
  const unified = conversationListQuery({ kind: "unifiedInbox" }, false);
  await queryClient.fetchInfiniteQuery(account);
  await queryClient.fetchInfiniteQuery(unified);

  await queryClient.invalidateQueries({ queryKey: mailKeys.account(2), refetchType: "none" });

  expect(queryClient.getQueryState(account.queryKey)?.isInvalidated).toBe(true);
  expect(queryClient.getQueryState(unified.queryKey)?.isInvalidated).toBe(false);
  await queryClient.invalidateQueries({ queryKey: mailKeys.unified, refetchType: "none" });
  expect(queryClient.getQueryState(unified.queryKey)?.isInvalidated).toBe(true);
});

const threadRefs = (count: number) =>
  Array.from({ length: count }, (_, index) => ({ accountId: 1, threadId: index + 1 }));
const archive = { kind: "move", folder: "archive" } as const;
const undoFor = (threadId: number) =>
  ({
    accountId: 1,
    messageId: threadId,
    change: { kind: "undo", operationId: `op-${threadId}` },
  }) as never;

test("a selection beyond the command limit is split into requests of at most the limit", () => {
  const batches = inBatches(threadRefs(MAX_BATCH_THREADS * 2 + 1));

  expect(batches.map((batch) => batch.length)).toEqual([MAX_BATCH_THREADS, MAX_BATCH_THREADS, 1]);
  expect(inBatches([])).toEqual([]);
});

test("the outcomes of every request are joined into one", async () => {
  const sent: number[] = [];
  const outcome = await organizeInBatches(
    async ({ threads }) => {
      sent.push(threads.length);
      const first = threads[0].threadId;
      return {
        undo: [undoFor(first)],
        failed:
          first === 1
            ? [{ accountId: 1, threadId: first, error: { kind: "messageNotFound" } }]
            : [],
      };
    },
    { threads: threadRefs(MAX_BATCH_THREADS + 3), change: archive },
  );

  expect(sent).toEqual([MAX_BATCH_THREADS, 3]);
  expect(outcome.undo).toHaveLength(2);
  expect(outcome.failed).toHaveLength(1);
  expect(outcome.interrupted).toBeNull();
});

test("a request that fails after others were recorded keeps their undo and separates its unknown outcome from what was not sent", async () => {
  let calls = 0;
  const outcome = await organizeInBatches(
    async ({ threads }) => {
      calls += 1;
      if (calls === 2) {
        throw new DesktopTransportError("transport");
      }
      return {
        undo: [undoFor(threads[0].threadId)],
        failed: [
          { accountId: 1, threadId: threads[0].threadId, error: { kind: "messageNotFound" } },
        ],
      };
    },
    { threads: threadRefs(MAX_BATCH_THREADS * 2 + 5), change: archive },
  );

  expect(outcome.undo).toHaveLength(1);
  expect(outcome.failed).toHaveLength(1);
  expect(outcome.interrupted?.uncertain).toHaveLength(MAX_BATCH_THREADS);
  expect(outcome.interrupted?.unsent).toHaveLength(5);
  expect(outcome.interrupted?.error).toBeInstanceOf(DesktopTransportError);
});

test("a first request rejected with a typed failure changed nothing and fails as usual", async () => {
  await expect(
    organizeInBatches(
      async () => {
        throw new DesktopRequestError("refused", "invalidBatch");
      },
      { threads: threadRefs(3), change: archive },
    ),
  ).rejects.toThrow("refused");
});

test("a first request lost in transport has an unknown outcome and the later ones were not sent", async () => {
  const outcome = await organizeInBatches(
    async () => {
      throw new DesktopTransportError("transport");
    },
    { threads: threadRefs(MAX_BATCH_THREADS + 4), change: archive },
  );

  expect(outcome.undo).toEqual([]);
  expect(outcome.interrupted?.uncertain).toHaveLength(MAX_BATCH_THREADS);
  expect(outcome.interrupted?.unsent).toHaveLength(4);
});

test("a later request rejected with a typed failure was not applied, nor were the ones after it", async () => {
  let calls = 0;
  const outcome = await organizeInBatches(
    async ({ threads }) => {
      calls += 1;
      if (calls === 2) {
        throw new DesktopRequestError("refused", "organizeUnavailable");
      }
      return { undo: [undoFor(threads[0].threadId)], failed: [] };
    },
    { threads: threadRefs(MAX_BATCH_THREADS * 2 + 5), change: archive },
  );

  expect(outcome.undo).toHaveLength(1);
  expect(outcome.interrupted?.uncertain).toEqual([]);
  expect(outcome.interrupted?.unsent).toHaveLength(MAX_BATCH_THREADS + 5);
});
