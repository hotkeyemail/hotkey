import type { QueryClient } from "@tanstack/react-query";
import { createFileRoute } from "@tanstack/react-router";
import { InboxRoute } from "../components/inbox";
import { conversationPageQuery, type ListScope, unifiedScope } from "../lib/conversations";
import { isMailboxUnavailable } from "../lib/error";
import { accountsQuery, NEWEST_PAGE, pagePositionFromSearch } from "../lib/mail";
import { mailboxesQuery } from "../lib/mailboxes";
import { preferencesQuery } from "../lib/preferences";
import { searchQuery, searchTextFromParam, unreadOnlyFromParam } from "../lib/search";
import type { PagePosition } from "../lib/tauri/generated/bindings";
import { readViewedAccount, rememberViewedAccount, resolveAccountId } from "../lib/viewed-account";

type InboxSearch = {
  page?: PagePosition;
  /** Search text. While present the screen shows search results, not a mailbox page. */
  q?: string;
  /** Lists only unread messages, in the mailbox or in the search results. */
  unread?: true;
};

/**
 * Reads the page into the cache. Returns false when the account's mail cannot be opened,
 * which has its own inline state; every other failure keeps the route's error recovery.
 */
async function readPageUnlessUnavailable(
  queryClient: QueryClient,
  scope: ListScope,
  position: PagePosition,
  unreadOnly: boolean,
): Promise<boolean> {
  try {
    await queryClient.ensureQueryData(conversationPageQuery(scope, position, unreadOnly));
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
    page: pagePositionFromSearch(search.page),
    q: searchTextFromParam(search.q),
    unread: unreadOnlyFromParam(search.unread),
  }),
  loaderDeps: ({ search }) => ({
    account: search.account,
    mailbox: search.mailbox,
    unified: search.unified,
    page: search.page ?? NEWEST_PAGE,
    q: search.q,
    unread: search.unread === true,
  }),
  loader: async ({ deps, context: { queryClient } }) => {
    // Shares the layout's in-flight accounts read; a failure carries its own message.
    const accounts = await queryClient.ensureQueryData(accountsQuery);
    // The remembered account comes from the stored preferences; without them the first one opens.
    await queryClient.ensureQueryData(preferencesQuery).catch(() => undefined);
    const accountId = resolveAccountId(
      accounts.map((account) => account.id),
      deps.account,
      readViewedAccount(queryClient),
    );
    if (accountId === undefined) {
      return null;
    }
    // A merged view is one role of every account; it has no mailbox of its own and does not
    // change which account was viewed last.
    const unified = deps.mailbox === undefined ? deps.unified : undefined;
    if (unified === undefined) {
      rememberViewedAccount(queryClient, accountId);
    }
    const mailboxes = queryClient.prefetchQuery(mailboxesQuery(accountId));
    const scope: ListScope =
      unified === undefined
        ? { kind: "mailbox", accountId, mailboxId: deps.mailbox }
        : unifiedScope(unified);
    let mailAvailable = true;
    if (deps.q !== undefined && unified === undefined) {
      // A failed search is explained inside the screen, next to the search box, so
      // it is only warmed here; the person keeps their query and can edit it.
      await Promise.all([
        queryClient.prefetchQuery(searchQuery(accountId, deps.q, deps.unread)),
        mailboxes,
      ]);
    } else {
      const [available] = await Promise.all([
        readPageUnlessUnavailable(queryClient, scope, deps.page, deps.unread),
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
      unified,
      page: deps.page,
      // Search covers one account at a time, so a merged view has none.
      searchText: unified === undefined ? deps.q : undefined,
      unreadOnly: deps.unread,
      // The account's store failed to open: the screen explains it in place, beside the
      // sidebar, instead of replacing the whole workspace with the route error.
      mailUnavailable: !mailAvailable,
    };
  },
  component: InboxRoute,
});
