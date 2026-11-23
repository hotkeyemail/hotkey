import { type QueryClient, queryOptions, useQuery } from "@tanstack/react-query";
import { preferencesQuery } from "../preferences";

/**
 * The account most recently viewed, so that opening the Inbox without naming an account returns
 * to the one the person was using instead of always the first.
 *
 * The query cache holds it for the session and the address still names the account whenever the
 * person picks one. It is not the sidebar's scope: viewing a folder of one account while the
 * sidebar lists every account does not change what the sidebar lists (see `lib/account-scope`).
 * The account Rust remembers as the scope is the fallback after a launch.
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

/**
 * Records the account a view resolved to for this session. Written every time, because the value
 * read back may come from the stored scope, which choosing All Accounts clears.
 */
export function rememberViewedAccount(queryClient: QueryClient, accountId: number): void {
  queryClient.setQueryData(viewedAccountQuery.queryKey, accountId);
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
