import { createFileRoute } from "@tanstack/react-router";
import { DraftsRoute } from "../components/drafts";
import { draftsQuery } from "../lib/drafts";
import { accountsQuery } from "../lib/mail";

/** The viewed account's stored drafts. The account comes from the layout's search. */
export const Route = createFileRoute("/_app/drafts")({
  loaderDeps: ({ search }) => ({ account: search.account }),
  loader: async ({ deps, context: { queryClient } }) => {
    // Shares the layout's in-flight accounts read; a failure carries its own message.
    const accountId = deps.account ?? (await queryClient.ensureQueryData(accountsQuery))[0]?.id;
    if (accountId === undefined) {
      return null;
    }
    await queryClient.ensureQueryData(draftsQuery(accountId));
    return { accountId };
  },
  component: DraftsRoute,
});
