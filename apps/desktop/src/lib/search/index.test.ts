import { beforeEach, expect, mock, test } from "bun:test";

type Handler = (command: string, args?: Record<string, unknown>) => Promise<unknown>;

let requests: unknown[] = [];
let handle: Handler = async () => null;
const tauriCore = { ...(await import("@tauri-apps/api/core")) };
mock.module("@tauri-apps/api/core", () => ({
  ...tauriCore,
  invoke: (command: string, args?: Record<string, unknown>) => {
    requests.push({ command, args });
    return handle(command, args);
  },
}));
const { InfiniteQueryObserver } = await import("@tanstack/react-query");
const { createQueryClient } = await import("../query");
const { mailKeys } = await import("../mail");
const {
  describeSearchCoverage,
  listingFromSearch,
  MAX_SEARCH_TEXT_LENGTH,
  searchQuery,
  searchTextFromParam,
  showMoreResults,
  unreadOnlyFromParam,
} = await import("./index");

const one = { kind: "account", accountId: 7 } as const;
const all = { kind: "allAccounts" } as const;

type Response = Parameters<typeof listingFromSearch>[1][number];

function response(found: [accountId: number, threadId: number][], rest: Partial<Response> = {}) {
  return {
    conversations: found.map(([accountId, threadId]) => ({
      accountId,
      messageCount: 3,
      unreadCount: 2,
      latest: {
        id: threadId * 10,
        threadId,
        sender: { name: null, address: "a@example.test" },
        subject: "Subject",
        snippet: "",
        bodyComplete: true,
        receivedAt: "100",
        unread: false,
        starred: false,
        mailboxIds: [1],
      },
    })),
    coverage: "complete",
    accountCoverage: [],
    older: null,
    ...rest,
  } satisfies Response;
}

beforeEach(() => {
  requests = [];
  handle = async () => response([]);
});
test("search text from the address is trimmed, and blank or oversized text is no search", () => {
  expect(searchTextFromParam("  quarterly report ")).toBe("quarterly report");
  for (const invalid of ["", "   ", "a".repeat(MAX_SEARCH_TEXT_LENGTH + 1), 5, null, undefined]) {
    expect(searchTextFromParam(invalid)).toBeUndefined();
  }
  expect(searchTextFromParam("a".repeat(MAX_SEARCH_TEXT_LENGTH))).toBeDefined();
});

test("only the boolean true switches the unread filter on", () => {
  expect(unreadOnlyFromParam(true)).toBe(true);
  for (const other of [false, "true", 1, null, undefined]) {
    expect(unreadOnlyFromParam(other)).toBeUndefined();
  }
});

/** The warning a screen shows above `listing`. */
function warningFor(
  listing: ReturnType<typeof listingFromSearch>,
  nameOf?: (accountId: number) => string | undefined,
) {
  if (listing?.search === undefined) {
    throw new Error("Not a search listing.");
  }
  return describeSearchCoverage(listing.search, nameOf);
}

/** A mounted result list: the query with someone watching it, as the screen holds it. */
function watch(queryClient: ReturnType<typeof createQueryClient>, text = "invoice") {
  const observer = new InfiniteQueryObserver(queryClient, {
    ...searchQuery(one, text, false),
    retry: false,
  });
  const stop = observer.subscribe(() => {});
  const shown = () =>
    listingFromSearch(one.kind, observer.getCurrentResult().data?.pages ?? [])?.entries.map(
      (entry) => entry.key,
    );
  return { observer, shown, stop };
}

/** Answers each request from the position it asks for. */
function servePages(pages: Record<string, Response>) {
  handle = async (_command, args) => {
    const { after } = (args as { request: { after: string | null } }).request;
    return pages[after ?? "newest"];
  };
}

test("a search asks Rust for its scope and text, one account or all of them", async () => {
  const queryClient = createQueryClient();

  await queryClient.fetchInfiniteQuery(searchQuery(one, "invoice", true));
  await queryClient.fetchInfiniteQuery(searchQuery(all, "invoice", false));

  expect(requests).toEqual([
    {
      command: "search_mail",
      args: { request: { scope: one, query: "invoice", limit: 50, unreadOnly: true, after: null } },
    },
    {
      command: "search_mail",
      args: {
        request: { scope: all, query: "invoice", limit: 50, unreadOnly: false, after: null },
      },
    },
  ]);
});

test("a result row carries its own account and the whole conversation's counts", () => {
  const listing = listingFromSearch(all.kind, [
    response([
      [2, 9],
      [1, 9],
    ]),
  ]);

  expect(
    listing?.entries.map((entry) => [entry.key, entry.messageCount, entry.unreadCount]),
  ).toEqual([
    ["2:9", 3, 2],
    ["1:9", 3, 2],
  ]);
});

test("showing more reads only the next page and keeps the results already shown", async () => {
  servePages({
    newest: response(
      [
        [7, 3],
        [7, 2],
      ],
      { older: "2.7.20" },
    ),
    // Mail that arrived meanwhile moved conversation 2 into this page too.
    "2.7.20": response([
      [7, 2],
      [7, 1],
    ]),
  });
  const { observer, shown, stop } = watch(createQueryClient());
  await observer.refetch();
  requests = [];

  await observer.fetchNextPage();

  expect(requests).toMatchObject([{ args: { request: { after: "2.7.20" } } }]);
  expect(shown()).toEqual(["7:3", "7:2", "7:1"]);
  expect(observer.getCurrentResult().hasNextPage).toBe(false);
  stop();
});

test("show more still delivers its page when mail changes while it loads", async () => {
  servePages({
    newest: response([[7, 3]], { older: "3.7.30" }),
    "3.7.30": response([[7, 2]], { older: "2.7.20" }),
    "2.7.20": response([[7, 1]]),
  });
  const queryClient = createQueryClient();
  const { observer, shown, stop } = watch(queryClient);
  await observer.refetch();
  requests = [];

  const showingMore = showMoreResults(queryClient, searchQuery(one, "invoice", false));
  const mailChange = queryClient.invalidateQueries({ queryKey: mailKeys.account(7) });
  await Promise.all([showingMore, mailChange]);

  expect(shown()).toEqual(["7:3", "7:2"]);
  // The cancelled load, the refresh of what was shown, then the page that was asked for.
  expect(requests).toMatchObject(
    ["3.7.30", null, "3.7.30"].map((after) => ({ args: { request: { after } } })),
  );
  stop();
});

test("a failed show more or refresh keeps the loaded results and reports the problem", async () => {
  servePages({ newest: response([[7, 3]], { older: "3.7.30" }) });
  const queryClient = createQueryClient();
  const { observer, shown, stop } = watch(queryClient);
  await observer.refetch();
  handle = async () => {
    throw { kind: "sourceUnavailable" };
  };

  await observer.fetchNextPage();

  expect(observer.getCurrentResult().error?.message).toBe("The local mailbox is unavailable.");
  expect(shown()).toEqual(["7:3"]);

  await observer.refetch();

  expect(observer.getCurrentResult().isError).toBe(true);
  expect(shown()).toEqual(["7:3"]);
  stop();
});

test("a refresh reads again every page that was loaded", async () => {
  servePages({
    newest: response([[7, 3]], { older: "3.7.30" }),
    "3.7.30": response([[7, 2]]),
  });
  const queryClient = createQueryClient();
  const { observer, shown, stop } = watch(queryClient);
  await observer.refetch();
  await observer.fetchNextPage();
  requests = [];

  await queryClient.invalidateQueries({ queryKey: mailKeys.account(7) });

  expect(requests).toHaveLength(2);
  expect(shown()).toEqual(["7:3", "7:2"]);
  stop();
});

test("searches are cached per scope, text and filter, and refresh with that scope's mail", async () => {
  const queryClient = createQueryClient();
  const account = (accountId: number) => ({ kind: "account", accountId }) as const;
  await queryClient.ensureInfiniteQueryData(searchQuery(account(1), "a", false));
  await queryClient.ensureInfiniteQueryData(searchQuery(account(1), "a", true));
  await queryClient.ensureInfiniteQueryData(searchQuery(account(2), "a", false));
  await queryClient.ensureInfiniteQueryData(searchQuery(all, "a", false));
  await queryClient.ensureInfiniteQueryData(searchQuery(account(1), "a", false));
  const stale = (scope: typeof all | ReturnType<typeof account>) =>
    queryClient.getQueryState(searchQuery(scope, "a", false).queryKey)?.isInvalidated;

  expect(requests).toHaveLength(4);

  await queryClient.invalidateQueries({ queryKey: mailKeys.account(1) });

  expect([stale(account(1)), stale(account(2)), stale(all)]).toEqual([true, false, false]);

  await queryClient.invalidateQueries({ queryKey: mailKeys.unified });

  expect([stale(account(2)), stale(all)]).toEqual([false, true]);
});

test("a failed search is a typed query error with a safe message, not cached data", async () => {
  handle = async () => {
    throw { kind: "sourceUnavailable" };
  };
  const queryClient = createQueryClient();
  const query = searchQuery(one, "secret words", false);

  await expect(queryClient.fetchInfiniteQuery(query)).rejects.toThrow(
    "The local mailbox is unavailable.",
  );
  expect(queryClient.getQueryData(query.queryKey)).toBeUndefined();
});

test("coverage warnings say what is missing, and fully downloaded mail has no warning", () => {
  const warning = (coverage: Response["coverage"]) =>
    warningFor(listingFromSearch(one.kind, [response([], { coverage })]));

  expect(warning("complete")).toBeNull();
  expect(warning("history")).toContain("older mail is still downloading");
  expect(warning("recentHeaders")).toContain("message text can't be searched yet");
  expect(warning("notStarted")).toContain("no mail has been downloaded");
});

test("a coverage warning across accounts names only the accounts missing mail", () => {
  const names: Record<number, string> = { 1: "Work", 2: "Home", 3: "Club" };
  const listing = listingFromSearch(all.kind, [
    response([], {
      coverage: "notStarted",
      accountCoverage: [
        { accountId: 1, coverage: "complete" },
        { accountId: 2, coverage: "history" },
        { accountId: 3, coverage: "notStarted" },
      ],
    }),
  ]);

  expect(listing?.coverage).toBe("notStarted");
  expect(warningFor(listing, (id) => names[id])).toBe(
    "Results may be missing from Home (older mail is still downloading); Club (no mail has been downloaded yet).",
  );
});
