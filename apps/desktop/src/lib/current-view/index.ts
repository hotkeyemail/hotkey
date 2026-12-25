import { type QueryClient, queryOptions } from "@tanstack/react-query";
import { orderedAccounts } from "../account-profile";
import { type AccountScope, readSelectedAccount, resolveScope } from "../account-scope";
import {
  categoryScope,
  type ListScope,
  type UnifiedRole,
  unifiedFromParam,
  unifiedScope,
} from "../conversations";
import { categoryFromParam, type FolderCategory, folderPathFromParam } from "../folders";
import { accountStatusQuery, accountsQuery } from "../mail";
import { categoryTitle, mailboxIdFromSearch, unifiedTitle, viewTitle } from "../mailboxes";
import { preferencesQuery } from "../preferences";
import { searchTextFromParam, unreadOnlyFromParam } from "../search";
import type { Folder, Mailbox_Serialize } from "../tauri/generated/bindings";

/**
 * Which list the person is viewing. The address, the account the sidebar lists and the account
 * viewed last decide it together, so an address alone does not say what it shows. Screens
 * resolve it as they render; a route loader resolves it only to warm the queries they read.
 */

/** The parts of the address that name a list. */
export type ListSearch = {
  account?: number;
  mailbox?: number;
  folder?: string;
  category?: FolderCategory;
  unified?: UnifiedRole;
};

/** Everything the address says about a list: which one, the search text and the unread filter. */
export type ListAddress = ListSearch & {
  /** Search text. While present the screen shows search results, not a mailbox page. */
  q?: string;
  /** Lists only unread messages, in the mailbox or in the search results. */
  unread?: true;
};

/** Reads the parts that name a list from untrusted URL state. */
export function listSearchFromParams(search: Record<string, unknown>): ListSearch {
  const { account } = search;
  return {
    account:
      typeof account === "number" && Number.isSafeInteger(account) && account > 0
        ? account
        : undefined,
    mailbox: mailboxIdFromSearch(search.mailbox),
    folder: folderPathFromParam(search.folder),
    category: categoryFromParam(search.category),
    unified: unifiedFromParam(search.unified),
  };
}

/** Reads a whole list address from untrusted URL state. */
export function listAddressFromParams(search: Record<string, unknown>): ListAddress {
  return {
    ...listSearchFromParams(search),
    q: searchTextFromParam(search.q),
    unread: unreadOnlyFromParam(search.unread),
  };
}

/** What the current view is worked out from, beside the address. */
export type ViewChoices = {
  /** The connected accounts in the order they are shown. */
  accountIds: readonly number[];
  /** The account the sidebar is filtered to, or `null` for All Accounts. */
  selected: number | null;
  /** The account viewed last. */
  viewed: number | null;
};

export type CurrentView = {
  /** Which mail the sidebar lists. */
  scope: AccountScope;
  /** The account the view is anchored to, or `undefined` when none is connected. */
  accountId: number | undefined;
  /** The list the address shows, or `null` when no account is connected. */
  list: ListScope | null;
};

/**
 * The view an address shows. Its account is the one named in the address, else the one the
 * sidebar is filtered to, else the one viewed last, else the first. A mailbox or folder named
 * with an account that is not connected is never looked up in another one.
 */
export function resolveCurrentView(choices: ViewChoices, search: ListSearch): CurrentView {
  const { accountIds, selected, viewed } = choices;
  const scope = resolveScope(accountIds, selected);
  const preferred = [
    search.account,
    scope.kind === "account" ? scope.accountId : undefined,
    viewed,
  ];
  const accountId =
    preferred.find((id) => typeof id === "number" && accountIds.includes(id)) ?? accountIds[0];
  if (accountId === undefined) {
    return { scope, accountId, list: null };
  }
  const { category, unified } = search;
  const missing = search.account !== undefined && search.account !== accountId;
  const named = missing ? { category, unified } : search;
  return { scope, accountId, list: listAt(scope, accountId, named) };
}

/**
 * A mailbox or folder belongs to one account, so it comes before a list that merges accounts.
 * With nothing more specific named, All Accounts shows the merged Inbox and one account shows
 * its own; an account in the address anchors the view to that account.
 */
function listAt(scope: AccountScope, accountId: number, search: ListSearch): ListScope {
  const { mailbox: mailboxId, folder: path, unified, category } = search;
  if (mailboxId !== undefined) {
    return { kind: "mailbox", accountId, mailboxId };
  }
  if (path !== undefined) {
    return { kind: "folder", accountId, path };
  }
  if (unified !== undefined) {
    return unifiedScope(unified);
  }
  if (category !== undefined) {
    return categoryScope(category);
  }
  return scope.kind === "all" && search.account === undefined
    ? { kind: "unifiedInbox" }
    : { kind: "mailbox", accountId, mailboxId };
}

/** The view an address shows, for a route loader, which reads the accounts and choices first. */
export async function loadCurrentView(
  queryClient: QueryClient,
  search: ListSearch,
): Promise<CurrentView> {
  const [accounts] = await Promise.all([
    queryClient.ensureQueryData(accountsQuery),
    // Without the stored preferences nothing was chosen, so the view falls back.
    queryClient.ensureQueryData(preferencesQuery).catch(() => undefined),
  ]);
  const statuses = queryClient.getQueryData(accountStatusQuery.queryKey)?.accounts;
  return resolveCurrentView(
    {
      accountIds: orderedAccounts(accounts, statuses).map((account) => account.id),
      selected: readSelectedAccount(queryClient),
      viewed: queryClient.getQueryData(viewedAccountQuery.queryKey) ?? null,
    },
    search,
  );
}

/**
 * The account whose own mail was viewed last in this session, so that a view that names no
 * account returns to the one the person was using instead of always the first.
 *
 * It is not the sidebar's scope: viewing a folder of one account while the sidebar lists every
 * account does not change what the sidebar lists.
 */
export const viewedAccountQuery = queryOptions<number | null>({
  queryKey: ["viewed-account"],
  queryFn: () => null,
  enabled: false,
  initialData: null,
  staleTime: Number.POSITIVE_INFINITY,
  gcTime: Number.POSITIVE_INFINITY,
});

/** Records the account of a view that shows one account's mail. A merged list names none. */
export function rememberViewedAccount(queryClient: QueryClient, { list }: CurrentView): void {
  if (list !== null && !isMergedList(list)) {
    queryClient.setQueryData(viewedAccountQuery.queryKey, list.accountId);
  }
}

/** A list that takes conversations from every account, so it names none. */
type MergedList = Exclude<ListScope, { accountId: number }>;

/** Whether the list takes conversations from every account. */
export function isMergedList(list: ListScope): list is MergedList {
  switch (list.kind) {
    case "unifiedInbox":
    case "unifiedRole":
    case "unifiedCategory":
    case "reminders":
      return true;
    case "mailbox":
    case "folder":
      return false;
  }
}

/** The role a list merges across accounts, if it merges one. */
export function mergedRoleOf(list: ListScope): UnifiedRole | undefined {
  switch (list.kind) {
    case "unifiedInbox":
      return "inbox";
    case "reminders":
      return "reminders";
    case "unifiedRole":
      return list.role;
    case "unifiedCategory":
    case "mailbox":
    case "folder":
      return undefined;
  }
}

/** The list's title. `mailboxes` are those of the account the list belongs to. */
export function listTitle(list: ListScope, mailboxes: Mailbox_Serialize[]): string {
  switch (list.kind) {
    case "unifiedInbox":
      return unifiedTitle("inbox");
    case "reminders":
      return unifiedTitle("reminders");
    case "unifiedRole":
      return unifiedTitle(list.role);
    case "unifiedCategory":
      return categoryTitle(list.category);
    case "folder":
      return list.path;
    case "mailbox":
      return viewTitle(mailboxes, list.mailboxId);
  }
}

/**
 * The folder a move takes a conversation out of: the Inbox, with its categories and Reminders,
 * or Spam. Any other list keeps a conversation that moves. `mailboxes` are those of the account
 * the list belongs to.
 */
export function moveSource(
  list: ListScope,
  mailboxes: Mailbox_Serialize[],
): Extract<Folder, "inbox" | "spam"> | undefined {
  switch (list.kind) {
    case "unifiedInbox":
    case "unifiedCategory":
    case "reminders":
      return "inbox";
    case "unifiedRole":
      return list.role === "spam" ? "spam" : undefined;
    case "folder":
      return undefined;
    case "mailbox": {
      if (list.mailboxId === undefined) {
        return "inbox";
      }
      const mailbox = mailboxes.find((item) => item.id === list.mailboxId);
      if (mailbox?.kind.kind === "category") {
        return "inbox";
      }
      return mailbox?.role === "spam" ? "spam" : undefined;
    }
  }
}
