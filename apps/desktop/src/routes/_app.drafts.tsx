import { createFileRoute } from "@tanstack/react-router";
import { DraftsRoute } from "../components/drafts";
import { loadViewedAccount } from "../lib/account-scope";
import { draftsQuery } from "../lib/drafts";

/** The viewed account's stored drafts. The account comes from the layout's search. */
export const Route = createFileRoute("/_app/drafts")({
  loaderDeps: ({ search }) => ({ account: search.account }),
  loader: async ({ deps, context: { queryClient } }) => {
    const { accountId } = await loadViewedAccount(queryClient, deps.account);
    if (accountId === undefined) {
      return null;
    }
    await queryClient.ensureQueryData(draftsQuery(accountId));
    return { accountId };
  },
  component: DraftsRoute,
});
