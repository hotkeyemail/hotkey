import { useQueries, useQuery } from "@tanstack/react-query";
import {
  type AccountStanding,
  standingOf,
  standingPhrase,
  standingSummary,
} from "../../../lib/account-standing";
import { attentionQuery } from "../../../lib/attention";
import { describeAccountSync, syncSnapshotQuery } from "../../../lib/sync";
import type { Account } from "../../../lib/tauri/generated/bindings";
import { useAccountStatus } from "../../accounts/hooks/use-account-status";
import { useClock } from "./use-clock";

/**
 * Every account's standing, from the status Rust pushes, its sync snapshot and the work waiting
 * on the person. Settings reads the same words from here.
 */
export function useAccountStandings(accounts: readonly Account[]): AccountStanding[] {
  const status = useAccountStatus();
  const attention = useQuery(attentionQuery);
  const now = useClock();
  const snapshots = useQueries({ queries: accounts.map((a) => syncSnapshotQuery(a.id)) });
  return accounts.map((account, index) => {
    const accountStatus = status.data?.accounts.find((item) => item.id === account.id);
    const indicator = describeAccountSync(
      accountStatus,
      snapshots[index]?.data,
      now,
      status.isError,
    );
    const stuck = attention.data?.find((entry) => entry.accountId === account.id);
    const storageIssue = account.storageIssue ?? null;
    const standing = standingOf(accountStatus, indicator, stuck, storageIssue);
    return {
      accountId: account.id,
      standing,
      phrase: standingPhrase(standing, indicator, stuck, storageIssue),
      summary: standingSummary(standing, indicator, stuck, storageIssue),
    };
  });
}
