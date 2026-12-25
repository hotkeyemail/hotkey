import type { QueryClient } from "@tanstack/react-query";
import { createFileRoute, redirect } from "@tanstack/react-router";
import { InboxRoute } from "../components/inbox";
import { conversationListQuery, type ListScope, threadKey } from "../lib/conversations";
import { isMergedList, loadCurrentView, rememberViewedAccount } from "../lib/current-view";
import { isMailboxUnavailable } from "../lib/error";
import { mailboxesQuery } from "../lib/mailboxes";
import { searchQuery, searchScope, searchTextFromParam, unreadOnlyFromParam } from "../lib/search";

declare module "@tanstack/history" {
  interface HistoryState {
    inboxAlert?: { accountId: number; key: string; requestId: string };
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
  // Warms what the screen reads. The screen works its list out itself, because the router keeps
  // an address's answer and what the address shows can change meanwhile.
  loader: async ({ deps, context: { queryClient }, location, preload }) => {
    if (!preload && deps.account !== undefined && deps.thread !== undefined) {
      throw redirect({
        to: "/",
        replace: true,
        search: { ...location.search, thread: undefined },
        state: {
          inboxAlert: {
            accountId: deps.account,
            key: threadKey(deps.account, deps.thread),
            requestId: location.state.__TSR_key ?? location.href,
          },
        },
      });
    }
    const view = await loadCurrentView(queryClient, deps);
    const { accountId, list } = view;
    if (accountId === undefined || list === null) {
      return { unavailableList: null };
    }
    rememberViewedAccount(queryClient, view);
    const mailboxes = queryClient.prefetchQuery(mailboxesQuery(accountId));
    let mailAvailable = true;
    if (deps.q !== undefined) {
      await Promise.all([
        queryClient.prefetchInfiniteQuery(
          searchQuery(searchScope(isMergedList(list), accountId), deps.q, deps.unread),
        ),
        mailboxes,
      ]);
    } else {
      const [available] = await Promise.all([
        readListUnlessUnavailable(queryClient, list, deps.unread),
        mailboxes,
      ]);
      mailAvailable = available;
    }
    return { unavailableList: mailAvailable ? null : list };
  },
  component: InboxRoute,
});
