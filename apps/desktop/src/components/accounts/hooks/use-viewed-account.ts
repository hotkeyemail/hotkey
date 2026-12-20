import { useQuery } from "@tanstack/react-query";
import { getRouteApi } from "@tanstack/react-router";
import { resolveViewedAccount, type ViewedAccount } from "../../../lib/account-scope";
import { viewedAccountQuery } from "../../../lib/viewed-account";
import { useUiPreferences } from "../../preferences/hooks/use-ui-preferences";
import { useAccounts } from "./use-accounts";

const appRoute = getRouteApi("/_app");

/** The sidebar's scope and the account the current address shows. */
export function useViewedAccount(): ViewedAccount {
  const { accounts } = useAccounts();
  const { stored } = useUiPreferences();
  return resolveViewedAccount({
    accountIds: accounts.map((account) => account.id),
    named: appRoute.useSearch().account,
    selected: stored.values.lastViewedAccountId ?? null,
    viewed: useQuery(viewedAccountQuery).data ?? null,
  });
}
