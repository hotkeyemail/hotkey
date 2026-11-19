import type { QueryClient } from "@tanstack/react-query";
import { createFileRoute } from "@tanstack/react-router";
import { InboxRoute } from "../components/inbox";
import { isMailboxUnavailable } from "../lib/error";
import { accountsQuery, NEWEST_PAGE, pagePositionFromSearch } from "../lib/mail";
import { mailboxesQuery, mailPageQuery } from "../lib/mailboxes";
import type { PagePosition } from "../lib/tauri/generated/bindings";

/**
 * Reads the page into the cache. Returns false when the account's mail cannot be opened,
 * which has its own inline state; every other failure keeps the route's error recovery.
 */
async function readPageUnlessUnavailable(
  queryClient: QueryClient,
  accountId: number,
  mailboxId: number | undefined,
  position: PagePosition,
): Promise<boolean> {
  try {
    await queryClient.ensureQueryData(mailPageQuery(accountId, mailboxId, position));
    return true;
  } catch (error) {
    if (isMailboxUnavailable(error)) {
      return false;
    }
    throw error;
  }
}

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
    const [mailAvailable] = await Promise.all([
      readPageUnlessUnavailable(queryClient, accountId, deps.mailbox, deps.page),
      // The heading and sidebar read the mailbox list. A failure there must not block
      // the page, so it is only warmed; each consumer shows its own error.
      queryClient.prefetchQuery(mailboxesQuery(accountId)),
    ]);
    // The resolved page identity, so the screen subscribes to exactly this query.
    return {
      accountId,
      mailboxId: deps.mailbox,
      page: deps.page,
      // The account's store failed to open: the screen explains it in place, beside the
      // sidebar, instead of replacing the whole workspace with the route error.
      mailUnavailable: !mailAvailable,
    };
  },
  component: InboxRoute,
});
