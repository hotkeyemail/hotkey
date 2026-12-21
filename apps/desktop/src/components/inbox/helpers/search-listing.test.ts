import { expect, test } from "bun:test";
import { describeSearchCoverage } from "../../../lib/search";
import type { SearchResponse_Serialize } from "../../../lib/tauri/generated/bindings";
import { listingFromSearch } from "./search-listing";

const one = { kind: "account" } as const;
const all = { kind: "allAccounts" } as const;

function response(
  found: [accountId: number, threadId: number][],
  rest: Partial<SearchResponse_Serialize> = {},
): SearchResponse_Serialize {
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
  };
}

function warningFor(
  listing: ReturnType<typeof listingFromSearch>,
  nameOf?: (accountId: number) => string | undefined,
) {
  if (listing?.search === undefined) {
    throw new Error("Not a search listing.");
  }
  return describeSearchCoverage(listing.search, nameOf);
}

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

test("coverage warnings say what is missing, and fully downloaded mail has no warning", () => {
  const warning = (coverage: SearchResponse_Serialize["coverage"]) =>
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
