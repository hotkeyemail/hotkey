import { createFileRoute } from "@tanstack/react-router";
import { InboxRoute } from "../components/inbox";
import { DesktopRequestError } from "../lib/error";
import { accountsQuery, inboxQuery, NEWEST_PAGE, pagePositionFromSearch } from "../lib/mail";
import type { PagePosition } from "../lib/tauri/generated/bindings";

export const Route = createFileRoute("/_app/")({
  validateSearch: (search: Record<string, unknown>): { page?: PagePosition } => ({
    page: pagePositionFromSearch(search.page),
  }),
  loaderDeps: ({ search }) => ({ account: search.account, page: search.page ?? NEWEST_PAGE }),
  loader: async ({ deps, context: { queryClient } }) => {
    // Shares the layout's in-flight accounts read; a failure carries its own message.
    const accountId = deps.account ?? (await queryClient.ensureQueryData(accountsQuery))[0]?.id;
    if (accountId === undefined) {
      throw new DesktopRequestError("No accounts are available. Retry to reconnect.");
    }
    await queryClient.ensureQueryData(inboxQuery(accountId, deps.page));
    // The resolved page identity, so the screen subscribes to exactly this query.
    return { accountId, page: deps.page };
  },
  component: InboxRoute,
});
