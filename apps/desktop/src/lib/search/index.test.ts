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
const { createQueryClient } = await import("../query");
const { mailKeys } = await import("../mail");
const {
  describeSearchCoverage,
  MAX_SEARCH_TEXT_LENGTH,
  searchQuery,
  searchTextFromParam,
  unifiedSearchQuery,
  unreadOnlyFromParam,
} = await import("./index");

beforeEach(() => {
  requests = [];
  handle = async () => ({
    messages: [],
    coverage: "complete",
    complete: true,
    moreAvailable: false,
    next: null,
  });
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

test("a search asks Rust for that account's text and presents results as one unpaged list", async () => {
  handle = async () => ({
    messages: [{ id: 3 }, { id: 2 }],
    coverage: "history",
    complete: false,
    moreAvailable: true,
    next: "-5.2",
  });
  const queryClient = createQueryClient();

  const listing = await queryClient.fetchQuery(searchQuery(7, "invoice", true));

  expect(requests).toEqual([
    {
      command: "search_mail",
      args: {
        request: { accountId: 7, query: "invoice", limit: 50, unreadOnly: true, after: null },
      },
    },
  ]);
  expect(listing).toMatchObject({
    total: 2,
    older: null,
    newer: null,
    coverage: "history",
    search: { complete: false, moreAvailable: true, coverage: "history" },
  });
});

test("showing more reads the next page after the last result and appends it", async () => {
  const responses = [
    { messages: [{ id: 3 }, { id: 2 }], next: "-3.2", moreAvailable: true },
    { messages: [{ id: 1 }], next: null, moreAvailable: false },
  ];
  handle = async () => ({
    coverage: "complete",
    complete: true,
    ...responses.shift(),
  });
  const queryClient = createQueryClient();

  const listing = await queryClient.fetchQuery(searchQuery(7, "invoice", false, 2));

  expect(listing.messages.map((message) => message.id)).toEqual([3, 2, 1]);
  expect(listing.total).toBe(3);
  expect(listing.search?.moreAvailable).toBe(false);
  expect(requests).toMatchObject([
    { args: { request: { after: null } } },
    { args: { request: { after: "-3.2" } } },
  ]);
});

test("asking for more pages than exist stops at the last one", async () => {
  const queryClient = createQueryClient();

  await queryClient.fetchQuery(searchQuery(7, "invoice", false, 4));

  expect(requests).toHaveLength(1);
});

test("searches are cached per account, text and filter, and refresh with the account's mail", async () => {
  const queryClient = createQueryClient();
  await queryClient.ensureQueryData(searchQuery(1, "a", false));
  await queryClient.ensureQueryData(searchQuery(1, "a", true));
  await queryClient.ensureQueryData(searchQuery(2, "a", false));
  await queryClient.ensureQueryData(searchQuery(1, "a", false));

  expect(requests).toHaveLength(3);

  await queryClient.invalidateQueries({ queryKey: mailKeys.account(1) });

  expect(queryClient.getQueryState(searchQuery(1, "a", false).queryKey)?.isInvalidated).toBe(true);
  expect(queryClient.getQueryState(searchQuery(2, "a", false).queryKey)?.isInvalidated).toBe(false);
});

test("a failed search is a typed query error with a safe message, not cached data", async () => {
  handle = async () => {
    throw { kind: "sourceUnavailable" };
  };
  const queryClient = createQueryClient();

  await expect(queryClient.fetchQuery(searchQuery(1, "secret words", false))).rejects.toThrow(
    "The local mailbox is unavailable.",
  );
  expect(queryClient.getQueryData(searchQuery(1, "secret words", false).queryKey)).toBeUndefined();
});

test("coverage warnings say what is missing, and fully downloaded mail has no warning", () => {
  const search = { moreAvailable: false };

  expect(describeSearchCoverage({ ...search, coverage: "complete", complete: true })).toBeNull();
  expect(describeSearchCoverage({ ...search, coverage: "history", complete: false })).toContain(
    "older mail is still downloading",
  );
  expect(
    describeSearchCoverage({ ...search, coverage: "recentHeaders", complete: false }),
  ).toContain("message text can't be searched yet");
  expect(describeSearchCoverage({ ...search, coverage: "notStarted", complete: false })).toContain(
    "no mail has been downloaded",
  );
});

test("a search across accounts sends no account, keeps each hit's account and reports the least downloaded coverage", async () => {
  handle = async () => ({
    hits: [
      { accountId: 2, message: { id: 4, threadId: 9 } },
      { accountId: 1, message: { id: 3, threadId: 9 } },
    ],
    coverage: [
      { accountId: 1, coverage: "complete" },
      { accountId: 2, coverage: "history" },
    ],
    complete: false,
    moreAvailable: false,
    next: null,
  });
  const queryClient = createQueryClient();

  const results = await queryClient.fetchQuery(unifiedSearchQuery("invoice", true));

  expect(requests).toEqual([
    {
      command: "search_all_mail",
      args: { request: { query: "invoice", limit: 50, unreadOnly: true, after: null } },
    },
  ]);
  expect(results.hits.map((hit) => hit.accountId)).toEqual([2, 1]);
  expect(results.coverage).toBe("history");
  expect(results.search).toMatchObject({ complete: false, coverage: "history" });
});

test("showing more across accounts continues after the cursor and appends the hits", async () => {
  const responses = [
    { hits: [{ accountId: 1, message: { id: 2 } }], next: "-2.1.2", moreAvailable: true },
    { hits: [{ accountId: 2, message: { id: 1 } }], next: null, moreAvailable: false },
  ];
  handle = async () => ({
    coverage: [{ accountId: 1, coverage: "complete" }],
    complete: true,
    ...responses.shift(),
  });
  const queryClient = createQueryClient();

  const results = await queryClient.fetchQuery(unifiedSearchQuery("invoice", false, 2));

  expect(results.hits.map((hit) => [hit.accountId, hit.message.id])).toEqual([
    [1, 2],
    [2, 1],
  ]);
  expect(requests).toMatchObject([
    { args: { request: { after: null } } },
    { args: { request: { after: "-2.1.2" } } },
  ]);
});

test("searches across accounts refresh with any account's mail, not one account's", async () => {
  const queryClient = createQueryClient();
  await queryClient.ensureQueryData(unifiedSearchQuery("a", false));

  await queryClient.invalidateQueries({ queryKey: mailKeys.unified });

  expect(queryClient.getQueryState(unifiedSearchQuery("a", false).queryKey)?.isInvalidated).toBe(
    true,
  );
  expect(queryClient.getQueryState(searchQuery(1, "a", false).queryKey)).toBeUndefined();
});

test("a coverage warning across accounts names only the accounts missing mail", () => {
  const names: Record<number, string> = { 1: "Work", 2: "Home", 3: "Club" };
  const summary = {
    coverage: "notStarted" as const,
    complete: false,
    moreAvailable: false,
    accounts: [
      { accountId: 1, coverage: "complete" as const },
      { accountId: 2, coverage: "history" as const },
      { accountId: 3, coverage: "notStarted" as const },
    ],
  };

  const warning = describeSearchCoverage(summary, (id) => names[id]);

  expect(warning).toBe(
    "Results may be missing from Home (older mail is still downloading); Club (no mail has been downloaded yet).",
  );
  expect(describeSearchCoverage({ ...summary, complete: true })).toBeNull();
});
