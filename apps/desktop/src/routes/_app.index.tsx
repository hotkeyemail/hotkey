import { createFileRoute } from "@tanstack/react-router";
import { InboxRoute } from "../components/inbox";
import { DesktopRequestError } from "../lib/error";
import { accountsQuery, inboxQuery } from "../lib/mail";

export const Route = createFileRoute("/_app/")({
  validateSearch: (search: Record<string, unknown>): { offset?: number } => ({
    offset:
      typeof search.offset === "number" && Number.isSafeInteger(search.offset) && search.offset >= 0
        ? search.offset
        : 0,
  }),
  loaderDeps: ({ search }) => ({ account: search.account, offset: search.offset ?? 0 }),
  loader: async ({ deps, context: { queryClient } }) => {
    // Shares the layout's in-flight accounts read; a failure carries its own message.
    const accountId = deps.account ?? (await queryClient.ensureQueryData(accountsQuery))[0]?.id;
    if (accountId === undefined) {
      throw new DesktopRequestError("No accounts are available. Retry to reconnect.");
    }
    await queryClient.ensureQueryData(inboxQuery(accountId, deps.offset));
    // The resolved page identity, so the screen subscribes to exactly this query.
    return { accountId, offset: deps.offset };
  },
  component: InboxRoute,
});
