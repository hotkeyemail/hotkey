import { createFileRoute } from "@tanstack/react-router";
import { InboxRoute } from "../components/inbox";
import { accountsQuery, NEWEST_PAGE, pagePositionFromSearch } from "../lib/mail";
import { mailboxesQuery, mailPageQuery } from "../lib/mailboxes";
import { searchQuery, searchTextFromParam, unreadOnlyFromParam } from "../lib/search";
import type { PagePosition } from "../lib/tauri/generated/bindings";

type InboxSearch = {
  page?: PagePosition;
  /** Search text. While present the screen shows search results, not a mailbox page. */
  q?: string;
  /** Lists only unread messages, in the mailbox or in the search results. */
  unread?: true;
};

export const Route = createFileRoute("/_app/")({
  validateSearch: (search: Record<string, unknown>): InboxSearch => ({
    page: pagePositionFromSearch(search.page),
    q: searchTextFromParam(search.q),
    unread: unreadOnlyFromParam(search.unread),
  }),
  loaderDeps: ({ search }) => ({
    account: search.account,
    mailbox: search.mailbox,
    page: search.page ?? NEWEST_PAGE,
    q: search.q,
    unread: search.unread === true,
  }),
  loader: async ({ deps, context: { queryClient } }) => {
    // Shares the layout's in-flight accounts read; a failure carries its own message.
    const accountId = deps.account ?? (await queryClient.ensureQueryData(accountsQuery))[0]?.id;
    if (accountId === undefined) {
      return null;
    }
    const mailboxes = queryClient.prefetchQuery(mailboxesQuery(accountId));
    if (deps.q !== undefined) {
      // A failed search is explained inside the screen, next to the search box, so
      // it is only warmed here; the person keeps their query and can edit it.
      await Promise.all([
        queryClient.prefetchQuery(searchQuery(accountId, deps.q, deps.unread)),
        mailboxes,
      ]);
    } else {
      await Promise.all([
        queryClient.ensureQueryData(mailPageQuery(accountId, deps.mailbox, deps.page, deps.unread)),
        // The heading and sidebar read the mailbox list. A failure there must not block
        // the page, so it is only warmed; each consumer shows its own error.
        mailboxes,
      ]);
    }
    // The resolved view identity, so the screen subscribes to exactly this query.
    return {
      accountId,
      mailboxId: deps.mailbox,
      page: deps.page,
      searchText: deps.q,
      unreadOnly: deps.unread,
    };
  },
  component: InboxRoute,
});
