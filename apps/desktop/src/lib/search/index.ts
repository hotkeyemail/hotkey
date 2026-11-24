import { queryOptions } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { describeCommandError } from "../error";
import { mailKeys, pageCachePolicy } from "../mail";
import { commands, type MailCoverage, type Message, type Page } from "../tauri/generated/bindings";
import { readCommand } from "../tauri/result";

/**
 * Searching an account's downloaded mail. Rust runs the search over its local index
 * and reports how much of the account was available to it; this module caches the
 * result and turns that coverage into words the person can act on.
 */

/** How many matches one page of a search shows. Rust returns at most 99. */
export const SEARCH_RESULT_LIMIT = 50;

/** Longer text is a paste, not a search. Rust enforces the same limit. */
export const MAX_SEARCH_TEXT_LENGTH = 256;

/** How long typing must pause before the search runs. */
export const SEARCH_DEBOUNCE_MS = 250;

export type AccountSearchCoverage = { accountId: number; coverage: MailCoverage };

/** What a search found beyond the messages themselves. */
export type SearchSummary = {
  coverage: MailCoverage;
  /** Every message of the account is downloaded, so no match can be missing. */
  complete: boolean;
  /** More messages match than are shown. */
  moreAvailable: boolean;
  accounts?: AccountSearchCoverage[];
};

export type SearchHit = { accountId: number; message: Message };

export type UnifiedSearchResults = {
  hits: SearchHit[];
  coverage: MailCoverage;
  search: SearchSummary;
};

const COVERAGE_ORDER: readonly MailCoverage[] = [
  "notStarted",
  "recentHeaders",
  "history",
  "complete",
];

function leastDownloaded(accounts: readonly AccountSearchCoverage[]): MailCoverage {
  let least: MailCoverage = "complete";
  for (const { coverage } of accounts) {
    if (COVERAGE_ORDER.indexOf(coverage) < COVERAGE_ORDER.indexOf(least)) {
      least = coverage;
    }
  }
  return least;
}

async function readSearchPages<Response extends { next?: string | null }>(
  pages: number,
  read: (after: string | null) => Promise<Response>,
): Promise<Response[]> {
  const responses: Response[] = [];
  let after: string | null = null;
  for (let page = 0; page < pages; page += 1) {
    const response = await read(after);
    responses.push(response);
    after = response.next ?? null;
    if (after === null) {
      break;
    }
  }
  if (responses.length === 0) {
    throw new Error("A search reads at least one page.");
  }
  return responses;
}

/**
 * What the message list shows: a page of a mailbox, or search results. Results have
 * no older or newer pages, and `total` is the number shown.
 */
export type MailListing = Page & { search?: SearchSummary };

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

/**
 * The newest matches of `text` in one account's downloaded mail: `pages` pages of
 * {@link SEARCH_RESULT_LIMIT}, each found after the last result of the one before. "Show more"
 * asks for one page more; a refresh reads the same number of pages again.
 */
export function searchQuery(accountId: number, text: string, unreadOnly: boolean, pages = 1) {
  return queryOptions({
    queryKey: [...mailKeys.account(accountId), "search", { text, unreadOnly, pages }],
    queryFn: async (): Promise<MailListing> => {
      const responses = await readSearchPages(pages, (after) =>
        readCommand(
          commands.searchMail({
            accountId,
            query: text,
            limit: SEARCH_RESULT_LIMIT,
            unreadOnly,
            after,
          }),
          describeCommandError,
        ),
      );
      const last = responses[responses.length - 1];
      const messages: Message[] = responses.flatMap((response) => response.messages);
      return {
        messages,
        total: messages.length,
        coverage: last.coverage,
        older: null,
        newer: null,
        search: {
          coverage: last.coverage,
          complete: last.complete,
          moreAvailable: last.moreAvailable,
        },
      };
    },
    ...pageCachePolicy,
  });
}

export function unifiedSearchQuery(text: string, unreadOnly: boolean, pages = 1) {
  return queryOptions({
    queryKey: [...mailKeys.unified, "search", { text, unreadOnly, pages }],
    queryFn: async (): Promise<UnifiedSearchResults> => {
      const responses = await readSearchPages(pages, (after) =>
        readCommand(
          commands.searchAllMail({
            query: text,
            limit: SEARCH_RESULT_LIMIT,
            unreadOnly,
            after,
          }),
          describeCommandError,
        ),
      );
      const last = responses[responses.length - 1];
      const coverage = leastDownloaded(last.coverage);
      return {
        hits: responses.flatMap((response) => response.hits),
        coverage,
        search: {
          coverage,
          complete: last.complete,
          moreAvailable: last.moreAvailable,
          accounts: last.coverage,
        },
      };
    },
    ...pageCachePolicy,
  });
}

const ACCOUNT_COVERAGE_REASONS: Record<MailCoverage, string> = {
  notStarted: "no mail has been downloaded yet",
  recentHeaders:
    "only recent senders and subjects are downloaded, and message text can't be searched yet",
  history: "older mail is still downloading",
  complete: "",
};

/**
 */
/**
 * The warning shown above search results, or `null` when the account's mail is
 * fully downloaded and nothing the text matches can be missing.
 */
export function describeSearchCoverage(
  summary: SearchSummary,
  nameOf: (accountId: number) => string | undefined = () => undefined,
): string | null {
  if (summary.complete) {
    return null;
  }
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

/**
 * Text being typed into the search box, applied after a pause. `applied` is the
 * text the page currently searches for; it replaces the draft when it changes from
 * outside (clearing the search, leaving for another mailbox).
 */
export function useSearchDraft(
  applied: string,
  apply: (text: string) => void,
  delayMs: number = SEARCH_DEBOUNCE_MS,
): [draft: string, setDraft: (text: string) => void, applyNow: (text: string) => void] {
  const [draft, setDraft] = useState(applied);
  const [appliedBefore, setAppliedBefore] = useState(applied);
  if (applied !== appliedBefore) {
    setAppliedBefore(applied);
    setDraft(applied);
  }

  useEffect(() => {
    if (draft.trim() === applied) {
      return;
    }
    const timer = setTimeout(() => apply(draft.trim()), delayMs);
    return () => clearTimeout(timer);
  }, [draft, applied, apply, delayMs]);

  const applyNow = (text: string) => {
    setDraft(text);
    apply(text.trim());
  };
  return [draft, setDraft, applyNow];
}
