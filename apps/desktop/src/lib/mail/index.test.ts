import { beforeEach, expect, mock, test } from "bun:test";
import { InfiniteQueryObserver, MutationObserver } from "@tanstack/react-query";

type Handler = (command: string, args?: Record<string, unknown>) => Promise<unknown>;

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
  mailOutboxQuery,
  observeAccountStatus,
  organizeMessageMutation,
  reloadMail,
  requestMessageBodyQuery,
} = await import("./index");
const { conversationListQuery } = await import("../conversations");

const noConversations = {
  conversations: [],
  total: 0,
  coverage: "complete",
  older: null,
  newer: null,
};

/** The list the Inbox screen shows for one mailbox, or the account's Inbox without one. */
function mailList(accountId: number, mailboxId?: number) {
  return conversationListQuery({ kind: "mailbox", accountId, mailboxId }, false);
}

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

  await expect(queryClient.fetchInfiniteQuery(mailList(1))).rejects.toThrow(
    "The local mailbox is unavailable.",
  );
  expect(queryClient.getQueryState(mailList(1).queryKey)?.status).toBe("error");
  expect(queryClient.getQueryData(mailList(1).queryKey)).toBeUndefined();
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

/** Subscribes to account 1's Inbox, as the Inbox screen does, and clears recorded calls. */
async function showInbox(queryClient: ReturnType<typeof createQueryClient>) {
  const visibleList = new InfiniteQueryObserver(queryClient, mailList(1));
  const unsubscribe = visibleList.subscribe(() => {});
  await visibleList.refetch();
  calls = [];
  return unsubscribe;
}

test("reload re-reads the list on screen, marks the account's other lists stale and retries a failed account list", async () => {
  let accountsAvailable = false;
  handle = async (command) => {
    if (command === "accounts") {
      if (!accountsAvailable) {
        throw { kind: "sourceUnavailable" };
      }
      return [];
    }
    return noConversations;
  };
  const queryClient = createQueryClient();
  await queryClient.prefetchQuery(accountsQuery);
  await queryClient.ensureInfiniteQueryData(mailList(1, 5));
  await queryClient.ensureInfiniteQueryData(mailList(2));
  const unsubscribe = await showInbox(queryClient);
  accountsAvailable = true;

  await reloadMail(queryClient, 1);
  unsubscribe();

  expect(calls.toSorted()).toEqual(["accounts", "conversation_page"]);
  expect(queryClient.getQueryData(accountsQuery.queryKey)).toEqual([]);
  expect(queryClient.getQueryState(mailList(1, 5).queryKey)?.isInvalidated).toBe(true);
  expect(queryClient.getQueryState(mailList(2).queryKey)?.isInvalidated).toBe(false);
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

  await queryClient.fetchQuery(requestMessageBodyQuery(1, 7));

  expect(sent).toEqual({ request: { accountId: 1, messageId: 7 } });
});

function archiveMessage(queryClient: ReturnType<typeof createQueryClient>) {
  return new MutationObserver(queryClient, organizeMessageMutation(queryClient)).mutate({
    accountId: 1,
    messageId: 7,
    change: { kind: "move", folder: "archive" },
  });
}

test("organizing returns Rust's undo and re-reads the account's list instead of predicting it", async () => {
  const undo = { accountId: 1, messageId: 7, change: { kind: "move", folder: "inbox" } };
  handle = async (command) =>
    command === "organize_message" ? { kind: "recorded", undo } : noConversations;
  const queryClient = createQueryClient();
  await queryClient.ensureInfiniteQueryData(mailList(2));
  const unsubscribe = await showInbox(queryClient);

  const outcome = await archiveMessage(queryClient);
  unsubscribe();

  expect(outcome).toEqual({ kind: "recorded", undo });
  expect(calls).toEqual(["organize_message", "conversation_page"]);
  expect(queryClient.getQueryState(mailList(2).queryKey)?.isInvalidated).toBe(false);
});

test("an organizing transport failure still re-reads the list, since Rust may have recorded it", async () => {
  handle = async (command) => {
    if (command === "organize_message") {
      throw new Error("connection reset");
    }
    return noConversations;
  };
  const queryClient = createQueryClient();
  const unsubscribe = await showInbox(queryClient);

  await expect(archiveMessage(queryClient)).rejects.toBeInstanceOf(DesktopTransportError);
  unsubscribe();

  expect(calls).toEqual(["organize_message", "conversation_page"]);
});
