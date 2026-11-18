import { beforeEach, expect, mock, test } from "bun:test";
import { MutationObserver, QueryObserver } from "@tanstack/react-query";

type Handler = (command: string, args?: Record<string, unknown>) => Promise<unknown>;

let calls: string[] = [];
let handle: Handler = async () => null;
mock.module("@tauri-apps/api/core", () => ({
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
  organizeMessageMutation,
  reloadMail,
  sessionQuery,
  toggleStarMutation,
} = await import("./index");

const emptySession = { stars: [], draft: { accountId: null, to: "", subject: "", body: "" } };
const starredSession = { ...emptySession, stars: [{ accountId: 1, messageId: 7 }] };

beforeEach(() => {
  calls = [];
  handle = async () => null;
});

function toggleStar(queryClient: ReturnType<typeof createQueryClient>) {
  return new MutationObserver(queryClient, toggleStarMutation(queryClient)).mutate({
    accountId: 1,
    messageId: 7,
  });
}

test("a typed Rust failure becomes a query error with a safe message, not cached data", async () => {
  handle = async () => {
    throw { kind: "sourceUnavailable" };
  };
  const queryClient = createQueryClient();

  await expect(queryClient.fetchQuery(inboxQuery(1, 0))).rejects.toThrow(
    "The local mailbox is unavailable.",
  );
  expect(queryClient.getQueryState(inboxQuery(1, 0).queryKey)?.status).toBe("error");
  expect(queryClient.getQueryData(inboxQuery(1, 0).queryKey)).toBeUndefined();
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

test("inbox pages are cached separately per account and offset", async () => {
  handle = async (_command, args) => ({ messages: [], total: 0, request: args?.request });
  const queryClient = createQueryClient();

  await queryClient.ensureQueryData(inboxQuery(1, 0));
  await queryClient.ensureQueryData(inboxQuery(2, 0));
  await queryClient.ensureQueryData(inboxQuery(1, 25));
  await queryClient.ensureQueryData(inboxQuery(1, 0));

  expect(calls).toEqual(["inbox", "inbox", "inbox"]);
  expect(queryClient.getQueryData(inboxQuery(2, 0).queryKey)).toMatchObject({
    request: { accountId: 2, offset: 0, limit: 25 },
  });
});

test("a star command replaces the session snapshot with Rust's response", async () => {
  handle = async (command) => (command === "session" ? emptySession : starredSession);
  const queryClient = createQueryClient();
  await queryClient.ensureQueryData(sessionQuery);

  await toggleStar(queryClient);

  expect(queryClient.getQueryData(sessionQuery.queryKey)).toEqual(starredSession);
  expect(calls).toEqual(["session", "toggle_star"]);
});

test("an older session read still in flight cannot overwrite a newer command result", async () => {
  const slowRead = Promise.withResolvers<unknown>();
  handle = async (command) => (command === "session" ? slowRead.promise : starredSession);
  const queryClient = createQueryClient();
  const staleRead = queryClient.fetchQuery(sessionQuery).catch(() => null);

  await toggleStar(queryClient);
  slowRead.resolve(emptySession);
  await staleRead;

  expect(queryClient.getQueryData(sessionQuery.queryKey)).toEqual(starredSession);
});

test("session commands run one at a time in the order they were issued", async () => {
  const firstCommand = Promise.withResolvers<unknown>();
  let commandsStarted = 0;
  handle = async () => {
    commandsStarted += 1;
    return commandsStarted === 1 ? firstCommand.promise : emptySession;
  };
  const queryClient = createQueryClient();

  const first = toggleStar(queryClient);
  const second = toggleStar(queryClient);
  await Promise.resolve();
  expect(commandsStarted).toBe(1);

  firstCommand.resolve(starredSession);
  await Promise.all([first, second]);
  expect(commandsStarted).toBe(2);
  expect(queryClient.getQueryData(sessionQuery.queryKey)).toEqual(emptySession);
});

test("a transport failure is not retried and re-reads what Rust actually holds", async () => {
  handle = async (command) => {
    if (command === "toggle_star") {
      throw new Error("connection reset");
    }
    return calls.filter((call) => call === "session").length === 1 ? emptySession : starredSession;
  };
  const queryClient = createQueryClient();
  await queryClient.ensureQueryData(sessionQuery);

  await expect(toggleStar(queryClient)).rejects.toBeInstanceOf(DesktopTransportError);

  expect(calls).toEqual(["session", "toggle_star", "session"]);
  expect(queryClient.getQueryData(sessionQuery.queryKey)).toEqual(starredSession);
});

test("a typed command failure keeps the current snapshot without another read", async () => {
  handle = async (command) => {
    if (command === "toggle_star") {
      throw { kind: "messageNotFound" };
    }
    return emptySession;
  };
  const queryClient = createQueryClient();
  await queryClient.ensureQueryData(sessionQuery);

  await expect(toggleStar(queryClient)).rejects.toThrow("This message is unavailable.");

  expect(calls).toEqual(["session", "toggle_star"]);
  expect(queryClient.getQueryData(sessionQuery.queryKey)).toEqual(emptySession);
});

test("reload re-reads the page on screen, marks the account's other pages stale and retries failed snapshots", async () => {
  let sessionAvailable = false;
  handle = async (command) => {
    if (command === "accounts") {
      return [];
    }
    if (command === "session") {
      if (!sessionAvailable) {
        throw { kind: "sessionUnavailable" };
      }
      return emptySession;
    }
    return { messages: [], total: 0 };
  };
  const queryClient = createQueryClient();
  await queryClient.prefetchQuery(accountsQuery);
  await queryClient.prefetchQuery(sessionQuery);
  await queryClient.ensureQueryData(inboxQuery(1, 25));
  await queryClient.ensureQueryData(inboxQuery(2, 0));
  // The page on screen is the one with a subscriber.
  const visiblePage = new QueryObserver(queryClient, inboxQuery(1, 0));
  const unsubscribe = visiblePage.subscribe(() => {});
  await visiblePage.refetch();
  calls = [];
  sessionAvailable = true;

  await reloadMail(queryClient, 1);
  unsubscribe();

  expect(calls.toSorted()).toEqual(["inbox", "session"]);
  expect(queryClient.getQueryData(sessionQuery.queryKey)).toEqual(emptySession);
  expect(queryClient.getQueryState(inboxQuery(1, 25).queryKey)?.isInvalidated).toBe(true);
  expect(queryClient.getQueryState(inboxQuery(2, 0).queryKey)?.isInvalidated).toBe(false);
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
  const visiblePage = new QueryObserver(queryClient, inboxQuery(1, 0));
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
  await queryClient.ensureQueryData(inboxQuery(2, 0));
  const unsubscribe = await showFirstPage(queryClient);

  const outcome = await archiveMessage(queryClient);
  unsubscribe();

  expect(outcome).toEqual({ kind: "recorded", undo });
  expect(calls).toEqual(["organize_message", "inbox"]);
  expect(queryClient.getQueryState(inboxQuery(2, 0).queryKey)?.isInvalidated).toBe(false);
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
