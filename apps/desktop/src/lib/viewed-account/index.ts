import { type QueryClient, queryOptions, useQuery } from "@tanstack/react-query";

/**
 * The account most recently viewed, so that opening the Inbox without naming an account returns
 * to the one the person was using instead of always the first.
 *
 * This is route state, not a preference: it lives in the query cache for the session and the
 * address still names the account whenever the person picks one. Rust keeps no default account.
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
  queryClient.setQueryData(viewedAccountQuery.queryKey, accountId);
}

export function readViewedAccount(queryClient: QueryClient): number | null {
  return queryClient.getQueryData(viewedAccountQuery.queryKey) ?? null;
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
