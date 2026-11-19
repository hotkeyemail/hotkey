import { type QueryClient, queryOptions, useQuery } from "@tanstack/react-query";
import { preferencesQuery } from "../preferences";
import { commands } from "../tauri/generated/bindings";

/**
 * The account most recently viewed, so that opening the Inbox without naming an account returns
 * to the one the person was using instead of always the first.
 *
 * The query cache holds it for the session and the address still names the account whenever the
 * person picks one. Rust keeps no default account, but it does remember the last account viewed
 * (in the preference store), so the next launch opens where the person left off.
 */
const viewedAccountQuery = queryOptions<number | null>({
  queryKey: ["viewed-account"],
  // Never fetched: it only holds the last account a view resolved to.
  queryFn: () => null,
  enabled: false,
  initialData: null,
  staleTime: Number.POSITIVE_INFINITY,
  gcTime: Number.POSITIVE_INFINITY,
});

export function rememberViewedAccount(queryClient: QueryClient, accountId: number): void {
  if (readViewedAccount(queryClient) === accountId) {
    return;
  }
  queryClient.setQueryData(viewedAccountQuery.queryKey, accountId);
  queryClient.setQueryData(preferencesQuery.queryKey, (state) =>
    state ? { ...state, values: { ...state.values, lastViewedAccountId: accountId } } : state,
  );
  // A convenience, not a change the person is waiting on: if Rust cannot store it, the next
  // launch opens the first account.
  void commands.setLastViewedAccount(accountId).catch(() => undefined);
}

/** The account viewed in this session, else the one Rust remembered from the last launch. */
export function readViewedAccount(queryClient: QueryClient): number | null {
  return (
    queryClient.getQueryData(viewedAccountQuery.queryKey) ??
    queryClient.getQueryData(preferencesQuery.queryKey)?.values.lastViewedAccountId ??
    null
  );
}

export function useViewedAccount(): number | null {
  return useQuery(viewedAccountQuery).data ?? null;
}

/**
 * The account a view shows: the one named in the address, else the one viewed last if it is
 * still connected, else the first.
 */
export function resolveAccountId(
  accountIds: readonly number[],
  named: number | undefined,
  viewed: number | null,
): number | undefined {
  if (named !== undefined) {
    return named;
  }
  if (viewed !== null && accountIds.includes(viewed)) {
    return viewed;
  }
  return accountIds[0];
}
