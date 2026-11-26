import type { QueryClient } from "@tanstack/react-query";
import { preferencesQuery } from "../preferences";
import { commands } from "../tauri/generated/bindings";
import { settleCommand } from "../tauri/result";
import { resolveAccountId } from "../viewed-account";

/**
 * Which mail the sidebar lists: every account together, or one account.
 *
 * Rust keeps the choice with the machine's state (`null` is All Accounts), so the next launch
 * opens where the person left off. A choice that no longer fits what is connected falls back:
 * a removed account becomes All Accounts, and with a single account there is nothing to choose.
 */
export type AccountScope = { kind: "all" } | { kind: "account"; accountId: number };

/** The scope in effect for the connected accounts and the stored choice. */
export function resolveScope(
  accountIds: readonly number[],
  selected: number | null | undefined,
): AccountScope {
  if (accountIds.length === 1 && accountIds[0] !== undefined) {
    return { kind: "account", accountId: accountIds[0] };
  }
  if (selected !== null && selected !== undefined && accountIds.includes(selected)) {
    return { kind: "account", accountId: selected };
  }
  return { kind: "all" };
}

export function resolveViewAccount(
  accountIds: readonly number[],
  scope: AccountScope,
  named: number | undefined,
  viewed: number | null,
): number | undefined {
  return resolveAccountId(
    accountIds,
    named ?? (scope.kind === "account" ? scope.accountId : undefined),
    viewed,
  );
}

/** The stored choice from the cached preferences, or `null` before they are read. */
export function readSelectedAccount(queryClient: QueryClient): number | null {
  return queryClient.getQueryData(preferencesQuery.queryKey)?.values.lastViewedAccountId ?? null;
}

/** Scope writes run one after another, so the last choice is the one stored last. */
let scopeWrites: Promise<unknown> = Promise.resolve();
let latestScopeChoice = 0;
let latestScopeNavigation = 0;

/**
 * Chooses the account the sidebar lists, or All Accounts with `null`. The choice shows at once;
 * if Rust cannot store it, the cache returns to what Rust has and `onRestored` runs, so views
 * built from the refused choice can reload. Writes are serialized, and only the newest choice
 * reads the stored value back, so a quick series of choices ends on the last.
 */
export function setAccountScope(
  queryClient: QueryClient,
  accountId: number | null,
  onRestored?: () => void,
): void {
  const choice = ++latestScopeChoice;
  void queryClient.cancelQueries({ queryKey: preferencesQuery.queryKey });
  queryClient.setQueryData(preferencesQuery.queryKey, (state) =>
    state ? { ...state, values: { ...state.values, lastViewedAccountId: accountId } } : state,
  );
  const readStored = () =>
    queryClient.invalidateQueries({ queryKey: preferencesQuery.queryKey, refetchType: "all" });
  const restore = async () => {
    if (choice === latestScopeChoice) {
      await readStored();
      onRestored?.();
    }
  };
  // Rust refuses with a typed error result; a transport failure rejects. Both restore.
  scopeWrites = scopeWrites
    .then(() => settleCommand(commands.setLastViewedAccount(accountId)))
    .then((result) => {
      if (result.status === "error") {
        return restore();
      }
      return choice === latestScopeChoice ? readStored() : undefined;
    }, restore);
}

/** What the address says about the view: the pieces that name a mailbox, folder or merged list. */
export type ViewSearch = {
  account?: number;
  mailbox?: number;
  folder?: string;
  category?: string;
  unified?: string;
};

/**
 * Whether the Inbox with no account named lists every account together: the scope is All and
 * the address names nothing more specific. Mailboxes and folders belong to one account, and an
 * account named in the address anchors the view to it.
 */
export function showsMergedInbox(scope: AccountScope, search: ViewSearch): boolean {
  return (
    scope.kind === "all" &&
    search.account === undefined &&
    search.mailbox === undefined &&
    search.folder === undefined &&
    search.category === undefined
  );
}

export type AccountScopeRouter = {
  navigate: (options: { to: "/"; search: { account?: number } }) => Promise<void>;
  invalidate: () => Promise<unknown>;
};

/**
 * Shows the chosen scope's Inbox. All Accounts reloads even if navigation leaves an already
 * unnamed Inbox URL unchanged. A refused write returns the address to the restored scope, and
 * a failed navigation puts the previous scope back, so the sidebar and the list always agree.
 */
export async function navigateAccountScope(
  queryClient: QueryClient,
  accountId: number | null,
  router: AccountScopeRouter,
): Promise<void> {
  const previous = readSelectedAccount(queryClient);
  const navigation = ++latestScopeNavigation;
  const showStoredScope = async () => {
    if (navigation !== latestScopeNavigation) {
      return;
    }
    const stored = readSelectedAccount(queryClient);
    await router.navigate({ to: "/", search: stored === null ? {} : { account: stored } });
    await router.invalidate();
  };
  setAccountScope(queryClient, accountId, () => {
    // The address may still name the refused account; nothing more can be done if this fails.
    showStoredScope().catch(() => undefined);
  });
  try {
    await router.navigate({ to: "/", search: accountId === null ? {} : { account: accountId } });
  } catch (error) {
    // Only the newest navigation rolls back; an older one failing late must not undo a newer.
    if (navigation === latestScopeNavigation) {
      setAccountScope(queryClient, previous);
    }
    throw error;
  }
  if (accountId === null) {
    await router.invalidate();
  }
}
