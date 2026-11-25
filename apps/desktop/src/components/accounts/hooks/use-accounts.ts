import { useQuery } from "@tanstack/react-query";
import { useMemo } from "react";
import { orderedAccounts } from "../../../lib/account-profile/order";
import { describeError } from "../../../lib/error";
import { accountStatusQuery, accountsQuery } from "../../../lib/mail";
import type { Account } from "../../../lib/tauri/generated/bindings";

const noAccounts: Account[] = [];

/** Registered accounts, or none with a safe explanation when Rust could not list them. */
export function useAccounts(): { accounts: Account[]; error: string | null } {
  const query = useQuery(accountsQuery);
  const status = useQuery(accountStatusQuery);
  const statuses = status.data?.accounts;
  // The list is read once; the pushed status carries each account's current appearance and the
  // person's order, so the two are merged here.
  const accounts = useMemo(
    () => (query.data ? orderedAccounts(query.data, statuses) : noAccounts),
    [query.data, statuses],
  );
  return {
    accounts,
    error: query.error ? describeError(query.error) : null,
  };
}
