import { createFileRoute } from "@tanstack/react-router";
import { InboxRoute } from "../components/inbox";
import { accountsQuery, NEWEST_PAGE, pagePositionFromSearch } from "../lib/mail";
import { mailboxesQuery, mailPageQuery } from "../lib/mailboxes";
import type { PagePosition } from "../lib/tauri/generated/bindings";

export const Route = createFileRoute("/_app/")({
  validateSearch: (search: Record<string, unknown>): { page?: PagePosition } => ({
    page: pagePositionFromSearch(search.page),
  }),
  loaderDeps: ({ search }) => ({
    account: search.account,
    mailbox: search.mailbox,
    page: search.page ?? NEWEST_PAGE,
  }),
  loader: async ({ deps, context: { queryClient } }) => {
    // Shares the layout's in-flight accounts read; a failure carries its own message.
    const accountId = deps.account ?? (await queryClient.ensureQueryData(accountsQuery))[0]?.id;
    if (accountId === undefined) {
      return null;
    }
    await Promise.all([
      queryClient.ensureQueryData(mailPageQuery(accountId, deps.mailbox, deps.page)),
      // The heading and sidebar read the mailbox list. A failure there must not block
      // the page, so it is only warmed; each consumer shows its own error.
      queryClient.prefetchQuery(mailboxesQuery(accountId)),
    ]);
    // The resolved page identity, so the screen subscribes to exactly this query.
    return { accountId, mailboxId: deps.mailbox, page: deps.page };
  },
  component: InboxRoute,
});
