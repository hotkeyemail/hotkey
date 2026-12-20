import type { ViewedAccount } from "../account-scope";
import { categoryScope, type ListScope, type UnifiedRole, unifiedScope } from "../conversations";
import type { FolderCategory } from "../folders";
import { categoryTitle, unifiedTitle, viewTitle } from "../mailboxes";
import type { Folder, Mailbox_Serialize } from "../tauri/generated/bindings";

/** The parts of the address that name a list. */
export type ListSearch = {
  account?: number;
  mailbox?: number;
  folder?: string;
  category?: FolderCategory;
  unified?: UnifiedRole;
};

/**
 * The list an address shows, or `null` when it needs an account and none is connected.
 *
 * A mailbox or folder belongs to one account, so it comes before a list that merges accounts.
 * With nothing more specific named, All Accounts shows the merged Inbox and one account shows
 * its own; an account in the address anchors the view to that account.
 */
export function viewedList(
  { scope, accountId }: ViewedAccount,
  search: ListSearch,
): ListScope | null {
  const { mailbox: mailboxId, folder: path, unified, category } = search;
  if (mailboxId === undefined && path === undefined) {
    if (unified !== undefined) {
      return unifiedScope(unified);
    }
    if (category !== undefined) {
      return categoryScope(category);
    }
    if (scope.kind === "all" && search.account === undefined) {
      return { kind: "unifiedInbox" };
    }
  }
  if (accountId === undefined) {
    return null;
  }
  return mailboxId === undefined && path !== undefined
    ? { kind: "folder", accountId, path }
    : { kind: "mailbox", accountId, mailboxId };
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
