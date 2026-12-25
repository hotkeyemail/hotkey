import type { QueryClient } from "@tanstack/react-query";
import { preferencesQuery } from "../preferences";
import { commands } from "../tauri/generated/bindings";
import { settleCommand } from "../tauri/result";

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

/** The stored choice from the cached preferences, or `null` before they are read. */
export function readSelectedAccount(queryClient: QueryClient): number | null {
  return queryClient.getQueryData(preferencesQuery.queryKey)?.values.lastViewedAccountId ?? null;
}

/** Scope writes run one after another, so the last choice is the one stored last. */
let scopeWrites: Promise<unknown> = Promise.resolve();
let latestScopeChoice = 0;

/**
 * Shows a choice in the sidebar at once and has Rust store it. If Rust cannot, the cache returns
 * to what Rust has and `showStored` opens it. Only the newest choice reads the stored value back,
 * so a quick series of choices ends on the last. The result says whether it is still the newest.
 */
function storeScopeChoice(
  queryClient: QueryClient,
  accountId: number | null,
  showStored: () => Promise<void>,
): () => boolean {
  const choice = ++latestScopeChoice;
  const isNewest = () => choice === latestScopeChoice;
  void queryClient.cancelQueries({ queryKey: preferencesQuery.queryKey });
  queryClient.setQueryData(preferencesQuery.queryKey, (state) =>
    state ? { ...state, values: { ...state.values, lastViewedAccountId: accountId } } : state,
  );
  const readStored = async () => {
    if (isNewest()) {
      await queryClient.invalidateQueries({
        queryKey: preferencesQuery.queryKey,
        refetchType: "all",
      });
    }
  };
  const restore = async () => {
    await readStored();
    if (isNewest()) {
      // The sidebar already shows the stored scope, and the next write does not wait for a screen.
      showStored().catch(() => undefined);
    }
  };
  scopeWrites = scopeWrites
    .then(() => settleCommand(commands.setLastViewedAccount(accountId)))
    .then((result) => (result.status === "error" ? restore() : readStored()), restore);
  return isNewest;
}

/** The screens that follow the account the sidebar lists. */
type ScopeScreen = "/" | "/drafts";

export type AccountScopeRouter = {
  navigate: (options: { to: ScopeScreen; search: { account?: number } }) => Promise<void>;
  invalidate: () => Promise<unknown>;
};

/**
 * Chooses the account the sidebar lists, or All Accounts with `null`, and opens its Inbox or its
 * Drafts. The only way to change the scope, so the sidebar and the list always agree: a choice
 * Rust refuses to store opens the stored scope on the same screen, and a failed navigation puts
 * the previous scope back and rejects. A newer choice is never undone by an older one.
 */
export async function navigateAccountScope(
  queryClient: QueryClient,
  accountId: number | null,
  router: AccountScopeRouter,
  screen: ScopeScreen = "/",
): Promise<void> {
  const previous = readSelectedAccount(queryClient);
  const open = (account: number | null) =>
    router.navigate({ to: screen, search: account === null ? {} : { account } });
  const showStored = async () => {
    await open(readSelectedAccount(queryClient));
    await router.invalidate();
  };
  const isNewest = storeScopeChoice(queryClient, accountId, showStored);
  try {
    await open(accountId);
  } catch (error) {
    if (isNewest()) {
      storeScopeChoice(queryClient, previous, showStored);
    }
    throw error;
  }
  if (accountId === null) {
    // The address may already have named no account, and then navigating to it changes nothing.
    await router.invalidate();
  }
}
