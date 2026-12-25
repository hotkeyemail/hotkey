import { useQuery } from "@tanstack/react-query";
import { getRouteApi } from "@tanstack/react-router";
import {
  type CurrentView,
  resolveCurrentView,
  viewedAccountQuery,
} from "../../../lib/current-view";
import { useAccounts } from "../../accounts/hooks/use-accounts";
import { useUiPreferences } from "../../preferences/hooks/use-ui-preferences";

const appRoute = getRouteApi("/_app");

/** The sidebar's scope, and the account and list the current address shows. */
export function useCurrentView(): CurrentView {
  const { accounts } = useAccounts();
  const { stored } = useUiPreferences();
  const viewed = useQuery(viewedAccountQuery).data ?? null;
  const search = appRoute.useSearch();
  return resolveCurrentView(
    {
      accountIds: accounts.map((account) => account.id),
      selected: stored.values.lastViewedAccountId ?? null,
      viewed,
    },
    search,
  );
}
