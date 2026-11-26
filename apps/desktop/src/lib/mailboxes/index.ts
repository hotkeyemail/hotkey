import { queryOptions } from "@tanstack/react-query";
import type { UnifiedRole } from "../conversations";
import { describeCommandError } from "../error";
import { categoryTitles, type FolderCategory, folderTitle } from "../folders";
import { INBOX_PAGE_SIZE, inboxQuery, mailKeys, pageCachePolicy } from "../mail";
import {
  commands,
  type Mailbox_Serialize,
  type MailboxRole,
  type PagePosition,
} from "../tauri/generated/bindings";
import { readCommand } from "../tauri/result";

/**
 * Mailboxes are Gmail labels or IMAP folders. Rust lists them with their fixed roles;
 * this module caches those lists, reads pages of any mailbox, and decides how the
 * navigation presents them.
 */

export function mailboxesQuery(accountId: number) {
  return queryOptions({
    queryKey: [...mailKeys.account(accountId), "mailboxes"],
    queryFn: () => readCommand(commands.mailboxes(accountId), describeCommandError),
    // Mailboxes change with synchronization; the account's change event
    // invalidates them with everything else cached for the account.
    staleTime: 30_000,
  });
}

/** One page of any of the account's mailboxes, found from a cursor Rust returned. */
export function mailboxPageQuery(
  accountId: number,
  mailboxId: number,
  position: PagePosition,
  unreadOnly = false,
) {
  return queryOptions({
    queryKey: [
      ...mailKeys.account(accountId),
      "mailbox",
      mailboxId,
      { position, limit: INBOX_PAGE_SIZE, unreadOnly },
    ],
    queryFn: () =>
      readCommand(
        commands.mailboxPage({
          accountId,
          mailboxId,
          position,
          limit: INBOX_PAGE_SIZE,
          unreadOnly,
        }),
        describeCommandError,
      ),
    ...pageCachePolicy,
  });
}

/** The Inbox when no mailbox is chosen, otherwise that mailbox. */
export function mailPageQuery(
  accountId: number,
  mailboxId: number | undefined,
  position: PagePosition,
  unreadOnly = false,
) {
  if (mailboxId === undefined) {
    return inboxQuery(accountId, position, unreadOnly);
  }
  return mailboxPageQuery(accountId, mailboxId, position, unreadOnly);
}

/** Reads a mailbox ID from untrusted URL state. Rust still checks that it exists. */
export function mailboxIdFromSearch(value: unknown): number | undefined {
  if (typeof value !== "number" || !Number.isSafeInteger(value) || value <= 0) {
    return undefined;
  }
  return value;
}

const roleTitles: Record<MailboxRole, string> = {
  inbox: "Inbox",
  starred: "Starred",
  sent: "Sent",
  drafts: "Drafts",
  archive: "Archive",
  all: "All Mail",
  trash: "Trash",
  spam: "Spam",
};

/** The roles listed under the Inbox entry, in the order the sidebar shows them. */
const navigationRoles: MailboxRole[] = [
  "starred",
  "sent",
  "drafts",
  "archive",
  "all",
  "spam",
  "trash",
];

/**
 * One sidebar entry below the Inbox. Drafts is not a mailbox page: Rust keeps the drafts
 * itself, and the Drafts mailbox only holds the provider's copies of the same messages.
 */
export type NavigationPlace = { kind: "mailbox"; mailbox: Mailbox_Serialize } | { kind: "drafts" };

export type MailboxNavigation = {
  /** The entries below the Inbox, in display order. */
  places: NavigationPlace[];
};

/**
 * The sidebar's view of an account's mailboxes with a fixed role. The Inbox has its own entry that
 * does not depend on the list, so it is left out. Drafts is always present because every account
 * keeps drafts, whatever its provider lists. The categories and the account's own labels are
 * folders; see `lib/folders`.
 */
export function mailboxNavigation(mailboxes: Mailbox_Serialize[]): MailboxNavigation {
  const places = navigationRoles.flatMap((role): NavigationPlace[] => {
    if (role === "drafts") {
      return [{ kind: "drafts" }];
    }
    const mailbox = mailboxes.find((candidate) => candidate.role === role);
    return mailbox ? [{ kind: "mailbox", mailbox }] : [];
  });
  return { places };
}

/**
 * Whether the sidebar shows how many conversations in a mailbox are unread. The Inbox, Spam,
 * Starred and the account's own labels do; Sent, Drafts, Trash, Archive and All Mail hold mail
 * that is not waiting to be read, so a count there would only be noise. Categories show none:
 * a Promotions count is mostly noise too.
 */
export function showsUnreadCount(role: MailboxRole | null): boolean {
  return role === null || role === "inbox" || role === "starred" || role === "spam";
}

/** The heading of a mailbox: its role's name, a category's tab name, or the label's own name. */
export function mailboxTitle(mailbox: Mailbox_Serialize): string {
  return mailbox.role === null ? folderTitle(mailbox) : roleTitles[mailbox.role];
}

/** The heading of an inbox category merged across accounts. */
export function categoryTitle(category: FolderCategory): string {
  return categoryTitles[category];
}

/** The heading of a role merged across accounts: "All inboxes", else the role's name. */
export function unifiedTitle(role: UnifiedRole): string {
  if (role === "inbox") {
    return "All inboxes";
  }
  return role === "reminders" ? "Remind Me" : roleTitles[role];
}

/** The heading of the page being shown: the Inbox when no mailbox is chosen. */
export function viewTitle(mailboxes: Mailbox_Serialize[], mailboxId: number | undefined): string {
  if (mailboxId === undefined) {
    return roleTitles.inbox;
  }
  const mailbox = mailboxes.find((candidate) => candidate.id === mailboxId);
  return mailbox ? mailboxTitle(mailbox) : "Mailbox";
}
