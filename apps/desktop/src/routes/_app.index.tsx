import type { QueryClient } from "@tanstack/react-query";
import { createFileRoute, redirect } from "@tanstack/react-router";
import { InboxRoute } from "../components/inbox";
import {
  readSelectedAccount,
  resolveScope,
  resolveViewAccount,
  showsMergedInbox,
} from "../lib/account-scope";
import {
  categoryScope,
  conversationListQuery,
  type ListScope,
  threadKey,
  unifiedScope,
} from "../lib/conversations";
import { isMailboxUnavailable } from "../lib/error";
import { accountsQuery } from "../lib/mail";
import { mailboxesQuery } from "../lib/mailboxes";
import { preferencesQuery } from "../lib/preferences";
import {
  searchQuery,
  searchTextFromParam,
  unifiedSearchQuery,
  unreadOnlyFromParam,
} from "../lib/search";
import { readViewedAccount, rememberViewedAccount } from "../lib/viewed-account";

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
    // Shares the layout's in-flight accounts read; a failure carries its own message.
    const accounts = await queryClient.ensureQueryData(accountsQuery);
    // The remembered account comes from the stored preferences; without them the first one opens.
    await queryClient.ensureQueryData(preferencesQuery).catch(() => undefined);
    const accountIds = accounts.map((account) => account.id);
    const accountScope = resolveScope(accountIds, readSelectedAccount(queryClient));
    // Without an account in the address, a single-account scope opens that account.
    const accountId = resolveViewAccount(
      accountIds,
      accountScope,
      deps.account,
      readViewedAccount(queryClient),
    );
    if (accountId === undefined) {
      return null;
    }
    // A merged view is one role or one inbox category of every account; it has no mailbox of
    // its own and does not change which account was viewed last. A mailbox or folder named
    // beside it wins.
    const named = deps.mailbox !== undefined || deps.folder !== undefined;
    // Under All Accounts the Inbox itself is the merged one.
    const mergedInbox = !named && showsMergedInbox(accountScope, deps);
    const unified = named ? undefined : (deps.unified ?? (mergedInbox ? "inbox" : undefined));
    const category = named || unified !== undefined ? undefined : deps.category;
    const folder = deps.mailbox === undefined ? deps.folder : undefined;
    if (unified === undefined && category === undefined) {
      rememberViewedAccount(queryClient, accountId);
    }
    const mailboxes = queryClient.prefetchQuery(mailboxesQuery(accountId));
    let scope: ListScope = { kind: "mailbox", accountId, mailboxId: deps.mailbox };
    if (unified !== undefined) {
      scope = unifiedScope(unified);
    } else if (category !== undefined) {
      scope = categoryScope(category);
    } else if (folder !== undefined) {
      scope = { kind: "folder", accountId, path: folder };
    }
    const merged = unified !== undefined || category !== undefined;
    let mailAvailable = true;
    if (deps.q !== undefined) {
      // A failed search is explained inside the screen, next to the search box, so
      await Promise.all([
        merged
          ? queryClient.prefetchQuery(unifiedSearchQuery(deps.q, deps.unread))
          : queryClient.prefetchQuery(searchQuery(accountId, deps.q, deps.unread)),
        mailboxes,
      ]);
    } else {
      const [available] = await Promise.all([
        readListUnlessUnavailable(queryClient, scope, deps.unread),
        // The heading and sidebar read the mailbox list. A failure there must not block
        // the page, so it is only warmed; each consumer shows its own error.
        mailboxes,
      ]);
      mailAvailable = available;
    }
    // The resolved view identity, so the screen subscribes to exactly this query.
    return {
      accountId,
      mailboxId: deps.mailbox,
      folder,
      category,
      unified,
      searchText: deps.q,
      unreadOnly: deps.unread,
      // The account's store failed to open: the screen explains it in place, beside the
      // sidebar, instead of replacing the whole workspace with the route error.
      mailUnavailable: !mailAvailable,
    };
  },
  component: InboxRoute,
});
