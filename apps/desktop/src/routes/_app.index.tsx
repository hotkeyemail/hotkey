import type { QueryClient } from "@tanstack/react-query";
import { createFileRoute, redirect } from "@tanstack/react-router";
import { InboxRoute } from "../components/inbox";
import { loadViewedAccount } from "../lib/account-scope";
import { conversationListQuery, type ListScope, threadKey } from "../lib/conversations";
import { isMailboxUnavailable } from "../lib/error";
import { mailboxesQuery } from "../lib/mailboxes";
import {
  searchQuery,
  searchTextFromParam,
  unifiedSearchQuery,
  unreadOnlyFromParam,
} from "../lib/search";
import { rememberViewedAccount } from "../lib/viewed-account";
import { isMergedList, viewedList } from "../lib/viewed-list";

declare module "@tanstack/history" {
  interface HistoryState {
    inboxAlert?: { key: string; requestId: string };
  }
}

type InboxSearch = {
  /** Search text. While present the screen shows search results, not a mailbox page. */
  q?: string;
  /** Lists only unread messages, in the mailbox or in the search results. */
  unread?: true;
  /** A conversation to select, by thread, in the account named beside it. Set by a clicked alert. */
  thread?: number;
};

/**
 * Reads the newest page of the list into the cache; the list loads older pages itself.
 * Returns false when the account's mail cannot be opened, which has its own inline state;
 * every other failure keeps the route's error recovery.
 */
async function readListUnlessUnavailable(
  queryClient: QueryClient,
  scope: ListScope,
  unreadOnly: boolean,
): Promise<boolean> {
  try {
    await queryClient.ensureInfiniteQueryData(conversationListQuery(scope, unreadOnly));
    return true;
  } catch (error) {
    if (isMailboxUnavailable(error)) {
      return false;
    }
    throw error;
  }
}

export const Route = createFileRoute("/_app/")({
  validateSearch: (search: Record<string, unknown>): InboxSearch => ({
    q: searchTextFromParam(search.q),
    unread: unreadOnlyFromParam(search.unread),
    thread:
      typeof search.thread === "number" && Number.isSafeInteger(search.thread) && search.thread > 0
        ? search.thread
        : undefined,
  }),
  loaderDeps: ({ search }) => ({
    account: search.account,
    mailbox: search.mailbox,
    folder: search.folder,
    category: search.category,
    unified: search.unified,
    q: search.q,
    thread: search.thread,
    unread: search.unread === true,
  }),
  loader: async ({ deps, context: { queryClient }, location, preload }) => {
    if (!preload && deps.account !== undefined && deps.thread !== undefined) {
      throw redirect({
        to: "/",
        replace: true,
        search: { ...location.search, thread: undefined },
        state: {
          inboxAlert: {
            key: threadKey(deps.account, deps.thread),
            requestId: location.state.__TSR_key ?? location.href,
          },
        },
      });
    }
    const viewed = await loadViewedAccount(queryClient, deps.account);
    const { accountId } = viewed;
    const list = viewedList(viewed, deps);
    if (accountId === undefined || list === null) {
      return null;
    }
    const merged = isMergedList(list);
    if (!merged) {
      rememberViewedAccount(queryClient, accountId);
    }
    const mailboxes = queryClient.prefetchQuery(mailboxesQuery(accountId));
    let mailAvailable = true;
    if (deps.q !== undefined) {
      await Promise.all([
        merged
          ? queryClient.prefetchQuery(unifiedSearchQuery(deps.q, deps.unread))
          : queryClient.prefetchQuery(searchQuery(accountId, deps.q, deps.unread)),
        mailboxes,
      ]);
    } else {
      const [available] = await Promise.all([
        readListUnlessUnavailable(queryClient, list, deps.unread),
        mailboxes,
      ]);
      mailAvailable = available;
    }
    return {
      accountId,
      list,
      searchText: deps.q,
      unreadOnly: deps.unread,
      mailUnavailable: !mailAvailable,
    };
  },
  component: InboxRoute,
});
