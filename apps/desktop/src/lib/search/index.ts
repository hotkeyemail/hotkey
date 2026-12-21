import {
  InfiniteQueryObserver,
  infiniteQueryOptions,
  type QueryClient,
} from "@tanstack/react-query";
import { type Listing, listEntryOf, listingFromPages } from "../conversations";
import { describeCommandError } from "../error";
import { mailKeys, pageCachePolicy } from "../mail";
import {
  type AccountCoverage,
  commands,
  type MailCoverage,
  type SearchResponse_Serialize,
  type SearchScope,
} from "../tauri/generated/bindings";
import { readCommand } from "../tauri/result";

/**
 * Searching downloaded mail, in one account or all of them. Rust runs the search over its
 * local indexes and reports how much mail was available to it; this module caches the
 * pages and turns that coverage into words the person can act on.
 */

/** How many conversations one page of a search shows. Rust returns at most 99. */
export const SEARCH_RESULT_LIMIT = 50;

/** Longer text is a paste, not a search. Rust enforces the same limit. */
export const MAX_SEARCH_TEXT_LENGTH = 256;

/** How long typing must pause before the search runs. */
export const SEARCH_DEBOUNCE_MS = 250;

/** The page position of a search's first request: no earlier page to continue from. */
const NEWEST_RESULTS: string | null = null;

/** What a search found beyond the rows themselves. */
export type SearchSummary = {
  /** The least downloaded of the searched accounts. */
  coverage: MailCoverage;
  /** More conversations match than are shown. */
  moreAvailable: boolean;
  /** Each searched account's coverage, when the search covers every account. */
  accounts?: AccountCoverage[];
};

/** Reads the search text from untrusted URL state; blank or oversized text is no search. */
export function searchTextFromParam(value: unknown): string | undefined {
  if (typeof value !== "string") {
    return undefined;
  }
  const text = value.trim();
  if (text === "" || text.length > MAX_SEARCH_TEXT_LENGTH) {
    return undefined;
  }
  return text;
}

/** Reads the unread filter from untrusted URL state. Absent means all mail. */
export function unreadOnlyFromParam(value: unknown): true | undefined {
  return value === true ? true : undefined;
}

/** A merged view searches every account; any other searches the one it is anchored to. */
export function searchScope(merged: boolean, accountId: number): SearchScope {
  return merged ? { kind: "allAccounts" } : { kind: "account", accountId };
}

/**
 * The conversations matching `text` in `scope`, newest first: one page of
 * {@link SEARCH_RESULT_LIMIT}, then each older page from the position the previous one
 * returned. A refresh reads every loaded page again.
 */
export function searchQuery(scope: SearchScope, text: string, unreadOnly: boolean) {
  const owner = scope.kind === "account" ? mailKeys.account(scope.accountId) : mailKeys.unified;
  return infiniteQueryOptions({
    queryKey: [...owner, "search", { text, unreadOnly }],
    queryFn: ({ pageParam }) =>
      readCommand(
        commands.searchMail({
          scope,
          query: text,
          limit: SEARCH_RESULT_LIMIT,
          unreadOnly,
          after: pageParam,
        }),
        describeCommandError,
      ),
    initialPageParam: NEWEST_RESULTS,
    getNextPageParam: (last) => last.older ?? undefined,
    ...pageCachePolicy,
  });
}

/**
 * Loads the next older page of a search, because the person asked for it. A mail change
 * cancels a page load in flight to read the loaded pages again, so the page is asked for
 * again after that refresh, until it arrives or a read fails.
 */
export async function showMoreResults(
  queryClient: QueryClient,
  search: ReturnType<typeof searchQuery>,
): Promise<void> {
  // Watches this search only, so typing another one meanwhile does not redirect the loads.
  const observer = new InfiniteQueryObserver(queryClient, search);
  const loaded = observer.getCurrentResult().data?.pages.length ?? 0;
  let result = observer.getCurrentResult();
  do {
    result = await observer.fetchNextPage();
  } while (!result.isError && result.hasNextPage && (result.data?.pages.length ?? 0) <= loaded);
}

/**
 * The loaded pages of a search as list rows. `total` is the number shown, and coverage is
 * the most recently read page's.
 */
export function listingFromSearch(
  kind: SearchScope["kind"],
  pages: readonly SearchResponse_Serialize[],
): Listing | undefined {
  const last = pages.at(-1);
  const joined = listingFromPages(
    pages.map((page) => ({
      entries: page.conversations.map(listEntryOf),
      total: 0,
      coverage: page.coverage,
      older: page.older,
      newer: null,
    })),
  );
  if (last === undefined || joined === undefined) {
    return undefined;
  }
  return {
    ...joined,
    total: joined.entries.length,
    coverage: last.coverage,
    search: {
      coverage: last.coverage,
      moreAvailable: last.older !== null,
      accounts: kind === "allAccounts" ? last.accountCoverage : undefined,
    },
  };
}

const ACCOUNT_COVERAGE_REASONS: Record<MailCoverage, string> = {
  notStarted: "no mail has been downloaded yet",
  recentHeaders:
    "only recent senders and subjects are downloaded, and message text can't be searched yet",
  history: "older mail is still downloading",
  complete: "",
};

/**
 * The warning shown above search results, or `null` when the searched mail is
 * fully downloaded and nothing the text matches can be missing.
 */
export function describeSearchCoverage(
  summary: SearchSummary,
  nameOf: (accountId: number) => string | undefined = () => undefined,
): string | null {
  if (summary.accounts !== undefined) {
    const missing = summary.accounts
      .filter((account) => account.coverage !== "complete")
      .map(
        (account) =>
          `${nameOf(account.accountId) ?? "an account"} (${ACCOUNT_COVERAGE_REASONS[account.coverage]})`,
      );
    return missing.length === 0 ? null : `Results may be missing from ${missing.join("; ")}.`;
  }
  switch (summary.coverage) {
    case "notStarted":
      return "Results may be missing: no mail has been downloaded yet.";
    case "recentHeaders":
      return "Results may be missing: only recent senders and subjects are downloaded so far, and message text can't be searched yet.";
    case "history":
      return "Results may be missing: older mail is still downloading.";
    case "complete":
      return null;
  }
}
