import { createFileRoute } from "@tanstack/react-router";
import { DraftsRoute } from "../components/drafts";
import { loadCurrentView } from "../lib/current-view";
import { draftsQuery } from "../lib/drafts";

/** The viewed account's stored drafts. The account comes from the layout's search. */
export const Route = createFileRoute("/_app/drafts")({
  loaderDeps: ({ search }) => ({ account: search.account }),
  loader: {
    // The sidebar can list another account by the time the person comes back to the same address,
    // so an earlier answer is not shown while the new one loads.
    staleReloadMode: "blocking",
    handler: async ({ deps, context: { queryClient } }) => {
      const { accountId } = await loadCurrentView(queryClient, deps);
      if (accountId === undefined) {
        return null;
      }
      await queryClient.ensureQueryData(draftsQuery(accountId));
      return { accountId };
    },
  },
  component: DraftsRoute,
});
