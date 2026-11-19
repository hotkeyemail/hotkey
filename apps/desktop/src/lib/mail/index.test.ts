import { beforeEach, expect, mock, test } from "bun:test";
import { MutationObserver, QueryObserver } from "@tanstack/react-query";

type Handler = (command: string, args?: Record<string, unknown>) => Promise<unknown>;

const OLDER_PAGE = { kind: "olderThan", cursor: "10.7" } as const;
let calls: string[] = [];
let handle: Handler = async () => null;
const tauriCore = { ...(await import("@tauri-apps/api/core")) };
mock.module("@tauri-apps/api/core", () => ({
  ...tauriCore,
  invoke: (command: string, args?: Record<string, unknown>) => {
    calls.push(command);
    return handle(command, args);
  },
}));
const { DesktopTransportError } = await import("../error");
const { createQueryClient } = await import("../query");
const {
  accountsQuery,
  inboxQuery,
  mailKeys,
  mailOutboxQuery,
  messageQuery,
  observeAccountStatus,
  NEWEST_PAGE,
  pagePositionFromSearch,
  organizeMessageMutation,
  reloadMail,
  requestMessageBodyMutation,
} = await import("./index");

beforeEach(() => {
  calls = [];
  handle = async () => null;
});

test("leaving the shell stops the Rust status listener, even if cleanup runs before it was registered", async () => {
  let registered: (listenerId: number) => void = () => undefined;
  handle = async (command) => {
    if (command === "watch_account_status") {
      return new Promise((resolve) => {
        registered = resolve;
      });
    }
    return null;
  };
  const queryClient = createQueryClient();
  // Channels register a native callback with the webview's bridge, which bun has none of.
  Object.assign(globalThis, {
    window: { __TAURI_INTERNALS__: { transformCallback: () => 1 } },
  });

  const stopObserving = observeAccountStatus(queryClient);
  stopObserving();
  expect(calls).not.toContain("unwatch_account_status");
  registered(41);
  await new Promise((resolve) => setTimeout(resolve, 0));

  expect(calls).toContain("unwatch_account_status");
  Reflect.deleteProperty(globalThis, "window");
});

test("a typed Rust failure becomes a query error with a safe message, not cached data", async () => {
  handle = async () => {
    throw { kind: "sourceUnavailable" };
  };
  const queryClient = createQueryClient();

  await expect(queryClient.fetchQuery(inboxQuery(1, NEWEST_PAGE))).rejects.toThrow(
    "The local mailbox is unavailable.",
  );
  expect(queryClient.getQueryState(inboxQuery(1, NEWEST_PAGE).queryKey)?.status).toBe("error");
  expect(queryClient.getQueryData(inboxQuery(1, NEWEST_PAGE).queryKey)).toBeUndefined();
});

test("a transport rejection is reported as uncertain without exposing its diagnostics", async () => {
  handle = async () => {
    throw new Error("token=private");
  };
  const queryClient = createQueryClient();

  const read = queryClient.fetchQuery(accountsQuery);

  await expect(read).rejects.toBeInstanceOf(DesktopTransportError);
  await expect(read).rejects.toThrow("The desktop request failed. Retry to reconnect.");
});

test("concurrent readers of one snapshot share a single IPC request", async () => {
  handle = async () => [];
  const queryClient = createQueryClient();

  await Promise.all([
    queryClient.ensureQueryData(accountsQuery),
    queryClient.ensureQueryData(accountsQuery),
    queryClient.prefetchQuery(accountsQuery),
  ]);

  expect(calls).toEqual(["accounts"]);
});

test("inbox pages are cached separately per account and position", async () => {
  handle = async (_command, args) => ({ messages: [], total: 0, request: args?.request });
  const queryClient = createQueryClient();

  await queryClient.ensureQueryData(inboxQuery(1, NEWEST_PAGE));
  await queryClient.ensureQueryData(inboxQuery(2, NEWEST_PAGE));
  await queryClient.ensureQueryData(inboxQuery(1, OLDER_PAGE));
  await queryClient.ensureQueryData(inboxQuery(1, NEWEST_PAGE));

  expect(calls).toEqual(["inbox", "inbox", "inbox"]);
  expect(queryClient.getQueryData(inboxQuery(2, NEWEST_PAGE).queryKey)).toMatchObject({
    request: { accountId: 2, position: { kind: "newest" }, limit: 25 },
  });
});

test("mail change snapshots are scoped to the account and cursor", async () => {
  const queryClient = createQueryClient();
  const requests: unknown[] = [];
  handle = async (_command, args) => {
    requests.push(args);
    return { entries: [], older: null, canPush: false };
  };
  await queryClient.ensureQueryData(mailOutboxQuery(1, null));
  await queryClient.ensureQueryData(mailOutboxQuery(2, null));
  await queryClient.ensureQueryData(mailOutboxQuery(1, "12"));
  await queryClient.ensureQueryData(mailOutboxQuery(1, null));

  expect(calls).toEqual(["mail_outbox", "mail_outbox", "mail_outbox"]);
  expect(requests).toEqual([
    { accountId: 1, before: null },
    { accountId: 2, before: null },
    { accountId: 1, before: "12" },
  ]);
});

test("reload re-reads the page on screen, marks the account's other pages stale and retries a failed account list", async () => {
  let accountsAvailable = false;
  handle = async (command) => {
    if (command === "accounts") {
      if (!accountsAvailable) {
        throw { kind: "sourceUnavailable" };
      }
      return [];
    }
    return { messages: [], total: 0 };
  };
  const queryClient = createQueryClient();
  await queryClient.prefetchQuery(accountsQuery);
  await queryClient.ensureQueryData(inboxQuery(1, OLDER_PAGE));
  await queryClient.ensureQueryData(inboxQuery(2, NEWEST_PAGE));
  // The page on screen is the one with a subscriber.
  const visiblePage = new QueryObserver(queryClient, inboxQuery(1, NEWEST_PAGE));
  const unsubscribe = visiblePage.subscribe(() => {});
  await visiblePage.refetch();
  calls = [];
  accountsAvailable = true;

  await reloadMail(queryClient, 1);
  unsubscribe();

  expect(calls.toSorted()).toEqual(["accounts", "inbox"]);
  expect(queryClient.getQueryData(accountsQuery.queryKey)).toEqual([]);
  expect(queryClient.getQueryState(inboxQuery(1, OLDER_PAGE).queryKey)?.isInvalidated).toBe(true);
  expect(queryClient.getQueryState(inboxQuery(2, NEWEST_PAGE).queryKey)?.isInvalidated).toBe(false);
});

test("the reader reads one message by ID and a native change refetches it", async () => {
  handle = async (command) =>
    command === "message" ? { id: 7, body: "Hello", bodyComplete: true } : null;
  const queryClient = createQueryClient();

  const message = await queryClient.fetchQuery(messageQuery(1, 7));
  await queryClient.ensureQueryData(messageQuery(2, 7));
  expect(message).toMatchObject({ id: 7, bodyComplete: true });
  expect(calls).toEqual(["message", "message"]);

  // It lives under the account's key, so one invalidation reaches it with the pages.
  await queryClient.invalidateQueries({ queryKey: mailKeys.account(1) });
  expect(queryClient.getQueryState(messageQuery(1, 7).queryKey)?.isInvalidated).toBe(true);
  expect(queryClient.getQueryState(messageQuery(2, 7).queryKey)?.isInvalidated).toBe(false);
});

test("a failed message read is a safe error, not cached content", async () => {
  handle = async () => {
    throw { kind: "messageNotFound" };
  };
  const queryClient = createQueryClient();

  await expect(queryClient.fetchQuery(messageQuery(1, 7))).rejects.toThrow();
  expect(queryClient.getQueryData(messageQuery(1, 7).queryKey)).toBeUndefined();
});

test("asking for a missing body sends only the account and message", async () => {
  let sent: Record<string, unknown> | undefined;
  handle = async (command, args) => {
    if (command === "request_message_body") {
      sent = args;
    }
    return null;
  };
  const queryClient = createQueryClient();

  await new MutationObserver(queryClient, requestMessageBodyMutation).mutate({
    accountId: 1,
    messageId: 7,
  });

  expect(sent).toEqual({ request: { accountId: 1, messageId: 7 } });
});

function archiveMessage(queryClient: ReturnType<typeof createQueryClient>) {
  return new MutationObserver(queryClient, organizeMessageMutation(queryClient)).mutate({
    accountId: 1,
    messageId: 7,
    change: { kind: "move", folder: "archive" },
  });
}

/** Subscribes to account 1's first page, as the inbox screen does, and clears recorded calls. */
async function showFirstPage(queryClient: ReturnType<typeof createQueryClient>) {
  const visiblePage = new QueryObserver(queryClient, inboxQuery(1, NEWEST_PAGE));
  const unsubscribe = visiblePage.subscribe(() => {});
  await visiblePage.refetch();
  calls = [];
  return unsubscribe;
}

test("organizing returns Rust's undo and re-reads the account's page instead of predicting it", async () => {
  const undo = { accountId: 1, messageId: 7, change: { kind: "move", folder: "inbox" } };
  handle = async (command) =>
    command === "organize_message" ? { kind: "recorded", undo } : { messages: [], total: 0 };
  const queryClient = createQueryClient();
  await queryClient.ensureQueryData(inboxQuery(2, NEWEST_PAGE));
  const unsubscribe = await showFirstPage(queryClient);

  const outcome = await archiveMessage(queryClient);
  unsubscribe();

  expect(outcome).toEqual({ kind: "recorded", undo });
  expect(calls).toEqual(["organize_message", "inbox"]);
  expect(queryClient.getQueryState(inboxQuery(2, NEWEST_PAGE).queryKey)?.isInvalidated).toBe(false);
});

test("an organizing transport failure still re-reads the page, since Rust may have recorded it", async () => {
  handle = async (command) => {
    if (command === "organize_message") {
      throw new Error("connection reset");
    }
    return { messages: [], total: 0 };
  };
  const queryClient = createQueryClient();
  const unsubscribe = await showFirstPage(queryClient);

  await expect(archiveMessage(queryClient)).rejects.toBeInstanceOf(DesktopTransportError);
  unsubscribe();

  expect(calls).toEqual(["organize_message", "inbox"]);
});

test("page positions from the URL are validated, and anything malformed means the newest page", () => {
  expect(pagePositionFromSearch({ kind: "olderThan", cursor: "1700000000000.3" })).toEqual({
    kind: "olderThan",
    cursor: "1700000000000.3",
  });
  expect(pagePositionFromSearch(undefined)).toEqual(NEWEST_PAGE);
  expect(pagePositionFromSearch({ kind: "sideways", cursor: "1.3" })).toEqual(NEWEST_PAGE);
  expect(pagePositionFromSearch({ kind: "newerThan", cursor: 13 })).toEqual(NEWEST_PAGE);
  expect(pagePositionFromSearch({ kind: "newerThan", cursor: "x".repeat(65) })).toEqual(
    NEWEST_PAGE,
  );
  expect(pagePositionFromSearch({ kind: "newerThan", cursor: "1.3", extra: "x" })).toEqual({
    kind: "newerThan",
    cursor: "1.3",
  });
});
