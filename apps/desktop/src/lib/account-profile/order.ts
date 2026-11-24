import type { Account, AccountStatus } from "../tauri/generated/bindings";

/**
 * The accounts in the person's order, with each one's appearance as the status snapshot last
 * pushed it. The account list is read once and stays cached; the snapshot follows every edit
 * and reordering, so the two are merged here.
 */
export function orderedAccounts(
  accounts: readonly Account[],
  statuses: readonly AccountStatus[] | undefined,
): Account[] {
  if (!statuses) {
    return [...accounts];
  }
  const byId = new Map(accounts.map((account) => [account.id, account]));
  const ordered: Account[] = [];
  for (const status of statuses) {
    const account = byId.get(status.id);
    if (account) {
      ordered.push({ ...account, appearance: status.appearance });
      byId.delete(status.id);
    }
  }
  // An account the snapshot does not list yet keeps its place after the others.
  return [...ordered, ...byId.values()];
}

/** The account with this ID, if it is still connected. */
export function accountNamed(accounts: readonly Account[], id: number | null | undefined) {
  return id === null || id === undefined ? undefined : accounts.find((item) => item.id === id);
}
