import type { QueryClient } from "@tanstack/react-query";
import { preferencesQuery } from "../preferences";
import { commands, type SidebarLayout } from "../tauri/generated/bindings";
import { settleCommand } from "../tauri/result";

/**
 * How the sidebar lists mail, and which account sections the person folded.
 *
 * Rust stores both in the preferences. The layout is an ordinary setting; folding is
 * saved on its own so a stale Settings save never undoes it.
 */
export type { SidebarLayout };

export const DEFAULT_SIDEBAR_LAYOUT: SidebarLayout = "accounts";

export type SidebarLayoutOption = {
  value: SidebarLayout;
  label: string;
  description: string;
};

export const sidebarLayoutOptions: readonly SidebarLayoutOption[] = [
  {
    value: "accounts",
    label: "By account",
    description: "Each account is a section holding its own Inbox and folders.",
  },
  {
    value: "grouped",
    label: "Grouped inboxes",
    description:
      "One Inbox and one set of folders for every account, with each message's account shown.",
  },
];

/** Whether an account's section is folded. Sections start unfolded. */
export function isAccountCollapsed(
  collapsedAccounts: readonly number[],
  accountId: number,
): boolean {
  return collapsedAccounts.includes(accountId);
}

/** The folded accounts after folding or unfolding one, kept sorted like Rust's list. */
export function withAccountCollapsed(
  collapsedAccounts: readonly number[],
  accountId: number,
  collapsed: boolean,
): number[] {
  const others = collapsedAccounts.filter((id) => id !== accountId);
  return collapsed ? [...others, accountId].sort((first, second) => first - second) : others;
}

/**
 * Folds or unfolds an account's section. The section changes at once; if Rust cannot store
 * it, the cache returns to what Rust has.
 */
export function setAccountCollapsed(
  queryClient: QueryClient,
  accountId: number,
  collapsed: boolean,
): void {
  // A refetch still running (after an earlier failed change) would otherwise land after this
  // write and bring back the list from before it.
  void queryClient.cancelQueries({ queryKey: preferencesQuery.queryKey });
  queryClient.setQueryData(preferencesQuery.queryKey, (state) =>
    state
      ? {
          ...state,
          values: {
            ...state.values,
            collapsedAccounts: withAccountCollapsed(
              state.values.collapsedAccounts,
              accountId,
              collapsed,
            ),
          },
        }
      : state,
  );
  const restoreStored = () =>
    queryClient.invalidateQueries({ queryKey: preferencesQuery.queryKey, refetchType: "all" });
  void settleCommand(commands.setAccountCollapsed(accountId, collapsed))
    .then((result) => (result.status === "error" ? restoreStored() : undefined))
    .catch(restoreStored);
}
